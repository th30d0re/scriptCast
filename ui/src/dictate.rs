//! On-device note dictation through a lazily started Phonon-2 server.

use eframe::egui;
use rodio::{Source, microphone::MicrophoneBuilder};
use serde::Deserialize;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

const READY_TIMEOUT: Duration = Duration::from_secs(120);

/// The one server child this process owns. It lives outside the callers'
/// locks so [`shutdown`] can stop it while another thread is still loading.
static CHILD: Mutex<Option<(Child, u16)>> = Mutex::new(None);
static CLOSED: AtomicBool = AtomicBool::new(false);

fn child_slot() -> std::sync::MutexGuard<'static, Option<(Child, u16)>> {
    CHILD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn stop_child(slot: &mut Option<(Child, u16)>) {
    if let Some((mut child, _)) = slot.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Stop the server. Call on every way out of the process.
pub fn shutdown() {
    CLOSED.store(true, Ordering::SeqCst);
    stop_child(&mut child_slot());
}

#[derive(Debug)]
struct Server {
    project: Option<PathBuf>,
    fermion: Option<PathBuf>,
}

impl Server {
    /// Finding the engine runs Python probes, so never call this on the UI thread.
    fn locate(&mut self) -> Result<PathBuf, String> {
        if let Some(fermion) = &self.fermion {
            return Ok(fermion.clone());
        }
        let fermion = resolve_fermion(self.project.as_deref())?;
        self.fermion = Some(fermion.clone());
        Ok(fermion)
    }

    fn ensure(&mut self) -> Result<u16, String> {
        let fermion = self.locate()?;
        let port = {
            let mut slot = child_slot();
            if CLOSED.load(Ordering::SeqCst) {
                return Err("scriptCast is closing".into());
            }
            if slot
                .as_mut()
                .is_some_and(|(child, _)| !matches!(child.try_wait(), Ok(None)))
            {
                *slot = None;
            }
            match slot.as_ref() {
                Some((_, port)) => *port,
                None => {
                    let port = free_port()?;
                    let child = Command::new(&fermion)
                        .args(["serve", "phonon-2", "--port", &port.to_string()])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .map_err(|e| format!("Could not start Phonon-2: {e}"))?;
                    *slot = Some((child, port));
                    port
                }
            }
        };
        let deadline = Instant::now() + READY_TIMEOUT;
        loop {
            let alive = child_slot()
                .as_mut()
                .is_some_and(|(child, _)| matches!(child.try_wait(), Ok(None)));
            if !alive {
                stop_child(&mut child_slot());
                return Err("Phonon-2 stopped while loading".into());
            }
            if health(port).is_ok() {
                return Ok(port);
            }
            if Instant::now() >= deadline {
                stop_child(&mut child_slot());
                return Err("Phonon-2 health check timed out after 120 seconds".into());
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Disabled,
    Loading,
    Idle,
    Starting,
    Recording,
    Transcribing,
    Error,
}

#[derive(Debug)]
struct Recording {
    stop: Arc<AtomicBool>,
    discard: Arc<AtomicBool>,
    started: Instant,
}

#[derive(Debug)]
enum Event {
    Ready,
    Unavailable(String),
    Recording,
    Captured(Result<(Vec<f32>, u32, u16), String>),
    Text(Result<String, String>),
}

#[derive(Debug)]
pub struct Dictation {
    pub state: State,
    pub error: Option<String>,
    server: Option<Arc<Mutex<Server>>>,
    recording: Option<Recording>,
    events_tx: mpsc::Sender<Event>,
    events_rx: Receiver<Event>,
    project: Option<PathBuf>,
}

impl Default for Dictation {
    fn default() -> Self {
        let (events_tx, events_rx) = mpsc::channel();
        Self {
            state: State::Disabled,
            error: None,
            server: None,
            recording: None,
            events_tx,
            events_rx,
            project: None,
        }
    }
}

impl Dictation {
    pub fn warm(&mut self, project: Option<&Path>, ctx: &egui::Context) {
        self.project = project.map(Path::to_path_buf);
        if self.server.is_some() && !matches!(self.state, State::Disabled | State::Error) {
            return;
        }
        let server = Arc::new(Mutex::new(Server {
            project: self.project.clone(),
            fermion: None,
        }));
        self.server = Some(Arc::clone(&server));
        self.state = State::Loading;
        self.error = None;
        let tx = self.events_tx.clone();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let event = match server.lock() {
                Ok(mut server) => match server.locate() {
                    Err(error) => Event::Unavailable(error),
                    Ok(_) => match server.ensure() {
                        Ok(_) => Event::Ready,
                        Err(error) => Event::Text(Err(error)),
                    },
                },
                Err(_) => Event::Text(Err("Phonon-2 service lock failed".into())),
            };
            let _ = tx.send(event);
            repaint.request_repaint();
        });
    }

    pub fn poll(&mut self, ctx: &egui::Context) -> Option<String> {
        let mut append = None;
        while let Ok(event) = self.events_rx.try_recv() {
            match event {
                Event::Ready => {
                    self.state = State::Idle;
                    self.error = None;
                }
                Event::Unavailable(error) => {
                    self.server = None;
                    self.state = State::Disabled;
                    self.error = Some(error);
                }
                Event::Recording => self.state = State::Recording,
                Event::Captured(result) => {
                    self.recording = None;
                    match result {
                        Ok((samples, rate, channels)) if !samples.is_empty() => {
                            self.state = State::Transcribing;
                            self.transcribe(samples, rate, channels, ctx);
                        }
                        Ok(_) => {
                            self.state = State::Error;
                            self.error = Some(
                                "No audio was recorded. Check the microphone and try again.".into(),
                            );
                        }
                        Err(error) => {
                            self.state = State::Error;
                            self.error = Some(error);
                        }
                    }
                }
                Event::Text(Ok(text)) if !text.trim().is_empty() => {
                    self.state = State::Idle;
                    self.error = None;
                    append = Some(text.trim().to_owned());
                }
                Event::Text(Ok(_)) => {
                    self.state = State::Error;
                    self.error = Some(
                        "No speech was recognised. Try speaking longer or check the microphone."
                            .into(),
                    );
                }
                Event::Text(Err(error)) => {
                    self.state = State::Error;
                    self.error = Some(error);
                }
            }
        }
        append
    }

    pub fn toggle(&mut self, ctx: &egui::Context) {
        match self.state {
            State::Recording => self.stop(false),
            State::Idle | State::Error => self.start(ctx),
            State::Disabled => {
                let project = self.project.clone();
                self.warm(project.as_deref(), ctx);
            }
            State::Loading | State::Starting | State::Transcribing => {}
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        if self.server.is_none() {
            let project = self.project.clone();
            self.warm(project.as_deref(), ctx);
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let discard = Arc::new(AtomicBool::new(false));
        self.recording = Some(Recording {
            stop: Arc::clone(&stop),
            discard: Arc::clone(&discard),
            started: Instant::now(),
        });
        self.state = State::Starting;
        self.error = None;
        let tx = self.events_tx.clone();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let result = capture_microphone(&stop, &discard, &tx);
            let _ = tx.send(Event::Captured(result));
            repaint.request_repaint();
        });
    }

    fn stop(&mut self, discard: bool) {
        if let Some(recording) = &self.recording {
            recording.discard.store(discard, Ordering::Relaxed);
            recording.stop.store(true, Ordering::Relaxed);
        }
        if discard {
            self.recording = None;
            self.state = if self.server.is_some() {
                State::Idle
            } else {
                State::Disabled
            };
        }
    }

    /// Stop and transcribe, for push-to-talk. Does nothing when not recording.
    pub fn finish(&mut self) {
        if matches!(self.state, State::Recording | State::Starting) {
            self.stop(false);
        }
    }

    pub fn cancel(&mut self) {
        self.stop(true);
        self.error = None;
    }

    pub fn elapsed(&self) -> Duration {
        self.recording
            .as_ref()
            .map_or(Duration::ZERO, |recording| recording.started.elapsed())
    }

    fn transcribe(&mut self, samples: Vec<f32>, rate: u32, channels: u16, ctx: &egui::Context) {
        let Some(server) = self.server.clone() else {
            self.state = State::Error;
            self.error = Some("Phonon-2 is unavailable".into());
            return;
        };
        let tx = self.events_tx.clone();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let result = resample_mono(&samples, rate, channels, 16_000)
                .and_then(|samples| pcm16_wav(&samples, 16_000))
                .and_then(|wav| transcribe_wav_bytes(&server, &wav));
            let _ = tx.send(Event::Text(result));
            repaint.request_repaint();
        });
    }
}

impl Drop for Dictation {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn capture_microphone(
    stop: &AtomicBool,
    discard: &AtomicBool,
    tx: &mpsc::Sender<Event>,
) -> Result<(Vec<f32>, u32, u16), String> {
    let mut microphone = MicrophoneBuilder::new()
        .default_device()
        .map_err(|e| microphone_error(&e.to_string()))?
        .default_config()
        .map_err(|e| microphone_error(&e.to_string()))?
        .open_stream()
        .map_err(|e| microphone_error(&e.to_string()))?;
    let rate = microphone.sample_rate().get();
    let channels = microphone.channels().get();
    let _ = tx.send(Event::Recording);
    let mut samples = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        if let Some(sample) = microphone.next() {
            samples.push(sample);
        } else {
            break;
        }
    }
    drop(microphone);
    if discard.load(Ordering::Relaxed) {
        samples.clear();
    }
    Ok((samples, rate, channels))
}

fn microphone_error(detail: &str) -> String {
    let lower = detail.to_lowercase();
    if lower.contains("permission") || lower.contains("denied") {
        format!("Microphone permission denied: {detail}")
    } else if lower.contains("no input") || lower.contains("no device") {
        "No microphone input device is available.".into()
    } else {
        format!("Could not open the microphone: {detail}")
    }
}

pub fn resample_mono(
    interleaved: &[f32],
    input_rate: u32,
    channels: u16,
    output_rate: u32,
) -> Result<Vec<f32>, String> {
    if input_rate == 0 || output_rate == 0 || channels == 0 {
        return Err("Invalid microphone format".into());
    }
    let channels = channels as usize;
    let mut mono = Vec::with_capacity(interleaved.len() / channels);
    for frame in interleaved.chunks_exact(channels) {
        mono.push(frame.iter().copied().sum::<f32>() / channels as f32);
    }
    if input_rate == output_rate {
        return Ok(mono);
    }
    Ok(
        soundcraft_dsp::offline::resample(&[mono], input_rate, output_rate)
            .into_iter()
            .next()
            .unwrap_or_default(),
    )
}

fn pcm16_wav(samples: &[f32], rate: u32) -> Result<Vec<u8>, String> {
    let data_len = samples
        .len()
        .checked_mul(2)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| "Recording is too long".to_owned())?;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        let pcm = (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    Ok(out)
}

pub fn transcribe_file(path: &Path) -> Result<String, String> {
    let pcm = crate::waveform::output_samples(path, None, None, 16_000)?;
    let mono = resample_mono(&pcm.interleaved, pcm.sample_rate, pcm.channels, 16_000)?;
    let wav = pcm16_wav(&mono, 16_000)?;
    let server = Arc::new(Mutex::new(Server {
        project: env::current_dir().ok(),
        fermion: None,
    }));
    let text = transcribe_wav_bytes(&server, &wav);
    shutdown();
    text
}

fn transcribe_wav_bytes(server: &Arc<Mutex<Server>>, wav: &[u8]) -> Result<String, String> {
    let port = server
        .lock()
        .map_err(|_| "Phonon-2 service lock failed".to_owned())?
        .ensure()?;
    let boundary = format!("scriptcast-{}", unique_suffix());
    let mut body = Vec::new();
    write!(
        body,
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"dictation.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
    )
    .map_err(|e| e.to_string())?;
    body.extend_from_slice(wav);
    write!(
        body,
        "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\nverbose_json\r\n--{boundary}--\r\n"
    )
    .map_err(|e| e.to_string())?;
    let response = http(
        port,
        "POST",
        "/v1/audio/transcriptions",
        Some((&format!("multipart/form-data; boundary={boundary}"), &body)),
    )?;
    #[derive(Deserialize)]
    struct Response {
        text: Option<String>,
    }
    let parsed: Response = serde_json::from_slice(&response)
        .map_err(|e| format!("Phonon-2 returned invalid JSON: {e}"))?;
    Ok(parsed.text.unwrap_or_default().trim().to_owned())
}

fn health(port: u16) -> Result<(), String> {
    http(port, "GET", "/health", None).map(|_| ())
}

fn http(
    port: u16,
    method: &str,
    path: &str,
    body: Option<(&str, &[u8])>,
) -> Result<Vec<u8>, String> {
    let address = format!("127.0.0.1:{port}")
        .parse()
        .map_err(|e| format!("Invalid Phonon-2 address: {e}"))?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2))
        .map_err(|e| format!("Phonon-2 connection failed: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(120)))
        .map_err(|e| e.to_string())?;
    let (content_type, bytes) = body.unwrap_or(("application/octet-stream", &[]));
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\r\n",
        bytes.len()
    )
    .map_err(|e| e.to_string())?;
    stream.write_all(bytes).map_err(|e| e.to_string())?;
    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .map_err(|e| e.to_string())?;
    let split = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "Phonon-2 returned an invalid HTTP response".to_owned())?;
    let headers = String::from_utf8_lossy(&response[..split]);
    let status = headers
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    let payload = response[split + 4..].to_vec();
    if !(200..300).contains(&status) {
        let detail = String::from_utf8_lossy(&payload);
        return Err(format!(
            "Phonon-2 request failed ({status}): {}",
            detail.trim()
        ));
    }
    Ok(payload)
}

fn free_port() -> Result<u16, String> {
    TcpListener::bind(("127.0.0.1", 0))
        .and_then(|socket| socket.local_addr())
        .map(|address| address.port())
        .map_err(|e| format!("Could not choose a Phonon-2 port: {e}"))
}

fn resolve_fermion(project: Option<&Path>) -> Result<PathBuf, String> {
    resolve_fermion_with(
        env::var_os("SCRIPTCAST_FERMION"),
        project,
        &crate::cli::login_path(),
        env::current_exe().ok().as_deref(),
        |python, pythonpath, path| {
            crate::cli::probe_clip_engines_for_dictation(python, pythonpath, path)
        },
    )
}

fn resolve_fermion_with(
    override_path: Option<OsString>,
    project: Option<&Path>,
    path: &OsStr,
    executable: Option<&Path>,
    probe: impl Fn(&Path, Option<&Path>, &OsStr) -> bool,
) -> Result<PathBuf, String> {
    if let Some(value) = override_path.filter(|value| !value.is_empty()) {
        let candidate = PathBuf::from(value);
        return executable_file(&candidate)
            .then_some(candidate)
            .ok_or_else(|| "SCRIPTCAST_FERMION does not name an executable fermion binary".into());
    }
    let mut roots = Vec::new();
    if let Some(project) = project {
        roots.extend(project.ancestors().map(Path::to_path_buf));
    }
    if let Some(checkout) = executable.and_then(crate::cli::find_dev_checkout) {
        roots.extend(checkout.ancestors().map(Path::to_path_buf));
    }
    roots.sort();
    roots.dedup();
    let mut fallback = None;
    for root in roots {
        let mut venvs = fs::read_dir(&root)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry.path().is_dir() && entry.file_name().to_string_lossy().starts_with(".venv")
            })
            .map(|entry| entry.path())
            .collect::<Vec<_>>();
        venvs.sort();
        for venv in venvs {
            let fermion = venv.join("bin/fermion");
            if !executable_file(&fermion) {
                continue;
            }
            fallback.get_or_insert_with(|| fermion.clone());
            if probe(&venv.join("bin/python"), None, path) {
                return Ok(fermion);
            }
        }
    }
    if let Some(candidate) = env::split_paths(path)
        .map(|dir| dir.join("fermion"))
        .find(|candidate| executable_file(candidate))
    {
        return Ok(candidate);
    }
    fallback.ok_or_else(|| {
        "Dictation unavailable: fermion was not found. Set SCRIPTCAST_FERMION or install fermion in a project virtualenv or PATH.".into()
    })
}

fn executable_file(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    true
}

fn unique_suffix() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn executable(path: &Path) {
        fs::write(path, "#!/bin/sh\nexit 0\n").unwrap();
        let mut permissions = fs::metadata(path).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).unwrap();
    }

    #[test]
    fn fermion_resolution_prefers_capable_venv_then_path() {
        let temp = env::temp_dir().join(format!("scriptcast-fermion-{}", unique_suffix()));
        let a = temp.join(".venv-a/bin");
        let b = temp.join(".venv-b/bin");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        executable(&a.join("fermion"));
        executable(&a.join("python"));
        executable(&b.join("fermion"));
        executable(&b.join("python"));
        let found =
            resolve_fermion_with(None, Some(&temp), OsStr::new(""), None, |python, _, _| {
                python == b.join("python")
            })
            .unwrap();
        assert_eq!(found, b.join("fermion"));
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn resampling_downmixes_to_16khz_mono() {
        let stereo = (0..48_000)
            .flat_map(|i| {
                let value = (i as f32 / 48_000.0 * std::f32::consts::TAU * 440.0).sin();
                [value, -value * 0.5]
            })
            .collect::<Vec<_>>();
        let mono = resample_mono(&stereo, 48_000, 2, 16_000).unwrap();
        assert!((mono.len() as isize - 16_000).abs() <= 2);
        assert!(mono.iter().any(|sample| sample.abs() > 0.1));
    }
}

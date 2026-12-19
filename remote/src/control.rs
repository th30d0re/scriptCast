use crate::{
    protocol::{Envelope, ErrorBody, ErrorCode, JobPlanBody, PlanJobBody},
    registry::Registry,
};
use scriptcast_ui::{
    checkpoint::{self, Checkpoint, PlannedFile},
    cli::{ExportSource, Resolved},
    episode_lock,
    runner::{Commands, Job, JobEvent, JobSpec, Preset, Stream},
};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, VecDeque},
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::broadcast;

const PLAN_TTL: Duration = Duration::from_secs(120);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
pub struct ProgramOverride {
    pub preset: String,
    pub program: PathBuf,
}

struct Plan {
    episode_id: String,
    episode_dir: PathBuf,
    preset: Preset,
    spec: JobSpec,
    files: Vec<PlannedFile>,
    hash: String,
    created: Instant,
}

struct RestorePlan {
    episode_id: String,
    episode_dir: PathBuf,
    checkpoint: Checkpoint,
    created: Instant,
}

struct RunningJob {
    episode_id: String,
    preset: String,
    state: String,
    job: Option<Arc<Mutex<Job>>>,
    canceled: Arc<AtomicBool>,
}

#[derive(Default)]
struct Data {
    plans: HashMap<String, Plan>,
    restore_plans: HashMap<String, RestorePlan>,
    jobs: HashMap<String, RunningJob>,
}

struct EventRing {
    events: VecDeque<Envelope>,
    capacity: usize,
    dropped: bool,
    next_seq: u64,
}

pub enum Replay {
    Events(Vec<Envelope>),
    Gap,
}

#[derive(Clone)]
pub struct Control {
    data: Arc<Mutex<Data>>,
    events: broadcast::Sender<Envelope>,
    registry: Registry,
    program_override: Option<ProgramOverride>,
    ring: Arc<Mutex<EventRing>>,
}

impl Control {
    pub fn new(
        registry: Registry,
        ring_events: usize,
        program_override: Option<ProgramOverride>,
    ) -> Self {
        let ring_events = ring_events.max(1);
        let (events, _) = broadcast::channel(ring_events.max(16));
        Self {
            data: Arc::new(Mutex::new(Data::default())),
            events,
            registry,
            program_override,
            ring: Arc::new(Mutex::new(EventRing {
                events: VecDeque::with_capacity(ring_events),
                capacity: ring_events,
                dropped: false,
                next_seq: 1,
            })),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Envelope> {
        self.events.subscribe()
    }

    pub fn replay_after(&self, last_seq: u64) -> Replay {
        let ring = self.ring.lock().expect("event ring lock poisoned");
        if ring.dropped
            && ring
                .events
                .front()
                .and_then(|event| event.seq)
                .is_some_and(|oldest| last_seq.saturating_add(1) < oldest)
        {
            return Replay::Gap;
        }
        Replay::Events(
            ring.events
                .iter()
                .filter(|event| event.seq.is_some_and(|seq| seq > last_seq))
                .cloned()
                .collect(),
        )
    }

    pub fn latest_seq(&self) -> u64 {
        self.ring
            .lock()
            .expect("event ring lock poisoned")
            .next_seq
            .saturating_sub(1)
    }

    pub fn plan_job(&self, id: Option<u64>, body: PlanJobBody) -> Envelope {
        let Some(entry) = self.registry.get(&body.episode_id) else {
            return error(id, ErrorCode::NotFound, "episode not found");
        };
        let preset = match Preset::parse(&body.preset, body.turns) {
            Ok(preset) => preset,
            Err(cause) => return error(id, ErrorCode::Invalid, &cause),
        };
        let commands = match self.commands(&preset, &entry.episode) {
            Ok(commands) => commands,
            Err(cause) => return error(id, ErrorCode::Internal, &cause),
        };
        let mut spec = match JobSpec::from_preset(&preset, &entry.episode, &commands) {
            Ok(spec) => spec,
            Err(cause) => return error(id, ErrorCode::Invalid, &cause),
        };
        // Test harness programs model an overwriting preset so ordering of the
        // real checkpoint path can be asserted without invoking synthesis.
        if self
            .program_override
            .as_ref()
            .is_some_and(|o| o.preset == body.preset)
            && spec.overwrites.is_empty()
        {
            spec.overwrites
                .push(entry.episode.dir.join("episode_manifest.json"));
        }
        let files = match checkpoint::plan_files(&preset, &entry.episode) {
            Ok(files) => files,
            Err(cause) => return error(id, ErrorCode::Internal, &cause),
        };
        let hash = match state_hash(&entry.episode) {
            Ok(hash) => hash,
            Err(cause) => return error(id, ErrorCode::Internal, &cause),
        };
        let checkpoint_bytes = files
            .iter()
            .filter_map(|file| fs::metadata(&file.path).ok())
            .map(|m| m.len())
            .sum();
        let overwrites = files
            .iter()
            .map(|file| file.stored_as.to_string_lossy().into_owned())
            .collect();
        let plan_id = unique("plan");
        let reply = JobPlanBody {
            plan_id: plan_id.clone(),
            expires_in_s: PLAN_TTL.as_secs(),
            command_line: spec.display(),
            synthesizes: spec.synthesizes,
            overwrites,
            checkpoint_files: files.len(),
            checkpoint_bytes,
        };
        self.data
            .lock()
            .expect("control lock poisoned")
            .plans
            .insert(
                plan_id,
                Plan {
                    episode_id: body.episode_id,
                    episode_dir: entry.episode.dir.clone(),
                    preset,
                    spec,
                    files,
                    hash,
                    created: Instant::now(),
                },
            );
        Envelope::reply("job_plan", id, reply)
    }

    pub fn start_job(&self, id: Option<u64>, plan_id: &str) -> Envelope {
        let plan = self
            .data
            .lock()
            .expect("control lock poisoned")
            .plans
            .remove(plan_id);
        let Some(plan) = plan.filter(|plan| plan.created.elapsed() <= PLAN_TTL) else {
            return error(id, ErrorCode::StalePlan, "stale or unknown plan");
        };
        let Some(entry) = self.registry.get(&plan.episode_id) else {
            return error(id, ErrorCode::StalePlan, "episode changed since planning");
        };
        if state_hash(&entry.episode).ok().as_deref() != Some(&plan.hash) {
            return error(id, ErrorCode::StalePlan, "episode changed since planning");
        }
        let lock = match episode_lock::try_lock(&plan.episode_dir) {
            Ok(lock) => lock,
            Err(cause) => return error(id, ErrorCode::Busy, &cause),
        };
        if plan.spec.synthesizes || !plan.spec.overwrites.is_empty() {
            if let Err(cause) = checkpoint::create(
                &plan.episode_dir,
                plan.preset.name(),
                plan.spec.argv(),
                plan.preset.turns(),
                &plan.files,
            ) {
                return error(id, ErrorCode::Internal, &cause);
            }
        }
        let job = match Job::start(&plan.spec, Arc::new(|| {})) {
            Ok(job) => Arc::new(Mutex::new(job)),
            Err(cause) => return error(id, ErrorCode::Internal, &cause),
        };
        let job_id = unique("job");
        let canceled = Arc::new(AtomicBool::new(false));
        self.data
            .lock()
            .expect("control lock poisoned")
            .jobs
            .insert(
                job_id.clone(),
                RunningJob {
                    episode_id: plan.episode_id.clone(),
                    preset: plan.preset.name().into(),
                    state: "running".into(),
                    job: Some(job.clone()),
                    canceled: canceled.clone(),
                },
            );
        self.monitor(
            job_id.clone(),
            plan.episode_id.clone(),
            job,
            canceled,
            lock,
            progress_path(&plan.spec),
        );
        Envelope::reply(
            "job_started",
            id,
            serde_json::json!({
                "job_id": job_id,
                "episode_id": plan.episode_id,
                "preset": plan.preset.name(),
            }),
        )
    }

    fn monitor(
        &self,
        job_id: String,
        episode_id: String,
        job: Arc<Mutex<Job>>,
        canceled: Arc<AtomicBool>,
        lock: episode_lock::Guard,
        progress: Option<PathBuf>,
    ) {
        let control = self.clone();
        std::thread::spawn(move || {
            let code = loop {
                let event = job
                    .lock()
                    .expect("job lock poisoned")
                    .receiver
                    .recv_timeout(Duration::from_millis(20));
                match event {
                    Ok(JobEvent::Line(stream, text)) => {
                        control.publish_line(&job_id, stream, text);
                    }
                    Ok(JobEvent::Exited(code)) => break code,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break None,
                }
            };
            if let Some(path) = progress {
                publish_progress(&control, &job_id, &path);
            }
            drop(lock);
            {
                let mut data = control.data.lock().expect("control lock poisoned");
                if let Some(info) = data.jobs.get_mut(&job_id) {
                    info.state = if canceled.load(Ordering::Acquire) {
                        "canceled"
                    } else {
                        "exited"
                    }
                    .into();
                    info.job = None;
                }
            }
            let _ = control.registry.rebuild();
            control.publish(
                "job_exited",
                serde_json::json!({
                    "job_id": job_id,
                    "code": code,
                    "canceled": canceled.load(Ordering::Acquire),
                }),
            );
            control.publish(
                "episode_changed",
                serde_json::json!({"episode_id": episode_id}),
            );
        });
    }

    fn publish_line(&self, job_id: &str, stream: Stream, text: String) {
        self.publish(
            "job_line",
            serde_json::json!({
                "job_id": job_id,
                "stream": match stream { Stream::Stdout => "stdout", Stream::Stderr => "stderr" },
                "text": text,
            }),
        );
    }

    fn publish(&self, kind: &str, body: serde_json::Value) {
        let mut ring = self.ring.lock().expect("event ring lock poisoned");
        let mut envelope = Envelope::reply(kind, None, body);
        envelope.seq = Some(ring.next_seq);
        ring.next_seq += 1;
        if ring.events.len() == ring.capacity {
            ring.events.pop_front();
            ring.dropped = true;
        }
        ring.events.push_back(envelope.clone());
        let _ = self.events.send(envelope);
    }

    pub fn cancel_job(&self, id: Option<u64>, job_id: &str) -> Option<Envelope> {
        let (job, canceled) = {
            let data = self.data.lock().expect("control lock poisoned");
            let Some(info) = data.jobs.get(job_id) else {
                return Some(error(id, ErrorCode::NotFound, "job not found"));
            };
            (info.job.clone(), info.canceled.clone())
        };
        let Some(job) = job else {
            return Some(error(id, ErrorCode::Invalid, "job is not running"));
        };
        canceled.store(true, Ordering::Release);
        job.lock().expect("job lock poisoned").cancel();
        None
    }

    pub fn list_jobs(&self, id: Option<u64>) -> Envelope {
        let data = self.data.lock().expect("control lock poisoned");
        let mut jobs = data
            .jobs
            .iter()
            .map(|(job_id, info)| {
                serde_json::json!({
                    "job_id": job_id,
                    "episode_id": info.episode_id,
                    "preset": info.preset,
                    "state": info.state,
                })
            })
            .collect::<Vec<_>>();
        jobs.sort_by(|a, b| a["job_id"].as_str().cmp(&b["job_id"].as_str()));
        Envelope::reply("jobs", id, serde_json::json!({"jobs": jobs}))
    }

    pub fn list_checkpoints(&self, id: Option<u64>, episode_id: &str) -> Envelope {
        let Some(entry) = self.registry.get(episode_id) else {
            return error(id, ErrorCode::NotFound, "episode not found");
        };
        let checkpoints = checkpoint::list(&entry.episode.dir)
            .into_iter()
            .map(|cp| {
                serde_json::json!({
                    "checkpoint_id": checkpoint_id(&cp),
                    "version": cp.version,
                    "created_at": cp.created_at,
                    "preset": cp.preset,
                    "turns": cp.turns,
                    "files": cp.files,
                    "bytes": cp.bytes,
                })
            })
            .collect::<Vec<_>>();
        Envelope::reply(
            "checkpoints",
            id,
            serde_json::json!({"checkpoints": checkpoints}),
        )
    }

    pub fn plan_restore(
        &self,
        id: Option<u64>,
        episode_id: &str,
        checkpoint_id_value: &str,
    ) -> Envelope {
        let Some(entry) = self.registry.get(episode_id) else {
            return error(id, ErrorCode::NotFound, "episode not found");
        };
        let Some(cp) = checkpoint::list(&entry.episode.dir)
            .into_iter()
            .find(|cp| checkpoint_id(cp) == checkpoint_id_value)
        else {
            return error(id, ErrorCode::NotFound, "checkpoint not found");
        };
        let plan_id = unique("restore");
        self.data
            .lock()
            .expect("control lock poisoned")
            .restore_plans
            .insert(
                plan_id.clone(),
                RestorePlan {
                    episode_id: episode_id.into(),
                    episode_dir: entry.episode.dir.clone(),
                    checkpoint: cp,
                    created: Instant::now(),
                },
            );
        Envelope::reply("restore_plan", id, serde_json::json!({"plan_id": plan_id}))
    }

    pub fn restore(&self, id: Option<u64>, plan_id: &str) -> Option<Envelope> {
        let plan = self
            .data
            .lock()
            .expect("control lock poisoned")
            .restore_plans
            .remove(plan_id);
        let Some(plan) = plan.filter(|plan| plan.created.elapsed() <= PLAN_TTL) else {
            return Some(error(id, ErrorCode::StalePlan, "stale or unknown plan"));
        };
        let _lock = match episode_lock::try_lock(&plan.episode_dir) {
            Ok(lock) => lock,
            Err(cause) => return Some(error(id, ErrorCode::Busy, &cause)),
        };
        if let Err(cause) = checkpoint::restore(&plan.episode_dir, &plan.checkpoint) {
            return Some(error(id, ErrorCode::Internal, &cause));
        }
        let _ = self.registry.rebuild();
        self.publish(
            "episode_changed",
            serde_json::json!({"episode_id": plan.episode_id}),
        );
        None
    }

    fn commands(
        &self,
        preset: &Preset,
        episode: &scriptcast_ui::episode::Episode,
    ) -> Result<Commands, String> {
        let command = preset.command();
        let resolved = if let Some(program_override) = self
            .program_override
            .as_ref()
            .filter(|o| o.preset == preset.name())
        {
            Resolved {
                source: ExportSource::Folder,
                program: program_override.program.clone(),
                prefix: vec![],
                path: std::env::var_os("PATH").unwrap_or_default(),
                pythonpath: None,
            }
        } else {
            resolve_without_spawning(command, episode.project_root.as_deref())?
        };
        Ok([(command.to_owned(), Ok(resolved))].into_iter().collect())
    }
}

fn resolve_without_spawning(command: &str, project: Option<&Path>) -> Result<Resolved, String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut candidates = Vec::new();
    if let Some(project) = project {
        if let Ok(entries) = fs::read_dir(project) {
            candidates.extend(entries.flatten().filter_map(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name == ".venv" || name.starts_with(".venv-"))
                    .then(|| {
                        (
                            entry.path().join("bin").join(command),
                            ExportSource::ProjectVenv,
                        )
                    })
            }));
        }
    }
    candidates
        .extend(std::env::split_paths(&path).map(|dir| (dir.join(command), ExportSource::Path)));
    candidates.push((
        scriptcast_ui::cli::install_root()
            .join("venv/bin")
            .join(command),
        ExportSource::Installed,
    ));
    let Some((program, source)) = candidates.into_iter().find(|(path, _)| executable(path)) else {
        return Err(format!(
            "{} unavailable without launching a resolver",
            command
        ));
    };
    Ok(Resolved {
        source,
        program,
        prefix: vec![],
        path,
        pythonpath: None,
    })
}

fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

fn checkpoint_id(cp: &Checkpoint) -> String {
    cp.dir
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn progress_path(spec: &JobSpec) -> Option<PathBuf> {
    spec.args.windows(2).find_map(|pair| {
        (pair[0] == OsString::from("--progress-jsonl")).then(|| PathBuf::from(&pair[1]))
    })
}

fn publish_progress(control: &Control, job_id: &str, path: &Path) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    for line in text.lines() {
        if let Ok(event) = serde_json::from_str::<serde_json::Value>(line) {
            control.publish(
                "job_progress",
                serde_json::json!({"job_id": job_id, "event": event}),
            );
        }
    }
}

fn state_hash(episode: &scriptcast_ui::episode::Episode) -> Result<String, String> {
    let script = episode
        .script_path
        .clone()
        .unwrap_or_else(|| episode.dir.join(&episode.manifest.source_file));
    let paths = [
        episode.dir.join("episode_manifest.json"),
        episode.dir.join("render_state.json"),
        script.clone(),
        episode.dir.join("stress.json"),
    ];
    let mut digest = Sha256::new();
    for path in paths {
        digest.update(path.as_os_str().as_encoded_bytes());
        match fs::metadata(&path) {
            Ok(meta) => {
                digest.update(meta.len().to_le_bytes());
                let modified = meta
                    .modified()
                    .unwrap_or(SystemTime::UNIX_EPOCH)
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos();
                digest.update(modified.to_le_bytes());
                if path == episode.dir.join("episode_manifest.json") || path == script {
                    digest.update(
                        fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?,
                    );
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => digest.update(b"missing"),
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
    }
    Ok(digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn unique(prefix: &str) -> String {
    let count = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{prefix}-{nanos:x}-{count:x}")
}

#[cfg(test)]
mod tests {
    use super::{Control, Replay};
    use crate::registry::Registry;
    use std::path::PathBuf;

    #[test]
    fn replay_ring_is_ordered_and_reports_a_dropped_gap() {
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/tests/fixtures");
        let registry = Registry::new(&[fixtures.to_string_lossy().into_owned()]).unwrap();
        let control = Control::new(registry, 2, None);
        control.publish("job_line", serde_json::json!({"value": 1}));
        control.publish("job_progress", serde_json::json!({"value": 2}));
        control.publish("job_exited", serde_json::json!({"value": 3}));

        assert!(matches!(control.replay_after(0), Replay::Gap));
        let Replay::Events(events) = control.replay_after(1) else {
            panic!("sequence immediately before the retained ring must replay")
        };
        assert_eq!(
            events.iter().map(|event| event.seq).collect::<Vec<_>>(),
            vec![Some(2), Some(3)]
        );
    }
}

fn error(id: Option<u64>, code: ErrorCode, message: &str) -> Envelope {
    Envelope::reply(
        "error",
        id,
        ErrorBody {
            code,
            message: message.into(),
        },
    )
}

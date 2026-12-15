//! Send open review notes to a local CLI coding agent.
//!
//! This module deliberately has no egui dependency so command construction,
//! briefs, and process management can be tested without rendering the app.

use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Agent {
    #[default]
    Claude,
    Codex,
    Kimi,
    Gemini,
    Cursor,
}

impl Agent {
    pub const ALL: [Self; 5] = [
        Self::Claude,
        Self::Codex,
        Self::Kimi,
        Self::Gemini,
        Self::Cursor,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Kimi => "Kimi",
            Self::Gemini => "Gemini (agy)",
            Self::Cursor => "Cursor",
        }
    }

    pub const fn binary(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Kimi => "kimi",
            Self::Gemini => "agy",
            Self::Cursor => "cursor-agent",
        }
    }
}

pub fn locate(agent: Agent) -> Option<PathBuf> {
    std::env::split_paths(&agent_path())
        .map(|dir| dir.join(agent.binary()))
        .find(|candidate| is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    metadata.is_file()
}

fn agent_path() -> OsString {
    let mut dirs = std::env::split_paths(&crate::cli::login_path()).collect::<Vec<_>>();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for relative in [".local/bin", ".bun/bin", ".kimi-code/bin", ".cargo/bin"] {
            let path = home.join(relative);
            if !dirs.contains(&path) {
                dirs.push(path);
            }
        }
    }
    for path in ["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from) {
        if !dirs.contains(&path) {
            dirs.push(path);
        }
    }
    std::env::join_paths(dirs).unwrap_or_else(|_| crate::cli::login_path())
}

#[derive(Clone, Debug)]
pub struct BriefNote {
    pub turn: usize,
    pub turn_id: String,
    pub time: String,
    pub speaker: String,
    pub line: String,
    pub text: String,
    pub id: String,
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct BriefInput {
    pub episode_id: String,
    pub episode_dir: PathBuf,
    pub script_path: Option<PathBuf>,
    pub notes: Vec<BriefNote>,
}

fn quoted(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| format!("\"{value}\""))
}

pub fn build_brief(input: &BriefInput) -> String {
    let notes_path = input.episode_dir.join("notes.json");
    let script_instruction = match &input.script_path {
        Some(path) => format!(
            "Edit the SCRIPT TEXT file only: {}.",
            path.display()
        ),
        None => "No script path is known. Find the script text file that contains the quoted lines below, then edit that SCRIPT TEXT file only.".into(),
    };
    let mut brief = format!(
        "# Fix open review notes for episode {}\n\n{}\n\nFix the listed review notes by editing the script text. Never touch audio, episode_manifest.json, render_state.json, or stress.json.\n\nThe notes file is {}. After fixing a note, set only that note's `status` to `done` and leave every other field and every other note untouched. If a note cannot be fixed, leave its status `open` and add a short `agent_reply` string to that note.\n\nFollow the repository's AGENTS.md and CLAUDE.md rules for prose; they load from the working directory. Finish with a short summary of what changed.\n\n## Open notes\n",
        quoted(&input.episode_id),
        script_instruction,
        notes_path.display(),
    );
    for note in input.notes.iter().filter(|note| note.status == "open") {
        brief.push_str(&format!(
            "\n### Note {}\n- Turn: {} (`{}`)\n- Time: {}\n- Speaker: {}\n- Line: {}\n- Review note: {}\n",
            quoted(&note.id),
            note.turn,
            note.turn_id,
            note.time,
            quoted(&note.speaker),
            quoted(&note.line),
            quoted(&note.text),
        ));
    }
    brief
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub stdin: Option<PathBuf>,
    pub cwd: PathBuf,
}

/// Build an exact CLI invocation. `brief_path` is used for stdin-based agents;
/// `brief` is passed literally to agents whose measured interface requires a
/// prompt argument.
pub fn command_for(
    agent: Agent,
    program: impl Into<PathBuf>,
    brief: &str,
    brief_path: impl Into<PathBuf>,
    cwd: impl Into<PathBuf>,
) -> CommandSpec {
    let program = program.into();
    let brief_path = brief_path.into();
    let cwd = cwd.into();
    let (args, stdin) = match agent {
        Agent::Claude => (
            vec![
                "-p",
                "--permission-mode",
                "acceptEdits",
                "--output-format",
                "text",
            ]
            .into_iter()
            .map(OsString::from)
            .collect(),
            Some(brief_path),
        ),
        Agent::Codex => (
            vec![
                OsString::from("exec"),
                OsString::from("--cd"),
                cwd.as_os_str().to_owned(),
                OsString::from("-s"),
                OsString::from("workspace-write"),
                OsString::from("-m"),
                OsString::from("gpt-5.6-sol"),
                OsString::from("-"),
            ],
            Some(brief_path),
        ),
        Agent::Kimi => (
            vec!["--output-format", "text", "-p", brief]
                .into_iter()
                .map(OsString::from)
                .collect(),
            None,
        ),
        Agent::Gemini => (
            vec![
                OsString::from("--print-timeout"),
                OsString::from("60m"),
                OsString::from("--dangerously-skip-permissions"),
                OsString::from("--output-format"),
                OsString::from("json"),
                OsString::from(format!("--print={brief}")),
            ],
            None,
        ),
        Agent::Cursor => (
            vec!["-p", "--trust", "--force", "--output-format", "text", brief]
                .into_iter()
                .map(OsString::from)
                .collect(),
            None,
        ),
    };
    CommandSpec {
        program,
        args,
        stdin,
        cwd,
    }
}

pub fn agent_cwd(script: Option<&Path>, episode_dir: &Path) -> PathBuf {
    let Some(script) = script else {
        return episode_dir.to_owned();
    };
    let folder = if script.is_dir() {
        script
    } else {
        script
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(episode_dir)
    };
    for ancestor in folder.ancestors() {
        if ancestor.join(".git").exists() {
            return ancestor.to_owned();
        }
    }
    folder.to_owned()
}

#[derive(Clone, Debug)]
pub enum RunState {
    Running { started: Instant },
    Finished { code: i32, log: PathBuf },
    Failed(String),
}

pub struct Run {
    agent: Agent,
    started: Instant,
    log: PathBuf,
    stop: Arc<AtomicBool>,
    receiver: mpsc::Receiver<RunState>,
    state: RunState,
}

impl std::fmt::Debug for Run {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Run")
            .field("agent", &self.agent)
            .field("started", &self.started)
            .field("log", &self.log)
            .field("state", &self.state)
            .finish()
    }
}

impl Run {
    #[cfg(test)]
    pub(crate) fn finished_for_test(code: i32, log: PathBuf) -> Self {
        let (_, receiver) = mpsc::channel();
        Self {
            agent: Agent::Claude,
            started: Instant::now(),
            log: log.clone(),
            stop: Arc::new(AtomicBool::new(false)),
            receiver,
            state: RunState::Finished { code, log },
        }
    }
    pub fn start(
        agent: Agent,
        program: PathBuf,
        brief: String,
        cwd: PathBuf,
        episode_dir: &Path,
    ) -> Result<Self, String> {
        let output_dir = episode_dir.join("_notes_agent");
        fs::create_dir_all(&output_dir)
            .map_err(|error| format!("Could not create {}: {error}", output_dir.display()))?;
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let base = format!("{timestamp}-{}", agent.binary());
        let log = output_dir.join(format!("{base}.log"));
        let brief_path = output_dir.join(format!("{base}.brief.md"));
        fs::write(&brief_path, &brief)
            .map_err(|error| format!("Could not write {}: {error}", brief_path.display()))?;
        let spec = command_for(agent, program, &brief, &brief_path, cwd);
        let (sender, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker_log = log.clone();
        let started = Instant::now();
        std::thread::spawn(move || {
            let result = run_worker(spec, &worker_log, worker_stop, started);
            let _ = sender.send(result);
        });
        Ok(Self {
            agent,
            started,
            log,
            stop,
            receiver,
            state: RunState::Running { started },
        })
    }

    pub fn agent(&self) -> Agent {
        self.agent
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    pub fn poll(&mut self) -> RunState {
        match self.receiver.try_recv() {
            Ok(state) => self.state = state,
            Err(mpsc::TryRecvError::Disconnected)
                if matches!(self.state, RunState::Running { .. }) =>
            {
                self.state = RunState::Failed("Agent worker stopped unexpectedly".into());
            }
            Err(_) => {}
        }
        self.state.clone()
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_worker(
    spec: CommandSpec,
    log_path: &Path,
    stop: Arc<AtomicBool>,
    started: Instant,
) -> RunState {
    let result = (|| -> Result<i32, String> {
        let log = File::create(log_path)
            .map_err(|error| format!("Could not create {}: {error}", log_path.display()))?;
        let stderr = log
            .try_clone()
            .map_err(|error| format!("Could not open agent log: {error}"))?;
        let mut command = Command::new(&spec.program);
        command
            .args(&spec.args)
            .current_dir(&spec.cwd)
            .env("PATH", agent_path())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(stderr));
        if let Some(path) = &spec.stdin {
            let input = File::open(path)
                .map_err(|error| format!("Could not open {}: {error}", path.display()))?;
            command.stdin(Stdio::from(input));
        } else {
            command.stdin(Stdio::null());
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command
            .spawn()
            .map_err(|error| format!("Could not start {}: {error}", spec.program.display()))?;
        loop {
            if stop.load(Ordering::Acquire) || started.elapsed() >= TIMEOUT {
                crate::cli::kill_group(&mut child);
                let status = child
                    .wait()
                    .map_err(|error| format!("Could not stop agent: {error}"))?;
                return Ok(exit_code(status));
            }
            match child.try_wait() {
                Ok(Some(status)) => return Ok(exit_code(status)),
                Ok(None) => std::thread::sleep(Duration::from_millis(25)),
                Err(error) => return Err(format!("Could not poll agent: {error}")),
            }
        }
    })();
    match result {
        Ok(code) => RunState::Finished {
            code,
            log: log_path.to_owned(),
        },
        Err(error) => RunState::Failed(error),
    }
}

fn exit_code(status: std::process::ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        return status.signal().map_or(-1, |signal| 128 + signal);
    }
    #[allow(unreachable_code)]
    -1
}

pub fn log_tail(path: &Path) -> String {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| {
            text.lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "No output".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "scriptcast-agent-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn note(status: &str) -> BriefNote {
        BriefNote {
            turn: 7,
            turn_id: "turn-seven".into(),
            time: "01:02.3".into(),
            speaker: "Aisha".into(),
            line: "The quoted script line".into(),
            text: "Make this warmer".into(),
            id: format!("note-{status}"),
            status: status.into(),
        }
    }

    #[test]
    fn brief_contains_open_note_paths_and_rules() {
        let input = BriefInput {
            episode_id: "episode-one".into(),
            episode_dir: PathBuf::from("/episodes/one"),
            script_path: Some(PathBuf::from("/repo/script.md")),
            notes: vec![note("open"), note("done"), note("verified")],
        };
        let brief = build_brief(&input);
        assert!(brief.contains("/repo/script.md"));
        assert!(brief.contains("/episodes/one/notes.json"));
        assert!(brief.contains("\"The quoted script line\""));
        assert!(brief.contains("\"Make this warmer\""));
        assert!(brief.contains("note-open"));
        assert!(!brief.contains("note-done"));
        assert!(!brief.contains("note-verified"));

        let without_script = build_brief(&BriefInput {
            script_path: None,
            ..input
        });
        assert!(without_script.contains("No script path is known"));
        assert!(without_script.contains("contains the quoted lines"));
    }

    #[test]
    fn commands_match_measured_interfaces() {
        let cwd = PathBuf::from("/repo");
        let brief_path = PathBuf::from("/tmp/brief.md");
        let prompt = "fix these notes";
        let args = |agent| {
            command_for(agent, "/bin/agent", prompt, &brief_path, &cwd)
                .args
                .into_iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            args(Agent::Claude),
            [
                "-p",
                "--permission-mode",
                "acceptEdits",
                "--output-format",
                "text"
            ]
        );
        assert_eq!(
            args(Agent::Codex),
            [
                "exec",
                "--cd",
                "/repo",
                "-s",
                "workspace-write",
                "-m",
                "gpt-5.6-sol",
                "-"
            ]
        );
        assert_eq!(args(Agent::Kimi), ["--output-format", "text", "-p", prompt]);
        assert_eq!(
            args(Agent::Gemini),
            [
                "--print-timeout",
                "60m",
                "--dangerously-skip-permissions",
                "--output-format",
                "json",
                "--print=fix these notes"
            ]
        );
        assert_eq!(
            args(Agent::Cursor),
            [
                "-p",
                "--trust",
                "--force",
                "--output-format",
                "text",
                prompt
            ]
        );
        for agent in Agent::ALL {
            let spec = command_for(agent, "/bin/agent", prompt, &brief_path, &cwd);
            assert_eq!(
                spec.stdin.is_some(),
                matches!(agent, Agent::Claude | Agent::Codex)
            );
        }
        assert!(args(Agent::Gemini).last().unwrap().starts_with("--print="));
    }

    #[test]
    fn cwd_prefers_nearest_git_ancestor_then_script_folder() {
        let root = scratch("cwd");
        let nested = root.join("a/b");
        fs::create_dir_all(&nested).unwrap();
        let script = nested.join("script.md");
        fs::write(&script, "text").unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        assert_eq!(agent_cwd(Some(&script), &nested), root);
        let plain = scratch("plain");
        let plain_script = plain.join("script.md");
        fs::write(&plain_script, "text").unwrap();
        assert_eq!(agent_cwd(Some(&plain_script), Path::new("/episode")), plain);
        assert_eq!(
            agent_cwd(None, Path::new("/episode")),
            PathBuf::from("/episode")
        );
        assert_eq!(
            agent_cwd(Some(Path::new("script.md")), Path::new("/episode")),
            PathBuf::from("/episode")
        );
    }

    fn fake(path: &Path, body: &str) -> PathBuf {
        let file = path.join("agent.sh");
        fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        file
    }

    fn wait(run: &mut Run) -> RunState {
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            let state = run.poll();
            if !matches!(state, RunState::Running { .. }) {
                return state;
            }
            assert!(Instant::now() < until, "agent did not finish");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn run_finishes_with_zero_and_nonzero_and_stop_kills() {
        let root = scratch("run");
        let marker = root.join("marker");
        let ok = fake(
            &root,
            &format!("touch '{}'; echo done; exit 0", marker.display()),
        );
        let mut run = Run::start(Agent::Claude, ok, "brief".into(), root.clone(), &root).unwrap();
        match wait(&mut run) {
            RunState::Finished { code: 0, log } => assert!(log.is_file()),
            state => panic!("unexpected state: {state:?}"),
        }
        assert!(marker.is_file());

        let fail = fake(&root, "exit 3");
        let mut run = Run::start(Agent::Claude, fail, "brief".into(), root.clone(), &root).unwrap();
        assert!(matches!(wait(&mut run), RunState::Finished { code: 3, .. }));

        let sleeper = fake(&root, "sleep 60");
        let mut run =
            Run::start(Agent::Claude, sleeper, "brief".into(), root.clone(), &root).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        run.stop();
        assert!(matches!(wait(&mut run), RunState::Finished { .. }));
    }
}

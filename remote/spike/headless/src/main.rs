use scriptcast_ui::{
    cli,
    episode::Episode,
    runner::{Commands, Job, JobEvent, JobSpec, Preset},
};
use std::{env, ffi::OsString, path::Path};

fn commands(project: &Path) -> Commands {
    // Matches App::refresh_commands (ui/src/jobs.rs) without UI-thread plumbing.
    let path = cli::login_path();
    let exe = env::current_exe().ok();
    [
        "scriptcast",
        "scriptcast-verify",
        "scriptcast-word-timings",
        "scriptcast-clip-transcribe",
        "scriptcast-verify-ensemble",
        "scriptcast-review",
        "scriptcast-review-stats",
        "scriptcast-repair",
        "scriptcast-export",
        "scriptcast-relayout",
        "scriptcast-stitch",
        "scriptcast-mix",
        "scriptcast-turn-index",
        "scriptcast-youtube",
    ]
    .into_iter()
    .map(|name| {
        (
            name.into(),
            cli::resolve_with_flags(
                name,
                Some(project),
                None,
                &path,
                exe.as_deref(),
                cli::required_flags(name),
            )
            .map(|(resolved, _)| resolved),
        )
    })
    .collect()
}
fn main() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let episode_dir = args
        .next()
        .ok_or("usage: spike-headless <episode_dir> [preset]")?;
    let preset = args.next().unwrap_or_else(|| OsString::from("turn-index"));
    if args.next().is_some() {
        return Err("usage: spike-headless <episode_dir> [preset]".into());
    }
    let episode = Episode::load(Path::new(&episode_dir)).map_err(|e| e.to_string())?;
    let preset = Preset::parse(&preset.to_string_lossy(), vec![])?;
    let project = episode
        .project_root
        .as_deref()
        .ok_or("Missing scriptcast.toml project root")?;
    let spec = JobSpec::from_preset(&preset, &episode, &commands(project))?;
    let job = Job::start(&spec, std::sync::Arc::new(|| {}))?;
    loop {
        match job.receiver.recv().map_err(|e| e.to_string())? {
            JobEvent::Line(_, line) => eprintln!("{line}"),
            JobEvent::Exited(exit) => {
                println!(
                    "{{\"exit\":{}}}",
                    exit.map_or("null".into(), |n| n.to_string())
                );
                return Ok(());
            }
        }
    }
}

//! Notices episode files changing on disk so the open window stays current,
//! whoever wrote them: a job here, a CLI run, or another tool.

use std::{fs, path::Path, time::SystemTime};

type Mark = Option<(SystemTime, u64)>;

fn mark(path: &Path) -> Mark {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// Modification marks of the files a window is built from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// Turns and audio. A change needs a full reload.
    layout: [Mark; 2],
    /// Check results and timings. A change can be folded into the open episode.
    results: [Mark; 5],
    script: Mark,
}

impl Stamp {
    pub fn take(dir: &Path, verdicts: &Path, script: Option<&Path>) -> Self {
        Self {
            layout: ["episode_manifest.json", "render_state.json"]
                .map(|name| mark(&dir.join(name))),
            results: [
                mark(&dir.join("stress.json")),
                mark(&dir.join("stress_ensemble.json")),
                mark(&dir.join("word_timings.json")),
                mark(&dir.join("clip_transcripts.json")),
                mark(verdicts),
            ],
            script: script.and_then(mark),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub layout: bool,
    pub results: bool,
    pub script: bool,
}

#[derive(Debug)]
pub struct Watch {
    seen: Stamp,
    candidate: Option<Stamp>,
}

impl Watch {
    pub fn new(seen: Stamp) -> Self {
        Self {
            seen,
            candidate: None,
        }
    }

    /// Reports a change once the files have held still for one poll, so a
    /// half-written file is not read. It keeps reporting until `accept`.
    pub fn poll(&mut self, now: Stamp) -> Option<(Change, Stamp)> {
        if now == self.seen {
            self.candidate = None;
            return None;
        }
        if self.candidate.as_ref() != Some(&now) {
            self.candidate = Some(now);
            return None;
        }
        let change = Change {
            layout: now.layout != self.seen.layout,
            results: now.results != self.seen.results,
            script: now.script != self.seen.script,
        };
        Some((change, now))
    }

    pub fn accept(&mut self, stamp: Stamp) {
        self.seen = stamp;
        self.candidate = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_reported_after_it_settles_and_until_accepted() {
        let dir = std::env::temp_dir().join(format!("scriptcast-live-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let verdicts = dir.join("human_verdicts.jsonl");
        let take = || Stamp::take(&dir, &verdicts, None);
        let mut watch = Watch::new(take());
        assert_eq!(watch.poll(take()), None);
        fs::write(dir.join("stress.json"), "[]").unwrap();
        assert_eq!(watch.poll(take()), None, "first sight may be mid-write");
        let (change, stamp) = watch.poll(take()).unwrap();
        assert_eq!(
            change,
            Change {
                results: true,
                ..Change::default()
            }
        );
        assert!(watch.poll(take()).is_some(), "still pending until accepted");
        watch.accept(stamp);
        assert_eq!(watch.poll(take()), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}

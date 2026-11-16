use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

use scriptcast_ui::episode::{Episode, VerificationState, find_project_root};

#[derive(Clone)]
pub struct EpisodeEntry {
    pub id: String,
    pub episode: Arc<Episode>,
}

#[derive(Clone, Debug, Default)]
pub struct RebuildReport {
    pub loaded: usize,
    pub skipped: usize,
    pub projects: Vec<PathBuf>,
}

#[derive(Default)]
struct RegistryData {
    episodes: HashMap<String, EpisodeEntry>,
    report: RebuildReport,
}

#[derive(Clone)]
pub struct Registry {
    configured_roots: Arc<Vec<PathBuf>>,
    data: Arc<RwLock<RegistryData>>,
}

impl Registry {
    pub fn new(roots: &[String]) -> Result<Self, String> {
        let configured_roots = roots
            .iter()
            .map(|root| crate::config::expand_tilde(root))
            .collect::<Vec<_>>();
        let registry = Self {
            configured_roots: Arc::new(configured_roots),
            data: Arc::new(RwLock::new(RegistryData::default())),
        };
        registry.rebuild()?;
        Ok(registry)
    }

    pub fn rebuild(&self) -> Result<RebuildReport, String> {
        let mut projects = Vec::new();
        let mut seen_projects = HashSet::new();
        for root in self.configured_roots.iter() {
            let project = find_project_root(root)
                .ok_or_else(|| format!("project root not found for {}", root.display()))?;
            let project = fs::canonicalize(&project)
                .map_err(|error| format!("{}: {error}", project.display()))?;
            if seen_projects.insert(project.clone()) {
                projects.push(project);
            }
        }

        let mut episodes = HashMap::new();
        let mut skipped = 0;
        let mut seen_dirs = HashSet::new();
        for project in &projects {
            let mut candidates = Vec::new();
            let mut visited = HashSet::new();
            walk_project(project, project, &mut visited, &mut candidates);
            candidates.sort();
            for dir in candidates {
                if !seen_dirs.insert(dir.clone()) {
                    continue;
                }
                match Episode::load(&dir) {
                    Ok(episode) => {
                        let id = episode_id(&dir);
                        episodes.insert(
                            id.clone(),
                            EpisodeEntry {
                                id,
                                episode: Arc::new(episode),
                            },
                        );
                    }
                    Err(error) => {
                        skipped += 1;
                        eprintln!("skipping episode directory: {error}");
                    }
                }
            }
        }

        let report = RebuildReport {
            loaded: episodes.len(),
            skipped,
            projects,
        };
        *self.data.write().map_err(|_| "registry lock poisoned")? = RegistryData {
            episodes,
            report: report.clone(),
        };
        Ok(report)
    }

    pub fn list(&self) -> Vec<EpisodeEntry> {
        let mut entries = self
            .data
            .read()
            .expect("registry lock poisoned")
            .episodes
            .values()
            .cloned()
            .collect::<Vec<_>>();
        entries.sort_by(|a, b| a.id.cmp(&b.id));
        entries
    }

    pub fn get(&self, id: &str) -> Option<EpisodeEntry> {
        if id.len() != 16 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        self.data.read().ok()?.episodes.get(id).cloned()
    }

    pub fn report(&self) -> RebuildReport {
        self.data
            .read()
            .expect("registry lock poisoned")
            .report
            .clone()
    }
}

fn walk_project(
    project: &Path,
    dir: &Path,
    visited: &mut HashSet<PathBuf>,
    candidates: &mut Vec<PathBuf>,
) {
    let Ok(canonical) = fs::canonicalize(dir) else {
        return;
    };
    if !canonical.starts_with(project) || !visited.insert(canonical.clone()) {
        return;
    }
    if canonical.join("episode_manifest.json").is_file() {
        candidates.push(canonical.clone());
    }
    let Ok(entries) = fs::read_dir(&canonical) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_project(project, &path, visited, candidates);
        }
    }
}

fn episode_id(dir: &Path) -> String {
    let digest = Sha256::digest(dir.as_os_str().as_encoded_bytes());
    digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn verification_name(state: VerificationState) -> crate::protocol::Verification {
    match state {
        VerificationState::Passed => crate::protocol::Verification::Passed,
        VerificationState::Failed => crate::protocol::Verification::Failed,
        VerificationState::NotVerified => crate::protocol::Verification::NotVerified,
        VerificationState::MissingAudio => crate::protocol::Verification::MissingAudio,
    }
}

pub fn verification_counts(episode: &Episode) -> crate::protocol::VerificationCounts {
    let mut passed = 0;
    let mut failed = 0;
    let mut not_verified = 0;
    let mut missing_audio = 0;
    for turn in &episode.turns {
        match turn.verification {
            VerificationState::Passed => passed += 1,
            VerificationState::Failed => failed += 1,
            VerificationState::NotVerified => not_verified += 1,
            VerificationState::MissingAudio => missing_audio += 1,
        }
    }
    crate::protocol::VerificationCounts {
        passed,
        failed,
        not_verified,
        missing_audio,
    }
}

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn default_ring_events() -> u64 {
    5000
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub port: u16,
    pub owner_login: String,
    pub project_roots: Vec<String>,
    #[serde(default = "default_ring_events")]
    pub ring_events: u64,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let mut config: Self =
            toml::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
        config.validate()?;
        config.project_roots = config
            .project_roots
            .iter()
            .map(|root| expand_tilde(root).to_string_lossy().into_owned())
            .collect();
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.owner_login.trim().is_empty() {
            return Err("owner_login is required".into());
        }
        if self.project_roots.is_empty()
            || self.project_roots.iter().any(|root| root.trim().is_empty())
        {
            return Err("project_roots is required and must be non-empty".into());
        }
        Ok(())
    }

    pub fn expanded_roots(&self) -> Vec<PathBuf> {
        self.project_roots
            .iter()
            .map(|root| expand_tilde(root))
            .collect()
    }
}

pub fn expand_tilde(value: &str) -> PathBuf {
    if value == "~" || value.starts_with("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(value.strip_prefix("~/").unwrap_or(""));
        }
    }
    PathBuf::from(value)
}

pub fn default_path() -> PathBuf {
    expand_tilde("~/Library/Application Support/scriptCast/remote.toml")
}

#[cfg(test)]
mod tests {
    use super::Config;

    #[test]
    fn required_fields_are_named() {
        let owner = toml::from_str::<Config>("port=1\nproject_roots=['x']")
            .unwrap_err()
            .to_string();
        assert!(owner.contains("owner_login"));
        let roots = toml::from_str::<Config>("port=1\nowner_login='x'")
            .unwrap_err()
            .to_string();
        assert!(roots.contains("project_roots"));
    }
}

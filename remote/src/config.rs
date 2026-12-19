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
    /// Also listen on the local network, guarded by a key instead of Tailscale.
    #[serde(default)]
    pub lan: bool,
    /// Local-network port. Defaults to `port + 1`.
    #[serde(default)]
    pub lan_port: Option<u16>,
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

impl Config {
    pub fn lan_port(&self) -> u16 {
        self.lan_port.unwrap_or(self.port.saturating_add(1))
    }
}

/// The key a local-network client must send. The Mac app reads it to build
/// the pairing QR, so it lives beside the config.
pub fn lan_key_path() -> PathBuf {
    expand_tilde("~/Library/Application Support/scriptCast/remote-lan-key")
}

/// Read the local-network key, creating a random one (mode 0600) if missing.
pub fn load_or_create_lan_key(path: &Path) -> Result<String, String> {
    if let Ok(text) = std::fs::read_to_string(path) {
        let key = text.trim().to_string();
        if key.len() >= 32 {
            return Ok(key);
        }
    }
    let mut bytes = [0u8; 24];
    use std::io::Read;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .map_err(|error| format!("random key: {error}"))?;
    let key: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(path, &key).map_err(|error| format!("{}: {error}", path.display()))?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .map_err(|error| error.to_string())?;
    Ok(key)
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

pub mod config;
pub mod control;
pub mod edit;
pub mod http;
pub mod identity;
pub mod protocol;
pub mod registry;
pub mod session;
pub mod turn_id;
pub mod wav;

use std::sync::Arc;

use config::Config;
use registry::Registry;
use std::path::PathBuf;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub registry: Registry,
    pub tokens: session::TokenStore,
    pub sessions: session::SessionStore,
    pub control: control::Control,
    /// Set when the local-network listener is on.
    pub lan_key: Option<Arc<str>>,
}

impl AppState {
    pub fn new(config: Config) -> Result<Self, String> {
        let registry = Registry::new(&config.project_roots)?;
        let control = control::Control::new(registry.clone(), config.ring_events as usize, None);
        Ok(Self {
            config: Arc::new(config),
            registry,
            tokens: session::TokenStore::default(),
            sessions: session::SessionStore::default(),
            control,
            lan_key: None,
        })
    }

    /// Constructs a server with one preset redirected to a local fixture.
    pub fn new_with_program_override(
        config: Config,
        preset: impl Into<String>,
        program: PathBuf,
    ) -> Result<Self, String> {
        let registry = Registry::new(&config.project_roots)?;
        let control = control::Control::new(
            registry.clone(),
            config.ring_events as usize,
            Some(control::ProgramOverride {
                preset: preset.into(),
                program,
            }),
        );
        Ok(Self {
            config: Arc::new(config),
            registry,
            tokens: session::TokenStore::default(),
            sessions: session::SessionStore::default(),
            control,
            lan_key: None,
        })
    }
}

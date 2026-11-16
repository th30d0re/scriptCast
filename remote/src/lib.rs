pub mod config;
pub mod http;
pub mod identity;
pub mod protocol;
pub mod registry;
pub mod session;

use std::sync::Arc;

use config::Config;
use registry::Registry;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub registry: Registry,
    pub tokens: session::TokenStore,
}

impl AppState {
    pub fn new(config: Config) -> Result<Self, String> {
        let registry = Registry::new(&config.project_roots)?;
        Ok(Self {
            config: Arc::new(config),
            registry,
            tokens: session::TokenStore::default(),
        })
    }
}

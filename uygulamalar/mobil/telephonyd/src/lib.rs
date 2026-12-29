//! See `main.rs`; a library so that the tests can run the service on a private bus.

#[cfg(unix)]
mod modem;
#[cfg(unix)]
pub mod service;

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    /// Call log, messages and contacts
    pub data_dir: PathBuf,
    /// Started for calls and when a message notification is tapped
    pub phone_app: PathBuf,
    pub turkish: bool,
}

//! Root service behind the System Center and the welcome guide.
//!
//! Every change needs the caller's current PIN, so no separate authentication
//! dialog is involved. The D-Bus policy limits callers to the device user, and
//! the user id always comes from the bus, never from the request.

#[cfg(unix)]
mod service;

#[cfg(unix)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    service::run()
}

#[cfg(not(unix))]
fn main() {
    eprintln!("mobil-settingsd runs on Linux only");
}

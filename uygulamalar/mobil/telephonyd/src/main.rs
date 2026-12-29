//! Session service that keeps calls and messages working while no app is open.
//!
//! It is the only program that talks to the modem and the only writer of the call
//! log and the messages; the phone app and the lock screen go through its bus name.

#[cfg(unix)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use mobil_telephonyd::{service, Config};
    let config = Config {
        data_dir: mobil_core::files::user_dir("XDG_DATA_HOME", ".local/share")
            .ok_or("no home directory")?,
        phone_app: "mobil-phone".into(),
        turkish: mobil_core::desktop::ui_language(|name| std::env::var(name).ok()) == "tr",
    };
    Ok(service::run(config, None)?)
}

#[cfg(not(unix))]
fn main() {
    eprintln!("mobil-telephonyd runs on Linux only");
}

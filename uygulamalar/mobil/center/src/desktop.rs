//! Light/dark preference, shared with the shell through GSettings.

use std::process::Command;

const SCHEMA: &str = "org.gnome.desktop.interface";
const KEY: &str = "color-scheme";

pub fn prefers_dark() -> bool {
    Command::new("gsettings")
        .args(["get", SCHEMA, KEY])
        .output()
        .is_ok_and(|out| out.stdout.starts_with(b"'prefer-dark'"))
}

pub fn set_dark(enabled: bool) {
    let value = if enabled {
        "prefer-dark"
    } else {
        "prefer-light"
    };
    std::thread::spawn(move || {
        match Command::new("gsettings")
            .args(["set", SCHEMA, KEY, value])
            .status()
        {
            Ok(status) if status.success() => {}
            other => eprintln!("mobil-center: theme not saved: {other:?}"),
        }
    });
}

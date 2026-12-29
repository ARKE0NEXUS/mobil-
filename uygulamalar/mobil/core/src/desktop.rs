//! Session preferences every app follows: language and light or dark colours.

use std::process::Command;

const SCHEMA: &str = "org.gnome.desktop.interface";
const KEY: &str = "color-scheme";

/// UI language from the usual environment variables; "" means English.
pub fn ui_language(lookup: impl Fn(&str) -> Option<String>) -> &'static str {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| lookup(name).filter(|value| !value.is_empty()))
        .unwrap_or_default();
    if locale.starts_with("tr") {
        "tr"
    } else {
        ""
    }
}

/// The preference is shared with the shell through GSettings.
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
            other => eprintln!("theme not saved: {other:?}"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_follows_the_locale_priority() {
        let env = |pairs: &'static [(&str, &str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| (*value).to_string())
            }
        };
        assert_eq!(ui_language(env(&[("LANG", "tr_TR.UTF-8")])), "tr");
        assert_eq!(
            ui_language(env(&[("LANG", "tr_TR.UTF-8"), ("LC_ALL", "C")])),
            ""
        );
        assert_eq!(
            ui_language(env(&[("LC_ALL", ""), ("LANG", "tr_TR.UTF-8")])),
            "tr"
        );
        assert_eq!(ui_language(env(&[])), "");
    }
}

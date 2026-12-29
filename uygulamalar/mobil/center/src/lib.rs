//! System Center and first-start guide. The UI lives in `ui/*.slint`; this crate
//! connects it to the device facts, the user's files and the settings service.

mod bus;
pub mod desktop;
pub mod welcome;

pub mod ui {
    #![allow(unsafe_code, clippy::all, clippy::pedantic)]
    slint::include_modules!();
}

use mobil_core::emergency::{self, EmergencyCard};
use mobil_core::pin::{self, PinError};
use mobil_core::{device, report};
use slint::{ComponentHandle, Weak};
use ui::{AppWindow, Backend, CardData, DeviceFacts, Notice, Theme};

pub use bus::{ServiceError, Status};

pub const APP_ID: &str = "io.github.arke0nexus.mobil.Center";

/// Language of the UI from the usual environment variables; "" means English.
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

pub fn select_language(language: &str) {
    if let Err(error) = slint::select_bundled_translation(language) {
        eprintln!("mobil-center: translation {language:?} unavailable: {error}");
    }
}

pub fn check_new_pin(new: &str, repeated: &str) -> Result<(), Notice> {
    pin::validate(new).map_err(|error| match error {
        PinError::NotDigits => Notice::PinNotDigits,
        PinError::Length => Notice::PinLength,
        PinError::TooSimple => Notice::PinTooSimple,
    })?;
    if new == repeated {
        Ok(())
    } else {
        Err(Notice::PinMismatch)
    }
}

fn card_to_ui(card: EmergencyCard) -> CardData {
    CardData {
        name: card.name.into(),
        blood_type: card.blood_type.into(),
        allergies: card.allergies.into(),
        medications: card.medications.into(),
        notes: card.notes.into(),
        contact_name: card.contact_name.into(),
        contact_phone: card.contact_phone.into(),
    }
}

fn card_from_ui(card: &CardData) -> EmergencyCard {
    EmergencyCard {
        name: card.name.to_string(),
        blood_type: card.blood_type.to_string(),
        allergies: card.allergies.to_string(),
        medications: card.medications.to_string(),
        notes: card.notes.to_string(),
        contact_name: card.contact_name.to_string(),
        contact_phone: card.contact_phone.to_string(),
    }
}

pub fn show_status(app: &AppWindow, status: Option<Status>) {
    let backend = app.global::<Backend>();
    backend.set_service_ready(status.is_some());
    if let Some(status) = status {
        backend.set_factory_pin(status.factory_pin);
        backend.set_firewall(status.firewall);
    }
}

fn show_error(app: &AppWindow, error: &ServiceError) {
    let backend = app.global::<Backend>();
    backend.set_notice(match error {
        ServiceError::Unavailable => Notice::Unavailable,
        ServiceError::WrongPin => Notice::WrongPin,
        ServiceError::WeakPin => Notice::PinTooSimple,
        ServiceError::Blocked(seconds) => {
            backend.set_wait_seconds(i32::try_from(*seconds).unwrap_or(i32::MAX));
            Notice::Blocked
        }
        ServiceError::Failed(detail) => {
            eprintln!("mobil-center: {detail}");
            Notice::Failed
        }
    });
}

/// Runs a service call off the UI thread, then shows its outcome and the new status.
fn run_action(
    app: &Weak<AppWindow>,
    success: Notice,
    action: impl FnOnce() -> Result<(), ServiceError> + Send + 'static,
) {
    let Some(window) = app.upgrade() else { return };
    window.global::<Backend>().set_busy(true);
    window.global::<Backend>().set_notice(Notice::None);
    let app = app.clone();
    std::thread::spawn(move || {
        let outcome = action();
        let status = bus::status().ok();
        let posted = app.upgrade_in_event_loop(move |app| {
            app.global::<Backend>().set_busy(false);
            match outcome {
                Ok(()) => app.global::<Backend>().set_notice(success),
                Err(error) => show_error(&app, &error),
            }
            show_status(&app, status);
        });
        if posted.is_err() {
            eprintln!("mobil-center: window closed before the action finished");
        }
    });
}

fn change_pin(app: &Weak<AppWindow>, current: String, new: String, repeated: &str) {
    if let Err(notice) = check_new_pin(&new, repeated) {
        if let Some(app) = app.upgrade() {
            app.global::<Backend>().set_notice(notice);
        }
        return;
    }
    run_action(app, Notice::PinChanged, move || {
        bus::change_pin(&current, &new)
    });
}

fn load_facts(app: &AppWindow, decimal_comma: bool) {
    let info = device::collect();
    let backend = app.global::<Backend>();
    backend.set_device(DeviceFacts {
        system: format!("{} {}", info.os_name, info.os_version)
            .trim()
            .into(),
        model: info.model.as_str().into(),
        kernel: info.kernel.as_str().into(),
        memory: device::format_gb(info.memory_bytes, decimal_comma).into(),
        storage: format!(
            "{} / {}",
            device::format_gb(info.storage_free, decimal_comma),
            device::format_gb(info.storage_total, decimal_comma)
        )
        .into(),
    });
    backend.set_sealed_system(info.root_read_only);
}

/// Fills the window with live data and connects every callback.
pub fn connect(app: &AppWindow, turkish: bool) {
    load_facts(app, turkish);
    app.global::<Theme>().set_dark(desktop::prefers_dark());
    let backend = app.global::<Backend>();
    if let Some(dir) = emergency::config_dir() {
        backend.set_card(card_to_ui(emergency::load(&dir)));
    }

    let weak = app.as_weak();
    backend.on_change_pin(move |current, new, repeated| {
        change_pin(&weak, current.into(), new.into(), &repeated);
    });
    let weak = app.as_weak();
    backend.on_set_first_pin(move |new, repeated| {
        change_pin(&weak, pin::FACTORY_PIN.into(), new.into(), &repeated);
    });
    let weak = app.as_weak();
    backend.on_set_firewall(move |pin, enabled| {
        run_action(&weak, Notice::FirewallChanged, move || {
            bus::set_firewall(&pin, enabled)
        });
    });
    let weak = app.as_weak();
    backend.on_factory_reset(move |pin| {
        run_action(&weak, Notice::Resetting, move || bus::factory_reset(&pin));
    });
    let weak = app.as_weak();
    backend.on_save_card(move |card| {
        let Some(app) = weak.upgrade() else { return };
        let saved = emergency::config_dir()
            .ok_or_else(|| std::io::Error::other("no configuration directory"))
            .and_then(|dir| emergency::save(&dir, &card_from_ui(&card)));
        if let Err(error) = &saved {
            eprintln!("mobil-center: emergency card: {error}");
        }
        let backend = app.global::<Backend>();
        backend.set_notice(if saved.is_ok() {
            Notice::Saved
        } else {
            Notice::SaveFailed
        });
        backend.set_card(card);
    });
    let weak = app.as_weak();
    backend.on_refresh_report(move || {
        let app = weak.clone();
        std::thread::spawn(move || {
            let text = report::collect(&device::collect());
            let _ = app.upgrade_in_event_loop(move |app| {
                app.global::<Backend>().set_report(text.into());
            });
        });
    });
    backend.on_open_network(|| {
        std::thread::spawn(|| {
            if let Err(error) = bus::open_quick_settings() {
                eprintln!("mobil-center: quick settings: {error:?}");
            }
        });
    });
    let weak = app.as_weak();
    backend.on_set_dark(move |enabled| {
        if let Some(app) = weak.upgrade() {
            app.global::<Theme>().set_dark(enabled);
        }
        desktop::set_dark(enabled);
    });
    backend.on_finish_welcome(|| {
        welcome::mark_seen();
        let _ = slint::quit_event_loop();
    });

    let weak = app.as_weak();
    std::thread::spawn(move || {
        let status = bus::status().ok();
        let _ = weak.upgrade_in_event_loop(move |app| show_status(&app, status));
    });
}

/// Service state for the start decision, before any window exists.
pub fn factory_pin_in_use() -> bool {
    bus::status().is_ok_and(|status| status.factory_pin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_pin_is_checked_before_the_service_is_asked() {
        assert_eq!(check_new_pin("258369", "258369"), Ok(()));
        assert_eq!(check_new_pin("258369", "258360"), Err(Notice::PinMismatch));
        assert_eq!(check_new_pin("123456", "123456"), Err(Notice::PinTooSimple));
        assert_eq!(check_new_pin("12", "12"), Err(Notice::PinLength));
        assert_eq!(check_new_pin("abcdef", "abcdef"), Err(Notice::PinNotDigits));
    }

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

    #[test]
    fn card_survives_the_ui_types() {
        let card = EmergencyCard {
            name: "Ayşe".into(),
            notes: "Astım".into(),
            ..Default::default()
        };
        assert_eq!(card_from_ui(&card_to_ui(card.clone())), card);
    }
}

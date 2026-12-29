//! Phone and messages app. The telephony service owns the modem and the history;
//! this crate shows them and passes on what the user asks for.

mod bus;
pub mod start;
pub mod when;

pub mod ui {
    #![allow(unsafe_code, clippy::all, clippy::pedantic)]
    slint::include_modules!();
}

use std::path::PathBuf;
use std::time::Duration;

use chrono::Local;
use mobil_core::contacts::{self, Contact};
use mobil_core::history::{self, CallKind as LoggedKind, Conversation};
use mobil_core::phone::{self, Dial};
use mobil_core::telephony::CallState;
use mobil_core::{desktop, files, sms};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel, Weak};
use ui::{
    AppWindow, Backend, CallEntry, CallKind, CallPhase, ContactEntry, ConversationEntry,
    CurrentCall, MessageEntry, Notice, SmsSize, Theme, View,
};

pub use bus::{Call, Event, Network, ServiceError};

pub const APP_ID: &str = "io.github.arke0nexus.mobil.Phone";
const MAX_CALLS: usize = 200;
const MAX_MESSAGES: usize = 300;

pub fn select_language(language: &str) {
    if let Err(error) = slint::select_bundled_translation(language) {
        eprintln!("mobil-phone: translation {language:?} unavailable: {error}");
    }
}

fn data_dir() -> Option<PathBuf> {
    files::user_dir("XDG_DATA_HOME", ".local/share")
}

fn load_contacts() -> Vec<Contact> {
    let Some(dir) = data_dir() else {
        return Vec::new();
    };
    contacts::load(&dir).unwrap_or_else(|error| {
        eprintln!("mobil-phone: contacts: {error}");
        Vec::new()
    })
}

fn title(contacts: &[Contact], number: &str, turkish: bool) -> String {
    if number.is_empty() {
        return if turkish {
            "Gizli numara"
        } else {
            "Hidden number"
        }
        .into();
    }
    contacts::name_of(contacts, number).map_or_else(|| phone::display(number), ToString::to_string)
}

fn model<T: Clone + 'static>(entries: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(entries))
}

pub fn call_entries(
    calls: &[history::Call],
    contacts: &[Contact],
    turkish: bool,
) -> Vec<CallEntry> {
    let now = Local::now();
    calls
        .iter()
        .take(MAX_CALLS)
        .map(|call| {
            let mut detail = when::short(&when::local(call.time), &now, turkish);
            if call.seconds > 0 {
                detail = format!("{detail} · {}", when::duration(call.seconds));
            }
            CallEntry {
                title: title(contacts, &call.number, turkish).into(),
                number: call.number.as_str().into(),
                detail: detail.into(),
                kind: match call.kind {
                    LoggedKind::Outgoing => CallKind::Outgoing,
                    LoggedKind::Incoming => CallKind::Incoming,
                    LoggedKind::Missed => CallKind::Missed,
                },
            }
        })
        .collect()
}

pub fn conversation_entries(
    conversations: &[Conversation],
    contacts: &[Contact],
    turkish: bool,
) -> Vec<ConversationEntry> {
    let now = Local::now();
    conversations
        .iter()
        .filter_map(|conversation| {
            let last = conversation.messages.last()?;
            Some(ConversationEntry {
                key: conversation.key.as_str().into(),
                title: title(contacts, &last.number, turkish).into(),
                preview: last.text.replace('\n', " ").into(),
                time: when::short(&when::local(last.time), &now, turkish).into(),
                unread: i32::try_from(conversation.unread).unwrap_or(i32::MAX),
            })
        })
        .collect()
}

pub fn message_entries(messages: &[history::Message], turkish: bool) -> Vec<MessageEntry> {
    let now = Local::now();
    let mut last_day = String::new();
    messages[messages.len().saturating_sub(MAX_MESSAGES)..]
        .iter()
        .map(|message| {
            let time = when::local(message.time);
            let day = when::day(&time, &now, turkish);
            let shown = if day == last_day { "" } else { day.as_str() }.into();
            last_day = day;
            MessageEntry {
                text: message.text.as_str().into(),
                time: when::clock(&time).into(),
                outgoing: message.outgoing,
                day: shown,
            }
        })
        .collect()
}

pub fn contact_entries(contacts: &[Contact], search: &str) -> Vec<ContactEntry> {
    let search = contacts::lowercase(search.trim());
    let digits = phone::normalize(&search);
    contacts
        .iter()
        .enumerate()
        .filter(|(_, contact)| {
            contacts::lowercase(&contact.name).contains(&search)
                || digits.as_ref().is_some_and(|digits| {
                    contact.numbers.iter().any(|number| {
                        phone::normalize(number).is_some_and(|number| number.contains(digits))
                    })
                })
        })
        .map(|(index, contact)| ContactEntry {
            index: i32::try_from(index).unwrap_or(-1),
            name: contact.name.as_str().into(),
            initial: contact
                .name
                .chars()
                .next()
                .map(|c| {
                    if c == 'i' {
                        "İ".into()
                    } else {
                        c.to_uppercase().to_string()
                    }
                })
                .unwrap_or_default()
                .into(),
            numbers: model(
                contact
                    .numbers
                    .iter()
                    .map(|number| SharedString::from(phone::display(number)))
                    .collect(),
            ),
        })
        .collect()
}

pub fn show_call(app: &AppWindow, call: &Call, turkish: bool) {
    let backend = app.global::<Backend>();
    let phase = match call.state {
        CallState::None => CallPhase::None,
        CallState::Dialing => CallPhase::Dialing,
        CallState::Alerting => CallPhase::Alerting,
        CallState::Incoming => CallPhase::Incoming,
        CallState::Active => CallPhase::Active,
        CallState::Held => CallPhase::Held,
    };
    let mut shown = backend.get_call();
    shown.phase = phase;
    // The ended call keeps its name on the screen
    if phase != CallPhase::None {
        shown.title = title(&load_contacts(), &call.number, turkish).into();
        shown.number = phone::display(&call.number).into();
        backend.set_call_seconds(i32::try_from(call.seconds).unwrap_or(i32::MAX));
    }
    backend.set_call(shown);
}

pub fn show_network(app: &AppWindow, network: Option<&Network>) {
    let backend = app.global::<Backend>();
    backend.set_service_ready(network.is_some());
    if let Some(network) = network {
        backend.set_has_modem(network.has_modem);
        backend.set_sim_lock(i32::try_from(network.sim_lock).unwrap_or_default());
        backend.set_sim_retries(i32::try_from(network.sim_retries).unwrap_or_default());
    }
}

fn show_error(app: &AppWindow, error: &ServiceError, otherwise: Notice) {
    app.global::<Backend>().set_notice(match error {
        ServiceError::Unavailable => Notice::Unavailable,
        ServiceError::NoModem => Notice::NoNetwork,
        ServiceError::InvalidNumber => Notice::InvalidNumber,
        ServiceError::Busy => Notice::Busy,
        ServiceError::NoCall => Notice::None,
        ServiceError::Failed(detail) => {
            eprintln!("mobil-phone: {detail}");
            otherwise
        }
    });
}

/// Reads the history again and shows it. Runs on the UI thread; the files are small.
fn show_history(app: &AppWindow, turkish: bool) {
    let Some(dir) = data_dir() else { return };
    let contacts = load_contacts();
    let calls = history::calls(&dir).unwrap_or_default();
    let conversations = history::conversations(&dir).unwrap_or_default();
    let backend = app.global::<Backend>();
    backend.set_calls(model(call_entries(&calls, &contacts, turkish)));
    backend.set_conversations(model(conversation_entries(
        &conversations,
        &contacts,
        turkish,
    )));

    let open = backend.get_conversation();
    if app.get_view() != View::Conversation || open.is_empty() {
        return;
    }
    let current = conversations.iter().find(|c| c.key == open.as_str());
    let messages = current.map_or(&[][..], |c| c.messages.as_slice());
    backend.set_messages(model(message_entries(messages, turkish)));
    if current.is_some_and(|c| c.unread > 0) {
        let key = open.to_string();
        std::thread::spawn(move || {
            if let Err(error) = bus::call("MarkRead", &(key,)) {
                eprintln!("mobil-phone: not marked as read: {error:?}");
            }
        });
    }
}

/// Opens a conversation, or an empty new one for "".
pub fn open_conversation(app: &AppWindow, key: &str, turkish: bool) {
    let backend = app.global::<Backend>();
    backend.set_notice(Notice::None);
    backend.set_conversation(key.into());
    backend.set_conversation_title(if key.is_empty() {
        SharedString::default()
    } else {
        title(&load_contacts(), key, turkish).into()
    });
    backend.set_recipient(SharedString::default());
    backend.set_draft(SharedString::default());
    backend.set_messages(ModelRc::default());
    app.set_view(View::Conversation);
    show_history(app, turkish);
}

/// Runs a service call off the UI thread, then `done` on it.
fn run_action<T: Send + 'static>(
    app: &Weak<AppWindow>,
    failure: Notice,
    action: impl FnOnce() -> Result<T, ServiceError> + Send + 'static,
    done: impl FnOnce(&AppWindow, T) + Send + 'static,
) {
    let Some(window) = app.upgrade() else { return };
    window.global::<Backend>().set_busy(true);
    window.global::<Backend>().set_notice(Notice::None);
    let app = app.clone();
    std::thread::spawn(move || {
        let outcome = action();
        let _ = app.upgrade_in_event_loop(move |app| {
            app.global::<Backend>().set_busy(false);
            match outcome {
                Ok(value) => done(&app, value),
                Err(error) => show_error(&app, &error, failure),
            }
        });
    });
}

fn dial(app: &Weak<AppWindow>, number: String) {
    if let Some(Dial::Ussd(code)) = phone::dial_target(&number) {
        run_action(
            app,
            Notice::CodeFailed,
            move || bus::run_code(&code),
            |app, reply| app.global::<Backend>().set_code_reply(reply.into()),
        );
        return;
    }
    // The service opens the call window
    run_action(
        app,
        Notice::CallFailed,
        move || bus::call("Dial", &(number,)).map(drop),
        |app, ()| app.set_number(SharedString::default()),
    );
}

/// Changes the stored contacts; returns whether that worked.
fn edit_contacts(change: impl FnOnce(&mut Vec<Contact>)) -> std::io::Result<()> {
    let dir = data_dir().ok_or_else(|| std::io::Error::other("no home directory"))?;
    // An unreadable file must not be replaced by an empty one
    let mut contacts = contacts::load(&dir)?;
    change(&mut contacts);
    contacts::save(&dir, &mut contacts)
}

fn after_contact_change(app: &AppWindow, outcome: std::io::Result<()>, turkish: bool) {
    let backend = app.global::<Backend>();
    if let Err(error) = outcome {
        eprintln!("mobil-phone: contacts not saved: {error}");
        backend.set_notice(Notice::SaveFailed);
        return;
    }
    backend.set_notice(Notice::None);
    backend.set_contacts(model(contact_entries(&load_contacts(), "")));
    show_history(app, turkish);
    app.set_view(View::Contacts);
}

pub fn update_contact(contact: &mut Contact, name: &str, first: &str, second: &str) {
    contact.name = name.trim().to_string();
    // Numbers after the second one are not shown in the form and stay
    let others = contact.numbers.split_off(contact.numbers.len().min(2));
    contact.numbers = [first, second]
        .into_iter()
        .map(str::trim)
        .filter(|number| !number.is_empty())
        .map(ToString::to_string)
        .chain(others)
        .collect();
}

fn connect_contacts(app: &AppWindow, turkish: bool) {
    let backend = app.global::<Backend>();
    let weak = app.as_weak();
    backend.on_search_contacts(move |text| {
        if let Some(app) = weak.upgrade() {
            app.global::<Backend>()
                .set_contacts(model(contact_entries(&load_contacts(), &text)));
        }
    });
    let weak = app.as_weak();
    backend.on_save_contact(move |index, name, first, second| {
        let Some(app) = weak.upgrade() else { return };
        if phone::normalize(&first).is_none()
            || (!second.trim().is_empty() && phone::normalize(&second).is_none())
        {
            app.global::<Backend>().set_notice(Notice::InvalidNumber);
            return;
        }
        let outcome = edit_contacts(|contacts| {
            let existing = usize::try_from(index).ok();
            if let Some(contact) = existing.and_then(|index| contacts.get_mut(index)) {
                update_contact(contact, &name, &first, &second);
            } else {
                let mut contact = Contact::default();
                update_contact(&mut contact, &name, &first, &second);
                contacts.push(contact);
            }
        });
        after_contact_change(&app, outcome, turkish);
    });
    let weak = app.as_weak();
    backend.on_delete_contact(move |index| {
        let Some(app) = weak.upgrade() else { return };
        let outcome = edit_contacts(|contacts| {
            if let Some(index) = usize::try_from(index).ok().filter(|i| *i < contacts.len()) {
                contacts.remove(index);
            }
        });
        after_contact_change(&app, outcome, turkish);
    });
    backend.on_name_of(|number| {
        contacts::name_of(&load_contacts(), &number)
            .unwrap_or_default()
            .into()
    });
}

fn connect_messages(app: &AppWindow, turkish: bool) {
    let backend = app.global::<Backend>();
    let weak = app.as_weak();
    backend.on_open_conversation(move |key| {
        if let Some(app) = weak.upgrade() {
            open_conversation(&app, &key, turkish);
        }
    });
    let weak = app.as_weak();
    backend.on_write_to(move |number| {
        if let Some(app) = weak.upgrade() {
            let key = if number.is_empty() {
                String::new()
            } else {
                phone::key(&number)
            };
            open_conversation(&app, &key, turkish);
        }
    });
    let weak = app.as_weak();
    backend.on_send_message(move |number, text| {
        let key = phone::key(&number);
        run_action(
            &weak,
            Notice::MessageFailed,
            move || bus::call("SendMessage", &(number.as_str(), text.as_str())).map(drop),
            move |app, ()| open_conversation(app, &key, turkish),
        );
    });
    let weak = app.as_weak();
    backend.on_delete_conversation(move |key| {
        run_action(
            &weak,
            Notice::SaveFailed,
            move || bus::call("DeleteConversation", &(key.as_str(),)).map(drop),
            move |app, ()| {
                app.global::<Backend>()
                    .set_conversation(SharedString::default());
                app.set_view(View::Messages);
                show_history(app, turkish);
            },
        );
    });
    backend.on_sms_size(|text| {
        let size = sms::size(&text);
        SmsSize {
            parts: i32::try_from(size.parts).unwrap_or(i32::MAX),
            left: i32::try_from(size.left).unwrap_or(i32::MAX),
        }
    });
}

fn connect_calls(app: &AppWindow) {
    let backend = app.global::<Backend>();
    let weak = app.as_weak();
    backend.on_dial(move |number| dial(&weak, number.into()));
    let weak = app.as_weak();
    backend.on_answer(move || {
        run_action(
            &weak,
            Notice::CallFailed,
            || bus::call("Answer", &()).map(drop),
            |_, ()| {},
        );
    });
    let weak = app.as_weak();
    backend.on_hang_up(move || {
        run_action(
            &weak,
            Notice::CallFailed,
            || bus::call("HangUp", &()).map(drop),
            |_, ()| {},
        );
    });
    backend.on_send_tone(|tone| {
        std::thread::spawn(move || {
            if let Err(error) = bus::call("SendTone", &(tone.as_str(),)) {
                eprintln!("mobil-phone: tone not sent: {error:?}");
            }
        });
    });
    let weak = app.as_weak();
    backend.on_unlock_sim(move |pin| {
        let unlock = move || bus::call("UnlockSim", &(pin.as_str(),)).map(drop);
        run_action(&weak, Notice::SimPinWrong, unlock, |_, ()| {});
        refresh_network(&weak);
    });
    backend.on_without_last(|text| {
        let mut text = text.to_string();
        text.pop();
        text.into()
    });
}

fn refresh_network(app: &Weak<AppWindow>) {
    let app = app.clone();
    std::thread::spawn(move || {
        let network = bus::network().ok();
        let _ = app.upgrade_in_event_loop(move |app| show_network(&app, network.as_ref()));
    });
}

/// The call window closes itself shortly after the call.
fn close_when_ended(app: &AppWindow) {
    if app.get_view() == View::Call && app.global::<Backend>().get_call().phase == CallPhase::None {
        slint::Timer::single_shot(Duration::from_millis(1200), || {
            let _ = slint::quit_event_loop();
        });
    }
}

/// Fills the window with live data and connects every callback.
pub fn connect(app: &AppWindow, turkish: bool) {
    app.global::<Theme>().set_dark(desktop::prefers_dark());
    connect_calls(app);
    connect_messages(app, turkish);
    connect_contacts(app, turkish);
    app.global::<Backend>()
        .set_contacts(model(contact_entries(&load_contacts(), "")));
    show_history(app, turkish);

    let weak = app.as_weak();
    let show = move |event: Event| {
        if event == Event::Network {
            refresh_network(&weak);
            return;
        }
        let _ = weak.upgrade_in_event_loop(move |app| match event {
            Event::Call(call) => {
                show_call(&app, &call, turkish);
                close_when_ended(&app);
            }
            Event::History => show_history(&app, turkish),
            Event::Network => {}
        });
    };
    let first = show.clone();
    std::thread::spawn(move || {
        if let Err(error) = bus::listen(show) {
            eprintln!("mobil-phone: no telephony events: {error:?}");
        }
    });
    std::thread::spawn(move || {
        first(Event::Network);
        // A call may have ended before this window was ready
        first(Event::Call(bus::current_call().unwrap_or_default()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_keeps_numbers_the_form_does_not_show() {
        let mut contact = Contact::new("Eski", &["1", "2", "3", "4"]);
        update_contact(&mut contact, " Yeni ", "5", "");
        assert_eq!(contact.name, "Yeni");
        assert_eq!(contact.numbers, ["5", "3", "4"]);
    }

    #[test]
    fn search_follows_turkish_letters_and_numbers() {
        let contacts = [
            Contact::new("İpek", &["0555 000 00 00"]),
            Contact::new("Işık", &["0555 000 00 11"]),
        ];
        let found = |text: &str| -> Vec<String> {
            contact_entries(&contacts, text)
                .iter()
                .map(|entry| entry.name.to_string())
                .collect()
        };
        assert_eq!(found("ip"), ["İpek"]);
        assert_eq!(found("IŞ"), ["Işık"]);
        assert_eq!(found("00 11"), ["Işık"]);
        assert_eq!(found("").len(), 2);
        assert_eq!(found("zz").len(), 0);
        assert_eq!(contact_entries(&contacts, "IŞ")[0].index, 1);
        assert_eq!(contact_entries(&contacts, "")[0].initial, "İ");
    }

    #[test]
    fn a_day_is_named_once() {
        let message = |time| history::Message {
            time,
            outgoing: false,
            read: true,
            number: "1".into(),
            text: "x".into(),
        };
        let entries = message_entries(&[message(0), message(60), message(10 * 86_400)], true);
        let days: Vec<bool> = entries.iter().map(|entry| entry.day.is_empty()).collect();
        assert_eq!(days, [false, true, false]);
    }
}

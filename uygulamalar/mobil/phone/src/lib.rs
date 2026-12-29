//! Phone and messages app. The telephony service owns the modem and the history;
//! this crate shows them and passes on what the user asks for.

mod backup;
mod bus;
pub mod start;
pub mod when;

pub mod ui {
    #![allow(unsafe_code, clippy::all, clippy::pedantic)]
    slint::include_modules!();
}

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use chrono::Local;
use mobil_core::blocked::{self, Blocked};
use mobil_core::contacts::{self, Contact};
use mobil_core::history::{self, CallKind as LoggedKind, Conversation};
use mobil_core::phone::{self, Dial};
use mobil_core::replies::{self, Replies};
use mobil_core::sims::{Purpose, Sims};
use mobil_core::telephony::CallState;
use mobil_core::{desktop, files, sms};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel, Weak};
use ui::{
    AppWindow, Backend, BlockEntry, CallEntry, CallKind, CallPhase, ContactEntry,
    ConversationEntry, MessageEntry, Notice, SimEntry, SmsSize, Theme, View, WaitingEntry,
    WaitingState,
};

pub use bus::{Call, Event, ServiceError, Sim};

pub const APP_ID: &str = "io.github.arke0nexus.mobil.Phone";
const MAX_CALLS: usize = 200;
const RECENT_CALLERS: usize = 5;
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

/// Names of the cards for past calls and messages
fn load_sims() -> Sims {
    data_dir()
        .and_then(|dir| Sims::load(&dir).ok())
        .unwrap_or_default()
}

fn load_blocked() -> Blocked {
    data_dir()
        .and_then(|dir| Blocked::load(&dir).ok())
        .unwrap_or_default()
}

/// The ready messages for declined calls
fn show_replies(app: &AppWindow, turkish: bool) {
    let replies = data_dir().and_then(|dir| Replies::load(&dir).ok());
    let texts = replies.unwrap_or_default().texts(turkish);
    let backend = app.global::<Backend>();
    backend.set_reply_limit(i32::try_from(replies::MAX_CHARS).unwrap_or(i32::MAX));
    let shown = backend.get_replies();
    if shown.row_count() == texts.len() {
        // Row by row: another one may hold a text that is not saved yet
        for (index, text) in texts.iter().enumerate() {
            shown.set_row_data(index, text.into());
        }
    } else {
        backend.set_replies(model(texts.iter().map(SharedString::from).collect()));
    }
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

/// The letter that stands for someone; none for hidden callers and plain numbers.
fn initial(title: &str, number: &str) -> SharedString {
    let first = title.chars().next().filter(|c| c.is_alphabetic());
    match first {
        Some(_) if number.is_empty() => SharedString::default(),
        Some('i') => "İ".into(),
        Some(c) => c.to_uppercase().to_string().into(),
        None => SharedString::default(),
    }
}

/// One of the colours of `Avatar`, always the same for the same name.
fn tone(title: &str) -> i32 {
    title.bytes().map(i32::from).sum::<i32>() % 6
}

fn model<T: Clone + 'static>(entries: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(entries))
}

pub fn call_entries(
    calls: &[history::Call],
    contacts: &[Contact],
    sims: &Sims,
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
            if let Some(sim) = sims.past_label(&call.sim) {
                detail = format!("{detail} · {sim}");
            }
            if call.kind == LoggedKind::Blocked {
                let blocked = if turkish { "Engellendi" } else { "Blocked" };
                detail = format!("{blocked} · {detail}");
            }
            let title = title(contacts, &call.number, turkish);
            CallEntry {
                initial: initial(&title, &call.number),
                tone: tone(&title),
                title: title.into(),
                number: call.number.as_str().into(),
                detail: detail.into(),
                kind: match call.kind {
                    LoggedKind::Outgoing => CallKind::Outgoing,
                    LoggedKind::Incoming => CallKind::Incoming,
                    LoggedKind::Missed => CallKind::Missed,
                    LoggedKind::Blocked => CallKind::Blocked,
                },
            }
        })
        .collect()
}

/// The latest callers that are neither contacts nor blocked, each one once.
pub fn recent_callers(
    calls: &[history::Call],
    contacts: &[Contact],
    blocked: &Blocked,
) -> Vec<BlockEntry> {
    let mut callers: Vec<BlockEntry> = Vec::new();
    for call in calls.iter().take(MAX_CALLS) {
        let key = phone::key(&call.number);
        let candidate = matches!(call.kind, LoggedKind::Incoming | LoggedKind::Missed)
            && !call.number.is_empty()
            && !phone::is_emergency(&call.number)
            && contacts::name_of(contacts, &call.number).is_none()
            && !blocked.matches(&call.number, false);
        if candidate && callers.iter().all(|caller| caller.address != key.as_str()) {
            callers.push(BlockEntry {
                title: phone::display(&key).into(),
                address: key.into(),
            });
        }
        if callers.len() == RECENT_CALLERS {
            break;
        }
    }
    callers
}

pub fn blocked_entries(blocked: &Blocked, contacts: &[Contact]) -> Vec<BlockEntry> {
    let entries = blocked.entries.iter().map(|entry| BlockEntry {
        address: entry.as_str().into(),
        title: contacts::name_of(contacts, entry)
            .map_or_else(|| blocked::display(entry), ToString::to_string)
            .into(),
    });
    entries.collect()
}

/// Conversations with blocked numbers are left out; they come back after unblocking.
pub fn conversation_entries(
    conversations: &[Conversation],
    contacts: &[Contact],
    blocked: &Blocked,
    turkish: bool,
) -> Vec<ConversationEntry> {
    let now = Local::now();
    conversations
        .iter()
        .filter_map(|conversation| {
            let last = conversation.messages.last()?;
            let known = contacts::name_of(contacts, &last.number).is_some();
            if !last.number.is_empty() && blocked.matches(&last.number, known) {
                return None;
            }
            let title = title(contacts, &last.number, turkish);
            Some(ConversationEntry {
                key: conversation.key.as_str().into(),
                initial: initial(&title, &last.number),
                tone: tone(&title),
                title: title.into(),
                preview: last.text.replace('\n', " ").into(),
                time: when::short(&when::local(last.time), &now, turkish).into(),
                unread: i32::try_from(conversation.unread).unwrap_or(i32::MAX),
            })
        })
        .collect()
}

pub fn message_entries(
    messages: &[history::Message],
    sims: &Sims,
    turkish: bool,
) -> Vec<MessageEntry> {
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
                time: match sims.past_label(&message.sim) {
                    Some(sim) => format!("{} · {sim}", when::clock(&time)).into(),
                    None => when::clock(&time).into(),
                },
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
            initial: initial(&contact.name, "-"),
            tone: tone(&contact.name),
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

fn call_phase(call: &Call) -> CallPhase {
    match call.state {
        CallState::None => CallPhase::None,
        CallState::Dialing => CallPhase::Dialing,
        CallState::Alerting => CallPhase::Alerting,
        CallState::Incoming => CallPhase::Incoming,
        CallState::Active => CallPhase::Active,
        CallState::Held => CallPhase::Held,
    }
}

/// `other` waits behind the current call.
pub fn show_calls(app: &AppWindow, call: &Call, other: &Call) {
    let backend = app.global::<Backend>();
    let mut behind = backend.get_other_call();
    behind.phase = call_phase(other);
    behind.title = other.name.as_str().into();
    backend.set_other_call(behind);
    let phase = call_phase(call);
    let mut shown = backend.get_call();
    shown.phase = phase;
    // The ended call keeps its name on the screen
    if phase != CallPhase::None {
        shown.title = call.name.as_str().into();
        shown.initial = initial(&call.name, &call.number);
        shown.tone = tone(&call.name);
        shown.number = phone::display(&call.number).into();
        shown.sim = call.sim.as_str().into();
        shown.can_message = phone::can_receive_message(&call.number);
        shown.can_hold = !phone::is_emergency(&call.number);
        backend.set_call_seconds(i32::try_from(call.seconds).unwrap_or(i32::MAX));
    }
    backend.set_call(shown);
}

fn sim_entry(sim: &Sim) -> SimEntry {
    SimEntry {
        id: sim.id.as_str().into(),
        name: sim.name.as_str().into(),
        slot: i32::try_from(sim.slot).unwrap_or_default(),
        operator: sim.operator.as_str().into(),
        in_use: sim.in_use,
        lock: i32::try_from(sim.lock).unwrap_or_default(),
        retries: i32::try_from(sim.retries).unwrap_or_default(),
        for_calls: sim.for_calls,
        for_messages: sim.for_messages,
    }
}

/// `None`: the telephony service does not answer.
pub fn show_sims(app: &AppWindow, sims: Option<&[Sim]>) {
    let backend = app.global::<Backend>();
    backend.set_service_ready(sims.is_some());
    let Some(sims) = sims else { return };
    backend.set_has_modem(sims.iter().any(|sim| sim.in_use && sim.state >= 0));
    let entries: Vec<SimEntry> = sims.iter().map(sim_entry).collect();
    let usable: Vec<SimEntry> = entries.iter().filter(|s| s.in_use).cloned().collect();
    // A card that waits for its PIN goes before one that only the operator can unlock
    let locked = |pin: bool| usable.iter().find(|s| s.lock != 0 && (s.lock == 2) == pin);
    let locked = locked(true).or_else(|| locked(false)).cloned();
    backend.set_locked_sim(locked.unwrap_or_default());
    // A new model would throw away a name that is being typed
    if !backend.get_sims().iter().eq(entries.iter().cloned()) {
        backend.set_sims(model(entries));
        backend.set_usable_sims(model(usable));
    }
    select_sim(app, Purpose::Calls, &backend.get_call_sim());
    // A conversation can be open before the cards are known
    let message = match backend.get_message_sim() {
        none if none.is_empty() => last_sim(&backend.get_conversation()),
        sim => sim.into(),
    };
    select_sim(app, Purpose::Messages, &message);
}

/// Selects the card with this id, or the user's usual one when it does not work now.
fn select_sim(app: &AppWindow, purpose: Purpose, id: &str) {
    let backend = app.global::<Backend>();
    let sims: Vec<SimEntry> = backend.get_usable_sims().iter().collect();
    let usual = |sim: &&SimEntry| match purpose {
        Purpose::Calls => sim.for_calls,
        Purpose::Messages => sim.for_messages,
    };
    let sim = sims.iter().find(|sim| sim.id == id);
    let sim = sim.or_else(|| sims.iter().find(usual));
    let id = sim.map(|sim| sim.id.clone()).unwrap_or_default();
    match purpose {
        Purpose::Calls => backend.set_call_sim(id),
        Purpose::Messages => backend.set_message_sim(id),
    }
}

fn show_error(app: &AppWindow, error: &ServiceError, otherwise: Notice) {
    app.global::<Backend>().set_notice(match error {
        ServiceError::Unavailable => Notice::Unavailable,
        ServiceError::NoModem => Notice::NoNetwork,
        ServiceError::NoSim => Notice::NoSim,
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
    let sims = load_sims();
    let blocked = load_blocked();
    let calls = history::calls(&dir).unwrap_or_default();
    let conversations = history::conversations(&dir).unwrap_or_default();
    let backend = app.global::<Backend>();
    backend.set_calls(model(call_entries(&calls, &contacts, &sims, turkish)));
    backend.set_conversations(model(conversation_entries(
        &conversations,
        &contacts,
        &blocked,
        turkish,
    )));
    backend.set_block_hidden(blocked.hidden);
    backend.set_blocked(model(blocked_entries(&blocked, &contacts)));
    backend.set_recent_callers(model(recent_callers(&calls, &contacts, &blocked)));

    let open = backend.get_conversation();
    if app.get_view() != View::Conversation || open.is_empty() {
        return;
    }
    let current = conversations.iter().find(|c| c.key == open.as_str());
    let messages = current.map_or(&[][..], |c| c.messages.as_slice());
    backend.set_messages(model(message_entries(messages, &sims, turkish)));
    if current.is_some_and(|c| c.unread > 0) {
        let key = open.to_string();
        std::thread::spawn(move || {
            if let Err(error) = bus::call("MarkRead", &(key,)) {
                eprintln!("mobil-phone: not marked as read: {error:?}");
            }
        });
    }
}

/// The card a conversation used last, so that the answer comes from the same number.
fn last_sim(key: &str) -> String {
    let conversations = data_dir().and_then(|dir| history::conversations(&dir).ok());
    conversations
        .unwrap_or_default()
        .into_iter()
        .find(|conversation| conversation.key == key)
        .and_then(|mut conversation| conversation.messages.pop())
        .map(|message| message.sim)
        .unwrap_or_default()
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
    let used = last_sim(key);
    select_sim(app, Purpose::Messages, &used);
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

/// Sends a network code, or an answer to the operator's menu, and shows what comes back.
fn ask_operator(app: &Weak<AppWindow>, method: &'static str, text: String, sim: String) {
    let Some(window) = app.upgrade() else { return };
    let backend = window.global::<Backend>();
    backend.set_code_running(true);
    backend.set_code_sim(sim.as_str().into());
    run_action(
        app,
        Notice::CodeFailed,
        move || Ok(bus::ask_operator(method, &text, &sim)),
        |app, outcome| {
            let backend = app.global::<Backend>();
            if !backend.get_code_running() {
                // Closed in the meantime
                return;
            }
            backend.set_code_running(false);
            let (reply, waits) = outcome.unwrap_or_else(|error| {
                show_error(app, &error, Notice::CodeFailed);
                Default::default()
            });
            backend.set_code_waits(waits);
            backend.set_code_reply(reply.into());
        },
    );
}

/// Shows the text or the menu that the operator sent on its own.
pub fn show_operator_text(app: &AppWindow) {
    run_action(
        &app.as_weak(),
        Notice::CodeFailed,
        bus::operator_text,
        |app, (text, waits, sim)| {
            let backend = app.global::<Backend>();
            backend.set_code_sim(sim.into());
            backend.set_code_waits(waits);
            backend.set_code_reply(text.into());
        },
    );
}

fn close_code(app: &AppWindow) {
    let backend = app.global::<Backend>();
    let open = backend.get_code_running() || backend.get_code_waits();
    backend.set_code_running(false);
    backend.set_code_waits(false);
    backend.set_code_reply(SharedString::default());
    if open {
        let sim = backend.get_code_sim();
        std::thread::spawn(move || {
            if let Err(error) = bus::call("CancelCode", &(sim.as_str(),)) {
                eprintln!("mobil-phone: code not cancelled: {error:?}");
            }
        });
    }
}

fn dial(app: &Weak<AppWindow>, number: String) {
    let Some(window) = app.upgrade() else { return };
    let sim = window.global::<Backend>().get_call_sim().to_string();
    if let Some(Dial::Ussd(code)) = phone::dial_target(&number) {
        ask_operator(app, "RunCode", code, sim);
        return;
    }
    // The service opens the call window
    run_action(
        app,
        Notice::CallFailed,
        move || bus::call("DialFrom", &(number, sim)).map(drop),
        |app, ()| {
            app.set_number(SharedString::default());
            // Another card was for this call only
            select_sim(app, Purpose::Calls, "");
        },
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
        let Some(app) = weak.upgrade() else { return };
        let key = phone::key(&number);
        let sim = app.global::<Backend>().get_message_sim();
        run_action(
            &weak,
            Notice::MessageFailed,
            move || {
                let message = (number.as_str(), text.as_str(), sim.as_str());
                bus::call("SendMessage", &message).map(drop)
            },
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

fn show_call_waiting(app: &AppWindow, sim: &str, state: WaitingState) {
    let entries = app.global::<Backend>().get_call_waiting();
    if let Some(index) = entries.iter().position(|entry| entry.id == sim) {
        let entry = entries.row_data(index).unwrap_or_default();
        entries.set_row_data(index, WaitingEntry { state, ..entry });
    }
}

/// The operator keeps the setting, and can take seconds to answer.
fn connect_call_waiting(app: &AppWindow) {
    let backend = app.global::<Backend>();
    let weak = app.as_weak();
    backend.on_ask_call_waiting(move || {
        let Some(app) = weak.upgrade() else { return };
        let backend = app.global::<Backend>();
        let usable = backend.get_usable_sims();
        let several = usable.row_count() > 1;
        let entries: Vec<_> = usable
            .iter()
            .filter(|sim| sim.lock == 0)
            .map(|sim| WaitingEntry {
                id: sim.id,
                sim: if several {
                    sim.name
                } else {
                    SharedString::default()
                },
                state: WaitingState::Asking,
            })
            .collect();
        let sims: Vec<String> = entries.iter().map(|entry| entry.id.to_string()).collect();
        backend.set_call_waiting(model(entries));
        let weak = weak.clone();
        std::thread::spawn(move || {
            for sim in sims {
                let state = match bus::call_waiting(&sim) {
                    Ok(true) => WaitingState::On,
                    Ok(false) => WaitingState::Off,
                    Err(error) => {
                        eprintln!("mobil-phone: call waiting not known: {error:?}");
                        WaitingState::Unknown
                    }
                };
                let _ = weak.upgrade_in_event_loop(move |app| show_call_waiting(&app, &sim, state));
            }
        });
    });
    let weak = app.as_weak();
    backend.on_set_call_waiting(move |sim, on| {
        let id = sim.to_string();
        let change = move || bus::call("SetCallWaiting", &(on, id.as_str())).map(drop);
        let state = if on {
            WaitingState::On
        } else {
            WaitingState::Off
        };
        let sim = sim.to_string();
        run_action(&weak, Notice::SaveFailed, change, move |app, ()| {
            show_call_waiting(app, &sim, state);
        });
    });
}

fn connect_calls(app: &AppWindow, turkish: bool) {
    let backend = app.global::<Backend>();
    let weak = app.as_weak();
    backend.on_decline_with(move |text| {
        let decline = move || bus::call("DeclineWith", &(text.as_str(),)).map(drop);
        run_action(&weak, Notice::MessageFailed, decline, |_, ()| {});
    });
    let weak = app.as_weak();
    backend.on_set_reply(move |index, text| {
        let index = u32::try_from(index).unwrap_or(u32::MAX);
        let save = move || bus::call("SetReadyMessage", &(index, text.as_str())).map(drop);
        run_action(&weak, Notice::SaveFailed, save, move |app, ()| {
            show_replies(app, turkish);
        });
    });
    let weak = app.as_weak();
    backend.on_dial(move |number| dial(&weak, number.into()));
    let weak = app.as_weak();
    backend.on_answer_code(move |text| {
        let Some(app) = weak.upgrade() else { return };
        let sim = app.global::<Backend>().get_code_sim();
        ask_operator(&weak, "AnswerCode", text.into(), sim.into());
    });
    let weak = app.as_weak();
    backend.on_close_code(move || {
        if let Some(app) = weak.upgrade() {
            close_code(&app);
        }
    });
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
    let weak = app.as_weak();
    backend.on_switch_calls(move || {
        run_action(
            &weak,
            Notice::CallFailed,
            || bus::call("SwitchCalls", &()).map(drop),
            |_, ()| {},
        );
    });
    backend.on_add_call(|| {
        let keypad = std::env::current_exe().and_then(|app| Command::new(app).spawn());
        match keypad {
            Ok(mut keypad) => {
                // Collects the exit status, so no zombie stays behind
                std::thread::spawn(move || keypad.wait());
            }
            Err(error) => eprintln!("mobil-phone: keypad not opened: {error}"),
        }
    });
    backend.on_send_tone(|tone| {
        std::thread::spawn(move || {
            if let Err(error) = bus::call("SendTone", &(tone.as_str(),)) {
                eprintln!("mobil-phone: tone not sent: {error:?}");
            }
        });
    });
    backend.on_without_last(|text| {
        let mut text = text.to_string();
        text.pop();
        text.into()
    });
}

fn connect_blocked(app: &AppWindow, turkish: bool) {
    let backend = app.global::<Backend>();
    let weak = app.as_weak();
    backend.on_block(move |address| {
        run_action(
            &weak,
            Notice::SaveFailed,
            move || bus::call("Block", &(address.as_str(),)).map(drop),
            move |app, ()| {
                let backend = app.global::<Backend>();
                backend.set_block_draft(SharedString::default());
                if app.get_view() == View::Conversation {
                    backend.set_conversation(SharedString::default());
                    app.set_view(View::Messages);
                }
                show_history(app, turkish);
            },
        );
    });
    let weak = app.as_weak();
    backend.on_unblock(move |address| {
        let unblock = move || bus::call("Unblock", &(address.as_str(),)).map(drop);
        run_action(&weak, Notice::SaveFailed, unblock, |_, ()| {});
    });
    let weak = app.as_weak();
    backend.on_set_block_hidden(move |on| {
        let change = move || bus::call("BlockHidden", &(on,)).map(drop);
        run_action(&weak, Notice::SaveFailed, change, |_, ()| {});
    });
}

fn connect_sims(app: &AppWindow) {
    let backend = app.global::<Backend>();
    let weak = app.as_weak();
    backend.on_unlock_sim(move |id, pin| {
        let unlock = move || bus::call("UnlockSim", &(pin.as_str(), id.as_str())).map(drop);
        run_action(&weak, Notice::SimPinWrong, unlock, |_, ()| {});
        refresh_sims(&weak);
    });
    let weak = app.as_weak();
    backend.on_name_sim(move |id, name| {
        let rename = move || bus::call("SetSimName", &(id.as_str(), name.as_str())).map(drop);
        run_action(&weak, Notice::SaveFailed, rename, |_, ()| {});
    });
    let weak = app.as_weak();
    backend.on_default_sim(move |purpose, id| {
        let calls = Purpose::parse(&purpose) == Some(Purpose::Calls);
        let choice = id.clone();
        run_action(
            &weak,
            Notice::SaveFailed,
            move || bus::call("SetDefaultSim", &(purpose.as_str(), id.as_str())).map(drop),
            move |app, ()| {
                if calls {
                    select_sim(app, Purpose::Calls, &choice);
                }
            },
        );
    });
    let weak = app.as_weak();
    backend.on_use_sim(move |id| {
        let switch = move || bus::call("UseSim", &(id.as_str(),)).map(drop);
        run_action(&weak, Notice::SimNotSwitched, switch, |_, ()| {});
    });
}

fn refresh_sims(app: &Weak<AppWindow>) {
    let app = app.clone();
    std::thread::spawn(move || {
        let sims = bus::sims().ok();
        let _ = app.upgrade_in_event_loop(move |app| show_sims(&app, sims.as_deref()));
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
    connect_calls(app, turkish);
    connect_call_waiting(app);
    show_replies(app, turkish);
    connect_sims(app);
    connect_blocked(app, turkish);
    connect_messages(app, turkish);
    connect_contacts(app, turkish);
    backup::connect(app, turkish);
    app.global::<Backend>()
        .set_contacts(model(contact_entries(&load_contacts(), "")));
    show_history(app, turkish);

    let weak = app.as_weak();
    let show = move |event: Event| {
        if event == Event::Sims {
            refresh_sims(&weak);
            return;
        }
        if event == Event::Calls {
            let call = bus::current_call().unwrap_or_default();
            let other = bus::other_call().unwrap_or_default();
            let _ = weak.upgrade_in_event_loop(move |app| {
                show_calls(&app, &call, &other);
                close_when_ended(&app);
            });
            return;
        }
        let _ = weak.upgrade_in_event_loop(move |app| show_history(&app, turkish));
    };
    let first = show.clone();
    std::thread::spawn(move || {
        if let Err(error) = bus::listen(show) {
            eprintln!("mobil-phone: no telephony events: {error:?}");
        }
    });
    std::thread::spawn(move || {
        first(Event::Sims);
        // A call may have ended before this window was ready
        first(Event::Calls);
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
    fn only_names_have_an_initial() {
        assert_eq!(initial("ipek", "0555"), "İ");
        assert_eq!(initial("ışık", "0555"), "I");
        assert_eq!(initial("BANKA", "BANKA"), "B");
        assert_eq!(initial("+44 20", "+4420"), "");
        assert_eq!(initial("Gizli numara", ""), "");
        assert_eq!(initial("", ""), "");
        assert_eq!(tone("İpek"), tone("İpek"));
        assert!((0..6).contains(&tone(&"ş".repeat(1000))));
    }

    #[test]
    fn only_strangers_are_offered_for_blocking() {
        let call = |kind, number: &str| history::Call {
            time: 0,
            kind,
            number: number.into(),
            seconds: 0,
            sim: String::new(),
        };
        let calls = [
            call(LoggedKind::Missed, "+905550000001"),
            call(LoggedKind::Incoming, "05550000001"),
            call(LoggedKind::Incoming, "05550000002"),
            call(LoggedKind::Outgoing, "05550000003"),
            call(LoggedKind::Missed, "08500000000"),
            call(LoggedKind::Incoming, "112"),
            call(LoggedKind::Missed, ""),
        ];
        let contacts = [Contact::new("İpek", &["0555 000 00 02"])];
        let mut blocked = Blocked::default();
        blocked.add("0850*");
        let callers = recent_callers(&calls, &contacts, &blocked);
        assert_eq!(callers.len(), 1);
        assert_eq!(callers[0].address, "+905550000001");
        assert_eq!(callers[0].title, "0555 000 00 01");

        blocked.add("05550000002");
        let titles: Vec<_> = blocked_entries(&blocked, &contacts)
            .into_iter()
            .map(|entry| entry.title)
            .collect();
        assert_eq!(titles, ["0850*", "İpek"]);
    }

    #[test]
    fn a_day_is_named_once() {
        let message = |time| history::Message {
            time,
            outgoing: false,
            read: true,
            number: "1".into(),
            text: "x".into(),
            sim: String::new(),
        };
        let messages = [message(0), message(60), message(10 * 86_400)];
        let entries = message_entries(&messages, &Sims::default(), true);
        let days: Vec<bool> = entries.iter().map(|entry| entry.day.is_empty()).collect();
        assert_eq!(days, [false, true, false]);
    }
}

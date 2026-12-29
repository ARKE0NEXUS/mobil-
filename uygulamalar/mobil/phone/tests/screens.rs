//! Renders every page without a display and checks that it shows real content.

#[path = "../../kit/tests/offscreen.rs"]
mod offscreen;

use mobil_core::blocked::Blocked;
use mobil_core::contacts::Contact;
use mobil_core::history::{Call, CallKind, Conversation, Message};
use mobil_core::sims::Sims;
use mobil_core::telephony::CallState;
use mobil_phone::ui::{
    AppWindow, Backend, BackupFile, BackupState, Notice, SmsSize, Theme, View, WaitingEntry,
    WaitingState,
};
use mobil_phone::{
    blocked_entries, call_entries, contact_entries, conversation_entries, message_entries,
    recent_callers, select_language, show_calls, show_sims, Sim,
};
use offscreen::capture;
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, Model, ModelRc, PhysicalSize, VecModel};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

fn model<T: Clone + 'static>(entries: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(entries))
}

fn sim(slot: u32, name: &str, operator: &str) -> Sim {
    Sim {
        id: format!("8990{slot}"),
        name: name.into(),
        slot,
        operator: operator.into(),
        in_use: true,
        state: 8,
        for_calls: slot == 1,
        for_messages: slot == 2,
        ..Default::default()
    }
}

fn two_sims() -> [Sim; 2] {
    [sim(1, "SIM 1", "Operatör A"), sim(2, "İş", "Operatör B")]
}

fn sample(app: &AppWindow, sims: &[Sim], turkish: bool) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let contacts = [
        Contact::new("Çağrı Merkezi", &["0850 000 00 00"]),
        Contact::new("İpek Örnek", &["0555 000 00 00", "0212 000 00 00"]),
        Contact::new("Uzun Adlı Bir Kişi Kurumu Danışma Hattı", &["4440000"]),
    ];
    let call = |ago, kind, number: &str, seconds| Call {
        time: now - ago,
        kind,
        number: number.into(),
        seconds,
        sim: "89901".into(),
    };
    let calls = [
        call(300, CallKind::Missed, "+905550000000", 0),
        call(4000, CallKind::Outgoing, "+442079460000", 75),
        call(90_000, CallKind::Incoming, "4440000", 3700),
        call(100_000, CallKind::Blocked, "08500000000", 0),
        call(200_000, CallKind::Missed, "02120000001", 0),
        call(900_000, CallKind::Incoming, "", 12),
    ];
    let message = |ago, outgoing, read, number: &str, text: &str| Message {
        time: now - ago,
        outgoing,
        read,
        number: number.into(),
        text: text.into(),
        sim: "89902".into(),
    };
    let chat = vec![
        message(
            90_000,
            false,
            true,
            "+905550000000",
            "Yarın kaçta geliyorsun?",
        ),
        message(
            89_000,
            true,
            true,
            "+905550000000",
            "Saat onda oradayım. Yanımda belgeleri de getiriyorum, başka bir şey gerekirse yaz.",
        ),
        message(500, false, false, "+905550000000", "Tamam, görüşürüz 👍"),
    ];
    let conversations = [
        Conversation {
            key: "+905550000000".into(),
            messages: chat.clone(),
            unread: 1,
        },
        Conversation {
            key: "BANKA".into(),
            messages: vec![message(
                200_000,
                false,
                true,
                "BANKA",
                "Tek kullanımlık kodunuz: 000000. Kimseyle paylaşmayın.",
            )],
            unread: 0,
        },
    ];
    let mut known = Sims::default();
    for sim in sims {
        known.saw(&sim.id, sim.slot);
        known.rename(&sim.id, &sim.name);
    }
    let mut blocked = Blocked::default();
    for entry in ["0850*", "0555 000 00 09", "REKLAM"] {
        assert!(blocked.add(entry));
    }
    let backend = app.global::<Backend>();
    backend.set_block_hidden(true);
    backend.set_blocked(model(blocked_entries(&blocked, &contacts)));
    let replies = mobil_core::replies::Replies::default().texts(turkish);
    backend.set_replies(model(
        replies.iter().map(slint::SharedString::from).collect(),
    ));
    backend.set_reply_limit(100);
    let several = sims.len() > 1;
    let states = [WaitingState::On, WaitingState::Unknown];
    let waiting = sims.iter().zip(states).map(|(sim, state)| WaitingEntry {
        id: sim.id.as_str().into(),
        sim: if several { sim.name.as_str() } else { "" }.into(),
        state,
    });
    backend.set_call_waiting(model(waiting.collect()));
    backend.set_recent_callers(model(recent_callers(&calls, &contacts, &blocked)));
    backend.set_calls(model(call_entries(&calls, &contacts, &known, turkish)));
    backend.set_contacts(model(contact_entries(&contacts, "")));
    backend.set_conversations(model(conversation_entries(
        &conversations,
        &contacts,
        &blocked,
        turkish,
    )));
    backend.set_messages(model(message_entries(&chat, &known, turkish)));
    backend.set_contact(contact_entries(&contacts, "")[1].clone());
    backend.set_conversation("+905550000000".into());
    backend.set_conversation_title("İpek Örnek".into());
    backend.on_name_of(|number| if number == "0555" { "İpek Örnek" } else { "" }.into());
    backend.on_sms_size(|text| {
        let size = mobil_core::sms::size(&text);
        SmsSize {
            parts: size.parts as i32,
            left: size.left as i32,
        }
    });
    show_sims(app, Some(sims));
}

fn show(app: &AppWindow, state: CallState, seconds: u32, sim: &str) {
    let call = mobil_phone::Call {
        state,
        number: "+905550000000".into(),
        name: "İpek Örnek".into(),
        seconds,
        sim: sim.into(),
    };
    show_calls(app, &call, &mobil_phone::Call::default());
}

/// Two calls at once; `other` waits behind the current one.
fn show_two(app: &AppWindow, state: CallState, other: CallState) {
    let call = |state, name: &str| mobil_phone::Call {
        state,
        number: "+905550000000".into(),
        name: name.into(),
        seconds: 65,
        sim: String::new(),
    };
    let (current, other) = (call(state, "İpek Örnek"), call(other, "Işık Şahinoğlu"));
    show_calls(app, &current, &other);
}

fn tap(app: &AppWindow, x: f32, y: f32) {
    let position = slint::LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    app.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    app.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
}

/// Presses "Decline with a message" and then the last message.
fn decline_with_a_message(app: &AppWindow) {
    let backend = app.global::<Backend>();
    let sent = Rc::new(RefCell::new(Vec::new()));
    let log = sent.clone();
    backend.on_decline_with(move |text| log.borrow_mut().push(text.to_string()));
    let long = "Şu an ders veriyorum, bitince ararım. Acilse lütfen mesaj yazın, molada bakacağım.";
    backend.get_replies().set_row_data(1, long.into());

    app.set_view(View::Call);
    show(app, CallState::Incoming, 0, "");
    let before = capture(app, "tr-phone-call-incoming");
    tap(app, 180.0, 562.0);
    let list = capture(app, "tr-phone-call-messages");
    assert_ne!(before, list, "the messages did not open");
    // Someone else calls: they must not get the message
    let other = mobil_phone::Call {
        state: CallState::Incoming,
        number: "+905550000001".into(),
        name: "Işık Şahinoğlu".into(),
        ..Default::default()
    };
    show_calls(app, &other, &mobil_phone::Call::default());
    assert_ne!(capture(app, "tr-phone-call-other-caller"), list);
    tap(app, 180.0, 562.0);
    capture(app, "tr-phone-call-other-messages");
    tap(app, 180.0, 610.0);
    assert_eq!(*sent.borrow(), ["Lütfen mesaj yaz."]);
    // Hidden callers cannot be written to
    show_calls(
        app,
        &mobil_phone::Call {
            number: String::new(),
            ..other
        },
        &mobil_phone::Call::default(),
    );
    capture(app, "tr-phone-call-hidden");
    tap(app, 180.0, 562.0);
    tap(app, 180.0, 610.0);
    assert_eq!(sent.borrow().len(), 1);
}

/// Opens the menu of a conversation and deletes it, which has to be confirmed.
fn delete_from_the_menu(app: &AppWindow) {
    let backend = app.global::<Backend>();
    let deleted = Rc::new(RefCell::new(Vec::new()));
    let log = deleted.clone();
    backend.on_delete_conversation(move |key| log.borrow_mut().push(key.to_string()));
    app.set_view(View::Conversation);
    let before = capture(app, "tr-phone-conversation");
    tap(app, 328.0, 32.0);
    assert_ne!(capture(app, "tr-phone-conversation-menu"), before);
    // Next to the menu closes it
    tap(app, 60.0, 400.0);
    assert_eq!(capture(app, "tr-phone-conversation"), before);
    tap(app, 328.0, 32.0);
    tap(app, 280.0, 138.0);
    capture(app, "tr-phone-conversation-delete");
    assert!(deleted.borrow().is_empty());
    tap(app, 260.0, 155.0);
    assert_eq!(*deleted.borrow(), ["+905550000000"]);
    assert_eq!(capture(app, "tr-phone-conversation"), before);
}

#[test]
fn every_page_renders() {
    let window = offscreen::install();
    let app = AppWindow::new().unwrap();
    app.show().unwrap();

    let pages = [
        (View::Keypad, "keypad"),
        (View::Recents, "recents"),
        (View::Contacts, "contacts"),
        (View::Contact, "contact"),
        (View::EditContact, "edit-contact"),
        (View::Messages, "messages"),
        (View::Conversation, "conversation"),
        (View::CallSettings, "call-settings"),
        (View::Blocked, "blocked"),
        (View::Replies, "replies"),
        (View::Backup, "backup"),
    ];
    let mut seen = HashSet::new();
    let mut english = Vec::new();
    for language in ["", "tr"] {
        select_language(language);
        sample(&app, &two_sims()[..1], language == "tr");
        let prefix = if language.is_empty() { "en" } else { language };
        for (index, (view, name)) in pages.iter().enumerate() {
            app.set_view(*view);
            let picture = capture(&app, &format!("{prefix}-phone-{name}"));
            if language.is_empty() {
                english.push(picture.clone());
            } else {
                assert_ne!(
                    english[index], picture,
                    "{name}: Turkish looks like English"
                );
            }
            assert!(
                seen.insert(picture),
                "{prefix}-{name}: same as another page"
            );
        }
    }

    let backend = app.global::<Backend>();
    app.set_view(View::Keypad);
    app.set_number("0555".into());
    backend.set_notice(Notice::CallFailed);
    capture(&app, "tr-phone-keypad-error");
    backend.set_notice(Notice::None);
    backend.set_code_reply("Kalan kullanımınız: 5 GB, 200 dakika.".into());
    capture(&app, "tr-phone-code");
    let view = app.get_view();
    app.set_view(View::Backup);
    capture(&app, "tr-phone-backup-none");
    let file = |name: &str, time: &str| BackupFile {
        path: name.into(),
        name: name.into(),
        time: time.into(),
    };
    backend.set_backups(ModelRc::new(VecModel::from(vec![
        file("sms-20261230-010500.xml", "Bugün"),
        file("sms-eski-telefonun-cok-uzun-adli-yedegi.xml", "12 Kas"),
    ])));
    backend.set_backup_count(1284);
    backend.set_backup_file("sms-20261230-010500.xml".into());
    backend.set_backup_state(BackupState::Saved);
    capture(&app, "tr-phone-backup-saved");
    backend.set_backup_state(BackupState::Imported);
    capture(&app, "tr-phone-backup-imported");
    app.set_view(view);
    backend.set_code_reply("1 Kalan kullanım\n2 Paketler\n3 Fatura\n0 Geri".into());
    backend.set_code_waits(true);
    capture(&app, "tr-phone-code-menu");
    backend.set_code_running(true);
    capture(&app, "tr-phone-code-running");
    backend.set_code_running(false);
    backend.set_code_waits(false);
    backend.set_code_reply("".into());

    let mut locked = two_sims();
    (locked[0].lock, locked[0].retries) = (2, 3);
    show_sims(&app, Some(&locked[..1]));
    capture(&app, "tr-phone-sim-pin");
    show_sims(&app, Some(&[]));
    app.set_view(View::Messages);
    backend.set_conversations(ModelRc::default());
    capture(&app, "tr-phone-messages-empty");
    sample(&app, &two_sims()[..1], true);

    app.set_view(View::Conversation);
    backend.set_draft("Uzun bir mesaj ".repeat(9).into());
    capture(&app, "tr-phone-conversation-draft");
    backend.set_draft("".into());

    delete_from_the_menu(&app);
    decline_with_a_message(&app);
    show_two(&app, CallState::Incoming, CallState::Active);
    capture(&app, "tr-phone-call-waiting");
    show_two(&app, CallState::Active, CallState::Held);
    capture(&app, "tr-phone-call-two");
    show(&app, CallState::Held, 65, "");
    capture(&app, "tr-phone-call-held");
    app.global::<Theme>().set_dark(true);
    show(&app, CallState::Active, 65, "");
    capture(&app, "tr-phone-call-active-dark");
    app.set_view(View::Conversation);
    capture(&app, "tr-phone-conversation-dark");
    app.set_view(View::Recents);
    capture(&app, "tr-phone-recents-dark");
    app.set_view(View::Contact);
    capture(&app, "tr-phone-contact-dark");
    app.global::<Theme>().set_dark(false);

    two_sim_pages(&app);
    sample(&app, &two_sims(), true);
    app.set_view(View::Conversation);
    window.set_size(PhysicalSize::new(1280, 800));
    capture(&app, "tr-phone-conversation-wide");
}

/// One test for all of it: the platform can only be set once per thread
fn two_sim_pages(app: &AppWindow) {
    let backend = app.global::<Backend>();
    let mut sims = two_sims();
    sample(app, &sims, true);
    assert_eq!(backend.get_call_sim(), "89901");
    assert_eq!(backend.get_message_sim(), "89902");
    for (view, name) in [
        (View::Keypad, "keypad"),
        (View::Recents, "recents"),
        (View::Conversation, "conversation"),
        (View::Sims, "sims"),
        (View::CallSettings, "call-settings"),
    ] {
        app.set_view(view);
        capture(app, &format!("tr-phone-two-sims-{name}"));
    }
    app.set_view(View::Call);
    show(app, CallState::Incoming, 0, "İş");
    capture(app, "tr-phone-two-sims-call");

    // A choice survives news about the cards, but not the loss of its card
    backend.set_call_sim("89902".into());
    (sims[0].lock, sims[0].retries) = (2, 3);
    show_sims(app, Some(&sims));
    assert_eq!(backend.get_call_sim(), "89902");
    app.set_view(View::Keypad);
    app.set_number("0555".into());
    // The fullest keypad page: everything has to fit above the tab bar
    backend.set_notice(Notice::SimPinWrong);
    capture(app, "tr-phone-two-sims-pin");
    backend.set_notice(Notice::None);
    show_sims(app, Some(&sims[..1]));
    assert_eq!(backend.get_call_sim(), "89901");

    // One modem with two slots: the other card can only be switched to
    let mut slots = two_sims();
    slots[0].for_messages = true;
    slots[1].in_use = false;
    slots[1].for_messages = false;
    show_sims(app, Some(&slots));
    assert_eq!(backend.get_usable_sims().row_count(), 1);
    app.set_view(View::Sims);
    capture(app, "tr-phone-two-slots-sims");
}

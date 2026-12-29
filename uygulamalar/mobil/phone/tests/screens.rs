//! Renders every page without a display and checks that it shows real content.

#[path = "../../kit/tests/offscreen.rs"]
mod offscreen;

use mobil_core::contacts::Contact;
use mobil_core::history::{Call, CallKind, Conversation, Message};
use mobil_core::telephony::CallState;
use mobil_phone::ui::{AppWindow, Backend, Notice, SmsSize, Theme, View};
use mobil_phone::{
    call_entries, contact_entries, conversation_entries, message_entries, select_language,
    show_call, show_network, Network,
};
use offscreen::capture;
use slint::{ComponentHandle, ModelRc, PhysicalSize, VecModel};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

fn model<T: Clone + 'static>(entries: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(entries))
}

fn sample(app: &AppWindow, turkish: bool) {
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
    };
    let calls = [
        call(300, CallKind::Missed, "+905550000000", 0),
        call(4000, CallKind::Outgoing, "+442079460000", 75),
        call(90_000, CallKind::Incoming, "4440000", 3700),
        call(900_000, CallKind::Incoming, "", 12),
    ];
    let message = |ago, outgoing, read, number: &str, text: &str| Message {
        time: now - ago,
        outgoing,
        read,
        number: number.into(),
        text: text.into(),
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
    let backend = app.global::<Backend>();
    backend.set_calls(model(call_entries(&calls, &contacts, turkish)));
    backend.set_contacts(model(contact_entries(&contacts, "")));
    backend.set_conversations(model(conversation_entries(
        &conversations,
        &contacts,
        turkish,
    )));
    backend.set_messages(model(message_entries(&chat, turkish)));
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
    let network = Network {
        has_modem: true,
        ..Default::default()
    };
    show_network(app, Some(&network));
}

fn show(app: &AppWindow, state: CallState, seconds: u32) {
    let call = mobil_phone::Call {
        state,
        number: "+905550000000".into(),
        name: "İpek Örnek".into(),
        seconds,
    };
    show_call(app, &call);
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
    ];
    let mut seen = HashSet::new();
    let mut english = Vec::new();
    for language in ["", "tr"] {
        select_language(language);
        sample(&app, language == "tr");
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
    backend.set_code_reply("".into());

    let locked = Network {
        has_modem: true,
        sim_lock: 2,
        sim_retries: 3,
    };
    show_network(&app, Some(&locked));
    capture(&app, "tr-phone-sim-pin");
    show_network(&app, Some(&Network::default()));
    app.set_view(View::Messages);
    backend.set_conversations(ModelRc::default());
    capture(&app, "tr-phone-messages-empty");
    sample(&app, true);

    app.set_view(View::Conversation);
    backend.set_draft("Uzun bir mesaj ".repeat(9).into());
    capture(&app, "tr-phone-conversation-draft");
    backend.set_draft("".into());

    app.set_view(View::Call);
    show(&app, CallState::Incoming, 0);
    capture(&app, "tr-phone-call-incoming");
    app.global::<Theme>().set_dark(true);
    show(&app, CallState::Active, 65);
    capture(&app, "tr-phone-call-active-dark");
    app.set_view(View::Conversation);
    capture(&app, "tr-phone-conversation-dark");
    app.global::<Theme>().set_dark(false);

    window.set_size(PhysicalSize::new(1280, 800));
    capture(&app, "tr-phone-conversation-wide");
}

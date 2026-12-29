//! Renders every page without a display and checks that it shows real content.

#[path = "../../kit/tests/offscreen.rs"]
mod offscreen;

use mobil_center::select_language;
use mobil_center::ui::{AppWindow, Backend, CardData, DeviceFacts, Notice, Theme, View};
use offscreen::capture;
use slint::{ComponentHandle, PhysicalSize};
use std::collections::HashSet;

fn sample(app: &AppWindow) {
    let backend = app.global::<Backend>();
    backend.set_device(DeviceFacts {
        system: "Mobil İşletim Sistemi 0.1".into(),
        model: "QEMU Standard PC".into(),
        kernel: "6.18.0-mobil".into(),
        memory: "5,6 GB".into(),
        storage: "48,2 GB / 64,0 GB".into(),
    });
    backend.set_card(CardData {
        name: "Örnek Kişi".into(),
        blood_type: "0 Rh+".into(),
        ..Default::default()
    });
    backend.set_report("system    Mobil 0.1\nkernel    6.18.0-mobil\nfailed    none\n".into());
    backend.set_service_ready(true);
    backend.set_firewall(true);
    backend.set_sealed_system(true);
}

#[test]
fn every_page_renders() {
    let window = offscreen::install();
    let app = AppWindow::new().unwrap();
    app.show().unwrap();
    sample(&app);

    let pages = [
        (View::Home, "home"),
        (View::Device, "device"),
        (View::Security, "security"),
        (View::Emergency, "emergency"),
        (View::Updates, "updates"),
        (View::Diagnostics, "diagnostics"),
        (View::Reset, "reset"),
    ];
    let mut seen = HashSet::new();
    let mut english = Vec::new();
    for language in ["", "tr"] {
        select_language(language);
        let prefix = if language.is_empty() { "en" } else { language };
        for (index, (view, name)) in pages.iter().enumerate() {
            app.set_view(*view);
            let picture = capture(&app, &format!("{prefix}-{name}"));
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
    app.set_view(View::Security);
    backend.set_wait_seconds(30);
    backend.set_notice(Notice::Blocked);
    capture(&app, "tr-security-blocked");
    backend.set_notice(Notice::None);

    app.global::<Theme>().set_dark(true);
    app.set_view(View::Home);
    backend.set_factory_pin(true);
    capture(&app, "tr-home-dark-warning");
    app.global::<Theme>().set_dark(false);

    app.set_welcome(true);
    for step in 0..5 {
        app.set_welcome_step(step);
        capture(&app, &format!("tr-welcome-{step}"));
    }

    app.set_welcome(false);
    window.set_size(PhysicalSize::new(1280, 800));
    capture(&app, "tr-home-wide");
}

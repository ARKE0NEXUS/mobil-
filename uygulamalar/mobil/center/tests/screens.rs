//! Renders every page without a display and checks that it shows real content.
//! `MOBIL_SCREENS=<dir>` keeps the pictures as PPM files for review.

use mobil_center::select_language;
use mobil_center::ui::{AppWindow, Backend, CardData, DeviceFacts, Notice, Theme, View};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, PhysicalSize, PlatformError};
use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;

struct Offscreen(Rc<MinimalSoftwareWindow>);

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

fn capture(app: &AppWindow, name: &str) -> Vec<u8> {
    slint::platform::update_timers_and_animations();
    let picture = app.window().take_snapshot().expect("snapshot");
    let pixels: Vec<u8> = picture
        .as_slice()
        .iter()
        .flat_map(|p| [p.r, p.g, p.b])
        .collect();
    let colours: HashSet<&[u8]> = pixels.chunks_exact(3).collect();
    assert!(
        colours.len() > 40,
        "{name}: only {} colours, page looks empty",
        colours.len()
    );
    if let Some(dir) = std::env::var_os("MOBIL_SCREENS").map(PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        let mut file = std::fs::File::create(dir.join(format!("{name}.ppm"))).unwrap();
        write!(file, "P6 {} {} 255\n", picture.width(), picture.height()).unwrap();
        file.write_all(&pixels).unwrap();
    }
    pixels
}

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
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();
    window.set_size(PhysicalSize::new(360, 720));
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

//! `mobil-phone` opens the keypad. Other starts: `--messages`, `--history`,
//! `--conversation <number>`, `--call` and `--operator-text` (used by the telephony
//! service) and `tel:` or `sms:` links.

use mobil_core::desktop::ui_language;
use mobil_phone::ui::{AppWindow, View};
use mobil_phone::{connect, open_conversation, select_language, show_operator_text, start, APP_ID};
use slint::ComponentHandle;

fn main() -> Result<(), slint::PlatformError> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.first().is_some_and(|first| first == "--version") {
        println!("mobil-phone {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let Some(start) = start::parse(&arguments) else {
        eprintln!("mobil-phone: unknown option {}", arguments.join(" "));
        std::process::exit(2);
    };

    let language = ui_language(|name| std::env::var(name).ok());
    let turkish = language == "tr";
    let app = AppWindow::new()?;
    slint::set_xdg_app_id(APP_ID)?;
    select_language(language);
    app.set_view(start.view);
    connect(&app, turkish);
    match start.view {
        View::Conversation => open_conversation(&app, &start.target, turkish),
        View::Keypad => app.set_number(start.target.into()),
        _ => {}
    }
    if start.operator_text {
        show_operator_text(&app);
    }
    app.run()
}

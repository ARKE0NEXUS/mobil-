//! `mobil-center` opens System Center, `mobil-center --welcome` the first-start
//! guide, and `--first-start` the guide only when it is still needed.

use mobil_center::ui::AppWindow;
use mobil_center::{connect, factory_pin_in_use, select_language, welcome, APP_ID};
use mobil_core::desktop::ui_language;
use slint::ComponentHandle;

fn main() -> Result<(), slint::PlatformError> {
    let argument = std::env::args().nth(1).unwrap_or_default();
    let step = match argument.as_str() {
        "" => None,
        "--welcome" => Some(0),
        "--first-start" => match welcome::decide(welcome::was_seen(), factory_pin_in_use()) {
            welcome::Start::Skip => return Ok(()),
            welcome::Start::Step(step) => Some(step),
        },
        "--version" => {
            println!("mobil-center {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        other => {
            eprintln!("mobil-center: unknown option {other}");
            std::process::exit(2);
        }
    };

    let language = ui_language(|name| std::env::var(name).ok());
    let app = AppWindow::new()?;
    slint::set_xdg_app_id(APP_ID)?;
    select_language(language);
    app.set_welcome(step.is_some());
    app.set_welcome_step(step.unwrap_or_default());
    connect(&app, language == "tr");
    app.run()
}

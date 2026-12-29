//! Draws a window without a display. Shared by the screen tests of every app:
//! `#[path = "../../kit/tests/offscreen.rs"] mod offscreen;`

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

/// Call before the first component is created. The size is a small phone.
pub fn install() -> Rc<MinimalSoftwareWindow> {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();
    window.set_size(PhysicalSize::new(360, 720));
    window
}

/// Fails for an empty page. `MOBIL_SCREENS=<dir>` keeps the pictures as PPM files.
pub fn capture(app: &impl ComponentHandle, name: &str) -> Vec<u8> {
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
        writeln!(file, "P6 {} {} 255", picture.width(), picture.height()).unwrap();
        file.write_all(&pixels).unwrap();
    }
    pixels
}

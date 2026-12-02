// The graphical interface (timetable-gui.exe). Built with egui / eframe:
// pure Rust, one native window, no runtime to install.
//
// Like the console menu, the GUI only shows things and calls the services.
// Every rule still lives in `service`, so the GUI and the console behave
// exactly the same; the GUI just replaces typing with buttons and lists.
//
// Only built with the `gui` feature (on by default), see Cargo.toml.

mod app;
mod i18n;
mod pages;
mod settings;
mod widgets;

use eframe::egui;

/// Opens the window and runs until it is closed
pub fn run() -> Result<(), String> {
    i18n::load();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(app::window_title())
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "timetable",
        options,
        Box::new(|_creation| Ok(Box::new(app::App::new()))),
    )
    .map_err(|e| e.to_string())
}

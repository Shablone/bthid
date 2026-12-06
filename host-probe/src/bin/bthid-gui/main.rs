#![windows_subsystem = "windows"]

mod app;
mod keys;
mod mouse;
mod worker;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "bthid",
        options,
        Box::new(|cc| Ok(Box::new(app::BthidApp::new(cc)))),
    )
}

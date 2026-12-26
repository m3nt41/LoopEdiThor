#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod audio;
mod engine;
mod layout;
mod mp3;
mod panel;
mod session;
mod session_io;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size(layout::BASE_SIZE)
            .with_min_inner_size(layout::MIN_SIZE),
        ..Default::default()
    };
    eframe::run_native(
        "LoopEdiThor by m3nt41",
        options,
        Box::new(|context| Ok(Box::new(app::LoopApp::new(&context.egui_ctx)))),
    )
}

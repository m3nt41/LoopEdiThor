#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod audio;
mod engine;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 475.0])
            .with_min_inner_size([820.0, 410.0]),
        ..Default::default()
    };
    eframe::run_native(
        "LoopEdiThor by m3nt41",
        options,
        Box::new(|context| Ok(Box::new(app::LoopApp::new(&context.egui_ctx)))),
    )
}

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod core;

fn main() -> eframe::Result<()> {
    core::logging::init();

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("GC Launcher")
            .with_inner_size([1600.0, 739.0])
            .with_min_inner_size([1000.0, 620.0]),
        ..Default::default()
    };

    eframe::run_native(
        "GC Launcher",
        options,
        Box::new(|cc| Ok(Box::new(app::GcLauncherApp::new(cc)))),
    )
}

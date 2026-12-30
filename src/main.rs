#![allow(non_snake_case)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod audio;
mod console;
mod manage;
mod shortcut;
mod updater;
mod bones;
mod toolopts;
mod gizmo;
mod pixel;
mod split;
mod outlines;
mod lineart_ui;
mod smart;
mod tracker;
mod expressions;
mod extras;
mod input;
mod turn;
mod variations;
mod viewer;
mod dec;

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--tras-actualizar") {
        std::thread::sleep(std::time::Duration::from_millis(2500));
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([900.0, 560.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native("LiveVT2d", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}

#![allow(non_snake_case, dead_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! LiveVT2d Visor: solo seguimiento, sin editor. Comparte todo el motor con el editor.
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

use eframe::egui;

struct Visor {
    app: app::App,
}

impl eframe::App for Visor {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.app.viewer_frame(ctx);
    }

    /// Con el fondo transparente la ventana se limpia con alfa 0 (para capturarla con canal alfa).
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if self.app.backdrop == app::Backdrop::Alpha {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            let _ = visuals;
            [0.1, 0.1, 0.1, 1.0]
        }
    }
}

impl Drop for Visor {
    fn drop(&mut self) {
        self.app.tracker.stop_program();
        viewer::clear_lock("visor");
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Visor")
            .with_inner_size({
                let [w, h] = app::load_canvas();
                [w.clamp(480.0, 3840.0), h.clamp(320.0, 2160.0)]
            })
            .with_min_inner_size([420.0, 320.0])
            .with_transparent(true),
        ..Default::default()
    };
    eframe::run_native(
        "LiveVT2d Visor",
        options,
        Box::new(|cc| {
            let mut app = app::App::new(cc);
            app.viewer.is_viewer = true;
            for arg in std::env::args().skip(1) {
                if arg == "--desde-editor" {
                    app.viewer.from_editor = true;
                } else if !arg.starts_with("--") {
                    app.viewer.start_model = Some(arg);
                }
            }
            Ok(Box::new(Visor { app }))
        }),
    )
}

//! Modo pixel art: sin suavizado, zoom por píxeles enteros y rejilla.
use livevt2d::i18n::tr;
use crate::app::{settings_file, App};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use livevt2d::math::{self, v2, V2};

#[derive(Clone, Copy)]
pub(crate) struct PixelArt {
    pub(crate) on: bool,
    grid: bool,
    /// Cada cuántos píxeles va una línea marcada.
    cell: f32,
    /// Zoom continuo que lleva la rueda; el visible se redondea.
    free: f32,
}

impl PixelArt {
    pub(crate) fn load() -> PixelArt {
        let mut p = PixelArt { on: false, grid: true, cell: 8.0, free: 0.0 };
        let text = settings_file("pixel.txt").and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        for line in text.lines() {
            match line.split_once('=') {
                Some(("pixel", v)) => p.on = v == "1",
                Some(("rejilla", v)) => p.grid = v == "1",
                Some(("celda", v)) => p.cell = v.parse().ok().filter(|c| (1.0..=256.0).contains(c)).unwrap_or(8.0),
                _ => {}
            }
        }
        p
    }

    fn save(&self) {
        let Some(path) = settings_file("pixel.txt") else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, format!("pixel={}\nrejilla={}\ncelda={}\n", self.on as u8, self.grid as u8, self.cell));
    }

    /// Desplazamientos de píxel entero.
    pub(crate) fn snap(&self, d: V2) -> V2 {
        if self.on { v2(d.x.round(), d.y.round()) } else { d }
    }

    /// Mueve una malla entera para que su primera esquina caiga en un píxel.
    pub(crate) fn align(&self, verts: &mut [V2]) {
        if !self.on {
            return;
        }
        let Some(&first) = verts.first() else { return };
        let step = self.snap(first) - first;
        for v in verts {
            *v = *v + step;
        }
    }

    pub(crate) fn zoomed(&mut self, old: f32, factor: f32, ppp: f32) -> f32 {
        if !self.on {
            return (old * factor).clamp(0.02, 10.0);
        }
        if math::pixel_zoom(self.free, ppp) != old {
            self.free = old;
        }
        self.free = (self.free * factor).clamp(0.02, 64.0);
        math::pixel_zoom(self.free, ppp)
    }
}

impl App {
    /// Zoom y origen de la mesa; en pixel art, cuadrados con la pantalla.
    pub(crate) fn pixel_view(&mut self, rect: Rect, ppp: f32) -> (f32, Pos2) {
        let origin = rect.center() + self.pan;
        if !self.pixel.on {
            return (self.zoom, origin);
        }
        self.zoom = math::pixel_zoom(self.zoom, ppp);
        let round = |x: f32| (x * ppp).round() / ppp;
        (self.zoom, Pos2::new(round(origin.x), round(origin.y)))
    }

    pub(crate) fn pixel_grid(&self, painter: &egui::Painter, rect: Rect, ppp: f32, to_screen: &dyn Fn(V2) -> Pos2, to_model: &dyn Fn(Pos2) -> V2) {
        if !self.pixel.on || !self.pixel.grid || self.testing {
            return;
        }
        let (lo, hi) = (to_model(rect.min), to_model(rect.max));
        let lines = |step: f32, color: Color32| {
            // Solo si se distinguen: menos de 4 píxeles de pantalla sería un velo.
            if step * self.zoom * ppp < 4.0 {
                return;
            }
            let stroke = Stroke::new(1.0 / ppp, color);
            let mut x = (lo.x / step).ceil() * step;
            while x <= hi.x {
                let at = to_screen(v2(x, 0.0)).x;
                painter.line_segment([Pos2::new(at, rect.min.y), Pos2::new(at, rect.max.y)], stroke);
                x += step;
            }
            let mut y = (lo.y / step).ceil() * step;
            while y <= hi.y {
                let at = to_screen(v2(0.0, y)).y;
                painter.line_segment([Pos2::new(rect.min.x, at), Pos2::new(rect.max.x, at)], stroke);
                y += step;
            }
        };
        lines(1.0, Color32::from_rgba_unmultiplied(128, 128, 128, 70));
        if self.pixel.cell >= 2.0 {
            lines(self.pixel.cell, Color32::from_rgba_unmultiplied(170, 200, 255, 140));
        }
    }

    pub(crate) fn pixel_menu(&mut self, ui: &mut egui::Ui) {
        let before = (self.pixel.on, self.pixel.grid, self.pixel.cell);
        ui.checkbox(&mut self.pixel.on, tr("Modo pixel art (sin suavizado)"));
        if self.pixel.on {
            ui.checkbox(&mut self.pixel.grid, tr("Rejilla de píxeles"));
            ui.add(egui::DragValue::new(&mut self.pixel.cell).prefix("Línea marcada cada (px) "));
            self.pixel.cell = self.pixel.cell.clamp(1.0, 256.0).round();
        }
        if before == (self.pixel.on, self.pixel.grid, self.pixel.cell) {
            return;
        }
        if before.0 != self.pixel.on {
            self.reload_textures();
        }
        self.pixel.save();
    }

    /// Vuelve a subir las imágenes con el filtro que toque.
    fn reload_textures(&mut self) {
        for s in &mut self.sources {
            s.texture = None;
        }
        self.parts.clear();
    }
}

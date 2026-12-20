//! Dividir el dibujo de una capa en varias capas.
use livevt2d::trf;
use livevt2d::i18n::tr;
use crate::app::App;
use eframe::egui;
use livevt2d::math::{v2, V2};
use livevt2d::zone;

/// Más piezas que esto suele ser ruido de una foto.
const MOST: usize = 24;

impl App {
    pub(crate) fn split_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(tr("Dividir en capas"), |ui| {
            if ui.button(crate::dec::dec("Separar las piezas sueltas")).clicked() {
                ui.close_menu();
                self.split_selected(false);
            }
            if ui.button(crate::dec::dec("Partir en mitad izquierda y derecha")).clicked() {
                ui.close_menu();
                self.split_selected(true);
            }
            if ui.button(crate::dec::dec("Recortar una parte con la pluma")).clicked() {
                ui.close_menu();
                self.start_pen_split();
            }
        });
    }

    /// Contornos de las piezas del dibujo de una capa, en píxeles de su imagen.
    fn pieces(&self, id: u32, halves: bool) -> Option<Vec<Vec<V2>>> {
        let (min, size) = self.base_rect(id)?;
        if halves {
            let (x0, x1, y0, y1) = (min.x, min.x + size.x, min.y, min.y + size.y);
            let middle = (x0 + size.x * 0.5).round();
            let part = |a: f32, b: f32| vec![v2(a, y0), v2(b, y0), v2(b, y1), v2(a, y1)];
            let clip = &self.model.get(id)?.clip;
            // Una zona recortada a mano conserva su contorno: no se puede partir así.
            return clip.is_empty().then(|| vec![part(x0, middle), part(middle, x1)]);
        }
        let layer = self.model.get(id)?;
        let source = &self.sources[self.base_image(id)?];
        let [w, h] = source.px;
        if source.rgba.len() != w * h * 4 {
            return None;
        }
        // En una foto sin transparencia, el fondo es el color más repetido.
        let background = source.solid.then(|| zone::common_color(&source.rgba));
        let holes = self.model.holes(id);
        let solid: Vec<bool> = source
            .rgba
            .chunks_exact(4)
            .enumerate()
            .map(|(i, px)| {
                let drawn = match background {
                    Some(color) => !zone::similar(px, color),
                    None => px[3] > 16,
                };
                if !drawn || (layer.clip.is_empty() && holes.is_empty()) {
                    return drawn;
                }
                let p = v2((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                (layer.clip.is_empty() || zone::inside(&layer.clip, p)) && !holes.iter().any(|hole| zone::inside(hole.0, p))
            })
            .collect();
        // Si salen demasiadas, se juntan las que estén más cerca.
        let mut radius = (w.max(h) / 500).clamp(1, 4);
        let min_area = (w * h / 40_000).max(4);
        loop {
            let found = zone::islands(&solid, w, h, radius, min_area);
            if found.len() <= MOST || radius >= 24 {
                return Some(found);
            }
            radius *= 2;
        }
    }

    fn split_selected(&mut self, halves: bool) {
        let id = self.selected().filter(|&id| self.model.get(id).is_some_and(|l| !l.is_group));
        let Some(id) = id else {
            self.status = "Elige una sola capa con imagen.".into();
            return;
        };
        let Some(pieces) = self.pieces(id, halves) else {
            self.status = "Esta capa no se puede dividir así: usa la pluma.".into();
            return;
        };
        if pieces.len() < 2 {
            self.status = "No hay piezas separadas: marca la parte con la pluma.".into();
            return;
        }
        if pieces.len() > MOST {
            self.status = "Hay demasiadas piezas sueltas (¿foto con ruido?): usa la pluma.".into();
            return;
        }
        let count = pieces.len();
        let ids = self.model.split_layer(id, pieces);
        self.selection = ids;
        self.status = trf!("Dividida en {} capas.", count);
    }

    fn start_pen_split(&mut self) {
        self.tool = crate::app::Tool::Pen;
        self.picked.loose = true;
        self.status = "Rodea con la pluma la parte que quieres separar y ciérrala.".into();
    }
}

//! Varita inteligente: selecciona por color y contraste, quita fondos sin tocar
//! el archivo y saca la selección como capa nueva o como máscara.
use crate::app::App;
use eframe::egui::{self, Color32, Pos2, Stroke};
use livevt2d::i18n::tr;
use livevt2d::magic::{self, Erased, Op, Params};
use livevt2d::math::{v2, V2};
use livevt2d::model::Mask;
use livevt2d::trf;

/// Zona marcada en una capa, en píxeles de su imagen.
pub(crate) struct Selection {
    layer: u32,
    w: usize,
    h: usize,
    mask: Vec<bool>,
    outline: Vec<Vec<V2>>,
}

pub(crate) struct Smart {
    /// Ajustes de la varita.
    pub(crate) wand: Params,
    /// Detenerse en los bordes (contraste) además de comparar el color.
    pub(crate) stop_at_edges: bool,
    /// Ajustes para quitar el fondo.
    pub(crate) background: Params,
    /// Píxeles extra que se quitan junto al fondo, para no dejar halo.
    pub(crate) margin: i32,
    pub(crate) selection: Option<Selection>,
    /// Borde de la selección en línea intermitente blanca y negra que avanza (se ve sobre cualquier fondo).
    pub(crate) high_contrast: bool,
}

impl Default for Smart {
    fn default() -> Smart {
        Smart {
            wand: Params::default(),
            stop_at_edges: true,
            background: Params { tolerance: 28, edge: 256, contiguous: true },
            margin: 1,
            selection: None,
            high_contrast: true,
        }
    }
}

impl App {
    /// Los píxeles de la capa tal como se ven: lo ya borrado cuenta como transparente.
    fn smart_pixels(&self, id: u32) -> Option<(Vec<u8>, usize, usize)> {
        let source = &self.sources[self.base_image(id)?];
        let [w, h] = source.px;
        if source.rgba.len() != w * h * 4 {
            return None;
        }
        let mut rgba = source.rgba.clone();
        if let Some(e) = self.model.get(id)?.erased.as_ref().filter(|e| e.w == w && e.h == h) {
            for (px, gone) in rgba.chunks_exact_mut(4).zip(e.to_mask()) {
                if gone {
                    px[3] = 0;
                }
            }
        }
        Some((rgba, w, h))
    }

    fn smart_set(&mut self, id: u32, mask: Vec<bool>, w: usize, h: usize) {
        let outline = magic::outline(&mask, w, h, 2);
        self.smart.selection = Some(Selection { layer: id, w, h, mask, outline });
    }

    /// Clic de la varita en el punto `local` (píxeles de la imagen).
    pub(crate) fn smart_click(&mut self, id: u32, local: V2, add: bool, subtract: bool) {
        let Some((rgba, w, h)) = self.smart_pixels(id) else {
            self.status = "La varita necesita una capa con imagen.".into();
            return;
        };
        if local.x < 0.0 || local.y < 0.0 || local.x >= w as f32 || local.y >= h as f32 {
            return;
        }
        let mut params = self.smart.wand;
        if !self.smart.stop_at_edges {
            params.edge = 256;
        }
        let found = magic::select(&rgba, w, h, (local.x as usize, local.y as usize), &params);
        let op = if subtract { Op::Subtract } else if add { Op::Add } else { Op::Replace };
        let old = self.smart.selection.as_ref().filter(|s| s.layer == id && s.w == w && s.h == h);
        let mask = match old {
            Some(s) => magic::combine(&s.mask, &found, op),
            None => found,
        };
        let n = magic::count(&mask);
        self.smart_set(id, mask, w, h);
        self.status = if n == 0 { "No se seleccionó nada.".into() } else { trf!("Seleccionados {} píxeles.", n) };
    }

    fn smart_edit(&mut self, f: impl Fn(&[bool], usize, usize) -> Vec<bool>) {
        if let Some(s) = self.smart.selection.take() {
            let mask = f(&s.mask, s.w, s.h);
            self.smart_set(s.layer, mask, s.w, s.h);
        }
    }

    /// Suma o quita `mask` de lo borrado de la capa.
    fn smart_erase(&mut self, id: u32, mask: &[bool], w: usize, h: usize, op: Op) {
        if let Some(l) = self.model.get_mut(id) {
            l.erased = Erased::merged(l.erased.as_ref(), mask, w, h, op);
        }
    }

    fn remove_background(&mut self, id: u32) {
        let Some((rgba, w, h)) = self.smart_pixels(id) else {
            self.status = "Elige una capa con imagen.".into();
            return;
        };
        let mask = magic::background(&rgba, w, h, &self.smart.background);
        let mask = magic::grow(&mask, w, h, self.smart.margin);
        let n = magic::count(&mask);
        self.smart_erase(id, &mask, w, h, Op::Add);
        self.smart.selection = None;
        self.status = if n == 0 { "No se encontró fondo que quitar.".into() } else { trf!("Fondo quitado ({} píxeles).", n) };
    }

    fn selection_to_layer(&mut self, id: u32) {
        let Some(s) = self.smart.selection.take().filter(|s| s.layer == id) else { return };
        let (mut x0, mut y0, mut x1, mut y1) = (s.w, s.h, 0, 0);
        for (i, &on) in s.mask.iter().enumerate() {
            if on {
                let (x, y) = (i % s.w, i / s.w);
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
        if x1 <= x0 {
            return;
        }
        let rect = vec![v2(x0 as f32, y0 as f32), v2(x1 as f32, y0 as f32), v2(x1 as f32, y1 as f32), v2(x0 as f32, y1 as f32)];
        let center = v2((x0 + x1) as f32 * 0.5, (y0 + y1) as f32 * 0.5);
        let Some(zone) = self.model.add_zone(id, rect, center) else { return };
        if self.picked.loose {
            let beside = self.model.get(id).map(|l| (l.parent, l.group));
            if let Some((parent, group)) = beside {
                self.model.attach(id, parent, group);
            }
        }
        // La nueva conserva solo lo marcado; la original pierde exactamente eso.
        let rest = magic::invert(&s.mask);
        if let Some(l) = self.model.get_mut(zone) {
            l.cut = false;
            l.erased = Erased::merged(l.erased.as_ref(), &rest, s.w, s.h, Op::Add);
        }
        self.smart_erase(id, &s.mask, s.w, s.h, Op::Add);
        self.selection = vec![zone];
        self.status = "Selección convertida en una capa nueva.".into();
    }

    fn selection_to_mask(&mut self, id: u32) {
        let Some(s) = self.smart.selection.as_ref().filter(|s| s.layer == id) else { return };
        let polys = s.outline.clone();
        if let Some(l) = self.model.get_mut(id) {
            l.mask = Some(Mask::Draw(polys));
            l.mask_invert = false;
        }
        self.status = "La selección ahora es la máscara de la capa (Capas > Máscara).".into();
    }

    pub(crate) fn smart_menu(&mut self, ui: &mut egui::Ui, id: u32) {
        ui.label(tr("Clic: selecciona por color y contraste · Mayús suma · Alt resta"));
        let s = &mut self.smart;
        ui.add(egui::Slider::new(&mut s.wand.tolerance, 0..=120).text(tr("Tolerancia de color")));
        ui.checkbox(&mut s.stop_at_edges, tr("Detenerse en los bordes (contraste)"));
        ui.add_enabled(s.stop_at_edges, egui::Slider::new(&mut s.wand.edge, 4..=120).text(tr("Salto de contraste que frena")));
        ui.checkbox(&mut s.wand.contiguous, tr("Solo la zona conectada"));
        ui.checkbox(&mut s.high_contrast, tr("Alto contraste: borde intermitente"));
        ui.separator();
        let has = self.smart.selection.as_ref().is_some_and(|s| s.layer == id);
        ui.add_enabled_ui(has, |ui| {
            ui.label(tr("Ajustar la selección"));
            ui.horizontal(|ui| {
                if ui.button(crate::dec::dec("Expandir")).clicked() {
                    self.smart_edit(|m, w, h| magic::grow(m, w, h, 1));
                }
                if ui.button(crate::dec::dec("Contraer")).clicked() {
                    self.smart_edit(|m, w, h| magic::grow(m, w, h, -1));
                }
                if ui.button(crate::dec::dec("Suavizar")).clicked() {
                    self.smart_edit(magic::smooth);
                }
            });
            ui.horizontal(|ui| {
                if ui.button(crate::dec::dec("Rellenar huecos pequeños")).clicked() {
                    self.smart_edit(|m, w, h| magic::fill_holes(m, w, h, (w * h / 400).max(16)));
                }
                if ui.button(crate::dec::dec("Invertir")).clicked() {
                    self.smart_edit(|m, _, _| magic::invert(m));
                }
                if ui.button(crate::dec::dec("Quitar selección")).clicked() {
                    self.smart.selection = None;
                }
            });
            ui.separator();
            if ui.button(crate::dec::dec("Borrar lo seleccionado de la capa")).clicked() {
                ui.close_menu();
                if let Some(s) = self.smart.selection.take() {
                    self.smart_erase(id, &s.mask, s.w, s.h, Op::Add);
                    self.status = "Borrado. «Devolver lo borrado» lo recupera.".into();
                }
            }
            if ui.button(crate::dec::dec("Dejar solo lo seleccionado")).clicked() {
                ui.close_menu();
                if let Some(s) = self.smart.selection.take() {
                    self.smart_erase(id, &magic::invert(&s.mask), s.w, s.h, Op::Add);
                }
            }
            if ui.button(crate::dec::dec("Crear capa nueva con la selección")).clicked() {
                ui.close_menu();
                self.selection_to_layer(id);
            }
            if ui.button(crate::dec::dec("Usar la selección como máscara de la capa")).clicked() {
                ui.close_menu();
                self.selection_to_mask(id);
            }
        });
        ui.checkbox(&mut self.picked.loose, tr("La parte nueva queda suelta (no unida)"));
        ui.separator();
        ui.label(tr("Quitar el fondo de la capa"));
        let s = &mut self.smart;
        ui.add(egui::Slider::new(&mut s.background.tolerance, 0..=120).text(tr("Tolerancia del fondo")));
        ui.add(egui::Slider::new(&mut s.margin, 0..=6).text(tr("Píxeles extra junto al borde")));
        let mut inner = !s.background.contiguous;
        if ui.checkbox(&mut inner, tr("Quitar también ese color donde quede encerrado")).changed() {
            s.background.contiguous = !inner;
        }
        ui.horizontal(|ui| {
            if ui.button(crate::dec::dec("Quitar el fondo")).clicked() {
                ui.close_menu();
                self.remove_background(id);
            }
            let erased = self.model.get(id).is_some_and(|l| l.erased.is_some());
            if ui.add_enabled(erased, egui::Button::new(crate::dec::dec("Devolver lo borrado"))).clicked() {
                ui.close_menu();
                if let Some(l) = self.model.get_mut(id) {
                    l.erased = None;
                }
            }
        });
    }

    /// Contorno de la selección sobre la imagen.
    pub(crate) fn smart_overlay(&self, painter: &egui::Painter, id: u32, at: &dyn Fn(V2) -> Pos2) {
        let Some(s) = self.smart.selection.as_ref().filter(|s| s.layer == id) else { return };
        let (dark, light) = (Stroke::new(3.0, Color32::BLACK), Stroke::new(1.5, Color32::from_rgb(120, 230, 255)));
        if self.smart.high_contrast {
            // Hormigas: tramos blancos y negros que avanzan, y todo el borde parpadea un poco.
            let time = painter.ctx().input(|i| i.time);
            painter.ctx().request_repaint();
            let phase = (time * 24.0) as f32;
            let blink = ((time * 3.0).sin() * 0.5 + 0.5) as f32;
            let width = 2.0 + blink * 1.5;
            for poly in &s.outline {
                let points: Vec<Pos2> = poly.iter().map(|&p| at(p)).collect();
                let mut run = -phase;
                for n in 0..points.len() {
                    let (a, b) = (points[n], points[(n + 1) % points.len()]);
                    let len = a.distance(b);
                    if len < 0.01 {
                        continue;
                    }
                    // Se parte en tramos de 6 píxeles para alternar el color.
                    let steps = (len / 6.0).ceil().max(1.0) as usize;
                    for k in 0..steps {
                        let (t0, t1) = (k as f32 / steps as f32, (k + 1) as f32 / steps as f32);
                        let white = (((run + t0 * len) / 6.0).floor() as i64).rem_euclid(2) == 0;
                        let color = if white { Color32::WHITE } else { Color32::BLACK };
                        painter.line_segment([a + (b - a) * t0, a + (b - a) * t1], Stroke::new(width, color));
                    }
                    run += len;
                }
            }
            return;
        }
        for poly in &s.outline {
            let points: Vec<Pos2> = poly.iter().map(|&p| at(p)).collect();
            for stroke in [dark, light] {
                for n in 0..points.len() {
                    painter.line_segment([points[n], points[(n + 1) % points.len()]], stroke);
                }
            }
        }
    }
}

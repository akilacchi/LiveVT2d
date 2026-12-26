//! Dividir el dibujo de una capa en varias capas.
use livevt2d::trf;
use livevt2d::i18n::tr;
use crate::app::App;
use eframe::egui;
use livevt2d::math::{v2, V2};
use livevt2d::zone;

/// Más piezas que esto suele ser ruido de una foto.
pub(crate) const MOST: usize = 24;

/// Opciones de la separación automática por color.
#[derive(Clone, Debug)]
pub struct AutoSplit {
    pub tolerance: u32,
    pub edge: u32,
    /// Tamaño mínimo de una pieza, en % de la imagen.
    pub min_percent: f32,
    /// 0 = mantener el fondo, 1 = eliminarlo, 2 = separarlo en otra capa.
    pub background: u8,
}

impl Default for AutoSplit {
    fn default() -> Self {
        AutoSplit { tolerance: 40, edge: 60, min_percent: 0.3, background: 1 }
    }
}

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
            if ui.button(crate::dec::dec("Separar por color automáticamente…")).clicked() {
                ui.close_menu();
                self.auto_split.get_or_insert_with(AutoSplit::default);
            }
            if ui.button(crate::dec::dec("Recortar una parte con la pluma")).clicked() {
                ui.close_menu();
                self.start_pen_split();
            }
        });
    }

    /// Contornos de las piezas del dibujo de una capa, en píxeles de su imagen.
    pub(crate) fn pieces(&self, id: u32, halves: bool) -> Option<Vec<Vec<V2>>> {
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

    /// Ventana de la separación automática.
    pub(crate) fn auto_split_window(&mut self, ctx: &egui::Context) {
        let Some(mut o) = self.auto_split.clone() else { return };
        let mut open = true;
        let mut run = false;
        egui::Window::new(tr("Separar por color")).open(&mut open).resizable(false).show(ctx, |ui| {
            ui.label(tr("Reparte el dibujo de la capa elegida en piezas de color parecido, como usar la varita muchas veces."));
            ui.add_space(4.0);
            ui.add(egui::Slider::new(&mut o.tolerance, 5..=120).text(tr("Tolerancia de color")));
            ui.add(egui::Slider::new(&mut o.edge, 10..=255).text(tr("Corte en los bordes")));
            ui.add(egui::Slider::new(&mut o.min_percent, 0.05..=5.0).text(tr("Tamaño mínimo de pieza (%)")));
            ui.add_space(4.0);
            ui.label(tr("Fondo"));
            ui.radio_value(&mut o.background, 0, tr("Mantenerlo (se separa como una pieza más)"));
            ui.radio_value(&mut o.background, 1, tr("Eliminarlo"));
            ui.radio_value(&mut o.background, 2, tr("Separarlo en otra capa"));
            ui.add_space(6.0);
            if ui.button(crate::dec::dec("Separar")).clicked() {
                run = true;
            }
        });
        if run {
            self.run_auto_split(&o);
        }
        self.auto_split = if open && !run { Some(o) } else { None };
    }

    fn run_auto_split(&mut self, o: &AutoSplit) {
        let id = self.selected().filter(|&id| self.model.get(id).is_some_and(|l| !l.is_group));
        let Some(id) = id else {
            self.status = "Elige una sola capa con imagen.".into();
            return;
        };
        match self.auto_pieces(id, o) {
            Ok(pieces) => {
                let count = pieces.len();
                let ids = self.model.split_layer(id, pieces);
                self.selection = ids;
                self.status = trf!("Dividida en {} capas.", count);
            }
            Err(e) => self.status = e,
        }
    }

    fn auto_pieces(&self, id: u32, o: &AutoSplit) -> Result<Vec<Vec<V2>>, String> {
        use livevt2d::magic::{self, Params};
        let layer = self.model.get(id).ok_or("Elige una sola capa con imagen.")?;
        let source = &self.sources[self.base_image(id).ok_or("Esta capa no tiene imagen.")?];
        let [w, h] = source.px;
        if source.rgba.len() != w * h * 4 {
            return Err("Esta capa no se puede separar así.".into());
        }
        let holes = self.model.holes(id);
        let inside: Vec<bool> = source
            .rgba
            .chunks_exact(4)
            .enumerate()
            .map(|(i, px)| {
                if px[3] <= 16 {
                    return false;
                }
                if layer.clip.is_empty() && holes.is_empty() {
                    return true;
                }
                let p = v2((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                (layer.clip.is_empty() || zone::inside(&layer.clip, p)) && !holes.iter().any(|hole| zone::inside(hole.0, p))
            })
            .collect();
        let params = Params { tolerance: o.tolerance, edge: o.edge, contiguous: true };
        let min_area = ((w * h) as f32 * o.min_percent / 100.0).round().max(4.0) as usize;
        // El fondo solo cuenta si se va a quitar o separar.
        let bg: Vec<bool> = if o.background == 0 {
            vec![false; w * h]
        } else {
            magic::background(&source.rgba, w, h, &params).iter().zip(&inside).map(|(&b, &i)| b && i).collect()
        };
        let skip: Vec<bool> = inside.iter().zip(&bg).map(|(&i, &b)| !i || b).collect();
        let extra = (o.background == 2) as usize;
        let (labels, n) = magic::segment(&source.rgba, w, h, &params, min_area, MOST - extra, &skip);
        let mut pieces: Vec<Vec<V2>> = Vec::new();
        if o.background == 2 {
            pieces.extend(zone::islands(&bg, w, h, 0, min_area).into_iter().take(1));
        }
        for region in 1..=n as u32 {
            let mask: Vec<bool> = labels.iter().map(|&l| l == region).collect();
            pieces.extend(zone::islands(&mask, w, h, 0, min_area.min(64)).into_iter().take(1));
        }
        if pieces.len() < 2 {
            return Err("No se encontraron piezas distintas: sube la tolerancia o baja el tamaño mínimo.".into());
        }
        if pieces.len() > MOST {
            return Err("Hay demasiadas piezas: baja la tolerancia o sube el tamaño mínimo.".into());
        }
        Ok(pieces)
    }
}

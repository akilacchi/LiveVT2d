//! Editor de lineart limpio: detecta las líneas de un dibujo por contraste, deja corregirlas
//! a mano y crea una capa (o varias) con las líneas sobre fondo transparente.
use crate::app::App;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Vec2};
use livevt2d::i18n::tr;
use livevt2d::lineart::{self, Adjust, Detect};
use livevt2d::magic::{self, Params};
use livevt2d::trf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LTool {
    BrushAdd,
    BrushErase,
    WandAdd,
    WandRemove,
}

pub struct LineartEditor {
    /// Imagen de origen (índice en `App.sources`).
    pub source: usize,
    pub name: String,
    pub path: String,
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
    pub adjust: Adjust,
    pub detect: Detect,
    gray: Vec<f32>,
    auto: Vec<bool>,
    add: Vec<bool>,
    sub: Vec<bool>,
    pub preview: bool,
    pub tool: LTool,
    pub brush: f32,
    pub wand: Params,
    pub zoom: f32,
    texture: Option<egui::TextureHandle>,
    tex_dirty: bool,
    recompute: bool,
}

const MAX_SIDE: usize = 4096;

impl LineartEditor {
    fn new(source: usize, name: String, path: String, w: usize, h: usize, rgba: Vec<u8>) -> Self {
        let n = w * h;
        LineartEditor {
            source,
            name,
            path,
            w,
            h,
            rgba,
            adjust: Adjust::default(),
            detect: Detect::default(),
            gray: Vec::new(),
            auto: vec![false; n],
            add: vec![false; n],
            sub: vec![false; n],
            preview: false,
            tool: LTool::BrushErase,
            brush: 8.0,
            wand: Params { tolerance: 40, edge: 80, contiguous: true },
            zoom: 0.0,
            texture: None,
            tex_dirty: true,
            recompute: true,
        }
    }

    fn mask(&self) -> Vec<bool> {
        lineart::combine(&self.auto, &self.add, &self.sub)
    }

    fn refresh(&mut self) {
        self.gray = lineart::gray(&self.rgba, &self.adjust);
        self.auto = lineart::auto_mask(&self.gray, self.w, self.h, &self.detect);
        self.recompute = false;
        self.tex_dirty = true;
    }

    /// Imagen que se ve: el lineart sobre blanco, o el dibujo con lo detectado marcado.
    fn view(&self) -> Vec<u8> {
        let n = self.w * self.h;
        let mut out = vec![255u8; n * 4];
        if self.preview {
            let mask = self.mask();
            for i in 0..n {
                if mask[i] {
                    out[i * 4..i * 4 + 3].copy_from_slice(&[0, 0, 0]);
                }
            }
            return out;
        }
        for i in 0..n {
            let p = &self.rgba[i * 4..i * 4 + 4];
            let a = p[3] as f32 / 255.0;
            // El dibujo se muestra atenuado para que se vean las marcas.
            let base: [f32; 3] = std::array::from_fn(|k| (p[k] as f32 * a + 255.0 * (1.0 - a)) * 0.45 + 255.0 * 0.55);
            let on = (self.auto[i] && !self.sub[i]) || self.add[i];
            let mark: Option<[f32; 3]> = if self.add[i] {
                Some([40.0, 190.0, 70.0])
            } else if on {
                Some([230.0, 40.0, 40.0])
            } else if self.auto[i] && self.sub[i] {
                Some([60.0, 90.0, 230.0])
            } else {
                None
            };
            let c = mark.unwrap_or(base);
            for k in 0..3 {
                out[i * 4 + k] = c[k] as u8;
            }
        }
        out
    }

    fn stamp(&mut self, cx: f32, cy: f32, adding: bool) {
        let r = self.brush.max(1.0);
        let (x0, x1) = ((cx - r).floor().max(0.0) as usize, ((cx + r).ceil().max(0.0) as usize).min(self.w));
        let (y0, y1) = ((cy - r).floor().max(0.0) as usize, ((cy + r).ceil().max(0.0) as usize).min(self.h));
        for y in y0..y1 {
            for x in x0..x1 {
                if (x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2) <= r * r {
                    let i = y * self.w + x;
                    if adding {
                        self.add[i] = true;
                        self.sub[i] = false;
                    } else {
                        self.sub[i] = true;
                        self.add[i] = false;
                    }
                }
            }
        }
        self.tex_dirty = true;
    }

    fn apply_selection(&mut self, sel: &[bool], adding: bool) {
        for (i, &s) in sel.iter().enumerate() {
            if s {
                if adding {
                    self.add[i] = true;
                    self.sub[i] = false;
                } else {
                    self.sub[i] = true;
                    self.add[i] = false;
                }
            }
        }
        self.tex_dirty = true;
    }
}

enum Finish {
    Layer,
    Split,
    Svg,
}

impl App {
    /// Abre el editor de lineart con la imagen `i` de la lista de archivos.
    pub(crate) fn open_lineart(&mut self, i: usize) {
        let Some(s) = self.sources.get(i) else { return };
        let [w, h] = s.px;
        if s.rgba.is_empty() || s.rgba.len() != w * h * 4 {
            self.status = "Esta imagen no se encuentra.".into();
            return;
        }
        let (mut w2, mut h2, mut rgba) = (w, h, s.rgba.clone());
        if w.max(h) > MAX_SIDE {
            let k = MAX_SIDE as f32 / w.max(h) as f32;
            if let Some(full) = image::RgbaImage::from_raw(w as u32, h as u32, rgba.clone()) {
                let small = image::imageops::resize(&full, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1), image::imageops::FilterType::Triangle);
                w2 = small.width() as usize;
                h2 = small.height() as usize;
                rgba = small.into_raw();
            }
        }
        self.lineart = Some(LineartEditor::new(i, s.name.clone(), s.reference.path.clone(), w2, h2, rgba));
    }

    pub(crate) fn lineart_window(&mut self, ctx: &egui::Context) {
        let Some(mut ed) = self.lineart.take() else { return };
        if ed.recompute {
            ed.refresh();
        }
        let mut open = true;
        let mut finish: Option<Finish> = None;
        let mut cancel = false;
        egui::Window::new(trf!("Lineart limpio: {}", ed.name)).open(&mut open).default_size([980.0, 680.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    ui.label(tr("Ajustes de imagen"));
                    let mut ch = false;
                    ch |= ui.add(egui::Slider::new(&mut ed.adjust.contrast, -1.0..=1.0).text(tr("Contraste"))).changed();
                    ch |= ui.add(egui::Slider::new(&mut ed.adjust.gamma, 0.3..=3.0).text(tr("Gamma"))).changed();
                    ch |= ui.add(egui::Slider::new(&mut ed.adjust.saturation, 0.0..=2.0).text(tr("Saturación"))).changed();
                    ui.separator();
                    ui.label(tr("Detección automática"));
                    ch |= ui.add(egui::Slider::new(&mut ed.detect.sensitivity, 0.0..=1.0).text(tr("Sensibilidad"))).changed();
                    ch |= ui.add(egui::Slider::new(&mut ed.detect.radius, 2..=60).text(tr("Radio de comparación"))).changed();
                    ch |= ui.add(egui::Slider::new(&mut ed.detect.white, 0.5..=1.0).text(tr("Límite de blanco"))).changed();
                    ch |= ui.add(egui::Slider::new(&mut ed.detect.min_area, 1..=200).text(tr("Quitar manchas menores"))).changed();
                    ch |= ui.add(egui::Slider::new(&mut ed.detect.grow, -3..=4).text(tr("Grosor de línea"))).changed();
                    if ch {
                        ed.recompute = true;
                    }
                    ui.separator();
                    ui.label(tr("Herramienta"));
                    ui.radio_value(&mut ed.tool, LTool::BrushAdd, tr("Pincel: añadir línea"));
                    ui.radio_value(&mut ed.tool, LTool::BrushErase, tr("Pincel: borrar"));
                    ui.radio_value(&mut ed.tool, LTool::WandAdd, tr("Varita: añadir zona"));
                    ui.radio_value(&mut ed.tool, LTool::WandRemove, tr("Varita: quitar zona"));
                    if matches!(ed.tool, LTool::BrushAdd | LTool::BrushErase) {
                        ui.add(egui::Slider::new(&mut ed.brush, 1.0..=60.0).text(tr("Tamaño del pincel")));
                    } else {
                        ui.add(egui::Slider::new(&mut ed.wand.tolerance, 5..=150).text(tr("Tolerancia")));
                        ui.add(egui::Slider::new(&mut ed.wand.edge, 10..=255).text(tr("Corte en los bordes")));
                    }
                    ui.add_space(4.0);
                    let before = ed.preview;
                    ui.checkbox(&mut ed.preview, tr("Vista previa del resultado"));
                    if before != ed.preview {
                        ed.tex_dirty = true;
                    }
                    ui.weak(tr("Sin vista previa: rojo = detectado, verde = añadido a mano, azul = borrado a mano."));
                    if ui.button(crate::dec::dec("Quitar correcciones a mano")).clicked() {
                        ed.add.iter_mut().for_each(|v| *v = false);
                        ed.sub.iter_mut().for_each(|v| *v = false);
                        ed.tex_dirty = true;
                    }
                    ui.separator();
                    if ui.button(crate::dec::dec("Crear capa")).clicked() {
                        finish = Some(Finish::Layer);
                    }
                    if ui.button(crate::dec::dec("Crear y dividir en capas")).clicked() {
                        finish = Some(Finish::Split);
                    }
                    if ui.button(crate::dec::dec("Exportar a SVG…")).clicked() {
                        finish = Some(Finish::Svg);
                    }
                    if ui.button(crate::dec::dec("Cancelar edición")).clicked() {
                        cancel = true;
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        if ed.zoom <= 0.0 {
                            ed.zoom = (640.0 / ed.w.max(ed.h) as f32).min(1.0);
                        }
                        ui.add(egui::Slider::new(&mut ed.zoom, 0.05..=4.0).logarithmic(true).text(tr("Zoom")));
                        if ui.button(crate::dec::dec("Ajustar")).clicked() {
                            ed.zoom = (640.0 / ed.w.max(ed.h) as f32).min(1.0);
                        }
                    });
                    egui::ScrollArea::both().id_salt("lineart_vista").auto_shrink([false, false]).show(ui, |ui| {
                        if ed.tex_dirty || ed.texture.is_none() {
                            let img = egui::ColorImage::from_rgba_unmultiplied([ed.w, ed.h], &ed.view());
                            ed.texture = Some(ctx.load_texture("lineart_vista", img, egui::TextureOptions::NEAREST));
                            ed.tex_dirty = false;
                        }
                        let size = Vec2::new(ed.w as f32, ed.h as f32) * ed.zoom;
                        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
                        if let Some(t) = &ed.texture {
                            ui.painter().image(t.id(), rect, Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        let to_px = |p: Pos2| ((p.x - rect.left()) / ed.zoom, (p.y - rect.top()) / ed.zoom);
                        if let Some(p) = response.hover_pos() {
                            if matches!(ed.tool, LTool::BrushAdd | LTool::BrushErase) {
                                ui.painter().circle_stroke(p, ed.brush * ed.zoom, egui::Stroke::new(1.0, Color32::from_rgb(255, 160, 0)));
                            }
                        }
                        match ed.tool {
                            LTool::BrushAdd | LTool::BrushErase => {
                                if response.dragged() || response.clicked() {
                                    if let Some(p) = response.interact_pointer_pos() {
                                        let (x, y) = to_px(p);
                                        ed.stamp(x, y, ed.tool == LTool::BrushAdd);
                                    }
                                }
                            }
                            LTool::WandAdd | LTool::WandRemove => {
                                if response.clicked() {
                                    if let Some(p) = response.interact_pointer_pos() {
                                        let (x, y) = to_px(p);
                                        if x >= 0.0 && y >= 0.0 && (x as usize) < ed.w && (y as usize) < ed.h {
                                            let sel = magic::select(&ed.rgba, ed.w, ed.h, (x as usize, y as usize), &ed.wand);
                                            ed.apply_selection(&sel, ed.tool == LTool::WandAdd);
                                        }
                                    }
                                }
                            }
                        }
                    });
                });
            });
        });
        if cancel || !open {
            self.status = "Edición de lineart cancelada.".into();
            return;
        }
        if let Some(f) = finish {
            let mask = ed.mask();
            match f {
                Finish::Svg => {
                    let name = format!("{}_lineart.svg", sanitize(&ed.name));
                    if let Some(path) = rfd::FileDialog::new().add_filter("SVG", &["svg"]).set_file_name(name).save_file() {
                        let svg = lineart::to_svg(&mask, ed.w, ed.h, [0, 0, 0], 0.6);
                        self.status = match std::fs::write(&path, svg) {
                            Ok(_) => "Lineart exportado a SVG.".into(),
                            Err(e) => trf!("No se pudo guardar: {}", e),
                        };
                    }
                    // La ventana sigue abierta para poder seguir trabajando.
                    self.lineart = Some(ed);
                }
                Finish::Layer | Finish::Split => {
                    let split = matches!(f, Finish::Split);
                    self.finish_lineart(&ed, &mask, split);
                }
            }
        } else {
            self.lineart = Some(ed);
        }
    }

    fn finish_lineart(&mut self, ed: &LineartEditor, mask: &[bool], split: bool) {
        let px = lineart::render(mask, ed.w, ed.h, [0, 0, 0]);
        let Some(img) = image::RgbaImage::from_raw(ed.w as u32, ed.h as u32, px) else {
            self.status = "No se pudo crear la imagen.".into();
            return;
        };
        let stem = sanitize(&ed.name);
        let file = format!("{stem}_lineart.png");
        let beside = std::path::Path::new(&ed.path).parent().filter(|p| p.is_dir() && !ed.path.to_lowercase().ends_with(".svg")).map(|p| p.join(&file));
        let target = beside.filter(|p| img.save(p).is_ok()).or_else(|| {
            let p = crate::app::settings_file(&format!("lineart/{file}"))?;
            std::fs::create_dir_all(p.parent()?).ok()?;
            img.save(&p).ok().map(|_| p)
        });
        let Some(target) = target else {
            self.status = "No se pudo guardar el lineart en el disco.".into();
            return;
        };
        let path = target.to_string_lossy().into_owned();
        let source = match crate::app::read_image(&path) {
            Ok(s) => s,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let i = self.add_source(source);
        self.file_thumbs.remove(&i);
        let id = self.layer_from_source(i, None);
        // Si el dibujo original está en la mesa, el lineart queda justo encima.
        if let Some(pos) = self.model.layers.iter().find(|l| l.images[0] == Some(ed.source)).map(|l| l.pos) {
            if let Some(l) = self.model.get_mut(id) {
                l.pos = pos;
            }
        }
        self.select(Some(id));
        self.status = trf!("Lineart guardado en {}", path);
        if split {
            match self.pieces(id, false) {
                Some(p) if p.len() >= 2 && p.len() <= crate::split::MOST => {
                    let n = p.len();
                    let ids = self.model.split_layer(id, p);
                    self.selection = ids;
                    self.status = trf!("Lineart dividido en {} capas.", n);
                }
                _ => self.status = "Lineart creado, pero no hay piezas separadas que dividir.".into(),
            }
        }
    }
}

fn sanitize(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || "-_".contains(c) { c } else { '_' }).collect();
    if s.trim_matches('_').is_empty() { "dibujo".into() } else { s }
}

//! Modo visor: el mismo motor sin el editor. Solo sigue tu cara y muestra el
//! modelo sobre un fondo liso, una imagen o transparente. También el aviso
//! entre el editor y el visor para no pisarse al editar un modelo.
use crate::app::{settings_file, App, Backdrop};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Vec2};
use livevt2d::i18n::tr;
use livevt2d::recent::{self, Entry, Lock};
use livevt2d::trf;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const THUMB: usize = 256;

/// Lo que se eligió en la pantalla de modelos.
pub(crate) enum Pick {
    None,
    Open(String),
    Add,
    New,
}

#[derive(Default)]
pub(crate) struct State {
    /// Verdadero en el programa visor (el editor no lo usa).
    pub(crate) is_viewer: bool,
    started: bool,
    recent: Vec<Entry>,
    thumbs: HashMap<String, Option<egui::TextureHandle>>,
    /// Modelo que se está mostrando.
    current: Option<String>,
    file_stamp: Option<SystemTime>,
    hide_ui: bool,
    borderless: bool,
    on_top: bool,
    /// Cuadros que faltan antes de sacar la miniatura (con el modelo quieto).
    pub(crate) thumb_wait: Option<u8>,
    backdrop_path: String,
    message: String,
    /// Modelo que se descargó para editarlo y se puede volver a abrir.
    unloaded: Option<String>,
    editor_alive: bool,
    editor_same: bool,
    /// El editor ya avisó de este modelo y se eligió seguir.
    ignore_editor: bool,
    last_beat: f64,
    last_check: f64,
    autostarted: bool,
    visor_warned: bool,
    recent_loaded: bool,
    /// Modelo que pidió abrir el editor («Abrir en visor») o la línea de comandos.
    pub(crate) start_model: Option<String>,
    pub(crate) from_editor: bool,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn lock_path(who: &str) -> Option<PathBuf> {
    settings_file(&format!("{who}.lock"))
}

fn read_lock(who: &str) -> Option<Lock> {
    Lock::parse(&std::fs::read_to_string(lock_path(who)?).ok()?)
}

fn write_lock(who: &str, model: &str) {
    if let Some(path) = lock_path(who) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, Lock { stamp: now(), model: model.to_string() }.text());
    }
}

pub(crate) fn clear_lock(who: &str) {
    if let Some(path) = lock_path(who) {
        let _ = std::fs::remove_file(path);
    }
}

fn thumb_path(model: &str) -> Option<PathBuf> {
    settings_file(&format!("miniaturas/{}", recent::thumb_name(model)))
}

fn stamp(path: &str) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn stem(path: &str) -> String {
    Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

fn backdrop_code(b: Backdrop) -> &'static str {
    match b {
        Backdrop::Gray => "gris",
        Backdrop::Green => "verde",
        Backdrop::Blue => "azul",
        Backdrop::Alpha => "alfa",
        Backdrop::Image => "imagen",
    }
}

impl App {
    /// El editor avisa de que está abierto (y con qué archivo) para que el visor lo sepa.
    pub(crate) fn editor_heartbeat(&mut self, ctx: &egui::Context) {
        if self.viewer.is_viewer {
            return;
        }
        let time = ctx.input(|i| i.time);
        if time - self.viewer.last_beat < 2.0 {
            return;
        }
        self.viewer.last_beat = time;
        let model = self.path.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        write_lock("editor", &model);
        // Si el visor tiene este mismo modelo abierto, se avisa una vez.
        let visor = read_lock("visor").filter(|l| l.alive(now()) && !model.is_empty() && l.same_model(&model) && !l.model.is_empty());
        if visor.is_some() && !self.viewer.visor_warned {
            self.status = "El visor tiene este modelo abierto: descárgalo allí para editar y guardar sin conflictos.".into();
        }
        self.viewer.visor_warned = visor.is_some();
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
    }

    /// Guarda la miniatura del modelo junto a los ajustes (la usa la galería del visor).
    pub(crate) fn write_thumbnail(&self, model: &Path) {
        let (Some(rgba), Some(out)) = (self.make_thumbnail(THUMB), thumb_path(&model.to_string_lossy())) else { return };
        if let Some(dir) = out.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Some(img) = image::RgbaImage::from_raw(THUMB as u32, THUMB as u32, rgba) {
            let _ = img.save(out);
        }
    }

    fn recent_file() -> Option<PathBuf> {
        settings_file("visor_modelos.txt")
    }

    fn save_recent(&self) {
        if let Some(path) = Self::recent_file() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, recent::text(&self.viewer.recent));
        }
    }

    fn viewer_settings_file() -> Option<PathBuf> {
        settings_file("visor_ajustes.txt")
    }

    fn save_viewer_settings(&self) {
        let Some(path) = Self::viewer_settings_file() else { return };
        let v = &self.viewer;
        let text = format!(
            "fondo={}\nimagen={}\nencima={}\nsin_bordes={}\n",
            backdrop_code(self.backdrop), v.backdrop_path, v.on_top as u8, v.borderless as u8
        );
        let _ = std::fs::write(path, text);
    }

    fn load_recent(&mut self) {
        if !self.viewer.recent_loaded {
            self.viewer.recent_loaded = true;
            self.viewer.recent = Self::recent_file()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .map(|t| recent::parse(&t))
                .unwrap_or_default();
        }
    }

    /// Apunta un modelo como el último abierto o guardado.
    pub(crate) fn note_recent(&mut self, path: &Path) {
        self.load_recent();
        recent::touch(&mut self.viewer.recent, &path.to_string_lossy(), now());
        self.viewer.thumbs.remove(&path.to_string_lossy().into_owned());
        self.save_recent();
    }

    /// Pantalla de inicio del editor: los mismos modelos que el visor y crear uno nuevo.
    pub(crate) fn home_screen(&mut self, ctx: &egui::Context) {
        self.load_recent();
        egui::CentralPanel::default().show(ctx, |ui| {
            if !self.viewer.message.is_empty() {
                ui.colored_label(Color32::from_rgb(240, 110, 110), self.viewer.message.clone());
            }
            match self.gallery_cards(ctx, ui, true) {
                Pick::New => {
                    self.reset(livevt2d::model::Model::default(), Vec::new());
                    self.home = false;
                }
                Pick::Add => {
                    let before = self.path.clone();
                    self.open();
                    if self.path.is_some() && self.path != before {
                        self.home = false;
                    }
                }
                Pick::Open(path) => {
                    if self.open_path(PathBuf::from(&path)) {
                        self.viewer.message.clear();
                        self.home = false;
                    } else {
                        self.viewer.message = std::mem::take(&mut self.status);
                    }
                }
                Pick::None => {}
            }
        });
    }

    fn start_viewer(&mut self, ctx: &egui::Context) {
        self.viewer.started = true;
        self.load_recent();
        let settings = Self::viewer_settings_file().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        for line in settings.lines() {
            match line.split_once('=') {
                Some(("fondo", v)) => {
                    self.backdrop = match v {
                        "verde" => Backdrop::Green,
                        "azul" => Backdrop::Blue,
                        "alfa" => Backdrop::Alpha,
                        "imagen" => Backdrop::Image,
                        _ => Backdrop::Gray,
                    }
                }
                Some(("imagen", v)) => self.viewer.backdrop_path = v.to_string(),
                Some(("encima", v)) => self.viewer.on_top = v == "1",
                Some(("sin_bordes", v)) => self.viewer.borderless = v == "1",
                _ => {}
            }
        }
        if self.backdrop == Backdrop::Image {
            let path = PathBuf::from(self.viewer.backdrop_path.clone());
            if self.load_backdrop(ctx, &path).is_err() {
                self.backdrop = Backdrop::Gray;
            }
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!self.viewer.borderless));
        let level = if self.viewer.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
        if let Some(path) = self.viewer.start_model.take() {
            self.viewer_open(path);
            // Lo abrió el propio editor: no hace falta avisar de que está abierto.
            self.viewer.ignore_editor = self.viewer.from_editor;
        }
    }

    fn viewer_pick(&mut self) {
        if let Some(path) = rfd::FileDialog::new().add_filter("Proyecto LiveVT2d", &["livevt", "titere"]).pick_file() {
            self.viewer_open(path.to_string_lossy().into_owned());
        }
    }

    fn viewer_open(&mut self, path: String) {
        self.set_testing(false);
        if !self.open_path(PathBuf::from(&path)) {
            self.viewer.message = std::mem::take(&mut self.status);
            recent::forget(&mut self.viewer.recent, &path);
            self.save_recent();
            return;
        }
        self.viewer.message.clear();
        recent::touch(&mut self.viewer.recent, &path, now());
        self.save_recent();
        self.viewer.file_stamp = stamp(&path);
        self.viewer.current = Some(path);
        self.viewer.unloaded = None;
        self.viewer.ignore_editor = false;
        // La miniatura se saca con el modelo quieto, antes de empezar a seguir la cara.
        self.viewer.thumb_wait = Some(3);
        self.selection.clear();
    }

    /// Suelta el modelo para poder editarlo y guardarlo sin conflictos.
    fn viewer_unload(&mut self, remember: bool) {
        self.set_testing(false);
        let name = self.viewer.current.take();
        if remember {
            self.viewer.unloaded = name;
        }
        self.reset(livevt2d::model::Model::default(), Vec::new());
        self.viewer.thumbs.clear();
        write_lock("visor", "");
    }

    fn viewer_checks(&mut self, ctx: &egui::Context) {
        let time = ctx.input(|i| i.time);
        if time - self.viewer.last_beat >= 2.0 {
            self.viewer.last_beat = time;
            write_lock("visor", self.viewer.current.as_deref().unwrap_or(""));
        }
        if time - self.viewer.last_check < 1.0 {
            return;
        }
        self.viewer.last_check = time;
        let editor = read_lock("editor").filter(|l| l.alive(now()));
        let was = self.viewer.editor_alive;
        self.viewer.editor_alive = editor.is_some();
        self.viewer.editor_same = match (&editor, &self.viewer.current) {
            (Some(l), Some(path)) => l.same_model(path),
            (Some(_), None) => false,
            _ => false,
        };
        if was && !self.viewer.editor_alive {
            self.viewer.ignore_editor = false;
        }
        // Si el archivo cambió (se guardó desde el editor), se vuelve a cargar.
        if let Some(path) = self.viewer.current.clone() {
            let changed = stamp(&path).is_some() && stamp(&path) != self.viewer.file_stamp;
            if changed && !self.viewer.editor_same {
                let testing = self.testing;
                self.viewer_open(path);
                self.viewer.message = tr("El modelo cambió y se volvió a cargar.");
                self.viewer.thumb_wait = Some(3).filter(|_| !testing);
            }
        }
    }

    fn thumb_texture(&mut self, ctx: &egui::Context, model: &str) -> Option<egui::TextureHandle> {
        if let Some(t) = self.viewer.thumbs.get(model) {
            return t.clone();
        }
        let loaded = thumb_path(model).and_then(|p| image::open(p).ok()).map(|img| {
            let img = img.to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            ctx.load_texture("miniatura", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), Default::default())
        });
        self.viewer.thumbs.insert(model.to_string(), loaded.clone());
        loaded
    }

    /// Un cuadro del visor: seguimiento, dibujo y la interfaz que toque.
    pub(crate) fn viewer_frame(&mut self, ctx: &egui::Context) {
        self.viewer.is_viewer = true;
        if !self.viewer.started {
            self.start_viewer(ctx);
        }
        self.viewer_checks(ctx);
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let typing = ctx.wants_keyboard_input();
        if self.viewer.current.is_none() {
            self.gallery(ctx);
            return;
        }

        // Miniatura con el modelo quieto y luego empieza el seguimiento.
        if let Some(n) = self.viewer.thumb_wait {
            self.viewer_step(ctx);
            if n == 0 {
                self.viewer.thumb_wait = None;
                if let Some(path) = self.viewer.current.clone() {
                    self.write_thumbnail(Path::new(&path));
                    self.viewer.thumbs.remove(&path);
                }
                self.set_testing(true);
                if !self.viewer.autostarted && self.tracker.child.is_none() && self.tracker.can_autostart() {
                    self.viewer.autostarted = true;
                    self.tracker.old_helper = false;
                    self.tracker.start_program();
                }
            } else {
                self.viewer.thumb_wait = Some(n - 1);
            }
            ctx.request_repaint();
        } else {
            self.viewer_step(ctx);
        }

        if !typing && ctx.input(|i| i.key_pressed(egui::Key::H)) {
            self.viewer.hide_ui = !self.viewer.hide_ui;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.viewer.hide_ui = false;
        }

        // Aviso del editor: se muestra siempre, también con la interfaz oculta.
        let conflict = self.viewer.editor_alive && self.viewer.editor_same && !self.viewer.ignore_editor;
        if conflict {
            egui::TopBottomPanel::top("aviso_editor").show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(Color32::from_rgb(255, 200, 80), tr("El editor está abierto con este modelo."));
                    ui.label(tr("Descárgalo aquí para editarlo y guardarlo sin conflictos."));
                    if ui.button(crate::dec::dec("Descargar el modelo")).clicked() {
                        self.viewer_unload(true);
                    }
                    if ui.button(crate::dec::dec("Seguir de todos modos")).clicked() {
                        self.viewer.ignore_editor = true;
                    }
                });
            });
            if self.viewer.current.is_none() {
                return;
            }
        }

        if !self.viewer.hide_ui {
            egui::TopBottomPanel::top("barra_visor").show(ctx, |ui| self.viewer_bar(ui, ctx));
            egui::TopBottomPanel::bottom("prueba_visor").show(ctx, |ui| self.test_panel(ui));
        }
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            self.canvas(ui);
            let rect = self.canvas_rect;
            let response = ui.interact(rect, ui.id().with("visor_mesa"), Sense::click_and_drag());
            if self.viewer.borderless && response.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if response.double_clicked() {
                self.viewer.hide_ui = !self.viewer.hide_ui;
            }
            response.context_menu(|ui| self.viewer_menu(ui, ctx));
        });
        if !self.viewer.hide_ui {
            if self.show_tracking {
                let mut open = true;
                egui::Window::new(tr("Rastreo facial")).open(&mut open).show(ctx, |ui| self.tracking_window(ui));
                self.show_tracking = open;
            }
            if self.show_console {
                let mut open = true;
                egui::Window::new(tr("Consola")).open(&mut open).default_size([520.0, 300.0]).show(ctx, |ui| self.console_window(ui));
                self.show_console = open;
            }
            self.manager_windows(ctx);
        }
    }

    fn viewer_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(crate::dec::dec("← Modelos")).clicked() {
                self.viewer_unload(false);
            }
            if let Some(path) = &self.viewer.current {
                ui.strong(stem(path));
            }
            ui.separator();
            self.backdrop_controls(ui, ctx);
            ui.separator();
            if ui.button(crate::dec::dec("Rastreo…")).clicked() {
                self.show_tracking = true;
            }
            if ui.button(crate::dec::dec("Consola")).clicked() {
                self.show_console = true;
            }
            if ui.button(crate::dec::dec("Ocultar interfaz (H)")).clicked() {
                self.viewer.hide_ui = true;
            }
        });
    }

    fn backdrop_controls(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let before = (self.backdrop, self.viewer.borderless, self.viewer.on_top);
        let label = |b: Backdrop| match b {
            Backdrop::Gray => tr("Gris"),
            Backdrop::Green => tr("Verde croma"),
            Backdrop::Blue => tr("Azul croma"),
            Backdrop::Alpha => tr("Transparente (alfa)"),
            Backdrop::Image => tr("Imagen"),
        };
        egui::ComboBox::from_label(tr("Fondo")).selected_text(label(self.backdrop)).show_ui(ui, |ui| {
            for b in [Backdrop::Gray, Backdrop::Green, Backdrop::Blue, Backdrop::Alpha, Backdrop::Image] {
                ui.selectable_value(&mut self.backdrop, b, label(b));
            }
        });
        if self.backdrop == Backdrop::Image {
            if self.backdrop_image.is_none() && !self.viewer.backdrop_path.is_empty() {
                let path = PathBuf::from(self.viewer.backdrop_path.clone());
                if let Err(e) = self.load_backdrop(ctx, &path) {
                    self.status = e;
                    self.viewer.backdrop_path.clear();
                }
            }
            if ui.button(crate::dec::dec("Elegir imagen…")).clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("Imagen", &["png", "jpg", "jpeg"]).pick_file() {
                    match self.load_backdrop(ctx, &path) {
                        Ok(()) => self.viewer.backdrop_path = path.to_string_lossy().into_owned(),
                        Err(e) => self.status = e,
                    }
                }
            }
            if self.backdrop_image.is_none() {
                ui.weak(tr("Falta elegir la imagen"));
            }
        }
        ui.menu_button(tr("Tamaño de ventana"), |ui| {
            for (name, size) in crate::app::CANVAS_PRESETS {
                if ui.button(name).clicked() {
                    ui.close_menu();
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(size[0], size[1])));
                    crate::app::save_canvas(size);
                }
            }
        });
        ui.checkbox(&mut self.viewer.borderless, tr("Sin bordes"));
        ui.checkbox(&mut self.viewer.on_top, tr("Siempre encima"));
        if before.1 != self.viewer.borderless {
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!self.viewer.borderless));
        }
        if before.2 != self.viewer.on_top {
            let level = if self.viewer.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
        }
        if before != (self.backdrop, self.viewer.borderless, self.viewer.on_top) {
            self.save_viewer_settings();
        }
    }

    /// Menú del clic derecho: sirve también con la interfaz oculta.
    fn viewer_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let hidden = self.viewer.hide_ui;
        if ui.button(if hidden { tr("Mostrar interfaz (H)") } else { tr("Ocultar interfaz (H)") }).clicked() {
            self.viewer.hide_ui = !hidden;
            ui.close_menu();
        }
        ui.separator();
        self.backdrop_controls(ui, ctx);
        ui.separator();
        if ui.button(crate::dec::dec("Calibrar")).clicked() {
            self.tracker.calibration.restart();
            ui.close_menu();
        }
        if ui.button(crate::dec::dec("Elegir otro modelo")).clicked() {
            ui.close_menu();
            self.viewer_unload(false);
        }
    }

    fn gallery(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.viewer.editor_alive {
                ui.colored_label(Color32::from_rgb(255, 200, 80), tr("El editor está abierto. Edita y guarda tranquilo: el visor no tiene ningún modelo cargado."));
            }
            if !self.viewer.message.is_empty() {
                ui.colored_label(Color32::from_rgb(240, 110, 110), self.viewer.message.clone());
            }
            if let Some(path) = self.viewer.unloaded.clone() {
                let label = trf!("Volver a abrir «{}»", stem(&path));
                if ui.add_enabled(!self.viewer.editor_alive, egui::Button::new(label)).clicked() {
                    self.viewer_open(path);
                    return;
                }
            }
            match self.gallery_cards(ctx, ui, false) {
                Pick::Add => self.viewer_pick(),
                Pick::Open(path) => self.viewer_open(path),
                _ => {}
            }
        });
    }

    /// Las tarjetas de modelos (recientes y «+»), iguales en el editor y en el visor.
    /// Con `with_new` añade también la tarjeta de crear un modelo nuevo.
    pub(crate) fn gallery_cards(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, with_new: bool) -> Pick {
            let entries = self.viewer.recent.clone();
        let (mut chosen, mut forgotten, mut add, mut new) = (None, None, false, false);
        let card = Vec2::new(150.0, 190.0);
        let per_row = ((ui.available_width() - 80.0) / (card.x + 40.0)).floor().max(1.0) as usize;
        let shown = (entries.len() + 1 + with_new as usize).min(per_row);
        let box_width = shown as f32 * (card.x + 40.0) + 40.0;
        let top = ((ui.available_height() - card.y - 140.0) * 0.4).max(10.0);
        ui.add_space(top);
        ui.vertical_centered(|ui| {
            egui::Frame::none()
                .stroke(egui::Stroke::new(1.0, Color32::from_gray(20)))
                .inner_margin(24.0)
                .show(ui, |ui| {
                    ui.set_width(box_width);
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(tr("Seleccione un modelo:")).size(26.0).strong());
                        ui.add_space(24.0);
                    });
                    egui::ScrollArea::vertical().max_height(ui.available_height().max(card.y + 20.0)).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(40.0, 28.0);
                            for entry in &entries {
                                let exists = Path::new(&entry.path).exists();
                                let texture = self.thumb_texture(ctx, &entry.path);
                                let (rect, response) = ui.allocate_exact_size(card, Sense::click());
                                let painter = ui.painter_at(rect);
                                let base = if response.hovered() { Color32::from_gray(255) } else { Color32::from_gray(236) };
                                painter.rect_filled(rect, 2.0, base);
                                let picture = Rect::from_min_size(rect.min, Vec2::new(card.x, card.x));
                                match texture {
                                    Some(t) => {
                                        let tint = if exists { Color32::WHITE } else { Color32::from_gray(120) };
                                        painter.image(t.id(), picture, Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)), tint);
                                    }
                                    None => {
                                        painter.text(picture.center(), egui::Align2::CENTER_CENTER, tr("sin miniatura"), egui::FontId::proportional(13.0), Color32::from_gray(90));
                                    }
                                }
                                painter.line_segment([picture.left_bottom(), picture.right_bottom()], egui::Stroke::new(1.0, Color32::from_gray(30)));
                                let days = recent::days_ago(now(), entry.opened);
                                let when = match days {
                                    0 => tr("Hoy"),
                                    1 => tr("Ayer"),
                                    n => trf!("Hace {} días", n),
                                };
                                let name = if exists { stem(&entry.path) } else { trf!("{} (no encontrado)", stem(&entry.path)) };
                                let font = egui::FontId::proportional(12.0);
                                painter.text(picture.left_bottom() + Vec2::new(6.0, 8.0), egui::Align2::LEFT_TOP, trf!("Nombre: {}", name), font.clone(), Color32::BLACK);
                                painter.text(picture.left_bottom() + Vec2::new(6.0, 24.0), egui::Align2::LEFT_TOP, trf!("Última vez: {}", when), font, Color32::BLACK);
                                let response = response.on_hover_text(entry.path.clone());
                                if response.clicked() && exists {
                                    chosen = Some(entry.path.clone());
                                }
                                response.context_menu(|ui| {
                                    if ui.button(crate::dec::dec("Quitar de la lista")).clicked() {
                                        forgotten = Some(entry.path.clone());
                                        ui.close_menu();
                                    }
                                });
                            }
                            if with_new {
                                let (rect, response) = ui.allocate_exact_size(card, Sense::click());
                                let painter = ui.painter_at(rect);
                                let base = if response.hovered() { Color32::from_gray(255) } else { Color32::from_gray(236) };
                                painter.rect_filled(rect, 2.0, base);
                                let picture = Rect::from_min_size(rect.min, Vec2::new(card.x, card.x));
                                // Una hoja en blanco con una esquina doblada.
                                let page = Rect::from_center_size(picture.center(), Vec2::new(card.x * 0.42, card.x * 0.56));
                                let ink = egui::Stroke::new(3.0, Color32::BLACK);
                                painter.rect_stroke(page, 2.0, ink);
                                for k in 1..4 {
                                    let y = page.top() + page.height() * (0.3 + 0.17 * k as f32);
                                    painter.line_segment([Pos2::new(page.left() + 12.0, y), Pos2::new(page.right() - 12.0, y)], egui::Stroke::new(2.0, Color32::from_gray(90)));
                                }
                                painter.line_segment([picture.left_bottom(), picture.right_bottom()], egui::Stroke::new(1.0, Color32::from_gray(30)));
                                painter.text(
                                    Pos2::new(rect.center().x, picture.bottom() + (card.y - card.x) * 0.5),
                                    egui::Align2::CENTER_CENTER,
                                    tr("Crear modelo nuevo"),
                                    egui::FontId::proportional(13.0),
                                    Color32::BLACK,
                                );
                                if response.clicked() {
                                    new = true;
                                }
                            }
                            // La tarjeta «+»: siempre está, y es la única la primera vez.
                            let (rect, response) = ui.allocate_exact_size(card, Sense::click());
                            let painter = ui.painter_at(rect);
                            let base = if response.hovered() { Color32::from_gray(255) } else { Color32::from_gray(236) };
                            painter.rect_filled(rect, 2.0, base);
                            let picture = Rect::from_min_size(rect.min, Vec2::new(card.x, card.x));
                            let (c, arm, thick) = (picture.center(), card.x * 0.22, card.x * 0.07);
                            painter.rect_filled(Rect::from_center_size(c, Vec2::new(arm * 2.0, thick)), 2.0, Color32::BLACK);
                            painter.rect_filled(Rect::from_center_size(c, Vec2::new(thick, arm * 2.0)), 2.0, Color32::BLACK);
                            painter.line_segment([picture.left_bottom(), picture.right_bottom()], egui::Stroke::new(1.0, Color32::from_gray(30)));
                            painter.text(
                                Pos2::new(rect.center().x, picture.bottom() + (card.y - card.x) * 0.5),
                                egui::Align2::CENTER_CENTER,
                                tr("Añadir modelo nuevo"),
                                egui::FontId::proportional(13.0),
                                Color32::BLACK,
                            );
                            if response.clicked() {
                                add = true;
                            }
                        });
                    });
                });
        });
            if let Some(path) = forgotten {
                recent::forget(&mut self.viewer.recent, &path);
                self.save_recent();
            }
            if new {
                Pick::New
            } else if add {
                Pick::Add
            } else if let Some(path) = chosen {
                Pick::Open(path)
            } else {
                Pick::None
            }
    }
}

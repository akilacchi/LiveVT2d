//! Gestión de los rastreadores: instalar, actualizar, borrar y buscar en carpetas.
use livevt2d::trf;
use livevt2d::i18n::tr;
use crate::app::App;
use crate::console::{self, installed_version, Latest, LicenseText, PACKAGES};
use crate::tracker::Source;
use eframe::egui::{self, Color32};
use livevt2d::scan;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

pub(crate) type Scan = Arc<Mutex<Option<Vec<(usize, PathBuf)>>>>;
pub(crate) type Cameras = Arc<Mutex<Option<Vec<(u32, String)>>>>;

/// Ventana con la licencia, antes de descargar o para leerla.
pub(crate) struct LicenseDialog {
    pub(crate) slot: usize,
    pub(crate) job: LicenseText,
    pub(crate) text: Option<Result<String, String>>,
    /// `true`: al aceptar empieza la descarga.
    pub(crate) accept: bool,
}

/// Cosas en segundo plano del gestor.
#[derive(Default)]
pub(crate) struct Jobs {
    pub(crate) check: Option<Latest>,
    pub(crate) scan: Option<Scan>,
    pub(crate) cameras: Option<Cameras>,
    pub(crate) license: Option<LicenseDialog>,
}

fn file_name(slot: usize) -> &'static str {
    PACKAGES[slot].exe
}

fn open_folder(path: &Path) {
    let dir = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
    let _ = Command::new(if cfg!(windows) { "explorer" } else { "xdg-open" }).arg(dir).spawn();
}

impl App {
    /// Recoge lo que terminó en segundo plano. Se llama en cada cuadro.
    /// Versión del ayudante de MediaPipe instalado por el programa (`None` si no lo está).
    pub(crate) fn mediapipe_installed(&self) -> Option<String> {
        let path = PathBuf::from(self.tracker.programs[1].trim().trim_matches('"'));
        let dir = self.managed_dir(1).filter(|_| path.is_file())?;
        Some(installed_version(dir.parent()?, 1).unwrap_or_else(|| "?".into()))
    }

    /// ¿Hay una versión de MediaPipe más nueva que la instalada?
    pub(crate) fn mediapipe_update(&self) -> Option<String> {
        let installed = self.mediapipe_installed()?;
        let latest = self.tracker.latest[1].clone()?;
        (installed != latest).then_some(latest)
    }

    pub(crate) fn tracker_jobs(&mut self, ctx: &egui::Context) {
        let t = &mut self.tracker;
        let mut busy = t.download.is_some();
        let finished = t.download.as_ref().and_then(|d| d.result.lock().ok().and_then(|mut r| r.take()).map(|r| (d.slot, r)));
        if let Some((slot, result)) = finished {
            t.download = None;
            match result {
                Ok((path, _)) => {
                    t.programs[slot] = path.to_string_lossy().into_owned();
                    t.error.clear();
                    t.cameras_tried = false;
                    t.cameras.clear();
                    t.save();
                    self.status = trf!("{} listo para iniciar.", PACKAGES[slot].title);
                }
                Err(e) => t.error = trf!("No se pudo descargar: {}", e),
            }
        }
        if let Some(job) = &t.jobs.check {
            busy = true;
            if let Some(tags) = job.lock().ok().and_then(|mut r| r.take()) {
                t.latest = tags;
                t.jobs.check = None;
            }
        }
        if let Some(job) = &t.jobs.scan {
            busy = true;
            if let Some(found) = job.lock().ok().and_then(|mut r| r.take()) {
                t.jobs.scan = None;
                let mut note = Vec::new();
                for slot in 0..2 {
                    let mine: Vec<&PathBuf> = found.iter().filter(|f| f.0 == slot).map(|f| &f.1).collect();
                    if let Some(first) = mine.first() {
                        t.programs[slot] = first.to_string_lossy().into_owned();
                        note.push(trf!("{}: {}{}", PACKAGES[slot].title, first.display(), if mine.len() > 1 { trf!(" (y {} más)", mine.len() - 1) } else { String::new() }));
                    }
                }
                t.scan_note = if note.is_empty() { "No se encontró ningún rastreador en esa carpeta.".into() } else { trf!("Encontrado: {}", note.join(" · ")) };
                t.cameras_tried = false;
                t.save();
            }
        }
        if let Some(job) = &t.jobs.cameras {
            busy = true;
            if let Some(list) = job.lock().ok().and_then(|mut r| r.take()) {
                t.jobs.cameras = None;
                t.cameras = list;
            }
        }
        if let Some(d) = &mut t.jobs.license {
            if d.text.is_none() {
                busy = true;
                d.text = d.job.lock().ok().and_then(|mut r| r.take());
            }
        }
        if busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
    }

    /// Programa que se usará para listar cámaras: el elegido o, si no, el otro.
    fn camera_program(&self) -> Option<(usize, PathBuf)> {
        let current = (self.tracker.source == Source::MediaPipe) as usize;
        [current, 1 - current].into_iter().map(|s| (s, PathBuf::from(self.tracker.programs[s].trim().trim_matches('"')))).find(|(_, p)| p.is_file())
    }

    /// Pregunta al rastreador los nombres de las cámaras.
    pub(crate) fn refresh_cameras(&mut self) {
        self.tracker.cameras_tried = true;
        let Some((slot, exe)) = self.camera_program() else { return };
        let job: Cameras = Arc::new(Mutex::new(None));
        let done = job.clone();
        std::thread::spawn(move || {
            let mut command = Command::new(&exe);
            if let Some(dir) = exe.parent() {
                command.current_dir(dir);
            }
            command.args(if slot == 0 { vec!["--list-cameras", "1"] } else { vec!["--list-cameras"] });
            console::quiet(&mut command).stdin(Stdio::null()).stderr(Stdio::null());
            let text = command.output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
            if let Ok(mut r) = done.lock() {
                *r = Some(scan::parse_cameras(&text));
            }
        });
        self.tracker.jobs.cameras = Some(job);
    }

    /// Lista de cámaras por nombre; sin lista, el número de siempre.
    pub(crate) fn camera_picker(&mut self, ui: &mut egui::Ui) {
        if self.tracker.cameras.is_empty() && !self.tracker.cameras_tried && self.tracker.jobs.cameras.is_none() {
            self.refresh_cameras();
        }
        let searching = self.tracker.jobs.cameras.is_some();
        ui.horizontal(|ui| {
            let list = self.tracker.cameras.clone();
            let mut camera = self.tracker.camera;
            if list.is_empty() {
                let mut number = camera as f32;
                ui.add(egui::DragValue::new(&mut number).prefix("Cámara número "));
                camera = number.clamp(0.0, 20.0).round() as u32;
            } else {
                let name = list.iter().find(|c| c.0 == camera).map_or(trf!("Cámara {} (no aparece)", camera), |c| c.1.clone());
                egui::ComboBox::from_id_salt("camara").selected_text(name).show_ui(ui, |ui| {
                    for (n, name) in &list {
                        ui.selectable_value(&mut camera, *n, trf!("{}: {}", n, name));
                    }
                });
            }
            self.tracker.camera = camera;
            if searching {
                ui.spinner();
            } else if ui.button(crate::dec::dec("Buscar cámaras")).on_hover_text(tr("Pregunta al rastreador qué cámaras ve")).clicked() {
                self.refresh_cameras();
            }
        });
        if self.tracker.cameras.is_empty() && !searching && self.tracker.cameras_tried {
            ui.label(tr("No se pudo leer la lista (¿rastreador sin instalar?). Se usa el número."));
        }
    }

    /// Dónde está el rastreador y si lo administra el programa.
    pub(crate) fn managed_dir(&self, slot: usize) -> Option<PathBuf> {
        let path = PathBuf::from(self.tracker.programs[slot].trim().trim_matches('"'));
        [console::install_root(), console::old_root()].into_iter().flatten().find_map(|root| {
            let first = path.strip_prefix(&root).ok()?.components().next()?.as_os_str().to_owned();
            Some(root.join(first))
        })
    }

    /// Pide la descarga: la primera vez muestra la licencia.
    pub(crate) fn request_download(&mut self, slot: usize) {
        if self.tracker.accepted[slot] {
            self.start_download(slot);
        } else {
            self.open_license(slot, true);
        }
    }

    fn open_license(&mut self, slot: usize, accept: bool) {
        let job = console::fetch_license(&self.tracker.console, slot);
        self.tracker.jobs.license = Some(LicenseDialog { slot, job, text: None, accept });
    }

    fn start_download(&mut self, slot: usize) {
        let Some(root) = console::install_root() else {
            self.tracker.error = "No hay dónde instalar el rastreador.".into();
            return;
        };
        // Un programa en marcha bloquea sus archivos.
        if self.tracker.child.is_some() {
            self.tracker.stop_program();
        }
        self.show_console = true;
        self.tracker.console.push(trf!("— Descarga de {} —", PACKAGES[slot].title));
        self.tracker.download = Some(console::start_download(&self.tracker.console, slot, root));
    }

    fn remove_tracker(&mut self, slot: usize) {
        let Some(dir) = self.managed_dir(slot) else { return };
        let ask = rfd::MessageDialog::new()
            .set_title(tr("Borrar rastreador"))
            .set_description(trf!("Se borrará la carpeta {} y todo lo que tiene dentro.", dir.display()))
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        if ask != rfd::MessageDialogResult::Yes {
            return;
        }
        self.tracker.stop_program();
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => {
                self.tracker.programs[slot].clear();
                self.tracker.cameras.clear();
                self.tracker.cameras_tried = false;
                self.tracker.save();
                self.status = trf!("{} borrado.", PACKAGES[slot].title);
            }
            Err(e) => self.tracker.error = format!("No se pudo borrar {}: {e}", dir.display()),
        }
    }

    fn start_scan(&mut self, dir: PathBuf) {
        self.tracker.scan_dir = dir.to_string_lossy().into_owned();
        self.tracker.scan_note = "Buscando…".into();
        let job: Scan = Arc::new(Mutex::new(None));
        let done = job.clone();
        std::thread::spawn(move || {
            let names = [file_name(0), file_name(1)];
            let found = scan::find_all(&dir, &names, 8);
            if let Ok(mut r) = done.lock() {
                *r = Some(found);
            }
        });
        self.tracker.jobs.scan = Some(job);
    }

    /// Las ventanas del gestor y de la licencia.
    pub(crate) fn manager_windows(&mut self, ctx: &egui::Context) {
        if self.tracker.manager {
            let mut open = true;
            egui::Window::new(tr("Rastreadores")).open(&mut open).default_width(460.0).show(ctx, |ui| self.manager_window(ui));
            self.tracker.manager = open;
        }
        if self.tracker.jobs.license.is_some() {
            let mut open = true;
            let mut choice = None;
            egui::Window::new(tr("Licencia")).open(&mut open).default_width(480.0).show(ctx, |ui| choice = self.license_window(ui));
            match choice {
                Some(true) => {
                    if let Some(d) = self.tracker.jobs.license.take() {
                        self.tracker.accepted[d.slot] = true;
                        self.tracker.save();
                        self.start_download(d.slot);
                    }
                }
                Some(false) => self.tracker.jobs.license = None,
                None if !open => self.tracker.jobs.license = None,
                None => {}
            }
        }
    }

    /// `Some(true)` = aceptó; `Some(false)` = cerró.
    fn license_window(&mut self, ui: &mut egui::Ui) -> Option<bool> {
        let d = self.tracker.jobs.license.as_ref()?;
        let package = &PACKAGES[d.slot];
        ui.strong(tr(package.title));
        ui.label(trf!("Licencia: {}", tr(package.license)));
        ui.label(tr(package.notice));
        ui.hyperlink_to("Abrir la página del proyecto", package.page);
        ui.separator();
        match &d.text {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Leyendo la licencia…"));
                });
            }
            Some(Err(e)) => {
                ui.colored_label(Color32::from_rgb(240, 110, 110), trf!("No se pudo leer la licencia ({}). Léela en la página del proyecto antes de aceptar.", e));
            }
            Some(Ok(text)) => {
                egui::ScrollArea::vertical().id_salt("licencia").max_height(240.0).auto_shrink([false, false]).show(ui, |ui| {
                    ui.monospace(text.clone());
                });
            }
        }
        ui.separator();
        let accept = d.accept;
        // Aunque no se pueda leer aquí, se puede aceptar tras leerla en la página.
        let ready = d.text.is_some();
        let mut choice = None;
        ui.horizontal(|ui| {
            if accept {
                ui.add_enabled_ui(ready, |ui| {
                    if ui.button(crate::dec::dec("Acepto y descargar")).clicked() {
                        choice = Some(true);
                    }
                });
                if ui.button(crate::dec::dec("Cancelar")).clicked() {
                    choice = Some(false);
                }
            } else if ui.button(crate::dec::dec("Cerrar")).clicked() {
                choice = Some(false);
            }
        });
        choice
    }

    fn manager_window(&mut self, ui: &mut egui::Ui) {
        let root = console::install_root();
        let downloading = self.tracker.download.as_ref().map(|d| d.slot);
        for slot in 0..2 {
            let package = &PACKAGES[slot];
            let path = PathBuf::from(self.tracker.programs[slot].trim().trim_matches('"'));
            let present = path.is_file();
            let managed = self.managed_dir(slot).filter(|_| present);
            let version = managed.as_ref().and_then(|d| d.parent().and_then(|root| installed_version(root, slot)));
            ui.group(|ui| {
                ui.strong(tr(package.title));
                if present {
                    ui.label(trf!("En: {}", path.display()));
                    if let Some(v) = &version {
                        ui.label(trf!("Versión instalada: {}", v));
                    } else if managed.is_none() {
                        ui.label(tr("Es una copia tuya (el programa no la administra)."));
                    }
                } else {
                    ui.label(tr("No instalado."));
                }
                if let (Some(latest), true) = (&self.tracker.latest[slot], managed.is_some()) {
                    if version.as_deref() != Some(latest.as_str()) {
                        ui.colored_label(Color32::from_rgb(230, 180, 60), trf!("Hay una versión nueva: {}", latest));
                    } else {
                        ui.label(tr("Está al día."));
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    if downloading == Some(slot) {
                        ui.spinner();
                        ui.label(tr("Descargando… (mira la consola)"));
                    } else {
                        let label = if managed.is_some() { "Actualizar" } else { "Descargar" };
                        if ui.button(tr(label)).clicked() {
                            self.request_download(slot);
                        }
                    }
                    if ui.button(crate::dec::dec("Elegir archivo…")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Programa", &["exe"]).pick_file() {
                            self.tracker.programs[slot] = p.to_string_lossy().into_owned();
                            self.tracker.cameras_tried = false;
                            self.tracker.save();
                        }
                    }
                    if present && ui.button(crate::dec::dec("Abrir carpeta")).clicked() {
                        open_folder(&path);
                    }
                    if managed.is_some() {
                        if ui.button(crate::dec::dec("Borrar (desinstalar)")).clicked() {
                            self.remove_tracker(slot);
                        }
                    } else if !self.tracker.programs[slot].is_empty() && ui.button(crate::dec::dec("Olvidar ruta")).clicked() {
                        self.tracker.programs[slot].clear();
                        self.tracker.save();
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(trf!("Licencia: {}", tr(package.license)));
                    if ui.small_button(tr("Leer")).clicked() {
                        self.open_license(slot, false);
                    }
                    ui.hyperlink_to("Página", package.page);
                });
            });
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if self.tracker.jobs.check.is_some() {
                ui.spinner();
                ui.label(tr("Buscando versiones nuevas…"));
            } else if ui.button(crate::dec::dec("Buscar actualizaciones")).clicked() {
                self.tracker.jobs.check = Some(console::start_check(&self.tracker.console));
            }
            if self.tracker.jobs.scan.is_some() {
                ui.spinner();
                ui.label(tr("Buscando en la carpeta…"));
            } else if ui.button(crate::dec::dec("Buscar en una carpeta…")).on_hover_text(tr("Revisa la carpeta y sus subcarpetas")).clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.start_scan(dir);
                }
            }
        });
        if !self.tracker.scan_note.is_empty() {
            ui.label(tr(&self.tracker.scan_note));
        }
        if let Some(root) = root {
            ui.horizontal_wrapped(|ui| {
                ui.label(trf!("Carpeta de instalación: {}", root.display()));
                if ui.small_button(tr("Abrir")).clicked() {
                    let _ = std::fs::create_dir_all(&root);
                    open_folder(&root);
                }
            });
        }
        ui.label(tr("Cada rastreador recuerda su propia ruta; al cambiar de uno a otro no hace falta elegirla de nuevo."));
    }
}

impl App {
    /// Resolución, cuadros por segundo y (OpenSeeFace) modelo: se aplican al iniciar.
    pub(crate) fn camera_quality(&mut self, ui: &mut egui::Ui, slot: usize) {
        const SIZES: [(u32, u32); 5] = [(320, 240), (640, 360), (640, 480), (1280, 720), (1920, 1080)];
        let t = &mut self.tracker;
        ui.horizontal(|ui| {
            ui.label(tr("Resolución"));
            egui::ComboBox::from_id_salt("resolucion").selected_text(format!("{}×{}", t.width, t.height)).show_ui(ui, |ui| {
                for (w, h) in SIZES {
                    if ui.selectable_label((t.width, t.height) == (w, h), format!("{w}×{h}")).clicked() {
                        (t.width, t.height) = (w, h);
                    }
                }
            });
            ui.label(tr("Cuadros/s"));
            egui::ComboBox::from_id_salt("fps_camara").selected_text(t.fps.to_string()).show_ui(ui, |ui| {
                for f in [15, 24, 30, 60] {
                    ui.selectable_value(&mut t.fps, f, f.to_string());
                }
            });
        });
        ui.label(tr("Menos resolución rastrea más rápido. Se aplica al iniciar el rastreador."));
        if slot == 0 {
            let name = |m: i32| match m {
                -9 => "De fábrica".to_string(),
                -1 => "-1 (el más rápido)".to_string(),
                3 => "3 (preciso)".to_string(),
                4 => "4 (preciso, guiños)".to_string(),
                m => m.to_string(),
            };
            ui.horizontal(|ui| {
                ui.label(tr("Modelo de OpenSeeFace"));
                egui::ComboBox::from_id_salt("modelo_osf").selected_text(name(t.osf_model)).show_ui(ui, |ui| {
                    for m in [-9, -1, 0, 1, 2, 3, 4] {
                        ui.selectable_value(&mut t.osf_model, m, name(m));
                    }
                });
            });
            ui.label(tr("Si va a pocos cuadros por segundo, prueba un modelo más bajo y menos resolución."));
        }
    }
}

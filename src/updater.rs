//! Búsqueda e instalación de versiones nuevas publicadas en GitHub.
use livevt2d::trf;
use livevt2d::i18n::tr;
use crate::app::{settings_file, App};
use crate::console::{run, Console};
use livevt2d::scan::find_file;
use eframe::egui;
use livevt2d::update;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

const API: &str = "https://api.github.com/repos/akilacchi/LiveVT2d/releases/latest";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
#[cfg(windows)]
const EXE: &str = "LiveVT2d.exe";
#[cfg(not(windows))]
const EXE: &str = "LiveVT2d";
#[cfg(windows)]
const VISOR_EXE: &str = "LiveVT2d-Visor.exe";
#[cfg(not(windows))]
const VISOR_EXE: &str = "LiveVT2d-Visor";

/// El visor instalado junto al editor (la carpeta por defecto), si existe.
pub(crate) fn visor_path() -> Option<PathBuf> {
    let mut exe = std::env::current_exe().ok()?;
    if exe.extension().is_some_and(|e| e == "old") {
        exe.set_extension("");
    }
    let path = exe.parent()?.join(VISOR_EXE);
    path.is_file().then_some(path)
}

/// Carpeta personal del usuario.
pub(crate) fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum State {
    Idle,
    Checking,
    UpToDate,
    Available { tag: String, url: String },
    Installing,
    Done(String),
    Failed(String),
}

#[derive(Clone)]
pub(crate) struct Updater {
    state: Arc<Mutex<State>>,
    /// Instalación del visor: 0 = nada, 1 = en curso, 2 = lista, 3 = falló.
    visor: Arc<Mutex<u8>>,
}

impl Updater {
    pub(crate) fn new() -> Updater {
        Updater { state: Arc::new(Mutex::new(State::Idle)), visor: Arc::new(Mutex::new(0)) }
    }

    pub(crate) fn get(&self) -> State {
        self.state.lock().map(|s| s.clone()).unwrap_or(State::Idle)
    }

    fn set(&self, state: State) {
        if let Ok(mut s) = self.state.lock() {
            *s = state;
        }
    }

    /// Pregunta a GitHub cuál es la última versión. En silencio, un fallo no molesta.
    pub(crate) fn check(&self, console: &Console, silent: bool) {
        if matches!(self.get(), State::Checking | State::Installing) {
            return;
        }
        self.set(State::Checking);
        let (me, log) = (self.clone(), console.clone());
        std::thread::spawn(move || match fetch_latest(&log) {
            Ok(Some((tag, url))) if update::newer(&tag, CURRENT) => me.set(State::Available { tag, url }),
            Ok(_) => me.set(State::UpToDate),
            Err(e) if silent => {
                log.push(trf!("(No se pudo buscar actualizaciones: {})", e));
                me.set(State::Idle);
            }
            Err(e) => me.set(State::Failed(e)),
        });
    }

    pub(crate) fn visor_state(&self) -> u8 {
        self.visor.lock().map(|v| *v).unwrap_or(0)
    }

    /// Descarga la última versión publicada y deja el visor junto al editor.
    pub(crate) fn install_visor(&self, console: &Console) {
        if self.visor_state() == 1 {
            return;
        }
        let set = |v: &Arc<Mutex<u8>>, n: u8| {
            if let Ok(mut s) = v.lock() {
                *s = n;
            }
        };
        set(&self.visor, 1);
        let (flag, log) = (self.visor.clone(), console.clone());
        std::thread::spawn(move || {
            let result = fetch_latest(&log)
                .and_then(|found| found.ok_or_else(|| tr("No hay ninguna versión publicada.")))
                .and_then(|(_, url)| install_visor_from(&log, &url));
            match result {
                Ok(()) => {
                    log.push(tr("Visor instalado."));
                    set(&flag, 2);
                }
                Err(e) => {
                    log.push(trf!("ERROR: {}", e));
                    set(&flag, 3);
                }
            }
        });
    }

    pub(crate) fn install(&self, console: &Console, tag: String, url: String) {
        self.set(State::Installing);
        let (me, log) = (self.clone(), console.clone());
        std::thread::spawn(move || match install(&log, &url) {
            Ok(()) => me.set(State::Done(tag)),
            Err(e) => {
                log.push(trf!("ERROR: {}", e));
                me.set(State::Failed(e));
            }
        });
    }
}

fn work_dir() -> Result<PathBuf, String> {
    let dir = settings_file("actualizacion").ok_or("No hay carpeta de ajustes.")?;
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear {}: {e}", dir.display()))?;
    Ok(dir)
}

fn fetch_latest(console: &Console) -> Result<Option<(String, String)>, String> {
    let dir = work_dir()?;
    let file = dir.join("release.json");
    run(console, Command::new("curl").args(["-fsSL", "-H", "User-Agent: LiveVT2d", "-o", &file.to_string_lossy(), API]))?;
    let json = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&dir);
    let (Some(tag), Some(url)) = (update::json_string(&json, "tag_name"), update::zip_link(&json)) else {
        return Ok(None);
    };
    Ok(Some((tag, url)))
}

/// Baja y descomprime el paquete publicado; devuelve (carpeta de trabajo, archivos).
fn fetch_package(console: &Console, url: &str) -> Result<(PathBuf, PathBuf), String> {
    let dir = work_dir()?;
    let (zip, files) = (dir.join("paquete.zip"), dir.join("archivos"));
    std::fs::create_dir_all(&files).map_err(|e| e.to_string())?;
    console.push(trf!("Descargando {}", url));
    run(console, Command::new("curl").args(["-fsSL", "-o", &zip.to_string_lossy(), url]))?;
    console.push(tr("Descomprimiendo…"));
    run(console, Command::new("tar").args(["-xf", &zip.to_string_lossy(), "-C", &files.to_string_lossy()]))?;
    Ok((dir, files))
}

fn install_visor_from(console: &Console, url: &str) -> Result<(), String> {
    let (dir, files) = fetch_package(console, url)?;
    let new = find_file(&files, VISOR_EXE).ok_or_else(|| trf!("El paquete no contiene {}.", VISOR_EXE))?;
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let target = current.parent().ok_or("No se encontró la carpeta del programa.")?.join(VISOR_EXE);
    std::fs::copy(&new, &target).map_err(|e| trf!("No se pudo copiar el visor a {}: {}", target.display(), e))?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

fn install(console: &Console, url: &str) -> Result<(), String> {
    let (dir, files) = fetch_package(console, url)?;
    let new = find_file(&files, EXE).ok_or_else(|| trf!("El paquete no contiene {}.", EXE))?;
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    // Un programa en marcha no se puede sobrescribir, pero sí renombrar.
    let old = old_path(&current);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&current, &old).map_err(|e| trf!("No se pudo apartar el programa actual: {}", e))?;
    if let Err(e) = std::fs::copy(&new, &current) {
        let _ = std::fs::rename(&old, &current);
        return Err(trf!("No se pudo copiar la versión nueva: {}", e));
    }
    // El visor viaja en el mismo paquete: se pone al lado del editor.
    if let (Some(visor), Some(folder)) = (find_file(&files, "LiveVT2d-Visor.exe"), current.parent()) {
        let target = folder.join("LiveVT2d-Visor.exe");
        let old = old_path(&target);
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(&target, &old);
        if std::fs::copy(&visor, &target).is_err() {
            let _ = std::fs::rename(&old, &target);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    console.push(tr("Actualización instalada. Reinicia LiveVT2d."));
    Ok(())
}

fn old_path(current: &std::path::Path) -> PathBuf {
    let mut name = current.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".old");
    current.with_file_name(name)
}

/// Abre otra copia del programa ya actualizado; la actual debe cerrarse enseguida.
pub(crate) fn relaunch() -> bool {
    let Ok(mut exe) = std::env::current_exe() else { return false };
    // Tras actualizar, el programa en marcha se llama «….old»: el nuevo ocupa el nombre original.
    if exe.extension().is_some_and(|e| e == "old") {
        exe.set_extension("");
    }
    // La copia nueva espera un momento para que esta termine de guardar sus ajustes.
    Command::new(exe).arg("--tras-actualizar").spawn().is_ok()
}

/// Borra el programa viejo que dejó una actualización anterior.
pub(crate) fn clean_old() {
    if let Ok(current) = std::env::current_exe() {
        let _ = std::fs::remove_file(old_path(&current));
        if let Some(folder) = current.parent() {
            let _ = std::fs::remove_file(old_path(&folder.join("LiveVT2d-Visor.exe")));
        }
    }
}

impl App {
    /// Menú Ayuda; la primera vez, busca versiones nuevas sin hacer ruido.
    /// Ventana de ayuda según la pestaña y la herramienta elegidas (F1 la abre y cierra).
    pub(crate) fn help_window(&mut self, ctx: &eframe::egui::Context) {
        if ctx.input(|i| i.key_pressed(eframe::egui::Key::F1)) {
            self.help_open = !self.help_open;
        }
        if !self.help_open {
            return;
        }
        use crate::app::{Tab, Tool};
        let tab = match self.tab {
            Tab::Layers => "tab:layers",
            Tab::Props => "tab:props",
            Tab::Variations => "tab:variations",
            Tab::Expressions => "tab:expressions",
            Tab::Bones => "tab:bones",
            Tab::Parallax => "tab:parallax",
            Tab::Tracking => "tab:tracking",
        };
        let tool = match self.tool {
            Tool::Select => "tool:select",
            Tool::Anchor => "tool:anchor",
            Tool::Chain => "tool:chain",
            Tool::Physics => "tool:physics",
            Tool::Pen => "tool:pen",
            Tool::Deform => "tool:deform",
            Tool::Magic => "tool:magic",
        };
        let spanish = livevt2d::i18n::language() == livevt2d::i18n::Language::Es;
        let mut open = true;
        eframe::egui::Window::new(tr("Ayuda")).open(&mut open).default_width(420.0).show(ctx, |ui| {
            if !spanish {
                ui.weak(tr("Esta ayuda está solo en español e inglés."));
            }
            eframe::egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                for key in [tab, tool] {
                    if let Some((title, body)) = livevt2d::ayuda::entry(key, spanish) {
                        ui.heading(format!("{} — {}", if key == tab { tr("Pestaña") } else { tr("Herramienta") }, title));
                        ui.label(body);
                        ui.separator();
                    }
                }
            });
        });
        self.help_open = open;
    }

    pub(crate) fn help_menu(&mut self, ui: &mut egui::Ui) {
        if !self.update_started {
            self.update_started = true;
            clean_old();
            self.updater.check(&self.tracker.console, true);
        }
        let state = self.updater.get();
        if let (State::Available { tag, .. }, false) = (&state, self.update_notified) {
            self.update_notified = true;
            self.status = trf!("Hay una versión nueva ({}). Ayuda > Actualizar.", tag);
        }
        if let (State::Done(tag), false) = (&state, self.update_done_notified) {
            self.update_done_notified = true;
            self.status = trf!("Actualizado a {}. Cierra y vuelve a abrir LiveVT2d.", tag);
            self.restart_asked = Some(tag.clone());
        }
        // Aviso de MediaPipe: se busca una vez al empezar si está instalado.
        if !self.mp_check_started && self.mediapipe_installed().is_some() {
            self.mp_check_started = true;
            if self.tracker.jobs.check.is_none() {
                self.tracker.jobs.check = Some(crate::console::start_check(&self.tracker.console));
            }
        }
        if let (Some(latest), false) = (self.mediapipe_update(), self.mp_notified) {
            self.mp_notified = true;
            self.status = trf!("Hay una versión nueva del ayudante de MediaPipe ({}). Ayuda > Actualizar MediaPipe.", latest);
        }
        ui.menu_button(tr("Ayuda"), |ui| {
            ui.label(trf!("LiveVT2d {}", CURRENT));
            if ui.button(crate::dec::dec("Ayuda de esta pestaña y herramienta (F1)")).clicked() {
                self.help_open = true;
                ui.close_menu();
            }
            self.shortcut_button(ui);
            ui.separator();
            self.mediapipe_help(ui);
            ui.separator();
            self.visor_help(ui);
            ui.separator();
            match &state {
                State::Available { tag, url } => {
                    if ui.button(trf!("Actualizar a {}", tag)).clicked() {
                        ui.close_menu();
                        self.show_console = true;
                        self.updater.install(&self.tracker.console, tag.clone(), url.clone());
                    }
                }
                State::Checking => {
                    ui.label(tr("Buscando actualizaciones…"));
                }
                State::Installing => {
                    ui.label(tr("Instalando… (mira la consola)"));
                }
                State::Done(tag) => {
                    ui.label(trf!("Ya está la {}: reinicia el programa.", tag));
                }
                other => {
                    match other {
                        State::UpToDate => ui.label(tr("Tienes la última versión.")),
                        State::Failed(e) => ui.label(trf!("No se pudo: {}", e)),
                        _ => ui.label(tr("")),
                    };
                    if ui.button(crate::dec::dec("Buscar actualizaciones")).clicked() {
                        self.update_notified = false;
                        self.updater.check(&self.tracker.console, false);
                    }
                }
            }
        });
    }

    /// Ayuda > Visor: instalar, acceso directo.
    fn visor_help(&mut self, ui: &mut egui::Ui) {
        match visor_path() {
            Some(path) => {
                ui.label(tr("Visor: instalado"));
                if ui.button(crate::dec::dec("Crear acceso directo al visor")).clicked() {
                    ui.close_menu();
                    self.shortcut_to_visor(&path);
                }
            }
            None if self.updater.visor_state() == 1 => {
                ui.label(tr("Instalando el visor… (mira la consola)"));
            }
            None => {
                ui.label(tr("Visor: no instalado"));
                if ui.button(crate::dec::dec("Instalar visor")).clicked() {
                    ui.close_menu();
                    self.show_console = true;
                    self.updater.install_visor(&self.tracker.console);
                }
            }
        }
    }

    /// Acceso directo en el escritorio (Windows).
    fn shortcut_to_visor(&mut self, visor: &std::path::Path) {
        let quote = |p: &std::path::Path| p.to_string_lossy().replace('\'', "''");
        let folder = visor.parent().map(|p| quote(p)).unwrap_or_default();
        let script = format!(
            "$d=[Environment]::GetFolderPath('Desktop'); $s=(New-Object -ComObject WScript.Shell).CreateShortcut(\"$d\\LiveVT2d Visor.lnk\"); \
             $s.TargetPath='{}'; $s.WorkingDirectory='{}'; $s.Save()",
            quote(visor),
            folder
        );
        self.show_console = true;
        let ok = run(&self.tracker.console, Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script])).is_ok();
        self.status = if ok { tr("Acceso directo creado en el escritorio.") } else { tr("No se pudo crear el acceso directo.") };
    }

    /// Guarda el modelo (o lo deja en una carpeta temporal si aún no tiene archivo) y abre el visor con él.
    pub(crate) fn open_in_viewer(&mut self) {
        let Some(visor) = visor_path() else {
            self.status = tr("El visor no está instalado (Ayuda > Instalar visor).");
            return;
        };
        let path = match self.path.clone() {
            Some(p) => {
                self.write_project(&p, true);
                p
            }
            None => {
                let Some(dir) = home_dir().map(|h| h.join("LiveVT2d").join("Temporal")) else {
                    self.status = tr("No se encontró la carpeta personal.");
                    return;
                };
                let _ = std::fs::create_dir_all(&dir);
                let p = dir.join("Modelo temporal.livevt");
                self.write_project(&p, false);
                p
            }
        };
        match Command::new(visor).arg(&path).arg("--desde-editor").spawn() {
            Ok(_) => self.status = trf!("Abierto en el visor: {}", path.display()),
            Err(e) => self.status = trf!("No se pudo abrir el visor: {}", e),
        }
    }

    /// Ayuda > MediaPipe: versión instalada, buscar y actualizar.
    fn mediapipe_help(&mut self, ui: &mut eframe::egui::Ui) {
        let installed = self.mediapipe_installed();
        match &installed {
            Some(v) => ui.label(trf!("MediaPipe: {}", v)),
            None => ui.label(tr("MediaPipe: no instalado")),
        };
        if self.tracker.jobs.check.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Buscando actualizaciones de MediaPipe…"));
            });
        } else if let Some(latest) = self.mediapipe_update() {
            if ui.button(format!("{} {latest}", tr("Actualizar MediaPipe a"))).clicked() {
                ui.close_menu();
                self.mp_notified = true;
                self.request_download(1);
            }
        } else {
            let found = installed.is_some() && self.tracker.latest[1].is_some();
            if found {
                ui.label(tr("MediaPipe está al día."));
            }
            if ui.button(crate::dec::dec("Buscar actualización de MediaPipe")).clicked() {
                self.mp_notified = false;
                self.tracker.jobs.check = Some(crate::console::start_check(&self.tracker.console));
            }
        }
    }
}

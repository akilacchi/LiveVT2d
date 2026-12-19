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
}

impl Updater {
    pub(crate) fn new() -> Updater {
        Updater { state: Arc::new(Mutex::new(State::Idle)) }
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

fn install(console: &Console, url: &str) -> Result<(), String> {
    let dir = work_dir()?;
    let (zip, files) = (dir.join("paquete.zip"), dir.join("archivos"));
    std::fs::create_dir_all(&files).map_err(|e| e.to_string())?;
    console.push(trf!("Descargando {}", url));
    run(console, Command::new("curl").args(["-fsSL", "-o", &zip.to_string_lossy(), url]))?;
    console.push(tr("Descomprimiendo…"));
    run(console, Command::new("tar").args(["-xf", &zip.to_string_lossy(), "-C", &files.to_string_lossy()]))?;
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
            self.shortcut_button(ui);
            ui.separator();
            self.mediapipe_help(ui);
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
                    if ui.button(tr("Buscar actualizaciones")).clicked() {
                        self.update_notified = false;
                        self.updater.check(&self.tracker.console, false);
                    }
                }
            }
        });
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
            if ui.button(tr("Buscar actualización de MediaPipe")).clicked() {
                self.mp_notified = false;
                self.tracker.jobs.check = Some(crate::console::start_check(&self.tracker.console));
            }
        }
    }
}

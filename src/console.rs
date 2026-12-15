//! Consola interna: recoge lo que escriben los programas externos y descarga
//! los rastreadores sin abrir ventanas de terminal.
use crate::app::settings_file;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

const MAX_LINES: usize = 500;

/// Líneas de texto compartidas entre hilos; también se guardan en un archivo.
#[derive(Clone, Default)]
pub(crate) struct Console {
    lines: Arc<Mutex<Vec<String>>>,
    file: Arc<Mutex<Option<std::fs::File>>>,
}

impl Console {
    pub(crate) fn push(&self, text: impl Into<String>) {
        let text = text.into();
        if let Ok(mut file) = self.file.lock() {
            if let Some(f) = file.as_mut() {
                let _ = writeln!(f, "{text}");
            }
        }
        if let Ok(mut lines) = self.lines.lock() {
            lines.push(text);
            if lines.len() > MAX_LINES {
                lines.remove(0);
            }
        }
    }

    pub(crate) fn lines(&self) -> Vec<String> {
        self.lines.lock().map(|l| l.clone()).unwrap_or_default()
    }

    pub(crate) fn clear(&self) {
        if let Ok(mut lines) = self.lines.lock() {
            lines.clear();
        }
    }

    /// Empieza un archivo nuevo para lo que escriba el programa que se va a lanzar.
    pub(crate) fn restart_log(&self) {
        let file = log_file().and_then(|p| {
            std::fs::create_dir_all(p.parent()?).ok()?;
            std::fs::File::create(p).ok()
        });
        if let Ok(mut slot) = self.file.lock() {
            *slot = file;
        }
    }

    /// Lee un flujo línea a línea en un hilo, hasta que se cierre.
    pub(crate) fn watch(&self, stream: impl Read + Send + 'static) -> std::thread::JoinHandle<()> {
        let console = self.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stream).split(b'\n').map_while(Result::ok) {
                let text = String::from_utf8_lossy(&line).replace('\r', "\n");
                for part in text.lines().filter(|l| !l.trim().is_empty()) {
                    console.push(part.to_string());
                }
            }
        })
    }
}

pub(crate) fn log_file() -> Option<PathBuf> {
    settings_file("rastreador.log")
}

/// Evita que Windows abra una ventana de terminal para el programa.
pub(crate) fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

/// Ejecuta un programa auxiliar mostrando su salida en la consola.
fn run(console: &Console, command: &mut Command) -> Result<(), String> {
    quiet(command).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|e| format!("No se pudo ejecutar {:?}: {e}", command.get_program()))?;
    let watchers: Vec<_> = [
        child.stdout.take().map(|s| console.watch(s)),
        child.stderr.take().map(|s| console.watch(s)),
    ]
    .into_iter()
    .flatten()
    .collect();
    let status = child.wait().map_err(|e| e.to_string())?;
    for w in watchers {
        let _ = w.join();
    }
    if status.success() { Ok(()) } else { Err(format!("{:?} terminó con error ({status})", command.get_program())) }
}

/// Primer enlace a un .zip que aparece en la respuesta de la API de GitHub.
pub(crate) fn zip_link(json: &str) -> Option<String> {
    let key = "\"browser_download_url\"";
    let mut rest = json;
    while let Some(i) = rest.find(key) {
        rest = &rest[i + key.len()..];
        let start = rest.find('"')? + 1;
        let end = start + rest[start..].find('"')?;
        let url = &rest[start..end];
        if url.to_lowercase().ends_with(".zip") {
            return Some(url.to_string());
        }
        rest = &rest[end..];
    }
    None
}

/// Busca un archivo por nombre dentro de una carpeta.
pub(crate) fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_file(&path, name) {
                return Some(found);
            }
        } else if path.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name)) {
            return Some(path);
        }
    }
    None
}

/// Qué se descarga y de dónde. Siempre del último «release» del repositorio.
pub(crate) struct Package {
    pub(crate) api: &'static str,
    pub(crate) folder: &'static str,
    pub(crate) exe: &'static str,
}

pub(crate) const PACKAGES: [Package; 2] = [
    Package {
        api: "https://api.github.com/repos/emilianavt/OpenSeeFace/releases/latest",
        folder: "OpenSeeFace",
        exe: "facetracker.exe",
    },
    Package {
        api: "https://api.github.com/repos/akilacchi/LiveVT2d/releases/tags/ayudante",
        folder: "MediaPipe",
        exe: "LiveVT2d-mediapipe.exe",
    },
];

/// Descarga en segundo plano; el resultado aparece en `result`.
pub(crate) struct Download {
    pub(crate) slot: usize,
    pub(crate) result: Arc<Mutex<Option<Result<PathBuf, String>>>>,
}

pub(crate) fn start_download(console: &Console, slot: usize) -> Download {
    let result = Arc::new(Mutex::new(None));
    let (done, log) = (result.clone(), console.clone());
    std::thread::spawn(move || {
        let outcome = download(&log, &PACKAGES[slot]);
        if let Err(e) = &outcome {
            log.push(format!("ERROR: {e}"));
        }
        if let Ok(mut r) = done.lock() {
            *r = Some(outcome);
        }
    });
    Download { slot, result }
}

fn download(console: &Console, package: &Package) -> Result<PathBuf, String> {
    let base = settings_file("rastreadores").ok_or("No hay carpeta de ajustes.")?.join(package.folder);
    let files = base.join("archivos");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&files).map_err(|e| format!("No se pudo crear {}: {e}", base.display()))?;
    let (info, zip) = (base.join("release.json"), base.join("paquete.zip"));
    let text = |p: &Path| p.to_string_lossy().into_owned();

    console.push(format!("Buscando {} en GitHub…", package.folder));
    run(console, Command::new("curl").args(["-fsSL", "-H", "User-Agent: LiveVT2d", "-o", &text(&info), package.api]))
        .map_err(|e| format!("{e}. Si es el ayudante de MediaPipe, ¿ya se publicó el «release» ayudante en el repositorio?"))?;
    let json = std::fs::read_to_string(&info).map_err(|e| e.to_string())?;
    let url = zip_link(&json).ok_or("El release no tiene ningún archivo .zip.")?;

    console.push(format!("Descargando {url}"));
    console.push("Puede tardar unos minutos (MediaPipe pesa cientos de MB)…");
    run(console, Command::new("curl").args(["-fsSL", "-o", &text(&zip), &url]))?;

    console.push("Descomprimiendo…");
    run(console, Command::new("tar").args(["-xf", &text(&zip), "-C", &text(&files)]))?;
    let _ = std::fs::remove_file(&zip);
    let _ = std::fs::remove_file(&info);

    let exe = find_file(&files, package.exe).ok_or_else(|| format!("El paquete no contiene {}.", package.exe))?;
    console.push(format!("Listo: {}", exe.display()));
    Ok(exe)
}

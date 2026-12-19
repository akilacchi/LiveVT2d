//! Consola interna: recoge lo que escriben los programas externos y descarga
//! los rastreadores sin abrir ventanas de terminal.
use livevt2d::i18n::tr;
use livevt2d::trf;
use crate::app::settings_file;
use livevt2d::scan::find_file;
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
pub(crate) fn run(console: &Console, command: &mut Command) -> Result<(), String> {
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

/// Como `run`, pero sin escribir nada en la consola (para intentos que pueden fallar).
pub(crate) fn run_silent(command: &mut Command) -> bool {
    quiet(command).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.status().map(|s| s.success()).unwrap_or(false)
}

/// Carpeta donde se instalan los rastreadores: junto al programa si se puede
/// escribir ahí, y si no, en los ajustes del usuario.
pub(crate) fn install_root() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("rastreadores")));
    let writable = |dir: &Path| {
        std::fs::create_dir_all(dir).is_ok() && {
            let probe = dir.join(".prueba");
            let ok = std::fs::write(&probe, b"").is_ok();
            let _ = std::fs::remove_file(probe);
            ok
        }
    };
    beside.filter(|d| writable(d)).or_else(|| settings_file("rastreadores"))
}

/// Carpeta que usaban las versiones anteriores.
pub(crate) fn old_root() -> Option<PathBuf> {
    settings_file("rastreadores")
}

/// Qué se descarga y de dónde. Siempre del último «release» del repositorio.
pub(crate) struct Package {
    pub(crate) title: &'static str,
    pub(crate) api: &'static str,
    pub(crate) folder: &'static str,
    pub(crate) exe: &'static str,
    /// Nombre corto de la licencia y dónde leerla completa.
    pub(crate) license: &'static str,
    pub(crate) license_raw: &'static [&'static str],
    pub(crate) page: &'static str,
    /// Lo que se muestra además del texto de la licencia.
    pub(crate) notice: &'static str,
    /// Archivo de texto con el número de versión, si el release no lo lleva en su etiqueta.
    pub(crate) version_url: Option<&'static str>,
}

pub(crate) const PACKAGES: [Package; 2] = [
    Package {
        title: "OpenSeeFace",
        api: "https://api.github.com/repos/emilianavt/OpenSeeFace/releases/latest",
        folder: "OpenSeeFace",
        exe: "facetracker.exe",
        license: "BSD de 2 cláusulas",
        license_raw: &[
            "https://raw.githubusercontent.com/emilianavt/OpenSeeFace/master/LICENSE",
            "https://raw.githubusercontent.com/emilianavt/OpenSeeFace/HEAD/LICENSE",
        ],
        page: "https://github.com/emilianavt/OpenSeeFace",
        notice: "Programa de Emiliana (OpenSeeFace). Incluye además componentes de terceros con sus propias licencias; \
                 vienen en la carpeta «Licenses» del paquete y en https://github.com/emilianavt/OpenSeeFace/tree/master/Licenses.",
        version_url: None,
    },
    Package {
        title: "Ayudante MediaPipe",
        api: "https://api.github.com/repos/akilacchi/LiveVT2d/releases/tags/ayudante",
        folder: "MediaPipe",
        exe: "LiveVT2d-mediapipe.exe",
        license: "MIT (el ayudante) y licencias de terceros",
        license_raw: &[
            "https://raw.githubusercontent.com/akilacchi/LiveVT2d/HEAD/LICENSE",
            "https://raw.githubusercontent.com/akilacchi/LiveVT2d/HEAD/LICENSE.md",
            "https://raw.githubusercontent.com/akilacchi/LiveVT2d/HEAD/LICENSE.txt",
            "https://raw.githubusercontent.com/akilacchi/LiveVT2d/HEAD/LICENCE",
            "https://raw.githubusercontent.com/akilacchi/LiveVT2d/HEAD/COPYING",
        ],
        page: "https://github.com/akilacchi/LiveVT2d",
        notice: "El paquete incluye componentes de terceros con sus propias licencias, entre ellos MediaPipe y su modelo \
                 de cara, OpenCV (Apache 2.0), NumPy (BSD) y pygrabber (MIT). Los avisos completos vienen en el archivo \
                 AVISOS.txt del paquete.",
        version_url: Some("https://github.com/akilacchi/LiveVT2d/releases/download/ayudante/version.txt"),
    },
];

/// Descarga en segundo plano; el resultado (programa y versión) aparece en `result`.
pub(crate) struct Download {
    pub(crate) slot: usize,
    pub(crate) result: Arc<Mutex<Option<Result<(PathBuf, String), String>>>>,
}

pub(crate) fn start_download(console: &Console, slot: usize, root: PathBuf) -> Download {
    let result = Arc::new(Mutex::new(None));
    let (done, log) = (result.clone(), console.clone());
    std::thread::spawn(move || {
        let outcome = download(&log, &PACKAGES[slot], &root);
        if let Err(e) = &outcome {
            log.push(trf!("ERROR: {}", e));
        }
        if let Ok(mut r) = done.lock() {
            *r = Some(outcome);
        }
    });
    Download { slot, result }
}

/// Última versión publicada de cada paquete (o el error), en segundo plano.
pub(crate) type Latest = Arc<Mutex<Option<[Option<String>; 2]>>>;

pub(crate) fn start_check(console: &Console) -> Latest {
    let slot: Latest = Arc::new(Mutex::new(None));
    let (done, log) = (slot.clone(), console.clone());
    std::thread::spawn(move || {
        let mut tags: [Option<String>; 2] = [None, None];
        for (n, package) in PACKAGES.iter().enumerate() {
            let file = settings_file(&format!("version{n}.json"));
            let Some(file) = file else { continue };
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let url = package.version_url.unwrap_or(package.api);
            let fetched = run(&log, Command::new("curl").args(["-fsSL", "-H", "User-Agent: LiveVT2d", "-o", &file.to_string_lossy(), url]));
            if fetched.is_ok() {
                let text = std::fs::read_to_string(&file).ok();
                tags[n] = if package.version_url.is_some() {
                    text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty() && t.len() < 32 && !t.contains('<'))
                } else {
                    text.and_then(|j| livevt2d::update::json_string(&j, "tag_name"))
                };
            }
            let _ = std::fs::remove_file(&file);
        }
        if let Ok(mut r) = done.lock() {
            *r = Some(tags);
        }
    });
    slot
}

/// Texto de la licencia, leído de GitHub en segundo plano.
pub(crate) type LicenseText = Arc<Mutex<Option<Result<String, String>>>>;

pub(crate) fn fetch_license(console: &Console, slot: usize) -> LicenseText {
    let text: LicenseText = Arc::new(Mutex::new(None));
    let (done, log) = (text.clone(), console.clone());
    std::thread::spawn(move || {
        let outcome = (|| {
            let file = settings_file(&format!("licencia{slot}.txt")).ok_or("No hay carpeta de ajustes.")?;
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let mut last = String::from("sin dirección");
            let mut found = None;
            for url in PACKAGES[slot].license_raw {
                let _ = &log;
                match run_silent(Command::new("curl").args(["-fsSL", "-o", &file.to_string_lossy(), url])).then_some(()).ok_or_else(|| tr("No se encontró el texto de la licencia.")) {
                    Ok(_) => {
                        found = std::fs::read_to_string(&file).ok();
                        if found.is_some() {
                            break;
                        }
                    }
                    Err(e) => last = e,
                }
            }
            let _ = std::fs::remove_file(&file);
            found.ok_or(last)
        })();
        if let Ok(mut r) = done.lock() {
            *r = Some(outcome);
        }
    });
    text
}

fn download(console: &Console, package: &Package, root: &Path) -> Result<(PathBuf, String), String> {
    let base = root.join(package.folder);
    let work = base.join("_descarga");
    let files = work.join("archivos");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&files).map_err(|e| format!("No se pudo crear {}: {e}", work.display()))?;
    let (info, zip) = (work.join("release.json"), work.join("paquete.zip"));
    let text = |p: &Path| p.to_string_lossy().into_owned();

    console.push(trf!("Buscando {} en GitHub…", package.title));
    run(console, Command::new("curl").args(["-fsSL", "-H", "User-Agent: LiveVT2d", "-o", &text(&info), package.api]))
        .map_err(|e| trf!("{}. Si es el ayudante de MediaPipe, ¿ya se publicó el «release» ayudante en el repositorio?", e))?;
    let json = std::fs::read_to_string(&info).map_err(|e| e.to_string())?;
    let url = livevt2d::update::zip_link(&json).ok_or("El release no tiene ningún archivo .zip.")?;
    let mut tag = livevt2d::update::json_string(&json, "tag_name").unwrap_or_default();

    console.push(trf!("Descargando {}", url));
    console.push(tr("Puede tardar unos minutos (MediaPipe pesa cientos de MB)…"));
    run(console, Command::new("curl").args(["-fsSL", "-o", &text(&zip), &url]))?;

    console.push(tr("Descomprimiendo…"));
    run(console, Command::new("tar").args(["-xf", &text(&zip), "-C", &text(&files)]))?;
    let _ = std::fs::remove_file(&zip);
    find_file(&files, package.exe).ok_or_else(|| trf!("El paquete no contiene {}.", package.exe))?;
    // El ayudante de MediaPipe lleva su número de versión dentro del paquete (su etiqueta es siempre «ayudante»).
    if package.version_url.is_some() {
        if let Some(v) = find_file(&files, "version.txt").and_then(|p| std::fs::read_to_string(p).ok()) {
            if !v.trim().is_empty() {
                tag = v.trim().to_string();
            }
        }
    }

    // Todo bien: ahora sí se reemplaza lo anterior.
    let target = base.join("archivos");
    std::fs::remove_dir_all(&target).or_else(|e| if target.exists() { Err(e) } else { Ok(()) }).map_err(|e| {
        trf!("No se pudo reemplazar la versión anterior ({}). Detén el rastreador y vuelve a intentarlo.", e)
    })?;
    std::fs::rename(&files, &target).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&work);
    let _ = std::fs::write(base.join("version.txt"), &tag);
    // La licencia se guarda junto al programa.
    for url in package.license_raw {
        if run_silent(Command::new("curl").args(["-fsSL", "-o", &text(&base.join("LICENCIA.txt")), url])) {
            break;
        }
    }
    if !base.join("LICENCIA.txt").exists() {
        for name in ["LICENSE", "LICENSE.txt", "LICENCIA.txt"] {
            if let Some(f) = find_file(&target, name) {
                let _ = std::fs::copy(f, base.join("LICENCIA.txt"));
                break;
            }
        }
    }
    let exe = find_file(&target, package.exe).ok_or("No se encuentra el programa instalado.")?;
    console.push(trf!("Listo: {}", exe.display()));
    Ok((exe, tag))
}

/// Versión instalada en una carpeta de instalación.
pub(crate) fn installed_version(root: &Path, slot: usize) -> Option<String> {
    std::fs::read_to_string(root.join(PACKAGES[slot].folder).join("version.txt")).ok().map(|s| s.trim().to_string())
}

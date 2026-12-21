//! Rastreo facial: recibe datos de un programa externo y los aplica al modelo.
use livevt2d::trf;
use livevt2d::i18n::tr;
use crate::app::{settings_file, App};
use crate::console::{self, Console, Download};
use crate::manage::Jobs;
use livevt2d::scan;
use eframe::egui::{self, Color32};
use livevt2d::math::{v2, V2, Xf};
use livevt2d::model::{Role, Side};
use livevt2d::rig::{BoneKind, Preset};
use livevt2d::sim;
use livevt2d::tracking::{self, Calibration, Controls, Extremes, Outline, Recorder, Sample};
use std::net::UdpSocket;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Source {
    #[default]
    Off,
    OpenSeeFace,
    MediaPipe,
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Source::Off => "Ninguno",
            Source::OpenSeeFace => "OpenSeeFace",
            Source::MediaPipe => "MediaPipe",
        }
    }

    fn port(self) -> u16 {
        match self {
            Source::MediaPipe => 11574,
            _ => 11573,
        }
    }

    fn parse(self, data: &[u8]) -> Option<Sample> {
        match self {
            Source::Off => None,
            Source::OpenSeeFace => tracking::parse_openseeface(data),
            Source::MediaPipe => tracking::parse_helper(data),
        }
    }

    fn outline(self, data: &[u8]) -> Option<Outline> {
        match self {
            Source::Off => None,
            Source::OpenSeeFace => tracking::openseeface_outline(data),
            Source::MediaPipe => tracking::helper_outline(data),
        }
    }
}

pub(crate) struct Tracker {
    pub(crate) source: Source,
    /// Ejecutables de [OpenSeeFace, MediaPipe].
    pub(crate) programs: [String; 2],
    pub(crate) camera: u32,
    /// Resolución y cuadros por segundo que se piden a la cámara.
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: u32,
    /// Modelo de OpenSeeFace (-1 a 4); -9 = el de fábrica.
    pub(crate) osf_model: i32,
    /// El ayudante MediaPipe instalado no conoce las opciones de resolución (anterior a la 0.16).
    pub(crate) old_helper: bool,
    pub(crate) mirror: bool,
    /// 0 (inmediato) a 1 (muy suave).
    pub(crate) smoothing: f32,
    pub(crate) strength: f32,
    pub(crate) join_eyes: bool,
    /// Pedir al ayudante MediaPipe también los brazos.
    pub(crate) track_body: bool,
    pub(crate) preview: bool,
    /// Argumentos añadidos para `facetracker`.
    pub(crate) extra: String,
    pub(crate) outline: Option<Outline>,
    /// Segundos entre datos, promediados.
    pub(crate) interval: f32,
    pub(crate) socket: Option<UdpSocket>,
    pub(crate) child: Option<Child>,
    pub(crate) console: Console,
    pub(crate) download: Option<Download>,
    pub(crate) calibration: Calibration,
    /// Calibración avanzada: poses grabadas, la que se está grabando y la última medida.
    pub(crate) extremes: Extremes,
    pub(crate) recorder: Option<Recorder>,
    pub(crate) last_sample: Option<Sample>,
    /// Brazos de la persona, si el ayudante envía el cuerpo, y cuándo llegaron.
    pub(crate) body: Option<tracking::Body>,
    pub(crate) body_received: f64,
    /// Giro suavizado (brazo, antebrazo) de [izquierda, derecha] de la pantalla.
    pub(crate) arm_pose: [[f32; 2]; 2],
    pub(crate) arm_sides: Vec<(u32, bool)>,
    pub(crate) target: Controls,
    pub(crate) now: Controls,
    /// Vocal candidata y desde cuándo, para no cambiar de forma en cada cuadro.
    pub(crate) pending: (Option<u8>, f64),
    pub(crate) received: f64,
    pub(crate) error: String,
    /// Hay huesos movidos por el rastreo que habrá que soltar.
    pub(crate) driving: bool,
    pub(crate) cameras: Vec<(u32, String)>,
    pub(crate) cameras_tried: bool,
    pub(crate) latest: [Option<String>; 2],
    pub(crate) scan_dir: String,
    pub(crate) scan_note: String,
    /// Licencias ya aceptadas de [OpenSeeFace, MediaPipe].
    pub(crate) accepted: [bool; 2],
    pub(crate) manager: bool,
    pub(crate) jobs: Jobs,
}

impl Drop for Tracker {
    fn drop(&mut self) {
        self.stop_program();
    }
}

impl Tracker {
    pub(crate) fn load() -> Tracker {
        let mut t = Tracker {
            source: Source::Off,
            programs: Default::default(),
            camera: 0,
            width: 640,
            height: 480,
            fps: 30,
            osf_model: -9,
            old_helper: false,
            mirror: true,
            smoothing: 0.4,
            strength: 1.0,
            join_eyes: true,
            track_body: false,
            preview: false,
            extra: String::new(),
            outline: None,
            interval: 0.0,
            socket: None,
            child: None,
            console: Console::default(),
            download: None,
            calibration: Calibration::default(),
            extremes: Extremes::default(),
            recorder: None,
            last_sample: None,
            body: None,
            body_received: f64::NEG_INFINITY,
            arm_pose: [[0.0; 2]; 2],
            arm_sides: Vec::new(),
            target: Controls::default(),
            now: Controls::default(),
            pending: (None, 0.0),
            received: f64::NEG_INFINITY,
            error: String::new(),
            driving: false,
            cameras: Vec::new(),
            cameras_tried: false,
            latest: [None, None],
            scan_dir: String::new(),
            scan_note: String::new(),
            accepted: [false; 2],
            manager: false,
            jobs: Jobs::default(),
        };
        let text = settings_file("rastreo.txt").and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        let mut source = Source::Off;
        for line in text.lines() {
            match line.split_once('=') {
                Some(("fuente", "1")) => source = Source::OpenSeeFace,
                Some(("fuente", "2")) => source = Source::MediaPipe,
                Some(("openseeface", v)) => t.programs[0] = v.into(),
                Some(("mediapipe", v)) => t.programs[1] = v.into(),
                Some(("camara", v)) => t.camera = v.parse().unwrap_or(0),
                Some(("ancho", v)) => t.width = v.parse().unwrap_or(640),
                Some(("alto", v)) => t.height = v.parse().unwrap_or(480),
                Some(("fps", v)) => t.fps = v.parse().unwrap_or(30),
                Some(("modelo_osf", v)) => t.osf_model = v.parse().unwrap_or(-9),
                Some(("espejo", v)) => t.mirror = v == "1",
                Some(("suavizado", v)) => t.smoothing = v.parse().unwrap_or(0.4),
                Some(("intensidad", v)) => t.strength = v.parse().unwrap_or(1.0),
                Some(("ojos_juntos", v)) => t.join_eyes = v == "1",
                Some(("cuerpo", v)) => t.track_body = v == "1",
                Some(("ventana", v)) => t.preview = v == "1",
                Some(("extra", v)) => t.extra = v.into(),
                Some(("licencia0", v)) => t.accepted[0] = v == "1",
                Some(("licencia1", v)) => t.accepted[1] = v == "1",
                Some(("busqueda", v)) => t.scan_dir = v.into(),
                _ => {}
            }
        }
        t.extremes = settings_file("calibracion_avanzada.txt")
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|x| Extremes::from_text(&x))
            .unwrap_or_default();
        t.autodetect();
        t.select(source);
        t
    }

    /// Si falta la ruta de un rastreador, se busca en la carpeta de instalación.
    pub(crate) fn autodetect(&mut self) {
        for slot in 0..2 {
            if std::path::Path::new(self.programs[slot].trim().trim_matches('"')).is_file() {
                continue;
            }
            let found = [console::install_root(), console::old_root()]
                .into_iter()
                .flatten()
                .find_map(|root| scan::find_file(&root.join(console::PACKAGES[slot].folder), console::PACKAGES[slot].exe));
            if let Some(path) = found {
                self.programs[slot] = path.to_string_lossy().into_owned();
            }
        }
    }

    pub(crate) fn save(&self) {
        // Si no se puede escribir, los ajustes solo duran esta sesión.
        let Some(path) = settings_file("rastreo.txt") else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, self.settings());
    }

    pub(crate) fn save_extremes(&self) {
        let Some(path) = settings_file("calibracion_avanzada.txt") else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, self.extremes.to_text());
    }

    pub(crate) fn settings(&self) -> String {
        format!(
            "fuente={}\nopenseeface={}\nmediapipe={}\ncamara={}\nancho={}\nalto={}\nfps={}\nmodelo_osf={}\nespejo={}\nsuavizado={}\nintensidad={}\nojos_juntos={}\ncuerpo={}\nventana={}\nextra={}\nlicencia0={}\nlicencia1={}\nbusqueda={}\n",
            self.source as u8,
            self.programs[0],
            self.programs[1],
            self.camera,
            self.width,
            self.height,
            self.fps,
            self.osf_model,
            self.mirror as u8,
            self.smoothing,
            self.strength,
            self.join_eyes as u8,
            self.track_body as u8,
            self.preview as u8,
            self.extra,
            self.accepted[0] as u8,
            self.accepted[1] as u8,
            self.scan_dir
        )
    }

    fn select(&mut self, source: Source) {
        self.stop_program();
        self.source = source;
        self.socket = None;
        self.error.clear();
        self.received = f64::NEG_INFINITY;
        self.calibration.restart();
        self.target = Controls::default();
        self.now = Controls::default();
        self.outline = None;
        self.interval = 0.0;
        if source == Source::Off {
            return;
        }
        let bound = UdpSocket::bind(("127.0.0.1", source.port())).and_then(|s| s.set_nonblocking(true).map(|_| s));
        match bound {
            Ok(s) => self.socket = Some(s),
            Err(e) => self.error = format!("No se pudo usar el puerto {} ({e}). ¿Hay otro programa usándolo?", source.port()),
        }
    }

    /// ¿Hay un programa de rastreo elegido que se pueda iniciar solo?
    pub(crate) fn can_autostart(&self) -> bool {
        if self.source == Source::Off {
            return false;
        }
        let slot = (self.source == Source::MediaPipe) as usize;
        std::path::Path::new(self.programs[slot].trim().trim_matches('"')).is_file()
    }

    pub(crate) fn start_program(&mut self) {
        self.stop_program();
        let slot = (self.source == Source::MediaPipe) as usize;
        let mut path = PathBuf::from(self.programs[slot].trim().trim_matches('"'));
        // PyInstaller deja en `build` un .exe a medias; el que funciona está en `dist`.
        // El ejecutable completo lleva al lado la carpeta `_internal`.
        let complete = path.parent().is_some_and(|d| d.join("_internal").is_dir());
        if slot == 1 && !complete && path.components().any(|c| c.as_os_str() == "build") {
            let good: PathBuf = path.components().map(|c| if c.as_os_str() == "build" { "dist".as_ref() } else { c.as_os_str() }).collect();
            if !good.is_file() {
                self.error = "Ese archivo (carpeta build) está incompleto. Ejecuta construir.bat hasta que diga «Listo» y elige el de la carpeta dist.".into();
                return;
            }
            self.programs[slot] = good.to_string_lossy().into_owned();
            path = good;
        }
        let mut command = Command::new(&path);
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            command.current_dir(dir);
        }
        let (camera, port) = (self.camera.to_string(), self.source.port().to_string());
        match self.source {
            Source::OpenSeeFace => {
                command.args(["-c", &camera, "-i", "127.0.0.1", "-p", &port, "--silent", "1"]);
                command.args(["-W", &self.width.to_string(), "-H", &self.height.to_string(), "-F", &self.fps.to_string()]);
                if self.osf_model != -9 {
                    command.args(["--model", &self.osf_model.to_string()]);
                }
                if self.preview {
                    command.args(["-v", "1"]);
                }
                command.args(self.extra.split_whitespace());
            }
            _ => {
                command.args(["--camera", &camera, "--port", &port]);
                // Solo si se cambió: un ayudante descargado antes de la 0.16 no conoce estas opciones.
                if !self.old_helper && (self.width, self.height) != (640, 480) {
                    command.args(["--width", &self.width.to_string(), "--height", &self.height.to_string()]);
                }
                if !self.old_helper && self.fps != 30 {
                    command.args(["--fps", &self.fps.to_string()]);
                }
                if self.track_body && !self.old_helper {
                    command.arg("--body");
                }
                if !self.preview {
                    command.arg("--no-window");
                }
            }
        };
        // Lo que escriba el programa va a la consola interna y a un archivo.
        self.console.restart_log();
        console::quiet(&mut command).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        self.console.push(trf!("> {}", path.display()));
        match command.spawn() {
            Ok(mut child) => {
                if let Some(out) = child.stdout.take() {
                    self.console.watch(out);
                }
                if let Some(err) = child.stderr.take() {
                    self.console.watch(err);
                }
                self.child = Some(child);
                self.error.clear();
                self.calibration.restart();
                self.outline = None;
            }
            Err(e) => self.error = trf!("No se pudo abrir el programa: {}", e),
        }
    }

    pub(crate) fn stop_program(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// La malla de la cara tal como la ve la cámara.
    fn draw_outline(&self, ui: &mut egui::Ui, time: f64) {
        let (area, _) = ui.allocate_exact_size(egui::vec2(280.0, 210.0), egui::Sense::hover());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 4.0, Color32::BLACK);
        let fresh = time - self.received < 0.5;
        let Some(o) = self.outline.as_ref().filter(|o| fresh && o.size.x > 0.0 && o.size.y > 0.0) else {
            let text = if fresh { "Sin malla: vuelve a crear el ayudante" } else { "Sin imagen de la cara" };
            painter.text(area.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(14.0), Color32::GRAY);
            return;
        };
        let scale = (area.width() / o.size.x).min(area.height() / o.size.y);
        let size = egui::vec2(o.size.x * scale, o.size.y * scale);
        let corner = area.center() - size * 0.5;
        let at = |n: usize| {
            let p = o.points[n];
            let x = if self.mirror { o.size.x - p.x } else { p.x };
            corner + egui::vec2(x * scale, p.y * scale)
        };
        painter.rect_stroke(egui::Rect::from_min_size(corner, size), 0.0, egui::Stroke::new(1.0, Color32::GRAY));
        let line = egui::Stroke::new(1.5, Color32::from_rgb(90, 220, 140));
        for (path, closed) in tracking::OUTLINE {
            for pair in path.windows(2) {
                painter.line_segment([at(pair[0]), at(pair[1])], line);
            }
            if closed {
                painter.line_segment([at(path[path.len() - 1]), at(path[0])], line);
            }
        }
        for n in 0..o.points.len() {
            painter.circle_filled(at(n), if n >= 66 { 3.0 } else { 1.5 }, Color32::WHITE);
        }
    }

    /// Los brazos tal como los ve la cámara: hombro, codo y muñeca de cada lado.
    pub(crate) fn draw_body(&self, ui: &mut egui::Ui, time: f64) {
        let (area, _) = ui.allocate_exact_size(egui::vec2(280.0, 210.0), egui::Sense::hover());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 4.0, Color32::BLACK);
        let fresh = time - self.body_received < 0.5;
        let Some(body) = self.body.filter(|_| fresh) else {
            let text = if self.track_body { tr("Sin datos de brazos") } else { tr("Brazos desactivados") };
            painter.text(area.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(14.0), Color32::GRAY);
            return;
        };
        // El paquete trae píxeles de la imagen de la cámara.
        let (cw, ch) = (self.width.max(1) as f32, self.height.max(1) as f32);
        let scale = (area.width() / cw).min(area.height() / ch);
        let size = egui::vec2(cw * scale, ch * scale);
        let corner = area.center() - size * 0.5;
        painter.rect_stroke(egui::Rect::from_min_size(corner, size), 0.0, egui::Stroke::new(1.0, Color32::GRAY));
        let at = |p: livevt2d::math::V2| {
            let x = if self.mirror { cw - p.x } else { p.x };
            corner + egui::vec2(x * scale, p.y * scale)
        };
        let colors = [Color32::from_rgb(90, 200, 255), Color32::from_rgb(255, 170, 80)];
        for (n, arm) in body.arms.iter().enumerate() {
            let alpha = if body.seen[n] { 255 } else { 70 };
            let color = Color32::from_rgba_unmultiplied(colors[n].r(), colors[n].g(), colors[n].b(), alpha);
            let points = arm.map(at);
            painter.line_segment([points[0], points[1]], egui::Stroke::new(3.0, color));
            painter.line_segment([points[1], points[2]], egui::Stroke::new(3.0, color));
            for (k, point) in points.iter().enumerate() {
                painter.circle_filled(*point, if k == 2 { 6.0 } else { 4.0 }, color);
            }
        }
        painter.text(
            area.left_top() + egui::vec2(6.0, 4.0),
            egui::Align2::LEFT_TOP,
            trf!("Brazos vistos: {} / {}", body.seen[0] as u8, body.seen[1] as u8),
            egui::FontId::proportional(12.0),
            Color32::WHITE,
        );
    }

    fn status(&self, time: f64) -> (&'static str, Color32) {
        if self.source == Source::Off {
            ("apagado", Color32::GRAY)
        } else if time - self.received > 0.5 {
            ("esperando datos", Color32::from_rgb(230, 180, 60))
        } else if self.calibration.neutral.is_none() {
            ("calibrando: mira al frente, cara relajada", Color32::from_rgb(230, 180, 60))
        } else {
            ("siguiendo tu cara", Color32::from_rgb(90, 200, 110))
        }
    }
}

fn log_file() -> Option<PathBuf> {
    console::log_file()
}

/// Las últimas líneas que escribió el programa de rastreo.
fn log_tail() -> String {
    let text = log_file().and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(6)..].iter().map(|l| format!("\n{l}")).collect()
}

impl App {
    /// Lee lo que haya llegado y suaviza el movimiento.
    pub(crate) fn poll_tracking(&mut self, ctx: &egui::Context) {
        let (time, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.1)));
        let t = &mut self.tracker;
        let mut latest = None;
        let mut count = 0;
        if let Some(socket) = &t.socket {
            let mut buffer = [0u8; 65536];
            // El límite evita quedarse aquí si llegan datos sin parar.
            for _ in 0..200 {
                let Ok(n) = socket.recv(&mut buffer) else { break };
                if let Some(body) = tracking::parse_body(&buffer[..n]) {
                    t.body = Some(body);
                    t.body_received = time;
                    continue;
                }
                if let Some(sample) = t.source.parse(&buffer[..n]) {
                    latest = Some(sample);
                    t.outline = t.source.outline(&buffer[..n]);
                    count += 1;
                }
            }
            // Sin datos basta con mirar de vez en cuando.
            if time - t.received < 1.0 {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        if let Some(sample) = latest {
            let gap = ((time - t.received) / count as f64) as f32;
            if gap > 0.0 && gap < 1.0 {
                t.interval = if t.interval == 0.0 { gap } else { t.interval + (gap - t.interval) * 0.1 };
            }
            t.received = time;
            t.calibration.add(sample);
            t.last_sample = Some(sample);
            if let Some(rec) = t.recorder.as_mut() {
                if let Some(done) = rec.add(sample) {
                    let pose = rec.pose;
                    t.extremes.poses[pose] = Some(done);
                    t.recorder = None;
                    t.save_extremes();
                }
            }
            if let Some(neutral) = t.calibration.neutral {
                let scales = tracking::Scales::build(&neutral, &t.extremes);
                let mut c = tracking::amplify(tracking::controls_with(&sample, &neutral, &scales, t.mirror), t.strength);
                if t.join_eyes {
                    c.eyes = tracking::join_eyes(c.eyes);
                }
                t.target = c;
            }
        }
        if t.child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(Some(_)))) {
            t.child = None;
            let tail = log_tail();
            if t.source == Source::MediaPipe && !t.old_helper && tail.contains("unrecognized arguments") {
                // Ayudante anterior a la 0.16: se reintenta sin pedir resolución ni cuadros.
                t.old_helper = true;
                t.console.push(tr("El ayudante MediaPipe instalado es antiguo y no admite resolución; se inicia sin ella. Actualízalo desde Rastreadores para usarla."));
                t.start_program();
            } else {
                t.error = trf!("El programa de rastreo se cerró. Revisa la cámara y la ruta.{}", tail);
            }
        }
        let shape = t.now.shape;
        t.now = tracking::smooth(t.now, t.target, dt, tracking::response_time(t.smoothing, t.interval));
        if t.target.shape != t.pending.0 {
            t.pending = (t.target.shape, time);
        }
        t.now.shape = if time - t.pending.1 >= 0.08 { t.pending.0 } else { shape };
        self.live_face = (self.testing && time - t.received < 0.5 && t.calibration.neutral.is_some()).then_some(t.now);
        self.drive_bones();
        self.drive_arms(dt, time);
        self.tracker_jobs(ctx);
    }

    /// Brazos y manos: giran con los de la persona si el ayudante envía el cuerpo.
    fn drive_arms(&mut self, dt: f32, time: f64) {
        let fresh = self.testing && time - self.tracker.body_received < 0.5;
        let body = self.tracker.body.filter(|_| fresh);
        if body.is_some() && self.tracker.arm_sides.is_empty() {
            let rects = self.layer_rects();
            self.tracker.arm_sides = self
                .model
                .layers
                .iter()
                .filter(|l| matches!(self.model.effective(l.id).0, Role::Arm | Role::Hand))
                .map(|l| (l.id, self.model.screen_side(l.id, &rects) == Side::Right))
                .collect();
        }
        if body.is_none() {
            self.tracker.arm_sides.clear();
        }
        let mirror = self.tracker.mirror;
        for side in 0..2 {
            let goal = body.and_then(|b| tracking::arm_angles(&b, side == 1, mirror));
            let (up, fore) = goal.unwrap_or((0.0, 0.0));
            // Sin datos el brazo vuelve a su sitio con calma.
            let tau = if goal.is_some() { 0.06 } else { 0.4 };
            let pose = &mut self.tracker.arm_pose[side];
            pose[0] = tracking::ease_angle(pose[0], up, dt, tau);
            pose[1] = tracking::ease_angle(pose[1], fore, dt, tau);
        }
    }

    /// Gira un brazo (sobre el hombro) o una mano (sobre la muñeca, siguiendo al brazo).
    pub(crate) fn apply_arms(&self, id: u32, verts: &mut [V2]) {
        if !self.testing {
            return;
        }
        let (role, _) = self.model.effective(id);
        if !matches!(role, Role::Arm | Role::Hand) {
            return;
        }
        let Some(&(_, right)) = self.tracker.arm_sides.iter().find(|s| s.0 == id) else { return };
        let [up, fore] = self.tracker.arm_pose[right as usize];
        if up.abs() < 1e-3 && fore.abs() < 1e-3 {
            return;
        }
        let Some(l) = self.model.get(id) else { return };
        let own = self.world(id).apply(l.pivot);
        if role == Role::Arm {
            for v in verts.iter_mut() {
                *v = own + (*v - own).rot(up);
            }
            return;
        }
        // La mano cuelga del brazo: primero se mueve con él y después gira en la muñeca.
        let mut shoulder = None;
        let mut cur = l.parent.or(l.group);
        for _ in 0..8 {
            let Some(a) = cur.and_then(|c| self.model.get(c)) else { break };
            if self.model.effective(a.id).0 == Role::Arm && !a.is_group {
                shoulder = Some(self.world(a.id).apply(a.pivot));
                break;
            }
            cur = a.parent.or(a.group);
        }
        let wrist = shoulder.map_or(own, |s| s + (own - s).rot(up));
        for v in verts.iter_mut() {
            *v = wrist + (*v - own).rot(fore);
        }
    }

    /// Inclinación de la cabeza y cejas, a través de los huesos.
    fn drive_bones(&mut self) {
        let Some(c) = self.live_face else {
            if std::mem::take(&mut self.tracker.driving) {
                self.bone_values.clear();
            }
            self.contour_live.clear();
            return;
        };
        self.tracker.driving = true;
        self.bone_values.resize(self.model.bones.len(), 0.0);
        let rects = self.layer_rects();
        let side = if self.mirrored { -1.0 } else { 1.0 };
        // Puntos de la cara ahora y en reposo, para los contornos.
        let marks_now = self.tracker.outline.as_ref().and_then(|o| tracking::face_local(&o.points));
        if self.tracker.calibration.neutral.is_none() {
            self.marks_rest = None;
        } else if self.marks_rest.is_none() {
            self.marks_rest = marks_now.clone();
        }
        let mut live = vec![Vec::new(); self.model.bones.len()];
        for (n, bone) in self.model.bones.iter().enumerate() {
            if bone.kind != BoneKind::Contour {
                continue;
            }
            if let (Some(now), Some(rest)) = (&marks_now, &self.marks_rest) {
                live[n] = bone
                    .marks
                    .iter()
                    .map(|&m| {
                        let m = m as usize;
                        match (now.get(m), rest.get(m)) {
                            (Some(a), Some(b)) => v2(side * (a.x - b.x), a.y - b.y) * bone.scale,
                            _ => v2(0.0, 0.0),
                        }
                    })
                    .collect();
            }
        }
        self.contour_live = live;
        for (n, bone) in self.model.bones.iter().enumerate() {
            self.bone_values[n] = match bone.kind {
                BoneKind::Contour => {
                    if self.contour_live[n].is_empty() { 0.0 } else { 1.0 }
                }
                BoneKind::Head => (side * c.roll / bone.limit()).clamp(-1.0, 1.0),
                BoneKind::Brow => {
                    let [mut left, mut right] = c.brows;
                    if self.mirrored {
                        std::mem::swap(&mut left, &mut right);
                    }
                    match bone.layers.first().map(|&id| self.model.screen_side(id, &rects)) {
                        Some(Side::Left) => left,
                        Some(Side::Right) => right,
                        _ => (left + right) * 0.5,
                    }
                }
                BoneKind::Track => match bone.channel {
                    0 => c.mouth,
                    1 => c.smile,
                    2 => c.eyes[0],
                    _ => c.eyes[1],
                },
                BoneKind::Jaw | BoneKind::Free => 0.0,
            };
        }
    }

    /// Lo que se ha movido, por sus físicas o su cadena, el punto de la capa de pelo
    /// donde está unido un accesorio: el accesorio acompaña ese vaivén.
    pub(crate) fn host_sway(&self, id: u32) -> Option<V2> {
        let host = self.model.host_of(id)?;
        let (l, h) = (self.model.get(id)?, self.model.get(host)?);
        let hw = self.world(host);
        let q = hw.inverse(self.world(id).apply(l.pivot));
        let mut moved = q;
        if let (Some(ph), Some(live)) = (&h.physics, self.live.get(&host)) {
            if live.len() == ph.points.len() {
                moved = sim::hang(moved, &ph.ropes(), live);
            }
        }
        if let Some(live) = self.chain_live.get(&host) {
            if live.len() == h.rest.len() && live.len() >= 2 {
                let reach = if h.chain_reach > 0.0 { h.chain_reach } else { f32::MAX };
                moved = moved + (sim::skin(moved, &h.rest, live) - moved) * sim::chain_influence(moved, &h.rest, reach);
            }
        }
        let delta = hw.apply(moved) - hw.apply(q);
        (delta.len() > 1e-4).then_some(delta)
    }

    /// Cabeceo: las partes suben o bajan según su profundidad.
    pub(crate) fn apply_nod(&self, id: u32, verts: &mut [V2]) {
        let Some(c) = self.live_face else { return };
        let dy = c.nod * self.model.tune.nod * self.model.turn_shift(id, self.face_width());
        // Con los costados anclados, el centro de la parte sube o baja y los bordes se quedan
        // en la cara: la parte se deforma en vez de flotar.
        let (lo, hi) = verts.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.x), b.max(v.x)));
        let (center, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
        let anchor = self.model.anchor.clamp(0.0, 1.0);
        for v in verts {
            let t = if half > 1.0 { ((v.x - center) / half).abs().clamp(0.0, 1.0) } else { 0.0 };
            v.y += dy * (1.0 - anchor * t * t);
        }
    }

    /// La sonrisa o el gesto triste curvan la boca en reposo.
    pub(crate) fn add_smile(&self, id: u32, size: V2, warp: &mut Vec<V2>) {
        let Some(c) = self.live_face else { return };
        if c.smile.abs() < 0.1 || self.face.viseme().is_some() || self.model.effective(id).0 != Role::MouthClosed {
            return;
        }
        let extra = Preset::Smile.warp(Side::Both, size, c.smile * self.model.tune.smile);
        warp.resize(extra.len(), v2(0.0, 0.0));
        for (w, e) in warp.iter_mut().zip(extra) {
            *w = *w + e;
        }
    }

    /// Posición de una capa contando los huesos que giran, para que las físicas reaccionen.
    pub(crate) fn boned_world(&self, id: u32) -> Xf {
        let mut world = self.world(id);
        if let Some(c) = self.live_face {
            world.t.y += c.nod * self.model.tune.nod * self.model.turn_shift(id, self.face_width());
        }
        if !self.bones_active() {
            return world;
        }
        for (n, weight) in self.model.bone_stack(id) {
            let (Some(bone), Some(&value)) = (self.model.bones.get(n), self.bone_values.get(n)) else { continue };
            let limit = match bone.kind {
                BoneKind::Head | BoneKind::Free => bone.limit(),
                _ => continue,
            };
            if value != 0.0 && weight > 0.0 {
                let angle = value * limit * weight;
                let turn = Xf { t: bone.joint - bone.joint.rot(angle), rot: angle, ..Xf::ID };
                world = turn.then_inner(&world);
            }
        }
        world
    }

    /// Al empezar una prueba con rastreo hacen falta huesos.
    pub(crate) fn prepare_tracking_test(&mut self) {
        if self.tracker.source == Source::Off {
            return;
        }
        let rects = self.layer_rects();
        if self.model.bones.is_empty() {
            self.model.bones = self.model.auto_bones(&rects);
            if !self.model.bones.is_empty() {
                self.status = "Se crearon los huesos de cabeza, cejas y mandíbula para el rastreo.".into();
            }
        } else if self.model.sync_brow_bones(&rects) {
            self.status = "Se actualizaron los huesos de las cejas.".into();
        }
    }

    /// Accesos al gestor de rastreadores y a la consola.
    fn download_controls(&mut self, ui: &mut egui::Ui, slot: usize) {
        ui.horizontal(|ui| {
            let label = if self.tracker.programs[slot].trim().is_empty() { "Descargar o buscar rastreador…" } else { "Gestionar rastreadores…" };
            if ui.button(label).clicked() {
                self.tracker.manager = true;
            }
            if ui.button(crate::dec::dec("Consola")).clicked() {
                self.show_console = true;
            }
        });
        if self.tracker.download.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Descargando… (mira la consola)"));
            });
        }
    }

    pub(crate) fn console_window(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button(crate::dec::dec("Limpiar")).clicked() {
                self.tracker.console.clear();
            }
            ui.label(tr("Pliega esta ventana con la flecha del título."));
        });
        egui::ScrollArea::vertical().id_salt("consola").max_height(260.0).stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            for line in self.tracker.console.lines() {
                ui.monospace(line);
            }
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    }

    pub(crate) fn tracking_status(&mut self, ui: &mut egui::Ui) {
        let time = ui.input(|i| i.time);
        let (text, color) = self.tracker.status(time);
        if ui.button(crate::dec::dec("Rastreo…")).clicked() {
            self.show_tracking = true;
        }
        ui.colored_label(color, text);
        if self.tracker.source != Source::Off && ui.button(crate::dec::dec("Calibrar")).clicked() {
            self.tracker.calibration.restart();
        }
    }

    /// Graba poses concretas (ojos cerrados, boca abierta...) para que el rastreo
    /// sepa hasta dónde llegas en cada movimiento.
    fn advanced_calibration(&mut self, ui: &mut egui::Ui) {
        let mut header = egui::CollapsingHeader::new(tr("Calibración avanzada"));
        if std::mem::take(&mut self.open_calibration) {
            header = header.open(Some(true));
        }
        header.show(ui, |ui| {
            ui.label(tr("Primero calibra con la cara relajada. Luego elige una pose, pulsa «Grabar» y mantenla un par de segundos: el rastreo usará ese punto como el movimiento completo. Cada ojo va por separado: «abierto» es su reposo y «cerrado» su cierre total; los pasos intermedios del ojo se reparten entre ambos (abierto hasta 20 %, cerrado desde 80 %)."));
            if let Some(s) = self.tracker.last_sample {
                ui.label(format!("Ahora: ojos {:.2} / {:.2}   boca {:.2}   sonrisa {:+.2}", s.eye_r, s.eye_l, s.mouth_open, s.smile));
            }
            if let Some(n) = self.tracker.calibration.neutral {
                ui.label(format!("En reposo: ojos {:.2} / {:.2}", n.eye_r, n.eye_l));
            } else {
                ui.label(tr("Falta la calibración en reposo (mira al frente, cara relajada)."));
            }
            let mut changed = false;
            for (n, (name, help)) in tracking::CAL_POSES.iter().enumerate() {
                ui.horizontal(|ui| {
                    let done = self.tracker.extremes.poses[n].is_some();
                    ui.label(if done { trf!("✔ {}", tr(name)) } else { trf!("— {}", tr(name)) }).on_hover_text(tr(help));
                    match &self.tracker.recorder {
                        Some(r) if r.pose == n => {
                            ui.add(egui::ProgressBar::new(r.progress()).desired_width(90.0));
                            if ui.button(crate::dec::dec("Cancelar")).clicked() {
                                self.tracker.recorder = None;
                            }
                        }
                        _ => {
                            let ready = self.tracker.calibration.neutral.is_some() && self.tracker.recorder.is_none();
                            if ui.add_enabled(ready, egui::Button::new(crate::dec::dec("Grabar"))).on_hover_text(tr(help)).clicked() {
                                self.tracker.recorder = Some(Recorder::new(n));
                            }
                            if done && ui.button(crate::dec::dec("Borrar")).clicked() {
                                self.tracker.extremes.poses[n] = None;
                                changed = true;
                            }
                        }
                    }
                });
            }
            if self.tracker.extremes.any() && ui.button(crate::dec::dec("Borrar toda la calibración avanzada")).clicked() {
                self.tracker.extremes = Extremes::default();
                changed = true;
            }
            if changed {
                self.tracker.save_extremes();
            }
        });
    }

    pub(crate) fn tracking_window(&mut self, ui: &mut egui::Ui) {
        let before = self.tracker.settings();
        let mirror = self.tracker.mirror;
        let mut source = self.tracker.source;
        egui::ComboBox::from_label(tr("Rastreador")).selected_text(source.name()).show_ui(ui, |ui| {
            for s in [Source::Off, Source::OpenSeeFace, Source::MediaPipe] {
                ui.selectable_value(&mut source, s, s.name());
            }
        });
        if source != self.tracker.source {
            self.tracker.select(source);
        }
        if source == Source::Off {
            ui.label(tr("Elige cómo seguir tu cara. Necesitas una webcam."));
        } else {
            let slot = (source == Source::MediaPipe) as usize;
            let file = if slot == 0 { "facetracker.exe" } else { "LiveVT2d-mediapipe.exe" };
            ui.label(trf!("Programa: {}", file));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut self.tracker.programs[slot]);
                if ui.button(crate::dec::dec("Elegir…")).clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Programa", &["exe"]).pick_file() {
                        self.tracker.programs[slot] = path.to_string_lossy().into_owned();
                    }
                }
            });
            self.camera_picker(ui);
            self.camera_quality(ui, slot);
            self.download_controls(ui, slot);
            ui.horizontal(|ui| {
                if self.tracker.child.is_none() {
                    if ui.button(crate::dec::dec("Iniciar rastreador")).clicked() {
                        self.tracker.old_helper = false;
                        self.tracker.start_program();
                    }
                } else if ui.button(crate::dec::dec("Detener rastreador")).clicked() {
                    self.tracker.stop_program();
                }
                if ui.button(crate::dec::dec("Calibrar")).clicked() {
                    self.tracker.calibration.restart();
                }
            });
            self.advanced_calibration(ui);
            ui.checkbox(&mut self.tracker.mirror, tr("Como un espejo"));
            ui.checkbox(&mut self.tracker.join_eyes, tr("Parpadear con los dos ojos a la vez (salvo guiño claro)"));
            ui.checkbox(&mut self.tracker.track_body, tr("Seguir también brazos y manos (solo MediaPipe, al iniciar)"))
                .on_hover_text(tr("Los brazos del modelo (rol Brazo y Mano) copian los tuyos. Necesita pose_landmarker.task junto al ayudante."));
            ui.checkbox(&mut self.tracker.preview, tr("Abrir además la ventana de la cámara (al iniciar)"));
            ui.add(egui::Slider::new(&mut self.tracker.smoothing, 0.0..=1.0).text("Suavizado"));
            ui.add(egui::Slider::new(&mut self.tracker.strength, 0.3..=2.0).text("Intensidad"));
            if source == Source::OpenSeeFace {
                ui.label(tr("Opciones extra de facetracker (avanzado):"));
                ui.text_edit_singleline(&mut self.tracker.extra);
            }
            let time = ui.input(|i| i.time);
            let (text, color) = self.tracker.status(time);
            ui.colored_label(color, text);
            if self.tracker.interval > 0.0 && time - self.tracker.received < 1.0 {
                ui.label(format!("{:.0} datos por segundo", 1.0 / self.tracker.interval));
            }
            self.tracker.draw_outline(ui, time);
            if self.tracker.track_body {
                self.tracker.draw_body(ui, time);
                ui.label(tr("Los círculos grandes son las muñecas: es lo que mueve la mano del modelo."));
            }
            let c = self.tracker.now;
            ui.label(format!("Giro {:+.2}  Cabeceo {:+.2}  Inclinación {:+.2}", c.turn, c.nod, c.roll));
            ui.label(format!("Ojos cerrados {:.1} / {:.1}  Boca {:.2}", c.eyes[0], c.eyes[1], c.mouth));
            ui.label(format!("Cejas {:+.1} / {:+.1}  Sonrisa {:+.1}", c.brows[0], c.brows[1], c.smile));
            ui.label(tr("El modelo lo sigue en el modo de prueba (F5)."));
            if !self.tracker.error.is_empty() {
                ui.colored_label(Color32::from_rgb(240, 110, 110), &self.tracker.error);
            }
        }
        if mirror != self.tracker.mirror {
            self.tracker.calibration.restart();
        }
        if before != self.tracker.settings() {
            self.tracker.save();
        }
    }
}

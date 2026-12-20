//! Datos de rastreo facial: lectura, calibración y conversión a controles.
use crate::math::{v2, V2};

/// Medidas de la cara en la imagen de la cámara (sin espejo). Las distancias
/// van en proporción a la separación entre los ojos. "r" y "l" son de la persona.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    /// Nariz respecto del centro de la cara: positivo hacia la derecha de la imagen.
    pub yaw: f32,
    /// Positivo al mirar hacia abajo.
    pub pitch: f32,
    /// Inclinación en radianes, en sentido horario.
    pub roll: f32,
    /// Ojos: 1 abierto, 0 cerrado.
    pub eye_r: f32,
    pub eye_l: f32,
    pub gaze: V2,
    pub mouth_open: f32,
    pub mouth_wide: f32,
    /// Altura de las comisuras sobre el centro de la boca.
    pub smile: f32,
    pub brow_r: f32,
    pub brow_l: f32,
}

impl Sample {
    fn values(self) -> [f32; 12] {
        let s = self;
        [s.yaw, s.pitch, s.roll, s.eye_r, s.eye_l, s.gaze.x, s.gaze.y, s.mouth_open, s.mouth_wide, s.smile, s.brow_r, s.brow_l]
    }

    fn from_values(v: [f32; 12]) -> Sample {
        Sample {
            yaw: v[0],
            pitch: v[1],
            roll: v[2],
            eye_r: v[3],
            eye_l: v[4],
            gaze: v2(v[5], v[6]),
            mouth_open: v[7],
            mouth_wide: v[8],
            smile: v[9],
            brow_r: v[10],
            brow_l: v[11],
        }
    }
}

/// Bytes por cara en los paquetes de OpenSeeFace.
pub const OSF_FRAME: usize = 8 + 4 + 8 + 8 + 1 + 4 + 16 + 12 + 12 + 4 * 68 + 8 * 68 + 12 * 70 + 4 * 14;

/// Lee un datagrama de `facetracker` y mide la primera cara bien detectada.
pub fn parse_openseeface(data: &[u8]) -> Option<Sample> {
    if data.is_empty() || data.len() % OSF_FRAME != 0 {
        return None;
    }
    let face = data.chunks_exact(OSF_FRAME).find(|f| f[28] != 0)?;
    let float = |at: usize| f32::from_le_bytes([face[at], face[at + 1], face[at + 2], face[at + 3]]);
    let points: Vec<V2> = (0..68).map(|n| v2(float(345 + n * 8), float(349 + n * 8))).collect();
    let sample = measure(&points, float(20), float(24))?;
    sample.values().iter().all(|v| v.is_finite()).then_some(sample)
}

/// Medidas a partir de los 68 puntos (x, y) de OpenSeeFace.
fn measure(p: &[V2], eye_r: f32, eye_l: f32) -> Option<Sample> {
    let mean = |ids: &[usize]| ids.iter().fold(v2(0.0, 0.0), |a, &i| a + p[i]) * (1.0 / ids.len() as f32);
    let dot = |a: V2, b: V2| a.x * b.x + a.y * b.y;
    let (right, left) = (mean(&[36, 37, 38, 39, 40, 41]), mean(&[42, 43, 44, 45, 46, 47]));
    let apart = (left - right).len();
    let half_face = (p[16] - p[0]).len() * 0.5;
    if apart < 1.0 || half_face < 1.0 {
        return None;
    }
    // Ejes de la cara: hacia la derecha de la imagen y hacia abajo.
    let across = (left - right) * (1.0 / apart);
    let down = v2(-across.y, across.x);
    let (upper, lower) = (mean(&[59, 60, 61]), mean(&[63, 64, 65]));
    let (lips, corners) = ((upper + lower) * 0.5, (p[58] + p[62]) * 0.5);
    let mut gaze = v2(0.0, 0.0);
    let mut eyes = 0.0;
    for (pupil, center, outer, inner, open) in [(66, right, 36, 39, eye_r), (67, left, 45, 42, eye_l)] {
        let half = (p[outer] - p[inner]).len() * 0.5;
        if open > 0.3 && half > 0.5 {
            let d = p[pupil] - center;
            gaze = gaze + v2(dot(d, across), dot(d, down)) * (1.0 / half);
            eyes += 1.0;
        }
    }
    Some(Sample {
        yaw: dot(p[30] - (p[0] + p[16]) * 0.5, across) / half_face,
        pitch: dot(p[30] - (right + left) * 0.5, down) / apart,
        roll: across.y.atan2(across.x),
        eye_r,
        eye_l,
        gaze: if eyes > 0.0 { gaze * (1.0 / eyes) } else { gaze },
        mouth_open: dot(lower - upper, down) / apart,
        mouth_wide: (p[62] - p[58]).len() / apart,
        smile: dot(lips - corners, down) / apart,
        brow_r: dot(right - mean(&[17, 18, 19, 20, 21]), down) / apart,
        brow_l: dot(left - mean(&[22, 23, 24, 25, 26]), down) / apart,
    })
}

/// Línea del ayudante de MediaPipe: "LVT1" y las doce medidas.
pub fn parse_helper(data: &[u8]) -> Option<Sample> {
    let mut words = std::str::from_utf8(data).ok()?.split_whitespace();
    if words.next() != Some("LVT1") {
        return None;
    }
    let mut v = [0.0; 12];
    for x in &mut v {
        *x = words.next()?.parse().ok().filter(|x: &f32| x.is_finite())?;
    }
    Some(Sample::from_values(v))
}

/// Brazos vistos por la cámara: [hombro, codo, muñeca] de cada uno, en píxeles.
/// El primero es el que sale a la izquierda de la imagen de la cámara.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    pub arms: [[V2; 3]; 2],
    pub seen: [bool; 2],
}

/// Paquete del ayudante: «LVB1» y, por brazo, 6 coordenadas y la visibilidad.
pub fn parse_body(data: &[u8]) -> Option<Body> {
    let mut words = std::str::from_utf8(data).ok()?.split_whitespace();
    if words.next() != Some("LVB1") {
        return None;
    }
    let mut next = || words.next()?.parse::<f32>().ok().filter(|x| x.is_finite());
    let mut body = Body::default();
    for a in 0..2 {
        for p in 0..3 {
            body.arms[a][p] = v2(next()?, next()?);
        }
        body.seen[a] = next()? > 0.5;
    }
    Some(body)
}

/// Giro (radianes) que lleva un segmento «hacia abajo» a la dirección de `from`→`to`.
pub fn hang_angle(from: V2, to: V2, flip: bool) -> Option<f32> {
    let mut d = to - from;
    if d.len() < 8.0 {
        return None;
    }
    if flip {
        d.x = -d.x;
    }
    Some((-d.x).atan2(d.y))
}

/// Giro del brazo y del antebrazo para una capa de la izquierda o la derecha de la pantalla.
/// Con `mirror` el modelo es un reflejo de la persona.
pub fn arm_angles(body: &Body, screen_right: bool, mirror: bool) -> Option<(f32, f32)> {
    // Sin espejo, lo que sale a la izquierda de la cámara sale a la izquierda del modelo.
    let cam = if screen_right != mirror { 1 } else { 0 };
    if !body.seen[cam] {
        return None;
    }
    let [s, e, w] = body.arms[cam];
    let up = hang_angle(s, e, mirror)?;
    let fore = hang_angle(e, w, mirror)?;
    Some((up.clamp(-2.8, 2.8), fore.clamp(-2.8, 2.8)))
}

/// Mueve `cur` hacia `goal` con una constante de tiempo `tau`, por el camino corto.
pub fn ease_angle(cur: f32, goal: f32, dt: f32, tau: f32) -> f32 {
    let tau = tau.max(1e-3);
    cur + (goal - cur) * (1.0 - (-dt / tau).exp())
}

/// Promedia unas cuantas muestras para saber cómo es la cara en reposo.
#[derive(Default)]
pub struct Calibration {
    sum: [f32; 12],
    count: u32,
    pub neutral: Option<Sample>,
}

pub const CALIBRATION_FRAMES: u32 = 30;

impl Calibration {
    pub fn restart(&mut self) {
        *self = Calibration::default();
    }

    pub fn add(&mut self, s: Sample) {
        if self.neutral.is_some() {
            return;
        }
        for (a, v) in self.sum.iter_mut().zip(s.values()) {
            *a += v;
        }
        self.count += 1;
        if self.count >= CALIBRATION_FRAMES {
            self.neutral = Some(Sample::from_values(self.sum.map(|v| v / self.count as f32)));
        }
    }
}

/// Lo que mueve el modelo, ya desde el punto de vista de la pantalla.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    /// -1 (1/4) a 1 (3/4).
    pub turn: f32,
    pub nod: f32,
    pub roll: f32,
    /// Cierre de los ojos [izquierdo, derecho de la pantalla].
    pub eyes: [f32; 2],
    pub gaze: V2,
    pub mouth: f32,
    pub shape: Option<u8>,
    /// Cejas [izquierda, derecha], positivo hacia arriba.
    pub brows: [f32; 2],
    pub smile: f32,
}

/// Medida del rastreo a la que se puede atar un parámetro.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Channel {
    #[default]
    EyeLeft,
    EyeRight,
    Eyes,
    Mouth,
    Smile,
    BrowLeft,
    BrowRight,
    Turn,
    Nod,
    Roll,
}

impl Channel {
    pub const ALL: [Channel; 10] = [
        Channel::EyeLeft,
        Channel::EyeRight,
        Channel::Eyes,
        Channel::Mouth,
        Channel::Smile,
        Channel::BrowLeft,
        Channel::BrowRight,
        Channel::Turn,
        Channel::Nod,
        Channel::Roll,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Channel::EyeLeft => "Cierre del ojo izquierdo",
            Channel::EyeRight => "Cierre del ojo derecho",
            Channel::Eyes => "Cierre de los dos ojos",
            Channel::Mouth => "Apertura de la boca",
            Channel::Smile => "Sonrisa (triste → sonriente)",
            Channel::BrowLeft => "Ceja izquierda (baja → sube)",
            Channel::BrowRight => "Ceja derecha (baja → sube)",
            Channel::Turn => "Giro de la cabeza (1/4 → 3/4)",
            Channel::Nod => "Cabeceo (arriba → abajo)",
            Channel::Roll => "Inclinación de la cabeza",
        }
    }

    pub fn code(self) -> usize {
        Self::ALL.iter().position(|&c| c == self).unwrap_or(0)
    }

    pub fn from_code(n: usize) -> Channel {
        Self::ALL.get(n).copied().unwrap_or_default()
    }

    /// Valor de 0 a 1 de esta medida.
    pub fn read(self, c: &Controls) -> f32 {
        let signed = |x: f32| ((x + 1.0) * 0.5).clamp(0.0, 1.0);
        let v = match self {
            Channel::EyeLeft => c.eyes[0],
            Channel::EyeRight => c.eyes[1],
            Channel::Eyes => (c.eyes[0] + c.eyes[1]) * 0.5,
            Channel::Mouth => c.mouth,
            Channel::Smile => signed(c.smile),
            Channel::BrowLeft => signed(c.brows[0]),
            Channel::BrowRight => signed(c.brows[1]),
            Channel::Turn => signed(c.turn),
            Channel::Nod => signed(c.nod),
            Channel::Roll => signed(c.roll),
        };
        if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
    }
}

/// Vocal aproximada según la apertura y el ancho de la boca (índices de `SHAPES`).
pub fn vowel(open: f32, wide: f32) -> Option<u8> {
    if open < 0.12 {
        None
    } else if wide < -0.5 {
        Some(if open > 0.5 { 3 } else { 4 }) // O, U
    } else if wide > 0.5 {
        Some(if open > 0.4 { 1 } else { 2 }) // E, I
    } else {
        Some(if open > 0.35 { 0 } else { 1 }) // A, E
    }
}

/// Poses que se pueden grabar en la calibración avanzada: (nombre, ayuda).
/// Los ojos van por separado; el derecho y el izquierdo son los de la persona.
pub const CAL_POSES: [(&str, &str); 12] = [
    ("Ojo derecho abierto", "Reposo de ese ojo: ábrelo como lo tienes normalmente."),
    ("Ojo derecho cerrado", "Cierra ese ojo con suavidad (puedes guiñar). Entre abierto y cerrado se reparten los pasos intermedios."),
    ("Ojo izquierdo abierto", "Reposo de ese ojo: ábrelo como lo tienes normalmente."),
    ("Ojo izquierdo cerrado", "Cierra ese ojo con suavidad (puedes guiñar). Entre abierto y cerrado se reparten los pasos intermedios."),
    ("Boca muy abierta", "Abre la boca todo lo que quieras que llegue el modelo."),
    ("Boca en O", "Labios hacia delante, como para decir «o» o «u»."),
    ("Boca ancha", "Boca ancha y poco abierta, como para decir «i»."),
    ("Sonrisa grande", "La sonrisa más grande que vayas a usar."),
    ("Cejas arriba", "Sube las cejas todo lo que puedas."),
    ("Cejas abajo", "Frunce las cejas."),
    ("Girar a un lado", "Gira la cabeza hasta donde vayas a girar (sin perder la cara)."),
    ("Girar al otro lado", "Igual, hacia el lado contrario."),
];

/// Medidas grabadas de cada pose de `CAL_POSES`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extremes {
    pub poses: [Option<Sample>; CAL_POSES.len()],
}

impl Extremes {
    pub fn any(&self) -> bool {
        self.poses.iter().any(|p| p.is_some())
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for (n, p) in self.poses.iter().enumerate() {
            if let Some(s) = p {
                out += &format!("{n}={}\n", s.values().map(|v| v.to_string()).join(" "));
            }
        }
        out
    }

    pub fn from_text(text: &str) -> Extremes {
        let mut out = Extremes::default();
        for line in text.lines() {
            let Some((n, rest)) = line.split_once('=') else { continue };
            let Ok(n) = n.trim().parse::<usize>() else { continue };
            let values: Vec<f32> = rest.split_whitespace().filter_map(|w| w.parse().ok().filter(|x: &f32| x.is_finite())).collect();
            if n < CAL_POSES.len() && values.len() == 12 {
                let mut v = [0.0; 12];
                v.copy_from_slice(&values);
                out.poses[n] = Some(Sample::from_values(v));
            }
        }
        out
    }
}

/// Graba una pose: espera unos cuadros a que te coloques y promedia los siguientes.
#[derive(Clone, Debug)]
pub struct Recorder {
    pub pose: usize,
    seen: u32,
    sum: [f32; 12],
}

pub const RECORD_WAIT: u32 = 12;
pub const RECORD_FRAMES: u32 = 24;

impl Recorder {
    pub fn new(pose: usize) -> Recorder {
        Recorder { pose, seen: 0, sum: [0.0; 12] }
    }

    /// Avance de 0 a 1.
    pub fn progress(&self) -> f32 {
        self.seen as f32 / (RECORD_WAIT + RECORD_FRAMES) as f32
    }

    pub fn add(&mut self, s: Sample) -> Option<Sample> {
        self.seen += 1;
        if self.seen > RECORD_WAIT {
            for (a, v) in self.sum.iter_mut().zip(s.values()) {
                *a += v;
            }
        }
        (self.seen >= RECORD_WAIT + RECORD_FRAMES).then(|| Sample::from_values(self.sum.map(|v| v / RECORD_FRAMES as f32)))
    }
}

/// Cuánto vale cada movimiento completo; por omisión, las medidas de siempre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scales {
    /// Valor de cada ojo (derecho, izquierdo de la persona) abierto y cerrado, si se grabaron.
    pub eye_open: [Option<f32>; 2],
    pub eye_closed: [Option<f32>; 2],
    pub mouth: f32,
    pub wide_narrow: f32,
    pub wide_wide: f32,
    pub smile: f32,
    pub brow_up: f32,
    pub brow_down: f32,
    pub turn_pos: f32,
    pub turn_neg: f32,
}

impl Default for Scales {
    fn default() -> Self {
        Scales {
            eye_open: [None; 2],
            eye_closed: [None; 2],
            mouth: 0.35,
            wide_narrow: 0.15,
            wide_wide: 0.15,
            smile: 0.08,
            brow_up: 0.07,
            brow_down: 0.07,
            turn_pos: 0.4,
            turn_neg: 0.4,
        }
    }
}

impl Scales {
    pub fn build(neutral: &Sample, ex: &Extremes) -> Scales {
        let mut k = Scales::default();
        let pose = |n: usize| ex.poses[n];
        let big = |x: f32, min: f32| (x > min).then_some(x);
        for (n, eye) in [(0usize, 0usize), (2, 1)] {
            let rest = pose(n).map(|p| if eye == 0 { p.eye_r } else { p.eye_l });
            k.eye_open[eye] = rest;
            let open = rest.unwrap_or(if eye == 0 { neutral.eye_r } else { neutral.eye_l });
            if let Some(c) = pose(n + 1).map(|p| if eye == 0 { p.eye_r } else { p.eye_l }) {
                if open - c > 0.02 {
                    k.eye_closed[eye] = Some(c);
                }
            }
        }
        if let Some(v) = pose(4).and_then(|p| big(p.mouth_open - neutral.mouth_open - 0.03, 0.05)) {
            k.mouth = v;
        }
        if let Some(v) = pose(5).and_then(|p| big(neutral.mouth_wide - p.mouth_wide, 0.02)) {
            k.wide_narrow = v;
        }
        if let Some(v) = pose(6).and_then(|p| big(p.mouth_wide - neutral.mouth_wide, 0.02)) {
            k.wide_wide = v;
        }
        if let Some(v) = pose(7).and_then(|p| big(p.smile - neutral.smile, 0.02)) {
            k.smile = v;
        }
        if let Some(p) = pose(8) {
            if let Some(v) = big(((p.brow_r - neutral.brow_r) + (p.brow_l - neutral.brow_l)) * 0.5, 0.01) {
                k.brow_up = v;
            }
        }
        if let Some(p) = pose(9) {
            if let Some(v) = big(((neutral.brow_r - p.brow_r) + (neutral.brow_l - p.brow_l)) * 0.5, 0.01) {
                k.brow_down = v;
            }
        }
        for n in [10, 11] {
            if let Some(p) = pose(n) {
                let d = p.yaw - neutral.yaw;
                if d > 0.05 {
                    k.turn_pos = d;
                } else if d < -0.05 {
                    k.turn_neg = -d;
                }
            }
        }
        k
    }
}

/// Cierre de un ojo, de 0 (abierto) a 1 (cerrado). Con el ojo cerrado grabado,
/// va linealmente entre el valor abierto y ese; si no, usa una medida aproximada.
fn eye_closure(now: f32, rest: f32, closed: Option<f32>) -> f32 {
    let c = match closed {
        Some(closed) => (rest - now) / (rest - closed),
        None => (rest - now) / (rest * 0.6).max(0.2),
    }
    .clamp(0.0, 1.0);
    if c > 0.92 { 1.0 } else if c < 0.08 { 0.0 } else { c }
}

/// Con `mirror` el modelo se comporta como un reflejo de la persona.
pub fn controls(s: &Sample, neutral: &Sample, mirror: bool) -> Controls {
    controls_with(s, neutral, &Scales::default(), mirror)
}

pub fn controls_with(s: &Sample, neutral: &Sample, k: &Scales, mirror: bool) -> Controls {
    let side = if mirror { -1.0 } else { 1.0 };
    let unit = |x: f32| x.clamp(-1.0, 1.0);
    let rests = [k.eye_open[0].unwrap_or(neutral.eye_r), k.eye_open[1].unwrap_or(neutral.eye_l)];
    // En el reflejo, el lado izquierdo de la pantalla es el izquierdo de la persona.
    let pair = |right: f32, left: f32| if mirror { [left, right] } else { [right, left] };
    let mouth = ((s.mouth_open - neutral.mouth_open - 0.03) / k.mouth).clamp(0.0, 1.0);
    let mut gaze = v2(side * (s.gaze.x - neutral.gaze.x), s.gaze.y - neutral.gaze.y) * (1.0 / 0.3);
    if gaze.len() > 1.0 {
        gaze = gaze * (1.0 / gaze.len());
    }
    let yaw = s.yaw - neutral.yaw;
    let turn = if yaw >= 0.0 { yaw / k.turn_pos } else { yaw / k.turn_neg };
    let wide = s.mouth_wide - neutral.mouth_wide;
    let wide = if wide >= 0.0 { wide / k.wide_wide } else { wide / k.wide_narrow };
    let brow = |now: f32, rest: f32| {
        let d = now - rest;
        unit(if d >= 0.0 { d / k.brow_up } else { d / k.brow_down })
    };
    Controls {
        turn: unit(side * turn),
        nod: unit((s.pitch - neutral.pitch) / 0.2),
        roll: side * (s.roll - neutral.roll).clamp(-0.6, 0.6),
        eyes: pair(eye_closure(s.eye_r, rests[0], k.eye_closed[0]), eye_closure(s.eye_l, rests[1], k.eye_closed[1])),
        gaze,
        mouth,
        shape: vowel(mouth, wide),
        brows: pair(brow(s.brow_r, neutral.brow_r), brow(s.brow_l, neutral.brow_l)),
        smile: unit((s.smile - neutral.smile) / k.smile),
    }
}

/// Acerca `from` a `to` para quitar el temblor; los ojos y la boca responden
/// antes. `tau` es el tiempo de respuesta de la cabeza, en segundos.
pub fn smooth(from: Controls, to: Controls, dt: f32, tau: f32) -> Controls {
    let k = |tau: f32| 1.0 - (-dt / tau).exp();
    let (slow, fast) = (k(tau), k(tau * 0.4));
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    Controls {
        turn: mix(from.turn, to.turn, slow),
        nod: mix(from.nod, to.nod, slow),
        roll: mix(from.roll, to.roll, slow),
        eyes: [mix(from.eyes[0], to.eyes[0], fast), mix(from.eyes[1], to.eyes[1], fast)],
        gaze: from.gaze + (to.gaze - from.gaze) * k(tau * 1.5),
        mouth: mix(from.mouth, to.mouth, fast),
        shape: to.shape,
        brows: [mix(from.brows[0], to.brows[0], slow), mix(from.brows[1], to.brows[1], slow)],
        smile: mix(from.smile, to.smile, slow),
    }
}

/// Tiempo de respuesta según el suavizado elegido (0..1) y cada cuánto llegan
/// datos: con pocos cuadros por segundo hay que repartir más cada salto.
pub fn response_time(smoothing: f32, interval: f32) -> f32 {
    0.03 + smoothing.clamp(0.0, 1.0) * 0.2 + interval.clamp(0.0, 0.5) * 0.6
}

/// Parpadeo conjunto: solo una diferencia clara entre los ojos cuenta como guiño.
pub fn join_eyes(eyes: [f32; 2]) -> [f32; 2] {
    if (eyes[0] - eyes[1]).abs() < 0.6 {
        [(eyes[0] + eyes[1]) * 0.5; 2]
    } else {
        eyes
    }
}

/// Exagera o reduce los movimientos de cabeza, mirada, cejas y sonrisa.
pub fn amplify(c: Controls, k: f32) -> Controls {
    let unit = |x: f32| (x * k).clamp(-1.0, 1.0);
    let mut gaze = c.gaze * k;
    if gaze.len() > 1.0 {
        gaze = gaze * (1.0 / gaze.len());
    }
    Controls {
        turn: unit(c.turn),
        nod: unit(c.nod),
        roll: (c.roll * k).clamp(-0.6, 0.6),
        gaze,
        brows: c.brows.map(unit),
        smile: unit(c.smile),
        ..c
    }
}

/// Puntos de la cara tal como los ve la cámara, con la numeración de
/// OpenSeeFace (66 de la cara y las dos pupilas).
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub points: Vec<V2>,
    /// Tamaño de la imagen de la cámara.
    pub size: V2,
}

/// Cómo unir los puntos para dibujar la malla: (índices, contorno cerrado).
pub const OUTLINE: [(&[usize], bool); 9] = [
    (&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16], false),
    (&[17, 18, 19, 20, 21], false),
    (&[22, 23, 24, 25, 26], false),
    (&[27, 28, 29, 30], false),
    (&[31, 32, 33, 34, 35], false),
    (&[36, 37, 38, 39, 40, 41], true),
    (&[42, 43, 44, 45, 46, 47], true),
    (&[58, 48, 49, 50, 51, 52, 62, 53, 54, 55, 56, 57], true),
    (&[58, 59, 60, 61, 62, 63, 64, 65], true),
];

pub const OUTLINE_POINTS: usize = 68;

pub fn openseeface_outline(data: &[u8]) -> Option<Outline> {
    if data.is_empty() || data.len() % OSF_FRAME != 0 {
        return None;
    }
    let face = data.chunks_exact(OSF_FRAME).find(|f| f[28] != 0)?;
    let float = |at: usize| f32::from_le_bytes([face[at], face[at + 1], face[at + 2], face[at + 3]]);
    let points = (0..OUTLINE_POINTS).map(|n| v2(float(345 + n * 8), float(349 + n * 8))).collect();
    Some(Outline { points, size: v2(float(12), float(16)) })
}

/// Tras las doce medidas, el ayudante añade el tamaño de la imagen y los puntos.
pub fn helper_outline(data: &[u8]) -> Option<Outline> {
    let mut words = std::str::from_utf8(data).ok()?.split_whitespace();
    if words.next() != Some("LVT1") {
        return None;
    }
    let mut numbers = words.skip(12).map(|w| w.parse::<f32>().ok().filter(|x| x.is_finite()));
    let mut next = || numbers.next().flatten();
    let size = v2(next()?, next()?);
    let points = (0..OUTLINE_POINTS).map(|_| Some(v2(next()?, next()?))).collect::<Option<Vec<V2>>>()?;
    Some(Outline { points, size })
}

/// Puntos de la cara en coordenadas propias de la cara: el origen está entre los ojos,
/// y la unidad es la distancia entre ellos. Así no cuentan la posición, el giro ni la
/// distancia a la cámara. `x` crece hacia la derecha de la imagen y `y` hacia abajo.
pub fn face_local(points: &[V2]) -> Option<Vec<V2>> {
    if points.len() < 48 {
        return None;
    }
    let mean = |a: usize, b: usize| (a..b).fold(v2(0.0, 0.0), |s, i| s + points[i]) * (1.0 / (b - a) as f32);
    let (right, left) = (mean(36, 42), mean(42, 48));
    let apart = (left - right).len();
    if apart < 1.0 {
        return None;
    }
    let across = (left - right) * (1.0 / apart);
    let down = v2(-across.y, across.x);
    let origin = (right + left) * 0.5;
    Some(points.iter().map(|&p| v2((p - origin).x * across.x + (p - origin).y * across.y, (p - origin).x * down.x + (p - origin).y * down.y) * (1.0 / apart)).collect())
}

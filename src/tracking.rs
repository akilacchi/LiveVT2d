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

/// Con `mirror` el modelo se comporta como un reflejo de la persona.
pub fn controls(s: &Sample, neutral: &Sample, mirror: bool) -> Controls {
    let side = if mirror { -1.0 } else { 1.0 };
    let unit = |x: f32| x.clamp(-1.0, 1.0);
    let closure = |now: f32, rest: f32| {
        let c = ((rest - now) / (rest * 0.6).max(0.2)).clamp(0.0, 1.0);
        if c > 0.85 { 1.0 } else if c < 0.15 { 0.0 } else { c }
    };
    // En el reflejo, el lado izquierdo de la pantalla es el izquierdo de la persona.
    let pair = |right: f32, left: f32| if mirror { [left, right] } else { [right, left] };
    let mouth = ((s.mouth_open - neutral.mouth_open - 0.03) / 0.35).clamp(0.0, 1.0);
    let mut gaze = v2(side * (s.gaze.x - neutral.gaze.x), s.gaze.y - neutral.gaze.y) * (1.0 / 0.3);
    if gaze.len() > 1.0 {
        gaze = gaze * (1.0 / gaze.len());
    }
    Controls {
        turn: unit(side * (s.yaw - neutral.yaw) / 0.4),
        nod: unit((s.pitch - neutral.pitch) / 0.2),
        roll: side * (s.roll - neutral.roll).clamp(-0.6, 0.6),
        eyes: pair(closure(s.eye_r, neutral.eye_r), closure(s.eye_l, neutral.eye_l)),
        gaze,
        mouth,
        shape: vowel(mouth, (s.mouth_wide - neutral.mouth_wide) / 0.15),
        brows: pair(unit((s.brow_r - neutral.brow_r) / 0.07), unit((s.brow_l - neutral.brow_l) / 0.07)),
        smile: unit((s.smile - neutral.smile) / 0.08),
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

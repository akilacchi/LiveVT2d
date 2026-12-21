use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}

pub const fn v2(x: f32, y: f32) -> V2 {
    V2 { x, y }
}

impl Add for V2 {
    type Output = V2;
    fn add(self, o: V2) -> V2 {
        v2(self.x + o.x, self.y + o.y)
    }
}
impl Sub for V2 {
    type Output = V2;
    fn sub(self, o: V2) -> V2 {
        v2(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for V2 {
    type Output = V2;
    fn mul(self, k: f32) -> V2 {
        v2(self.x * k, self.y * k)
    }
}

impl V2 {
    pub fn len(self) -> f32 {
        self.x.hypot(self.y)
    }
    pub fn angle(self) -> f32 {
        self.y.atan2(self.x)
    }
    pub fn rot(self, a: f32) -> V2 {
        let (s, c) = a.sin_cos();
        v2(self.x * c - self.y * s, self.x * s + self.y * c)
    }
}

/// Ajusta un desplazamiento a la más cercana de 16 direcciones.
pub fn snap16(d: V2) -> V2 {
    let step = std::f32::consts::TAU / 16.0;
    let a = (d.angle() / step).round() * step;
    let dir = v2(1.0, 0.0).rot(a);
    dir * (d.x * dir.x + d.y * dir.y)
}

/// Semejanza con reflejo opcional: p' = t + escala * rotación * reflejo * p
#[derive(Clone, Copy, Debug)]
pub struct Xf {
    pub t: V2,
    pub rot: f32,
    pub scale: f32,
    /// Reflejo (signo) y estiramiento (valor) de cada eje.
    pub flip: V2,
}

pub fn mirror(p: V2, flip: V2) -> V2 {
    v2(p.x * flip.x, p.y * flip.y)
}

impl Xf {
    pub const ID: Xf = Xf { t: v2(0.0, 0.0), rot: 0.0, scale: 1.0, flip: v2(1.0, 1.0) };

    pub fn apply(&self, p: V2) -> V2 {
        self.t + mirror(p, self.flip).rot(self.rot) * self.scale
    }
    pub fn inverse(&self, p: V2) -> V2 {
        let q = (p - self.t).rot(-self.rot) * (1.0 / self.scale);
        v2(q.x / self.flip.x, q.y / self.flip.y)
    }
    /// -1 si la transformación invierte el sentido de giro.
    pub fn handedness(&self) -> f32 {
        (self.flip.x * self.flip.y).signum()
    }
    /// Primero `inner`, después `self`.
    pub fn then_inner(&self, inner: &Xf) -> Xf {
        Xf {
            t: self.apply(inner.t),
            rot: self.rot + inner.rot * self.handedness(),
            scale: self.scale * inner.scale,
            flip: mirror(inner.flip, self.flip),
        }
    }
}

/// Zoom en el que cada píxel del dibujo ocupa un número entero de píxeles de
/// pantalla (`ppp` = píxeles de pantalla por punto de la interfaz).
pub fn pixel_zoom(zoom: f32, ppp: f32) -> f32 {
    if zoom * ppp >= 1.0 { (zoom * ppp).round() / ppp } else { zoom }
}

/// Escalado desde un tirador. `handle` es su posición en el rectángulo (0, 0,5
/// o 1 por eje) y `cursor` está en coordenadas de la imagen. Devuelve los
/// factores de ancho y alto y el punto que debe quedarse quieto. `aspect` es el
/// estiramiento actual, para que «proporcional» se mida como se ve.
pub fn scale_factors(min: V2, size: V2, handle: V2, cursor: V2, from_center: bool, proportional: bool, aspect: V2) -> (V2, V2) {
    let at = |f: V2| min + v2(size.x * f.x, size.y * f.y);
    let fixed = if from_center { v2(0.5, 0.5) } else { v2(1.0 - handle.x, 1.0 - handle.y) };
    let (anchor, grabbed) = (at(fixed), at(handle));
    let (u, v) = (grabbed - anchor, cursor - anchor);
    let corner = handle.x != 0.5 && handle.y != 0.5;
    let clamp = |k: f32| k.clamp(0.05, 20.0);
    let factors = if corner && proportional {
        let (u, v) = (mirror(u, aspect), mirror(v, aspect));
        let k = clamp((u.x * v.x + u.y * v.y) / (u.x * u.x + u.y * u.y).max(1e-6));
        v2(k, k)
    } else {
        let axis = |h: f32, u: f32, v: f32| if h == 0.5 || u.abs() < 1e-6 { 1.0 } else { clamp(v / u) };
        v2(axis(handle.x, u.x, v.x), axis(handle.y, u.y, v.y))
    };
    (factors, anchor)
}

/// Límites (mínimo, máximo) del ancho del panel lateral para que la mesa de
/// trabajo conserve al menos `canvas_min` de ancho. Siempre `min <= max`.
pub fn panel_limits(screen_w: f32, canvas_min: f32, panel_min: f32) -> (f32, f32) {
    let hi = (screen_w - canvas_min).max(panel_min);
    (panel_min.min(hi), hi)
}

/// Ancho de las capas cuando van al lado de las pestañas (mitad, con topes).
pub fn layers_width(avail: f32) -> f32 {
    (avail * 0.45).clamp(140.0, (avail - 160.0).max(140.0))
}

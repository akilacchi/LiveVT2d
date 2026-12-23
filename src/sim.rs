//! Deformación por cadena de puntos y físicas de péndulo (Verlet).
use crate::math::{v2, V2, Xf};
use crate::model::Physics;

pub const GRID: usize = 24;

pub fn seg_dist(p: V2, a: V2, b: V2) -> f32 {
    let ab = b - a;
    let l2 = ab.x * ab.x + ab.y * ab.y;
    let t = if l2 > 0.0 { (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (p - (a + ab * t)).len()
}

/// Posición deformada de un punto según cuánto se movió cada eslabón.
pub fn skin(p: V2, rest: &[V2], pose: &[V2]) -> V2 {
    skin_limited(p, rest, pose, std::f32::consts::PI)
}

/// Como `skin`, con el giro de cada eslabón acotado a ±`limit` radianes.
pub fn skin_limited(p: V2, rest: &[V2], pose: &[V2], limit: f32) -> V2 {
    let n = rest.len().min(pose.len());
    if n == 0 {
        return p;
    }
    if n == 1 {
        return p + (pose[0] - rest[0]);
    }
    let mut sum = v2(0.0, 0.0);
    let mut total = 0.0;
    for i in 0..n - 1 {
        let d = seg_dist(p, rest[i], rest[i + 1]);
        let w = 1.0 / (d * d * d * d + 1.0);
        let mut turn = (pose[i + 1] - pose[i]).angle() - (rest[i + 1] - rest[i]).angle();
        // Giro normalizado y acotado: un eslabón nunca da la vuelta entera a la imagen.
        turn = (turn + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        let turn = turn.clamp(-limit, limit);
        sum = sum + (pose[i] + (p - rest[i]).rot(turn)) * w;
        total += w;
    }
    sum * (1.0 / total)
}

/// Cuánto le afectan las físicas a un punto (0 = nada, 1 = todo) según las zonas
/// inmunes: dentro del radio no se mueve y el borde se desvanece hasta 1,35 veces el radio.
pub fn immunity(p: V2, zones: &[(V2, f32)]) -> f32 {
    let mut k: f32 = 1.0;
    for &(c, r) in zones {
        let d = (p - c).len();
        let t = ((d - r) / (r * 0.35).max(1e-3)).clamp(0.0, 1.0);
        k = k.min(t * t * (3.0 - 2.0 * t));
    }
    k
}

/// Como `immunity`, para zonas dibujadas a mano: dentro no se mueve nada y fuera el
/// efecto vuelve poco a poco en una franja proporcional al tamaño de la zona.
pub fn immunity_poly(p: V2, polys: &[Vec<V2>]) -> f32 {
    let mut k: f32 = 1.0;
    for poly in polys {
        if poly.len() < 3 {
            continue;
        }
        if crate::zone::inside(poly, p) {
            return 0.0;
        }
        let mut d = f32::MAX;
        for i in 0..poly.len() {
            d = d.min(seg_dist(p, poly[i], poly[(i + 1) % poly.len()]));
        }
        let (mut lo, mut hi) = (v2(f32::MAX, f32::MAX), v2(f32::MIN, f32::MIN));
        for q in poly {
            lo = v2(lo.x.min(q.x), lo.y.min(q.y));
            hi = v2(hi.x.max(q.x), hi.y.max(q.y));
        }
        let feather = (((hi.x - lo.x) * (hi.y - lo.y)).max(1.0).sqrt() * 0.25).max(6.0);
        let t = (d / feather).clamp(0.0, 1.0);
        k = k.min(t * t * (3.0 - 2.0 * t));
    }
    k
}

/// Cuánto sigue un punto a una cuerda: nada en el anclaje y por detrás de él,
/// del todo a partir del primer tercio.
fn follow(p: V2, rope: &[V2; 3]) -> f32 {
    let axis = rope[2] - rope[0];
    let length = axis.len();
    if length < 1e-3 {
        return 0.0;
    }
    let along = ((p.x - rope[0].x) * axis.x + (p.y - rope[0].y) * axis.y) / length;
    let t = (along / (length * 0.33)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Deforma `p` con las físicas. `shaped` es el punto tras la cadena.
/// Con varias cuerdas, cada punto mezcla suavemente las más cercanas (si saltara de
/// una a otra de golpe, la imagen se rasgaría entre dos cuerdas que se mueven distinto).
pub fn hang(shaped: V2, rest: &[[V2; 3]], live: &[[V2; 3]]) -> V2 {
    // Ancho de la mezcla: algo menos que la separación entre anclajes.
    let mut spacing = f32::MAX;
    for (i, a) in rest.iter().enumerate() {
        for b in &rest[i + 1..] {
            spacing = spacing.min((a[0] - b[0]).len());
        }
    }
    let soft = if spacing.is_finite() && spacing < f32::MAX { (spacing * 0.7).max(30.0) } else { 1.0 };
    let mut sum = v2(0.0, 0.0);
    let mut total = 0.0;
    let mut reach: f32 = 0.0;
    for (r, l) in rest.iter().zip(live) {
        let d = seg_dist(shaped, r[0], r[1]).min(seg_dist(shaped, r[1], r[2]));
        let w = if rest.len() > 1 {
            let q = 1.0 + (d / soft) * (d / soft);
            1.0 / (q * q)
        } else {
            1.0 / (d * d * d * d + 1.0)
        };
        sum = sum + (skin_limited(shaped, r, l, 0.6) - shaped) * (follow(shaped, r) * w);
        total += w;
        reach = reach.max((r[2] - r[0]).len());
    }
    if total <= 0.0 {
        return shaped;
    }
    let mut shift = sum * (1.0 / total);
    // Un tope por seguridad: nada se mueve más que ~1,3 veces lo que mide la cuerda.
    let cap = reach * 1.3;
    if cap > 0.0 && shift.len() > cap {
        shift = shift * (cap / shift.len());
    }
    shaped + shift
}

/// Divisiones de la malla en horizontal y vertical.
pub type Dim = (usize, usize);

/// Malla automática: una división cada ~20 unidades de imagen, entre 8 y 40.
pub fn auto_grid(size: V2) -> Dim {
    let n = |v: f32| ((v / 20.0).round() as usize).clamp(8, 40);
    (n(size.x), n(size.y))
}

/// Divisiones de una capa: las suyas si las fijó a mano (0 = automática) o las automáticas.
pub fn grid_for(manual: [u8; 2], size: V2) -> Dim {
    let auto = auto_grid(size);
    let pick = |m: u8, a: usize| if m == 0 { a } else { (m as usize).clamp(2, 80) };
    (pick(manual[0], auto.0), pick(manual[1], auto.1))
}

/// Vértices de la malla sobre un rectángulo de la imagen, ya deformados.
pub fn mesh(min: V2, size: V2, warp: &[V2], rest: &[V2], pose: &[V2]) -> Vec<V2> {
    mesh_reach(min, size, warp, rest, pose, 0.0, (GRID, GRID))
}

/// Como `mesh`, pero la cadena solo arrastra lo que tiene cerca: a más de `reach`
/// de ella la imagen se queda quieta. Con `reach` 0 afecta a toda la imagen.
pub fn mesh_reach(min: V2, size: V2, warp: &[V2], rest: &[V2], pose: &[V2], reach: f32, dim: Dim) -> Vec<V2> {
    let (nx, ny) = dim;
    let limited = reach > 0.0 && rest.len() >= 2;
    let mut out = Vec::with_capacity((nx + 1) * (ny + 1));
    for j in 0..=ny {
        for i in 0..=nx {
            let f = v2(i as f32 / nx as f32, j as f32 / ny as f32);
            let p = min + v2(size.x * f.x, size.y * f.y) + crate::zone::warp(warp, f);
            out.push(if limited { p + (skin(p, rest, pose) - p) * chain_influence(p, rest, reach) } else { skin(p, rest, pose) });
        }
    }
    out
}

/// 1 sobre la cadena y 0 a `reach` o más de ella, con una transición suave.
pub fn chain_influence(p: V2, rest: &[V2], reach: f32) -> f32 {
    let d = rest.windows(2).map(|w| seg_dist(p, w[0], w[1])).fold(f32::MAX, f32::min);
    let t = (1.0 - d / reach.max(1e-3)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn triangles() -> Vec<[usize; 3]> {
    triangles_dim((GRID, GRID))
}

pub fn triangles_dim(dim: Dim) -> Vec<[usize; 3]> {
    let (nx, ny) = dim;
    let mut out = Vec::with_capacity(nx * ny * 2);
    for j in 0..ny {
        for i in 0..nx {
            let a = j * (nx + 1) + i;
            let (b, c, d) = (a + 1, a + nx + 1, a + nx + 2);
            out.push([a, b, c]);
            out.push([b, d, c]);
        }
    }
    out
}

/// Ensancha la zona elíptica (centro, radios) sin mover su borde exterior.
pub fn bulge(p: V2, center: V2, radius: V2, amount: f32) -> V2 {
    let d = p - center;
    let r = v2(d.x / radius.x.max(1.0), d.y / radius.y.max(1.0)).len();
    // Efecto completo en el centro, nulo a partir de 1,4 radios.
    let w = (1.0 - r / 1.4).clamp(0.0, 1.0);
    p + d * (amount * w * w * (3.0 - 2.0 * w))
}

/// Coordenada de textura (0..1) bajo el punto `p` en una malla ya deformada.
pub fn hit_uv(p: V2, verts: &[V2]) -> Option<V2> {
    hit_uv_dim(p, verts, (GRID, GRID))
}

pub fn hit_uv_dim(p: V2, verts: &[V2], dim: Dim) -> Option<V2> {
    let (nx, ny) = dim;
    let uv = |i: usize| v2((i % (nx + 1)) as f32 / nx as f32, (i / (nx + 1)) as f32 / ny as f32);
    for [a, b, c] in triangles_dim(dim) {
        let (va, vb, vc) = (verts[a], verts[b], verts[c]);
        let det = (vb.y - vc.y) * (va.x - vc.x) + (vc.x - vb.x) * (va.y - vc.y);
        if det.abs() < 1e-6 {
            continue;
        }
        let l1 = ((vb.y - vc.y) * (p.x - vc.x) + (vc.x - vb.x) * (p.y - vc.y)) / det;
        let l2 = ((vc.y - va.y) * (p.x - vc.x) + (va.x - vc.x) * (p.y - vc.y)) / det;
        let l3 = 1.0 - l1 - l2;
        if l1 >= 0.0 && l2 >= 0.0 && l3 >= 0.0 {
            return Some(uv(a) * l1 + uv(b) * l2 + uv(c) * l3);
        }
    }
    None
}

#[derive(Default)]
pub struct Rope {
    pos: Vec<V2>,
    prev: Vec<V2>,
    /// Desviación mostrada, suavizada por la inercia.
    lag: Vec<V2>,
    time: f32,
}

pub const DT: f32 = 1.0 / 120.0;

impl Rope {
    /// Traslada la cuerda con su anclaje cuando este salta de golpe (p. ej. al
    /// reflejar la escena), para que no se agite como si hubiera recibido un golpe.
    pub fn rebase(&mut self, world: Xf, pose: &[V2]) {
        let (Some(&first), Some(&old)) = (pose.first(), self.pos.first()) else { return };
        let shift = world.apply(first) - old;
        for p in self.pos.iter_mut().chain(self.prev.iter_mut()) {
            *p = *p + shift;
        }
    }

    /// Avanza un paso y devuelve la pose resultante en coordenadas de la imagen.
    pub fn step(&mut self, world: Xf, pose: &[V2], ph: &Physics) -> Vec<V2> {
        let target: Vec<V2> = pose.iter().map(|&p| world.apply(p)).collect();
        if target.is_empty() {
            return Vec::new();
        }
        if self.pos.len() != target.len() {
            self.pos = target.clone();
            self.prev = target.clone();
            self.lag = vec![v2(0.0, 0.0); target.len()];
        }
        let dt = DT * ph.speed;
        let reach: f32 = target.windows(2).map(|w| (w[1] - w[0]).len()).sum::<f32>().max(1.0);
        self.time += dt;
        self.pos[0] = target[0];
        self.prev[0] = target[0];
        for i in 1..target.len() {
            let p = self.pos[i];
            let mut vel = (p - self.prev[i]) * (1.0 - ph.damping * 0.15);
            // El rastreo llega a saltos: una velocidad enorme lanzaría el pelo por los aires.
            let cap = reach * 0.03;
            if vel.len() > cap {
                vel = vel * (cap / vel.len());
            }
            self.prev[i] = p;
            // Ráfagas: dos ondas desfasadas por eslabón, casi siempre hacia un lado.
            let t = self.time;
            let gust = 0.6 + 0.6 * (t * 1.7 - i as f32 * 0.8).sin() + 0.3 * (t * 4.3 + i as f32).sin();
            let mut next = p + vel + v2(ph.wind * 40.0 * gust, ph.gravity) * (dt * dt);
            next = next + (target[i] - next) * (ph.stiffness * ph.stiffness * 0.2);
            let length = (target[i] - target[i - 1]).len();
            let d = next - self.pos[i - 1];
            if d.len() > 1e-4 {
                next = self.pos[i - 1] + d * (length / d.len());
            }
            // El pelo nunca se aleja de su sitio más de una fracción de lo que mide.
            let away = next - target[i];
            let max_away = reach * 0.4 * (i as f32 / (target.len() - 1) as f32).max(0.35);
            if ph.gravity < 200.0 && away.len() > max_away {
                next = target[i] + away * (max_away / away.len());
                let d = next - self.pos[i - 1];
                if d.len() > 1e-4 {
                    next = self.pos[i - 1] + d * (length / d.len());
                }
            }
            self.pos[i] = next;
        }
        let tau = ph.inertia * ph.inertia * 1.2;
        let alpha = DT / (tau + DT);
        (0..target.len())
            .map(|i| {
                self.lag[i] = self.lag[i] + (self.pos[i] - target[i] - self.lag[i]) * alpha;
                world.inverse(target[i] + self.lag[i])
            })
            .collect()
    }
}

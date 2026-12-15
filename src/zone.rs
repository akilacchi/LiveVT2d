//! Contornos de la pluma y recorte de píxeles.
use crate::math::{v2, V2};

/// Nodo de la pluma: punto y tirador de salida (el de entrada es el opuesto).
#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub p: V2,
    pub h: V2,
}

/// Convierte los nodos en un polígono; `closed` une el último con el primero.
pub fn flatten(nodes: &[Node], closed: bool) -> Vec<V2> {
    let Some(first) = nodes.first() else { return Vec::new() };
    let mut out = vec![first.p];
    let segments = if closed { nodes.len() } else { nodes.len() - 1 };
    for i in 0..segments {
        let (a, b) = (nodes[i], nodes[(i + 1) % nodes.len()]);
        if a.h == v2(0.0, 0.0) && b.h == v2(0.0, 0.0) {
            out.push(b.p);
            continue;
        }
        let (c1, c2) = (a.p + a.h, b.p - b.h);
        for s in 1..=16 {
            let t = s as f32 / 16.0;
            let u = 1.0 - t;
            out.push(a.p * (u * u * u) + c1 * (3.0 * u * u * t) + c2 * (3.0 * u * t * t) + b.p * (t * t * t));
        }
    }
    if closed {
        out.pop();
    }
    out
}

/// Rectángulo de píxeles [x0, y0, x1, y1] que ocupa el polígono dentro de la imagen.
pub fn bounds(poly: &[V2], w: usize, h: usize) -> [usize; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (w as f32, h as f32, 0.0f32, 0.0f32);
    for p in poly {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    let x0 = (x0.floor().max(0.0) as usize).min(w);
    let y0 = (y0.floor().max(0.0) as usize).min(h);
    [x0, y0, (x1.ceil().max(0.0) as usize).clamp(x0, w), (y1.ceil().max(0.0) as usize).clamp(y0, h)]
}

/// Tramos horizontales [a, b) cuyo centro de píxel queda dentro del polígono.
fn spans(poly: &[V2], y: usize, x0: usize, x1: usize) -> Vec<(usize, usize)> {
    let cy = y as f32 + 0.5;
    let mut xs = Vec::new();
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.y <= cy) != (b.y <= cy) {
            xs.push(a.x + (cy - a.y) / (b.y - a.y) * (b.x - a.x));
        }
    }
    xs.sort_by(f32::total_cmp);
    let edge = |x: f32| ((x - 0.5).ceil().max(0.0) as usize).clamp(x0, x1);
    xs.chunks_exact(2).map(|p| (edge(p[0]), edge(p[1]))).filter(|(a, b)| a < b).collect()
}

pub fn inside(poly: &[V2], p: V2) -> bool {
    let mut inside = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.y <= p.y) != (b.y <= p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

/// Devuelve los píxeles de `rect`: solo lo interior a `clip` (si no está vacío)
/// y sin los `holes` (transparentes, o rellenos con el color que los rodea).
pub fn cut(rgba: &[u8], w: usize, rect: [usize; 4], clip: &[V2], holes: &[(&[V2], bool)]) -> Vec<u8> {
    let [x0, y0, x1, y1] = rect;
    let rw = x1 - x0;
    let mut out = vec![0u8; rw * (y1 - y0) * 4];
    for y in y0..y1 {
        let row = (y - y0) * rw * 4;
        let keep = if clip.is_empty() { vec![(x0, x1)] } else { spans(clip, y, x0, x1) };
        for (a, b) in keep {
            out[row + (a - x0) * 4..row + (b - x0) * 4].copy_from_slice(&rgba[(y * w + a) * 4..(y * w + b) * 4]);
        }
    }
    let height = if w == 0 { 0 } else { rgba.len() / 4 / w };
    for &(hole, fill) in holes {
        let color = if fill { around(rgba, w, height, hole) } else { [0; 4] };
        for y in y0..y1 {
            let row = (y - y0) * rw * 4;
            for (a, b) in spans(hole, y, x0, x1) {
                for px in out[row + (a - x0) * 4..row + (b - x0) * 4].chunks_exact_mut(4) {
                    // Solo se rellena donde la capa tenía dibujo.
                    if px[3] > 0 {
                        px.copy_from_slice(&color);
                    }
                }
            }
        }
    }
    out
}

/// Color medio de los píxeles opacos justo por fuera del contorno.
fn around(rgba: &[u8], w: usize, h: usize, poly: &[V2]) -> [u8; 4] {
    let n = poly.len().max(1) as f32;
    let center = poly.iter().fold(v2(0.0, 0.0), |a, &p| a + p) * (1.0 / n);
    let mut sum = [0u32; 4];
    let mut count = 0;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        for s in 0..8 {
            let p = a + (b - a) * (s as f32 / 8.0);
            let out = p - center;
            let q = p + out * (3.0 / out.len().max(1.0));
            if q.x < 0.0 || q.y < 0.0 || q.x >= w as f32 || q.y >= h as f32 {
                continue;
            }
            let i = (q.y as usize * w + q.x as usize) * 4;
            if rgba[i + 3] > 200 {
                for c in 0..4 {
                    sum[c] += rgba[i + c] as u32;
                }
                count += 1;
            }
        }
    }
    if count == 0 {
        return [0; 4];
    }
    sum.map(|v| (v / count) as u8)
}

/// Rectángulo [x0, y0, x1, y1] de los píxeles que no son transparentes.
pub fn opaque_bounds(rgba: &[u8], w: usize, h: usize) -> [usize; 4] {
    let mut r = [w, h, 0, 0];
    for y in 0..h {
        for x in 0..w {
            if rgba[(y * w + x) * 4 + 3] > 0 {
                r = [r[0].min(x), r[1].min(y), r[2].max(x + 1), r[3].max(y + 1)];
            }
        }
    }
    if r[2] == 0 { [0, 0, w, h] } else { r }
}

/// Multiplica la transparencia de un recorte por la de la máscara.
/// `alpha(p)` recibe el centro de cada píxel en coordenadas de la imagen.
pub fn mask(pixels: &mut [u8], rect: [usize; 4], alpha: impl Fn(V2) -> u8) {
    let width = rect[2] - rect[0];
    for (i, px) in pixels.chunks_exact_mut(4).enumerate() {
        if px[3] > 0 {
            let p = v2((rect[0] + i % width) as f32 + 0.5, (rect[1] + i / width) as f32 + 0.5);
            px[3] = (px[3] as u32 * alpha(p) as u32 / 255) as u8;
        }
    }
}

/// Color más repetido entre los píxeles opacos (el blanco del ojo).
pub fn common_color(rgba: &[u8]) -> [u8; 3] {
    let mut bins = vec![(0u32, [0u32; 3]); 4096];
    for px in rgba.chunks_exact(4) {
        if px[3] > 200 {
            let bin = &mut bins[(px[0] as usize >> 4) << 8 | (px[1] as usize >> 4) << 4 | (px[2] as usize >> 4)];
            bin.0 += 1;
            for c in 0..3 {
                bin.1[c] += px[c] as u32;
            }
        }
    }
    match bins.iter().max_by_key(|b| b.0) {
        Some(&(n, sum)) if n > 0 => sum.map(|v| (v / n) as u8),
        _ => [255; 3],
    }
}

pub fn similar(px: &[u8], color: [u8; 3]) -> bool {
    (0..3).map(|c| (px[c] as i32 - color[c] as i32).abs()).sum::<i32>() < 90
}

/// Semiejes del recorrido de una pupila según su tamaño y el del ojo.
pub fn pupil_range(eye: V2, pupil: V2) -> V2 {
    let short = pupil.x.min(pupil.y);
    v2(((eye.x - pupil.x) * 0.5).max(0.0) + short * 0.4, ((eye.y - pupil.y) * 0.5).max(0.0) + short * 0.25)
}

/// Rejilla de deformación: columnas y filas de puntos.
pub const WARP_COLS: usize = 5;
pub const WARP_ROWS: usize = 3;

/// Posición sin deformar (0..1) del punto `n` de la rejilla.
pub fn warp_point(n: usize) -> V2 {
    v2((n % WARP_COLS) as f32 / (WARP_COLS - 1) as f32, (n / WARP_COLS) as f32 / (WARP_ROWS - 1) as f32)
}

/// Curva suave que pasa por p1 (t = 0) y p2 (t = 1).
fn spline(p0: V2, p1: V2, p2: V2, p3: V2, t: f32) -> V2 {
    let (t2, t3) = (t * t, t * t * t);
    (p1 * 2.0 + (p2 - p0) * t + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * t2 + (p1 * 3.0 - p0 - p2 * 3.0 + p3) * t3) * 0.5
}

/// Desplazamiento en la posición `f` (0..1 en cada eje) del rectángulo deformado.
pub fn warp(offsets: &[V2], f: V2) -> V2 {
    if offsets.len() != WARP_COLS * WARP_ROWS {
        return v2(0.0, 0.0);
    }
    // Índice del tramo y posición dentro de él.
    let split = |x: f32, n: usize| {
        let x = x.clamp(0.0, 1.0) * (n - 1) as f32;
        let i = (x as usize).min(n - 2);
        (i, x - i as f32)
    };
    let ((col, tx), (row, ty)) = (split(f.x, WARP_COLS), split(f.y, WARP_ROWS));
    let at = |c: isize, r: isize| {
        // Fuera de la rejilla se prolonga la pendiente del borde.
        let get = |c: usize, r: usize| offsets[r * WARP_COLS + c];
        let line = |r: usize| match c {
            -1 => get(0, r) * 2.0 - get(1, r),
            c if c as usize >= WARP_COLS => get(WARP_COLS - 1, r) * 2.0 - get(WARP_COLS - 2, r),
            c => get(c as usize, r),
        };
        match r {
            -1 => line(0) * 2.0 - line(1),
            r if r as usize >= WARP_ROWS => line(WARP_ROWS - 1) * 2.0 - line(WARP_ROWS - 2),
            r => line(r as usize),
        }
    };
    let (c, r) = (col as isize, row as isize);
    let along = |r: isize| spline(at(c - 1, r), at(c, r), at(c + 1, r), at(c + 2, r), tx);
    spline(along(r - 1), along(r), along(r + 1), along(r + 2), ty)
}

/// Zona segura inicial de una pupila. `eye` es el centro del ojo visto desde el
/// reposo de la pupila; los tamaños van en píxeles de la imagen de la pupila.
/// Con ella la pupila llega hasta el borde del ojo sin salirse.
pub fn default_safe(eye: V2, eye_size: V2, pupil_size: V2) -> (V2, V2, f32) {
    let radius = |e: f32, p: f32| ((e - p) * 0.5).max(e * 0.1);
    (eye, v2(radius(eye_size.x, pupil_size.x), radius(eye_size.y, pupil_size.y)), 0.0)
}

/// Desplazamiento de la pupila: con `strength` 0 está en reposo y con 1 en el
/// borde de su zona, en la dirección `dir`.
pub fn safe_look(dir: V2, strength: f32, safe: (V2, V2, f32)) -> V2 {
    let len = dir.len();
    if len < 1e-4 {
        return v2(0.0, 0.0);
    }
    let (center, radius, angle) = safe;
    // La dirección se mide en los ejes de la elipse girada.
    let d = dir.rot(-angle) * (1.0 / len);
    (center + v2(d.x * radius.x, d.y * radius.y).rot(angle)) * strength.clamp(0.0, 1.0)
}

/// Cuánto baja un punto de la cara al abrir la mandíbula (0..1): nada por encima
/// de la línea de la boca y todo en la barbilla. `y` se mide desde arriba.
pub fn jaw_weight(y: f32, line: f32, height: f32) -> f32 {
    let t = ((y - line + height * 0.04) / (height * 0.2).max(1.0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Cuánto baja un punto cuando la mandíbula se ha marcado con la pluma: el
/// borde superior queda quieto, el resto baja, y fuera se desvanece en `feather`.
pub fn jaw_area_weight(poly: &[V2], p: V2, feather: f32) -> f32 {
    if poly.len() < 3 {
        return 0.0;
    }
    let (mut lo, mut hi) = (poly[0].y, poly[0].y);
    for q in poly {
        lo = lo.min(q.y);
        hi = hi.max(q.y);
    }
    // Rampa desde el borde superior del contorno en esa columna.
    let ramp = |q: V2| {
        let mut top = f32::MAX;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a.x <= q.x) != (b.x <= q.x) {
                top = top.min(a.y + (q.x - a.x) / (b.x - a.x) * (b.y - a.y));
            }
        }
        if top == f32::MAX {
            top = lo;
        }
        let t = ((q.y - top) / ((hi - lo) * 0.3).max(1.0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    if inside(poly, p) {
        return ramp(p);
    }
    let mut near = (f32::MAX, p);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let ab = b - a;
        let len2 = (ab.x * ab.x + ab.y * ab.y).max(1e-6);
        let t = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / len2).clamp(0.0, 1.0);
        let q = a + ab * t;
        if (p - q).len() < near.0 {
            near = ((p - q).len(), q);
        }
    }
    ramp(near.1) * (1.0 - near.0 / feather.max(1.0)).max(0.0)
}

/// Refleja una deformación de izquierda a derecha (`horizontal`) o de arriba abajo.
pub fn mirror_warp(offsets: &[V2], horizontal: bool) -> Vec<V2> {
    (0..WARP_COLS * WARP_ROWS)
        .map(|n| {
            let (col, row) = (n % WARP_COLS, n / WARP_COLS);
            let from = if horizontal { row * WARP_COLS + WARP_COLS - 1 - col } else { (WARP_ROWS - 1 - row) * WARP_COLS + col };
            let d = offsets.get(from).copied().unwrap_or_default();
            if horizontal { v2(-d.x, d.y) } else { v2(d.x, -d.y) }
        })
        .collect()
}

/// Reparte un movimiento de puntos de la rejilla de forma simétrica: cada punto
/// y su reflejo se mueven en espejo, siguiendo al que se agarra. La columna
/// central solo sube y baja.
pub fn symmetric_steps(moved: &[usize], grabbed: usize, step: V2) -> Vec<(usize, V2)> {
    let middle = (WARP_COLS - 1) / 2;
    let opposite = |n: usize| n - n % WARP_COLS + WARP_COLS - 1 - n % WARP_COLS;
    let mut all = Vec::new();
    for &n in moved {
        for m in [n, opposite(n)] {
            if !all.contains(&m) {
                all.push(m);
            }
        }
    }
    let right = grabbed % WARP_COLS > middle;
    all.into_iter()
        .map(|n| {
            let col = n % WARP_COLS;
            let value = if col == middle {
                v2(0.0, step.y)
            } else if (col > middle) == right {
                step
            } else {
                v2(-step.x, step.y)
            };
            (n, value)
        })
        .collect()
}

/// Copia en espejo una mitad de la deformación sobre la otra.
pub fn mirror_half(offsets: &[V2], from_left: bool) -> Vec<V2> {
    let middle = (WARP_COLS - 1) / 2;
    let flipped = mirror_warp(offsets, true);
    (0..WARP_COLS * WARP_ROWS)
        .map(|n| {
            let col = n % WARP_COLS;
            let own = offsets.get(n).copied().unwrap_or_default();
            if col == middle {
                v2(0.0, own.y)
            } else if (col < middle) == from_left {
                own
            } else {
                flipped[n]
            }
        })
        .collect()
}

/// Contornos de las piezas sueltas de un dibujo, de mayor a menor. `solid` dice
/// qué píxeles son dibujo; lo que queda a menos de `radius` píxeles se toma como
/// una sola pieza y las motas de menos de `min_area` píxeles se descartan.
pub fn islands(solid: &[bool], w: usize, h: usize, radius: usize, min_area: usize) -> Vec<Vec<V2>> {
    // Se engorda el dibujo para incluir sus bordes suaves.
    let spread = |src: &[bool], across: bool| -> Vec<bool> {
        let (lines, length) = if across { (h, w) } else { (w, h) };
        let at = |line: usize, i: usize| if across { line * w + i } else { i * w + line };
        let mut out = vec![false; w * h];
        for line in 0..lines {
            let mut reach = 0;
            for i in 0..length {
                if src[at(line, i)] {
                    for j in i.saturating_sub(radius).max(reach)..(i + radius + 1).min(length) {
                        out[at(line, j)] = true;
                    }
                    reach = (i + radius + 1).min(length);
                }
            }
        }
        out
    };
    let fat = spread(&spread(solid, true), false);

    let mut label = vec![0u32; w * h];
    let mut found: Vec<(usize, Vec<V2>)> = Vec::new();
    let mut next = 0;
    for start in 0..w * h {
        if !fat[start] || label[start] != 0 {
            continue;
        }
        next += 1;
        label[start] = next;
        let mut stack = vec![start];
        let mut area = 0;
        while let Some(i) = stack.pop() {
            area += solid[i] as usize;
            let (x, y) = (i % w, i / w);
            // Solo por los lados, para que el contorno sea de una pieza.
            let near = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)];
            for j in near.into_iter().flatten() {
                if fat[j] && label[j] == 0 {
                    label[j] = next;
                    stack.push(j);
                }
            }
        }
        if area >= min_area.max(1) {
            let outline = trace(&label, w, h, start, next);
            found.push((area, simplify(&outline, (radius as f32 * 0.7).max(0.5))));
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|f| f.1).collect()
}

/// Recorre el borde exterior de una pieza por las aristas de sus píxeles.
/// `start` es su primer píxel en orden de lectura.
fn trace(label: &[u32], w: usize, h: usize, start: usize, id: u32) -> Vec<V2> {
    let own = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && label[y as usize * w + x as usize] == id;
    // Direcciones: derecha, abajo, izquierda, arriba.
    const STEP: [(i64, i64); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    // Píxeles a la izquierda y a la derecha de la marcha, desde una esquina.
    const AHEAD: [[(i64, i64); 2]; 4] = [[(0, -1), (0, 0)], [(0, 0), (-1, 0)], [(-1, 0), (-1, -1)], [(-1, -1), (0, -1)]];
    let first = ((start % w) as i64, (start / w) as i64);
    let (mut at, mut dir) = (first, 0usize);
    let mut out = Vec::new();
    for _ in 0..4 * w * h + 4 {
        out.push(v2(at.0 as f32, at.1 as f32));
        at = (at.0 + STEP[dir].0, at.1 + STEP[dir].1);
        let [left, right] = AHEAD[dir].map(|d| own(at.0 + d.0, at.1 + d.1));
        dir = if left { (dir + 3) % 4 } else if right { dir } else { (dir + 1) % 4 };
        if at == first && dir == 0 {
            break;
        }
    }
    out
}

/// Quita vértices que se apartan menos de `tolerance` del contorno.
fn simplify(loop_: &[V2], tolerance: f32) -> Vec<V2> {
    if loop_.len() < 8 {
        return loop_.to_vec();
    }
    let distance = |p: V2, a: V2, b: V2| {
        let ab = b - a;
        let t = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / (ab.x * ab.x + ab.y * ab.y).max(1e-6)).clamp(0.0, 1.0);
        (p - (a + ab * t)).len()
    };
    let n = loop_.len();
    let far = (0..n).max_by(|&a, &b| (loop_[a] - loop_[0]).len().total_cmp(&(loop_[b] - loop_[0]).len())).unwrap_or(0);
    let mut keep = vec![false; n + 1];
    (keep[0], keep[far], keep[n]) = (true, true, true);
    let mut spans = vec![(0, far), (far, n)];
    while let Some((a, b)) = spans.pop() {
        let (pa, pb) = (loop_[a], loop_[b % n]);
        let worst = (a + 1..b).map(|i| (i, distance(loop_[i], pa, pb))).max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, d)) = worst {
            if d > tolerance {
                keep[i] = true;
                spans.push((a, i));
                spans.push((i, b));
            }
        }
    }
    (0..n).filter(|&i| keep[i]).map(|i| loop_[i]).collect()
}

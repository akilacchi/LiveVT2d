//! Lineart limpio a partir de un dibujo: ajustes de imagen, detección automática de
//! las líneas por contraste local, correcciones manuales y trazado a SVG.

/// Ajustes previos a la detección.
#[derive(Clone, Copy, Debug)]
pub struct Adjust {
    /// -1 a 1 (0 = igual).
    pub contrast: f32,
    /// 0,3 a 3 (1 = igual); más alto aclara las medias tintas.
    pub gamma: f32,
    /// 0 a 2 (1 = igual); 0 pasa a grises.
    pub saturation: f32,
}

impl Default for Adjust {
    fn default() -> Self {
        Adjust { contrast: 0.0, gamma: 1.0, saturation: 1.0 }
    }
}

/// Parámetros de la detección automática.
#[derive(Clone, Copy, Debug)]
pub struct Detect {
    /// 0 a 1: cuanto más alta, más trazos tenues se cogen.
    pub sensitivity: f32,
    /// Radio (px) de la zona con la que se compara cada píxel.
    pub radius: usize,
    /// Píxeles más claros que esto (0 a 1) nunca son línea.
    pub white: f32,
    /// Se descartan manchas de menos píxeles que esto.
    pub min_area: usize,
    /// Grosor: positivo engorda las líneas, negativo las afina (en píxeles).
    pub grow: i32,
}

impl Default for Detect {
    fn default() -> Self {
        Detect { sensitivity: 0.5, radius: 12, white: 0.9, min_area: 4, grow: 0 }
    }
}

/// Imagen en grises (0 = negro, 1 = blanco) con los ajustes aplicados; lo transparente cuenta como blanco.
pub fn gray(rgba: &[u8], adjust: &Adjust) -> Vec<f32> {
    let contrast = 1.0 + adjust.contrast.clamp(-1.0, 1.0) * 2.0;
    let inv_gamma = 1.0 / adjust.gamma.clamp(0.1, 5.0);
    rgba.chunks_exact(4)
        .map(|p| {
            let a = p[3] as f32 / 255.0;
            let mut c = [0.0f32; 3];
            for k in 0..3 {
                // Sobre blanco.
                c[k] = (p[k] as f32 / 255.0) * a + (1.0 - a);
            }
            let luma = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
            for v in c.iter_mut() {
                *v = luma + (*v - luma) * adjust.saturation;
            }
            let mut out = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
            out = ((out - 0.5) * contrast + 0.5).clamp(0.0, 1.0);
            out.powf(inv_gamma).clamp(0.0, 1.0)
        })
        .collect()
}

/// Cuánto más oscuro es cada píxel que su entorno (0 a 1). Los más claros que `white` valen -1.
pub fn contrast_map(gray: &[f32], w: usize, h: usize, radius: usize, white: f32) -> Vec<f32> {
    let n = w * h;
    if n == 0 || gray.len() != n {
        return vec![-1.0; n];
    }
    // Imagen integral para la media local.
    let stride = w + 1;
    let mut integral = vec![0.0f64; stride * (h + 1)];
    for y in 0..h {
        let mut row = 0.0f64;
        for x in 0..w {
            row += gray[y * w + x] as f64;
            integral[(y + 1) * stride + x + 1] = integral[y * stride + x + 1] + row;
        }
    }
    let r = radius.max(1);
    let mut out = vec![-1.0f32; n];
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(h));
        for x in 0..w {
            let g = gray[y * w + x];
            if g >= white {
                continue;
            }
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
            let sum = integral[y1 * stride + x1] - integral[y0 * stride + x1] - integral[y1 * stride + x0] + integral[y0 * stride + x0];
            let mean = (sum / ((x1 - x0) * (y1 - y0)) as f64) as f32;
            out[y * w + x] = mean - g;
        }
    }
    out
}

/// Diferencia de contraste mínima para ser línea con esa sensibilidad (0 a 1).
pub fn delta_for(sensitivity: f32) -> f32 {
    (1.0 - sensitivity.clamp(0.0, 1.0)) * 0.30 + 0.01
}

/// Detecta las líneas: un píxel es línea si es bastante más oscuro que su entorno.
pub fn auto_mask(gray: &[f32], w: usize, h: usize, d: &Detect) -> Vec<bool> {
    let n = w * h;
    if n == 0 || gray.len() != n {
        return vec![false; n];
    }
    let delta = delta_for(d.sensitivity);
    let mut mask: Vec<bool> = contrast_map(gray, w, h, d.radius, d.white).iter().map(|&c| c > delta).collect();
    if d.min_area > 1 {
        despeckle(&mut mask, w, h, d.min_area);
    }
    if d.grow != 0 {
        mask = grow(&mask, w, h, d.grow);
    }
    mask
}

/// De `mask`, solo las zonas conectadas que tocan alguna de las `seeds`.
pub fn connected_to(mask: &[bool], w: usize, h: usize, seeds: &[bool]) -> Vec<bool> {
    let mut out = vec![false; w * h];
    let mut stack: Vec<usize> = (0..w * h).filter(|&i| mask[i] && seeds[i]).collect();
    for &i in &stack {
        out[i] = true;
    }
    while let Some(i) = stack.pop() {
        let (x, y) = (i % w, i / w);
        for j in [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)].into_iter().flatten() {
            if mask[j] && !out[j] {
                out[j] = true;
                stack.push(j);
            }
        }
    }
    out
}

/// Color medio (RGBA) de los píxeles marcados, o `None` si no hay ninguno.
pub fn mean_color(rgba: &[u8], marked: &[bool]) -> Option<[u8; 4]> {
    let (mut sum, mut n) = ([0u64; 4], 0u64);
    for (i, &m) in marked.iter().enumerate() {
        if m {
            for k in 0..4 {
                sum[k] += rgba[i * 4 + k] as u64;
            }
            n += 1;
        }
    }
    (n > 0).then(|| std::array::from_fn(|k| (sum[k] / n) as u8))
}

/// Qué quitar guiándose por una muestra: píxeles de `mask` con color parecido al de la muestra
/// (tolerancia de color), opcionalmente zonas enteras, y luego ensanchado (+) o reducido (-).
pub fn like_sample(rgba: &[u8], w: usize, h: usize, mask: &[bool], sample: &[bool], tolerance: u32, whole: bool, grow_by: i32) -> Vec<bool> {
    let Some(mean) = mean_color(rgba, sample) else { return vec![false; w * h] };
    let mut hits: Vec<bool> = (0..w * h).map(|i| mask[i] && crate::magic::dist(&rgba[i * 4..i * 4 + 4], &mean) <= tolerance).collect();
    // La muestra misma siempre cuenta (si está dentro de lo detectado).
    for i in 0..w * h {
        if sample[i] && mask[i] {
            hits[i] = true;
        }
    }
    if whole {
        hits = connected_to(mask, w, h, &hits);
    }
    if grow_by != 0 {
        hits = grow(&hits, w, h, grow_by);
    }
    hits.iter().zip(mask).map(|(&a, &b)| a && b).collect()
}

/// Quita las manchas de menos de `min_area` píxeles.
pub fn despeckle(mask: &mut [bool], w: usize, h: usize, min_area: usize) {
    let mut seen = vec![false; w * h];
    for start in 0..w * h {
        if !mask[start] || seen[start] {
            continue;
        }
        let mut stack = vec![start];
        let mut cells = Vec::new();
        seen[start] = true;
        while let Some(i) = stack.pop() {
            cells.push(i);
            let (x, y) = (i % w, i / w);
            for j in [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)].into_iter().flatten() {
                if mask[j] && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        if cells.len() < min_area {
            for i in cells {
                mask[i] = false;
            }
        }
    }
}

/// Engorda (steps > 0) o afina (steps < 0) la máscara.
pub fn grow(mask: &[bool], w: usize, h: usize, steps: i32) -> Vec<bool> {
    let mut cur = mask.to_vec();
    let on = steps > 0;
    for _ in 0..steps.unsigned_abs() {
        let mut next = cur.clone();
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let near = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)];
                if on {
                    if !cur[i] && near.iter().flatten().any(|&j| cur[j]) {
                        next[i] = true;
                    }
                } else if cur[i] && near.iter().flatten().any(|&j| !cur[j]) {
                    next[i] = false;
                }
            }
        }
        cur = next;
    }
    cur
}

/// Máscara final: la automática sin lo borrado a mano, más lo añadido a mano.
pub fn combine(auto: &[bool], add: &[bool], sub: &[bool]) -> Vec<bool> {
    auto.iter().zip(add).zip(sub).map(|((&a, &p), &s)| (a && !s) || p).collect()
}

/// Imagen del lineart: líneas del color dado sobre fondo transparente, con bordes suaves.
pub fn render(mask: &[bool], w: usize, h: usize, color: [u8; 3]) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let alpha = if mask[i] {
                255
            } else {
                let mut sum = 0;
                let mut cells = 0;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                        if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                            cells += 1;
                            sum += mask[ny as usize * w + nx as usize] as u32;
                        }
                    }
                }
                (sum as f32 / cells as f32 * 0.9 * 255.0) as u8
            };
            out[i * 4..i * 4 + 4].copy_from_slice(&[color[0], color[1], color[2], alpha]);
        }
    }
    out
}

/// Contornos de la máscara como bucles de vértices (los huecos salen como bucles aparte).
pub fn trace(mask: &[bool], w: usize, h: usize, tolerance: f32) -> Vec<Vec<(f32, f32)>> {
    use std::collections::HashMap;
    if mask.len() != w * h {
        return Vec::new();
    }
    let on = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && mask[y as usize * w + x as usize];
    let key = |x: i64, y: i64| (y as usize * (w + 1) + x as usize) as u32;
    // Aristas dirigidas (en el sentido de las agujas del reloj con y hacia abajo).
    let mut edges: Vec<((i64, i64), (i64, i64))> = Vec::new();
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            if !on(x, y) {
                continue;
            }
            if !on(x, y - 1) {
                edges.push(((x, y), (x + 1, y)));
            }
            if !on(x + 1, y) {
                edges.push(((x + 1, y), (x + 1, y + 1)));
            }
            if !on(x, y + 1) {
                edges.push(((x + 1, y + 1), (x, y + 1)));
            }
            if !on(x - 1, y) {
                edges.push(((x, y + 1), (x, y)));
            }
        }
    }
    let mut from: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, e) in edges.iter().enumerate() {
        from.entry(key(e.0 .0, e.0 .1)).or_default().push(i);
    }
    let mut used = vec![false; edges.len()];
    let mut loops = Vec::new();
    for s in 0..edges.len() {
        if used[s] {
            continue;
        }
        let mut pts: Vec<(i64, i64)> = Vec::new();
        let mut e = s;
        loop {
            used[e] = true;
            pts.push(edges[e].0);
            let end = edges[e].1;
            let next = from.get(&key(end.0, end.1)).and_then(|list| list.iter().copied().find(|&j| !used[j]));
            match next {
                Some(j) => e = j,
                None => break,
            }
        }
        // Se quitan los vértices en línea recta.
        let n = pts.len();
        let mut clean: Vec<(f32, f32)> = Vec::new();
        for i in 0..n {
            let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            if (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0) != 0 {
                clean.push((b.0 as f32, b.1 as f32));
            }
        }
        if clean.len() >= 3 {
            loops.push(if tolerance > 0.0 { simplify_closed(&clean, tolerance) } else { clean });
        }
    }
    loops
}

fn dist_to_line(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-6 {
        return ((p.0 - a.0).powi(2) + (p.1 - a.1).powi(2)).sqrt();
    }
    ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / len
}

fn douglas(points: &[(f32, f32)], eps: f32, out: &mut Vec<(f32, f32)>) {
    // Sin incluir el último punto.
    if points.len() < 2 {
        out.extend_from_slice(points);
        return;
    }
    let (a, b) = (points[0], points[points.len() - 1]);
    let (mut far, mut at) = (0.0, 0);
    for (i, &p) in points.iter().enumerate().skip(1).take(points.len() - 2) {
        let d = dist_to_line(p, a, b);
        if d > far {
            far = d;
            at = i;
        }
    }
    if far > eps {
        douglas(&points[..=at], eps, out);
        douglas(&points[at..], eps, out);
    } else {
        out.push(a);
    }
}

fn simplify_closed(points: &[(f32, f32)], eps: f32) -> Vec<(f32, f32)> {
    let n = points.len();
    // Se parte el bucle por el punto más lejano del primero.
    let far = (1..n)
        .max_by(|&i, &j| {
            let d = |k: usize| (points[k].0 - points[0].0).powi(2) + (points[k].1 - points[0].1).powi(2);
            d(i).partial_cmp(&d(j)).unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(1);
    let first: Vec<(f32, f32)> = points[..=far].to_vec();
    let mut second: Vec<(f32, f32)> = points[far..].to_vec();
    second.push(points[0]);
    let mut out = Vec::new();
    douglas(&first, eps, &mut out);
    douglas(&second, eps, &mut out);
    if out.len() < 3 { points.to_vec() } else { out }
}

/// Documento SVG con los contornos de la máscara rellenos de `color` (regla par-impar, así los huecos quedan).
pub fn to_svg(mask: &[bool], w: usize, h: usize, color: [u8; 3], tolerance: f32) -> String {
    let mut d = String::new();
    for lp in trace(mask, w, h, tolerance) {
        for (k, (x, y)) in lp.iter().enumerate() {
            d += &format!("{}{} {} ", if k == 0 { "M" } else { "L" }, x, y);
        }
        d += "Z ";
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n<path fill=\"#{:02x}{:02x}{:02x}\" fill-rule=\"evenodd\" d=\"{}\"/>\n</svg>\n",
        color[0],
        color[1],
        color[2],
        d.trim_end()
    )
}

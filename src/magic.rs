//! Selección inteligente: compara el color y el contraste entre píxeles para
//! marcar zonas de una imagen, y borrado de fondo sin tocar el archivo original.
use crate::math::V2;
use crate::zone;

/// Cómo se decide qué píxeles entran en la selección.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// Diferencia máxima de color con el punto elegido (0..255).
    pub tolerance: u32,
    /// Salto de color máximo entre dos píxeles vecinos; mayor que 255 = sin límite.
    /// Con un valor bajo la selección se detiene en los bordes del dibujo.
    pub edge: u32,
    /// Solo la zona conectada con el punto; si no, todo lo parecido de la imagen.
    pub contiguous: bool,
}

impl Default for Params {
    fn default() -> Params {
        Params { tolerance: 32, edge: 48, contiguous: true }
    }
}

/// Operación al combinar con una selección anterior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Replace,
    Add,
    Subtract,
}

fn transparent(px: &[u8]) -> bool {
    px[3] < 16
}

/// Diferencia entre dos píxeles RGBA, de 0 a 255. Transparente y opaco son opuestos.
pub fn dist(a: &[u8], b: &[u8]) -> u32 {
    match (transparent(a), transparent(b)) {
        (true, true) => 0,
        (true, false) | (false, true) => 255,
        _ => ((0..3).map(|c| (a[c] as i32 - b[c] as i32).unsigned_abs()).sum::<u32>() / 3).min(255),
    }
}

fn px(rgba: &[u8], i: usize) -> &[u8] {
    &rgba[i * 4..i * 4 + 4]
}

/// Crece desde `seeds` por los lados, entrando solo en píxeles parecidos a `color`
/// y, si `p.edge` lo pide, sin cruzar saltos bruscos de color.
fn flood(rgba: &[u8], w: usize, h: usize, seeds: &[usize], color: [u8; 4], p: &Params) -> Vec<bool> {
    let mut mask = vec![false; w * h];
    let mut stack = Vec::new();
    for &s in seeds {
        if !mask[s] && dist(px(rgba, s), &color) <= p.tolerance {
            mask[s] = true;
            stack.push(s);
        }
    }
    while let Some(i) = stack.pop() {
        let (x, y) = (i % w, i / w);
        let near = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)];
        for j in near.into_iter().flatten() {
            if mask[j] || dist(px(rgba, j), &color) > p.tolerance {
                continue;
            }
            if p.edge <= 255 && dist(px(rgba, j), px(rgba, i)) > p.edge {
                continue;
            }
            mask[j] = true;
            stack.push(j);
        }
    }
    mask
}

/// Selecciona lo que se parece al píxel `seed`.
pub fn select(rgba: &[u8], w: usize, h: usize, seed: (usize, usize), p: &Params) -> Vec<bool> {
    if w == 0 || h == 0 || rgba.len() != w * h * 4 || seed.0 >= w || seed.1 >= h {
        return vec![false; w * h];
    }
    let at = seed.1 * w + seed.0;
    let color = [rgba[at * 4], rgba[at * 4 + 1], rgba[at * 4 + 2], rgba[at * 4 + 3]];
    if p.contiguous {
        flood(rgba, w, h, &[at], color, p)
    } else {
        (0..w * h).map(|i| dist(px(rgba, i), &color) <= p.tolerance).collect()
    }
}

/// Color del fondo: el más repetido en el borde de la imagen (o transparente).
pub fn background_color(rgba: &[u8], w: usize, h: usize) -> [u8; 4] {
    let mut border = Vec::new();
    for x in 0..w {
        border.push(x);
        border.push((h - 1) * w + x);
    }
    for y in 0..h {
        border.push(y * w);
        border.push(y * w + w - 1);
    }
    let clear = border.iter().filter(|&&i| transparent(px(rgba, i))).count();
    if clear * 2 > border.len() {
        return [0, 0, 0, 0];
    }
    let mut bins = vec![(0u32, [0u32; 3]); 4096];
    for &i in &border {
        let q = px(rgba, i);
        if transparent(q) {
            continue;
        }
        let bin = &mut bins[(q[0] as usize >> 4) << 8 | (q[1] as usize >> 4) << 4 | (q[2] as usize >> 4)];
        bin.0 += 1;
        for c in 0..3 {
            bin.1[c] += q[c] as u32;
        }
    }
    match bins.iter().max_by_key(|b| b.0) {
        Some(&(n, sum)) if n > 0 => {
            let c = sum.map(|v| (v / n) as u8);
            [c[0], c[1], c[2], 255]
        }
        _ => [255, 255, 255, 255],
    }
}

/// Fondo de la imagen: lo parecido al color del borde que toca el borde. Con
/// `p.contiguous` falso se quita también ese color donde quede encerrado.
pub fn background(rgba: &[u8], w: usize, h: usize, p: &Params) -> Vec<bool> {
    if w == 0 || h == 0 || rgba.len() != w * h * 4 {
        return vec![false; w * h];
    }
    let color = background_color(rgba, w, h);
    if !p.contiguous {
        return (0..w * h).map(|i| dist(px(rgba, i), &color) <= p.tolerance).collect();
    }
    let mut seeds = Vec::new();
    for x in 0..w {
        seeds.push(x);
        seeds.push((h - 1) * w + x);
    }
    for y in 0..h {
        seeds.push(y * w);
        seeds.push(y * w + w - 1);
    }
    flood(rgba, w, h, &seeds, color, p)
}

/// Combina una selección nueva con la anterior.
pub fn combine(old: &[bool], new: &[bool], op: Op) -> Vec<bool> {
    if old.len() != new.len() {
        return new.to_vec();
    }
    match op {
        Op::Replace => new.to_vec(),
        Op::Add => old.iter().zip(new).map(|(a, b)| *a || *b).collect(),
        Op::Subtract => old.iter().zip(new).map(|(a, b)| *a && !*b).collect(),
    }
}

pub fn invert(mask: &[bool]) -> Vec<bool> {
    mask.iter().map(|b| !b).collect()
}

pub fn count(mask: &[bool]) -> usize {
    mask.iter().filter(|b| **b).count()
}

/// Un paso de engordar (`erode` falso) o adelgazar a lo largo de un eje.
fn pass(src: &[bool], w: usize, h: usize, r: usize, across: bool, erode: bool) -> Vec<bool> {
    let (lines, length) = if across { (h, w) } else { (w, h) };
    let at = |line: usize, i: usize| if across { line * w + i } else { i * w + line };
    let mut out = vec![false; w * h];
    for line in 0..lines {
        // Sumas acumuladas de lo marcado (al adelgazar, fuera de la imagen cuenta como marcado).
        let mut sum = vec![0usize; length + 1];
        for i in 0..length {
            sum[i + 1] = sum[i] + (src[at(line, i)] != erode) as usize;
        }
        for i in 0..length {
            let (a, b) = (i.saturating_sub(r), (i + r + 1).min(length));
            let found = sum[b] - sum[a] > 0;
            out[at(line, i)] = found != erode;
        }
    }
    out
}

/// Engorda (`r` > 0) o adelgaza (`r` < 0) la selección `r` píxeles.
pub fn grow(mask: &[bool], w: usize, h: usize, r: i32) -> Vec<bool> {
    if r == 0 || mask.len() != w * h {
        return mask.to_vec();
    }
    let (n, erode) = (r.unsigned_abs() as usize, r < 0);
    pass(&pass(mask, w, h, n, true, erode), w, h, n, false, erode)
}

/// Quita dientes y motas: cada píxel toma lo que sea mayoría a su alrededor.
pub fn smooth(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let (mut on, mut total) = (0, 0);
            for yy in y.saturating_sub(1)..(y + 2).min(h) {
                for xx in x.saturating_sub(1)..(x + 2).min(w) {
                    on += mask[yy * w + xx] as usize;
                    total += 1;
                }
            }
            out[y * w + x] = on * 2 > total;
        }
    }
    out
}

/// Marca los huecos sin seleccionar de hasta `max_area` píxeles que no tocan el borde.
pub fn fill_holes(mask: &[bool], w: usize, h: usize, max_area: usize) -> Vec<bool> {
    let mut out = mask.to_vec();
    let mut seen = vec![false; w * h];
    for start in 0..w * h {
        if mask[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let (mut stack, mut cells, mut touches) = (vec![start], Vec::new(), false);
        while let Some(i) = stack.pop() {
            cells.push(i);
            let (x, y) = (i % w, i / w);
            touches |= x == 0 || y == 0 || x + 1 == w || y + 1 == h;
            let near = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)];
            for j in near.into_iter().flatten() {
                if !mask[j] && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        if !touches && cells.len() <= max_area {
            for i in cells {
                out[i] = true;
            }
        }
    }
    out
}

/// Rectángulo (x0, y0, x1, y1) que ocupan los píxeles que no son transparentes.
pub fn opaque_bounds(rgba: &[u8], w: usize, h: usize) -> Option<[usize; 4]> {
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        let row = &rgba[y * w * 4..(y + 1) * w * 4];
        let first = row.chunks_exact(4).position(|p| p[3] >= 16);
        if let Some(first) = first {
            let last = row.chunks_exact(4).rposition(|p| p[3] >= 16).unwrap_or(first);
            x0 = x0.min(first);
            x1 = x1.max(last + 1);
            y0 = y0.min(y);
            y1 = y1.max(y + 1);
        }
    }
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1, y1])
}

/// Contornos exteriores de las piezas de la selección, de la mayor a la menor.
pub fn outline(mask: &[bool], w: usize, h: usize, min_area: usize) -> Vec<Vec<V2>> {
    if mask.len() != w * h || count(mask) == 0 {
        return Vec::new();
    }
    zone::islands(mask, w, h, 0, min_area)
}

/// Lo borrado de una capa, guardado por tramos para que ocupe poco.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Erased {
    pub w: usize,
    pub h: usize,
    /// Tramos alternados que empiezan por «no borrado».
    pub runs: Vec<u32>,
}

impl Erased {
    pub fn from_mask(mask: &[bool], w: usize, h: usize) -> Option<Erased> {
        if mask.len() != w * h || !mask.iter().any(|b| *b) {
            return None;
        }
        let (mut runs, mut state, mut len) = (Vec::new(), false, 0u32);
        for &b in mask {
            if b == state {
                len += 1;
            } else {
                runs.push(len);
                (state, len) = (b, 1);
            }
        }
        runs.push(len);
        Some(Erased { w, h, runs })
    }

    pub fn to_mask(&self) -> Vec<bool> {
        let mut out = Vec::with_capacity(self.w * self.h);
        let mut state = false;
        for &n in &self.runs {
            out.extend(std::iter::repeat(state).take(n as usize));
            state = !state;
        }
        out.resize(self.w * self.h, false);
        out
    }

    /// Suma (`Add`) o quita (`Subtract`) `mask` de lo ya borrado.
    pub fn merged(old: Option<&Erased>, mask: &[bool], w: usize, h: usize, op: Op) -> Option<Erased> {
        let before = match old {
            Some(e) if e.w == w && e.h == h => e.to_mask(),
            _ => vec![false; w * h],
        };
        Erased::from_mask(&combine(&before, mask, op), w, h)
    }

    pub fn text(&self) -> String {
        self.runs.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",")
    }

    pub fn parse(w: usize, h: usize, runs: &str) -> Option<Erased> {
        let runs: Option<Vec<u32>> = runs.split(',').map(|n| n.parse().ok()).collect();
        let runs = runs?;
        (runs.iter().map(|&n| n as usize).sum::<usize>() <= w * h).then_some(Erased { w, h, runs })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Imagen de 10×6: fondo blanco, un cuadrado rojo de 4×4 y, a su lado, uno rosa
    /// pegado (casi del mismo color pero con un salto de contraste).
    fn picture() -> (Vec<u8>, usize, usize) {
        let (w, h) = (12, 6);
        let mut rgba = vec![255u8; w * h * 4];
        for y in 1..5 {
            for x in 1..5 {
                let i = (y * w + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[200, 30, 30, 255]);
            }
            for x in 5..9 {
                let i = (y * w + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[225, 60, 60, 255]);
            }
        }
        (rgba, w, h)
    }

    #[test]
    fn la_tolerancia_decide_que_se_une() {
        let (rgba, w, h) = picture();
        let tight = Params { tolerance: 10, edge: 256, contiguous: true };
        assert_eq!(count(&select(&rgba, w, h, (2, 2), &tight)), 16);
        let loose = Params { tolerance: 60, edge: 256, contiguous: true };
        assert_eq!(count(&select(&rgba, w, h, (2, 2), &loose)), 32);
    }

    #[test]
    fn el_contraste_frena_la_seleccion_en_los_bordes() {
        let (rgba, w, h) = picture();
        // Con tolerancia alta pasaría al cuadrado vecino; el salto entre ambos lo frena.
        let p = Params { tolerance: 60, edge: 20, contiguous: true };
        assert_eq!(count(&select(&rgba, w, h, (2, 2), &p)), 16);
    }

    #[test]
    fn sin_conexion_toma_todo_lo_parecido() {
        let (mut rgba, w, h) = picture();
        let i = (3 * w + 11) * 4;
        rgba[i..i + 4].copy_from_slice(&[200, 30, 30, 255]);
        let p = Params { tolerance: 10, edge: 256, contiguous: false };
        assert_eq!(count(&select(&rgba, w, h, (2, 2), &p)), 17);
        let p = Params { contiguous: true, ..p };
        assert_eq!(count(&select(&rgba, w, h, (2, 2), &p)), 16);
    }

    #[test]
    fn quita_el_fondo_pero_no_lo_encerrado() {
        let (mut rgba, w, h) = picture();
        // Un hueco blanco dentro del cuadrado rojo.
        let i = (2 * w + 2) * 4;
        rgba[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
        let p = Params { tolerance: 20, edge: 256, contiguous: true };
        let bg = background(&rgba, w, h, &p);
        assert_eq!(count(&bg), w * h - 32);
        assert!(!bg[2 * w + 2]);
        let all = background(&rgba, w, h, &Params { contiguous: false, ..p });
        assert_eq!(count(&all), w * h - 32 + 1);
    }

    #[test]
    fn fondo_transparente_se_reconoce() {
        let (w, h) = (4, 4);
        let mut rgba = vec![0u8; w * h * 4];
        let i = (1 * w + 1) * 4;
        rgba[i..i + 4].copy_from_slice(&[10, 20, 30, 255]);
        assert_eq!(background_color(&rgba, w, h), [0, 0, 0, 0]);
        assert_eq!(count(&background(&rgba, w, h, &Params::default())), 15);
    }

    #[test]
    fn engordar_y_adelgazar() {
        let (w, h) = (9, 9);
        let mut m = vec![false; w * h];
        m[4 * w + 4] = true;
        let big = grow(&m, w, h, 1);
        assert_eq!(count(&big), 9);
        assert_eq!(count(&grow(&big, w, h, -1)), 1);
        assert_eq!(count(&grow(&m, w, h, -1)), 0);
    }

    #[test]
    fn rellena_huecos_pequenos_pero_no_el_exterior() {
        let (w, h) = (7, 7);
        let mut m = vec![true; w * h];
        m[3 * w + 3] = false;
        m[0] = false;
        let out = fill_holes(&m, w, h, 4);
        assert!(out[3 * w + 3]);
        assert!(!out[0]);
    }

    #[test]
    fn suavizar_quita_motas() {
        let (w, h) = (7, 7);
        let mut m = vec![false; w * h];
        m[3 * w + 3] = true;
        assert_eq!(count(&smooth(&m, w, h)), 0);
    }

    #[test]
    fn los_tramos_guardan_y_recuperan_la_mascara() {
        let m: Vec<bool> = (0..50).map(|i| (i / 7) % 2 == 1 || i == 49).collect();
        let e = Erased::from_mask(&m, 10, 5).unwrap();
        assert_eq!(e.to_mask(), m);
        let back = Erased::parse(10, 5, &e.text()).unwrap();
        assert_eq!(back, e);
        assert!(Erased::from_mask(&vec![false; 50], 10, 5).is_none());
        assert!(Erased::parse(2, 2, "9,9").is_none());
    }

    #[test]
    fn sumar_y_restar_borrados() {
        let a: Vec<bool> = (0..16).map(|i| i < 4).collect();
        let b: Vec<bool> = (0..16).map(|i| (2..8).contains(&i)).collect();
        let e = Erased::merged(None, &a, 4, 4, Op::Add);
        let e = Erased::merged(e.as_ref(), &b, 4, 4, Op::Add).unwrap();
        assert_eq!(count(&e.to_mask()), 8);
        let e = Erased::merged(Some(&e), &a, 4, 4, Op::Subtract).unwrap();
        assert_eq!(count(&e.to_mask()), 4);
    }

    #[test]
    fn el_contenido_visible_ignora_lo_transparente() {
        let (w, h) = (10, 8);
        let mut rgba = vec![0u8; w * h * 4];
        for (x, y) in [(3, 2), (6, 5)] {
            rgba[(y * w + x) * 4 + 3] = 255;
        }
        assert_eq!(opaque_bounds(&rgba, w, h), Some([3, 2, 7, 6]));
        assert_eq!(opaque_bounds(&vec![0u8; w * h * 4], w, h), None);
    }

    #[test]
    fn el_contorno_rodea_la_seleccion() {
        let (rgba, w, h) = picture();
        let sel = select(&rgba, w, h, (2, 2), &Params { tolerance: 10, edge: 256, contiguous: true });
        let o = outline(&sel, w, h, 2);
        assert_eq!(o.len(), 1);
        assert!(o[0].len() >= 4);
    }
}

/// Reparte la imagen en regiones de color parecido, como si se usara la varita
/// una y otra vez. `skip` marca los píxeles que no cuentan (fondo, fuera de la capa).
/// Las regiones de menos de `min_area` píxeles se unen a la vecina con la que
/// más borde comparten, y si hay más de `max_regions` se unen las más pequeñas.
/// Devuelve la etiqueta de cada píxel (0 = no cuenta, 1.. = región) y cuántas hay.
pub fn segment(rgba: &[u8], w: usize, h: usize, p: &Params, min_area: usize, max_regions: usize, skip: &[bool]) -> (Vec<u32>, usize) {
    use std::collections::HashMap;
    let n = w * h;
    if n == 0 || rgba.len() != n * 4 || skip.len() != n {
        return (vec![0; n], 0);
    }
    // 1. Regiones por crecimiento desde cada píxel libre, en orden de lectura.
    let mut label = vec![0u32; n];
    let mut areas: Vec<usize> = vec![0];
    for start in 0..n {
        if skip[start] || label[start] != 0 {
            continue;
        }
        let id = areas.len() as u32;
        let color = [rgba[start * 4], rgba[start * 4 + 1], rgba[start * 4 + 2], rgba[start * 4 + 3]];
        label[start] = id;
        let mut stack = vec![start];
        let mut area = 0;
        while let Some(i) = stack.pop() {
            area += 1;
            let (x, y) = (i % w, i / w);
            let near = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)];
            for j in near.into_iter().flatten() {
                if skip[j] || label[j] != 0 || dist(px(rgba, j), &color) > p.tolerance {
                    continue;
                }
                if p.edge <= 255 && dist(px(rgba, j), px(rgba, i)) > p.edge {
                    continue;
                }
                label[j] = id;
                stack.push(j);
            }
        }
        areas.push(area);
    }
    // 2. Quién toca a quién y cuánto borde comparten.
    let count = areas.len();
    let mut adj: Vec<HashMap<u32, usize>> = vec![HashMap::new(); count];
    for i in 0..n {
        let a = label[i];
        if a == 0 {
            continue;
        }
        let (x, y) = (i % w, i / w);
        for j in [(x + 1 < w).then(|| i + 1), (y + 1 < h).then(|| i + w)].into_iter().flatten() {
            let b = label[j];
            if b != 0 && b != a {
                *adj[a as usize].entry(b).or_insert(0) += 1;
                *adj[b as usize].entry(a).or_insert(0) += 1;
            }
        }
    }
    // 3. Unir las pequeñas a su vecina principal (union-find sencillo).
    let mut into: Vec<u32> = (0..count as u32).collect();
    let mut alive = count - 1;
    let mut order: Vec<u32> = (1..count as u32).collect();
    loop {
        order.retain(|&r| into[r as usize] == r);
        order.sort_by_key(|&r| areas[r as usize]);
        let Some(&small) = order.first() else { break };
        if areas[small as usize] >= min_area && alive <= max_regions {
            break;
        }
        let best = adj[small as usize].iter().max_by_key(|(&k, &v)| (v, std::cmp::Reverse(k))).map(|(&k, _)| k);
        match best {
            Some(target) => {
                let moved = std::mem::take(&mut adj[small as usize]);
                for (c, k) in moved {
                    if c == target {
                        continue;
                    }
                    adj[c as usize].remove(&small);
                    *adj[c as usize].entry(target).or_insert(0) += k;
                    *adj[target as usize].entry(c).or_insert(0) += k;
                }
                adj[target as usize].remove(&small);
                areas[target as usize] += areas[small as usize];
                into[small as usize] = target;
                alive -= 1;
            }
            None => {
                // Pieza pequeña aislada: se descarta; si es grande y hay demasiadas, se queda.
                if areas[small as usize] < min_area {
                    into[small as usize] = 0;
                    alive -= 1;
                } else {
                    break;
                }
            }
        }
    }
    // 4. Etiquetas finales numeradas de la mayor a la menor.
    let root = |mut r: u32| {
        while into[r as usize] != r && into[r as usize] != 0 {
            r = into[r as usize];
        }
        if into[r as usize] == 0 { 0 } else { r }
    };
    let mut roots: Vec<u32> = (1..count as u32).filter(|&r| into[r as usize] == r).collect();
    roots.sort_by_key(|&r| std::cmp::Reverse(areas[r as usize]));
    let number: HashMap<u32, u32> = roots.iter().enumerate().map(|(k, &r)| (r, k as u32 + 1)).collect();
    for l in label.iter_mut() {
        if *l != 0 {
            *l = number.get(&root(*l)).copied().unwrap_or(0);
        }
    }
    (label, roots.len())
}

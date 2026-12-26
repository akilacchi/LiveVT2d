//! Lector mínimo de SVG (sin dependencias): formas, trazados, transformaciones,
//! relleno y contorno de color plano. Se ignoran degradados, recortes, máscaras y texto.

#[derive(Clone, Debug)]
pub struct Shape {
    /// Polilíneas ya transformadas (coordenadas del lienzo), con su marca de cerrada.
    pub subpaths: Vec<(Vec<(f32, f32)>, bool)>,
    pub fill: Option<[u8; 4]>,
    pub stroke: Option<[u8; 4]>,
    pub stroke_width: f32,
    pub evenodd: bool,
    /// Índice de la capa (grupo de primer nivel) a la que pertenece.
    pub layer: usize,
}

#[derive(Clone, Debug)]
pub struct Document {
    pub w: f32,
    pub h: f32,
    pub shapes: Vec<Shape>,
    pub layer_names: Vec<String>,
}

type M = [f32; 6];
const ID: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn mul(a: &M, b: &M) -> M {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

fn apply(m: &M, p: (f32, f32)) -> (f32, f32) {
    (m[0] * p.0 + m[2] * p.1 + m[4], m[1] * p.0 + m[3] * p.1 + m[5])
}

fn numbers(s: &str) -> Vec<f32> {
    let b: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() || b[i] == '.' || b[i] == '-' || b[i] == '+' {
            let st = i;
            i += 1;
            let mut dot = b[st] == '.';
            while i < b.len() {
                let c = b[i];
                if c.is_ascii_digit() {
                    i += 1;
                } else if c == '.' && !dot {
                    dot = true;
                    i += 1;
                } else if (c == 'e' || c == 'E') && i + 1 < b.len() && (b[i + 1].is_ascii_digit() || b[i + 1] == '-' || b[i + 1] == '+') {
                    i += 2;
                } else {
                    break;
                }
            }
            if let Ok(v) = b[st..i].iter().collect::<String>().parse::<f32>() {
                out.push(v);
            }
        } else {
            i += 1;
        }
    }
    out
}

fn parse_transform(s: &str) -> M {
    let mut m = ID;
    let mut rest = s;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().trim_start_matches(',').trim().to_string();
        let Some(close) = rest[open..].find(')') else { break };
        let n = numbers(&rest[open + 1..open + close]);
        let t: M = match (name.as_str(), n.len()) {
            ("matrix", 6) => [n[0], n[1], n[2], n[3], n[4], n[5]],
            ("translate", 1) => [1.0, 0.0, 0.0, 1.0, n[0], 0.0],
            ("translate", 2) => [1.0, 0.0, 0.0, 1.0, n[0], n[1]],
            ("scale", 1) => [n[0], 0.0, 0.0, n[0], 0.0, 0.0],
            ("scale", 2) => [n[0], 0.0, 0.0, n[1], 0.0, 0.0],
            ("rotate", 1) | ("rotate", 3) => {
                let (s, c) = n[0].to_radians().sin_cos();
                let r: M = [c, s, -s, c, 0.0, 0.0];
                if n.len() == 3 {
                    let a: M = [1.0, 0.0, 0.0, 1.0, n[1], n[2]];
                    let b: M = [1.0, 0.0, 0.0, 1.0, -n[1], -n[2]];
                    mul(&mul(&a, &r), &b)
                } else {
                    r
                }
            }
            ("skewX", 1) => [1.0, 0.0, n[0].to_radians().tan(), 1.0, 0.0, 0.0],
            ("skewY", 1) => [1.0, n[0].to_radians().tan(), 0.0, 1.0, 0.0, 0.0],
            _ => ID,
        };
        m = mul(&m, &t);
        rest = &rest[open + close + 1..];
    }
    m
}

fn named(s: &str) -> Option<[u8; 3]> {
    Some(match s {
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "red" => [255, 0, 0],
        "green" => [0, 128, 0],
        "lime" => [0, 255, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "gray" | "grey" => [128, 128, 128],
        "orange" => [255, 165, 0],
        "purple" => [128, 0, 128],
        "pink" => [255, 192, 203],
        "brown" => [165, 42, 42],
        "cyan" | "aqua" => [0, 255, 255],
        "magenta" | "fuchsia" => [255, 0, 255],
        _ => return None,
    })
}

/// Color CSS plano; `None` si es "none" o no se entiende (degradados incluidos).
fn color(s: &str) -> Option<[u8; 3]> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') {
        let d: Vec<u8> = h.chars().filter_map(|c| c.to_digit(16).map(|v| v as u8)).collect();
        return match d.len() {
            3 => Some([d[0] * 17, d[1] * 17, d[2] * 17]),
            6 | 8 => Some([d[0] * 16 + d[1], d[2] * 16 + d[3], d[4] * 16 + d[5]]),
            _ => None,
        };
    }
    if let Some(inner) = s.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let n = numbers(inner);
        if n.len() >= 3 {
            let pct = inner.contains('%');
            let f = |v: f32| if pct { v * 2.55 } else { v }.clamp(0.0, 255.0) as u8;
            return Some([f(n[0]), f(n[1]), f(n[2])]);
        }
        return None;
    }
    named(&s.to_lowercase())
}

#[derive(Clone)]
struct Style {
    fill: Option<[u8; 3]>,
    stroke: Option<[u8; 3]>,
    width: f32,
    opacity: f32,
    fill_opacity: f32,
    stroke_opacity: f32,
    evenodd: bool,
    hidden: bool,
}

impl Style {
    fn root() -> Style {
        Style { fill: Some([0, 0, 0]), stroke: None, width: 1.0, opacity: 1.0, fill_opacity: 1.0, stroke_opacity: 1.0, evenodd: false, hidden: false }
    }
    fn set(&mut self, key: &str, v: &str) {
        let v = v.trim();
        match key {
            "fill" => self.fill = if v == "none" { None } else { color(v) },
            "stroke" => self.stroke = if v == "none" { None } else { color(v) },
            "stroke-width" => self.width = numbers(v).first().copied().unwrap_or(1.0),
            "opacity" => self.opacity *= v.parse::<f32>().unwrap_or(1.0).clamp(0.0, 1.0),
            "fill-opacity" => self.fill_opacity = v.parse().unwrap_or(1.0),
            "stroke-opacity" => self.stroke_opacity = v.parse().unwrap_or(1.0),
            "fill-rule" => self.evenodd = v == "evenodd",
            "display" => self.hidden = v == "none",
            "visibility" => self.hidden = v == "hidden",
            _ => {}
        }
    }
}

struct Tag {
    name: String,
    attrs: Vec<(String, String)>,
    closing: bool,
    selfclose: bool,
}

impl Tag {
    fn get(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    fn num(&self, k: &str) -> f32 {
        self.get(k).and_then(|v| numbers(v).first().copied()).unwrap_or(0.0)
    }
}

fn tags(src: &str) -> Vec<Tag> {
    let mut out = Vec::new();
    let b = src.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        if src[i..].starts_with("<!--") {
            i = src[i..].find("-->").map(|p| i + p + 3).unwrap_or(b.len());
            continue;
        }
        if src[i..].starts_with("<?") || src[i..].starts_with("<!") {
            // Declaración o doctype (con posible [ ... ] interno).
            let mut depth = 0;
            while i < b.len() {
                match b[i] {
                    b'[' => depth += 1,
                    b']' => depth -= 1,
                    b'>' if depth <= 0 => break,
                    _ => {}
                }
                i += 1;
            }
            i += 1;
            continue;
        }
        // Etiqueta normal: se busca el '>' fuera de comillas.
        let st = i + 1;
        let mut j = st;
        let mut quote = 0u8;
        while j < b.len() {
            if quote != 0 {
                if b[j] == quote {
                    quote = 0;
                }
            } else if b[j] == b'"' || b[j] == b'\'' {
                quote = b[j];
            } else if b[j] == b'>' {
                break;
            }
            j += 1;
        }
        let body = &src[st..j.min(b.len())];
        i = j + 1;
        let closing = body.starts_with('/');
        let selfclose = body.ends_with('/');
        let body = body.trim_start_matches('/').trim_end_matches('/');
        let name_end = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        let name = body[..name_end].rsplit(':').next().unwrap_or("").to_string();
        let mut attrs = Vec::new();
        let rest = &body[name_end..];
        let rb: Vec<char> = rest.chars().collect();
        let mut k = 0;
        while k < rb.len() {
            while k < rb.len() && rb[k].is_whitespace() {
                k += 1;
            }
            let ks = k;
            while k < rb.len() && rb[k] != '=' && !rb[k].is_whitespace() {
                k += 1;
            }
            let key: String = rb[ks..k].iter().collect();
            while k < rb.len() && rb[k].is_whitespace() {
                k += 1;
            }
            if k < rb.len() && rb[k] == '=' {
                k += 1;
                while k < rb.len() && rb[k].is_whitespace() {
                    k += 1;
                }
                if k < rb.len() && (rb[k] == '"' || rb[k] == '\'') {
                    let q = rb[k];
                    k += 1;
                    let vs = k;
                    while k < rb.len() && rb[k] != q {
                        k += 1;
                    }
                    let v: String = rb[vs..k].iter().collect();
                    k += 1;
                    if !key.is_empty() {
                        attrs.push((key.rsplit(':').next().unwrap_or("").to_string(), v));
                    }
                }
            }
        }
        out.push(Tag { name, attrs, closing, selfclose });
    }
    out
}

fn flatten_cubic(out: &mut Vec<(f32, f32)>, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32)) {
    let len = ((p1.0 - p0.0).hypot(p1.1 - p0.1)) + ((p2.0 - p1.0).hypot(p2.1 - p1.1)) + ((p3.0 - p2.0).hypot(p3.1 - p2.1));
    let n = (len / 3.0).ceil().clamp(4.0, 64.0) as usize;
    for k in 1..=n {
        let t = k as f32 / n as f32;
        let u = 1.0 - t;
        out.push((
            u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0,
            u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1,
        ));
    }
}

fn flatten_arc(out: &mut Vec<(f32, f32)>, p0: (f32, f32), rx: f32, ry: f32, rot: f32, large: bool, sweep: bool, p1: (f32, f32)) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx < 1e-6 || ry < 1e-6 || p0 == p1 {
        out.push(p1);
        return;
    }
    let (s, c) = rot.to_radians().sin_cos();
    let (dx, dy) = ((p0.0 - p1.0) / 2.0, (p0.1 - p1.1) / 2.0);
    let (x1, y1) = (c * dx + s * dy, -s * dx + c * dy);
    let lam = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lam > 1.0 {
        let k = lam.sqrt();
        rx *= k;
        ry *= k;
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = if den == 0.0 { 0.0 } else { (num / den).max(0.0).sqrt() };
    if large == sweep {
        co = -co;
    }
    let (cxp, cyp) = (co * rx * y1 / ry, -co * ry * x1 / rx);
    let (cx, cy) = (c * cxp - s * cyp + (p0.0 + p1.0) / 2.0, s * cxp + c * cyp + (p0.1 + p1.1) / 2.0);
    let ang = |ux: f32, uy: f32| uy.atan2(ux);
    let t1 = ang((x1 - cxp) / rx, (y1 - cyp) / ry);
    let mut dt = ang((-x1 - cxp) / rx, (-y1 - cyp) / ry) - t1;
    if sweep && dt < 0.0 {
        dt += std::f32::consts::TAU;
    }
    if !sweep && dt > 0.0 {
        dt -= std::f32::consts::TAU;
    }
    let n = ((dt.abs() * rx.max(ry)) / 3.0).ceil().clamp(6.0, 96.0) as usize;
    for k in 1..=n {
        let t = t1 + dt * k as f32 / n as f32;
        let (ex, ey) = (rx * t.cos(), ry * t.sin());
        out.push((c * ex - s * ey + cx, s * ex + c * ey + cy));
    }
}

/// Convierte el atributo `d` en subtrazados sin transformar.
pub fn path_points(d: &str) -> Vec<(Vec<(f32, f32)>, bool)> {
    let chars: Vec<char> = d.chars().collect();
    let mut subs: Vec<(Vec<(f32, f32)>, bool)> = Vec::new();
    let mut cur: Vec<(f32, f32)> = Vec::new();
    let (mut pos, mut start) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32));
    let mut last_ctrl: Option<(f32, f32)> = None;
    let mut last_cmd = ' ';
    let mut i = 0;
    let flush = |cur: &mut Vec<(f32, f32)>, subs: &mut Vec<(Vec<(f32, f32)>, bool)>, closed: bool| {
        if cur.len() >= 2 || (closed && !cur.is_empty()) {
            subs.push((std::mem::take(cur), closed));
        } else {
            cur.clear();
        }
    };
    while i < chars.len() {
        if chars[i].is_alphabetic() && chars[i] != 'e' && chars[i] != 'E' {
            let cmd = chars[i];
            i += 1;
            let mut j = i;
            while j < chars.len() && !(chars[j].is_alphabetic() && chars[j] != 'e' && chars[j] != 'E') {
                j += 1;
            }
            let seg: String = chars[i..j].iter().collect();
            i = j;
            let n = if cmd.eq_ignore_ascii_case(&'a') {
                // Los indicadores de arco pueden ir pegados ("a1 1 0 01.5 2").
                arc_numbers(&seg)
            } else {
                numbers(&seg)
            };
            let rel = cmd.is_lowercase();
            let up = cmd.to_ascii_uppercase();
            let need = match up {
                'M' | 'L' | 'T' => 2,
                'H' | 'V' => 1,
                'C' => 6,
                'S' | 'Q' => 4,
                'A' => 7,
                _ => 0,
            };
            if up == 'Z' {
                if !cur.is_empty() {
                    flush(&mut cur, &mut subs, true);
                }
                pos = start;
                last_ctrl = None;
                last_cmd = 'Z';
                continue;
            }
            if need == 0 || n.len() < need {
                continue;
            }
            let mut first = true;
            for ch in n.chunks_exact(need) {
                let o = if rel { pos } else { (0.0, 0.0) };
                match up {
                    'M' => {
                        let p = (o.0 + ch[0], o.1 + ch[1]);
                        if first {
                            flush(&mut cur, &mut subs, false);
                            cur.push(p);
                            start = p;
                        } else {
                            cur.push(p);
                        }
                        pos = p;
                        last_ctrl = None;
                    }
                    'L' | 'H' | 'V' => {
                        if cur.is_empty() {
                            cur.push(pos);
                        }
                        let p = match up {
                            'L' => (o.0 + ch[0], o.1 + ch[1]),
                            'H' => (if rel { pos.0 + ch[0] } else { ch[0] }, pos.1),
                            _ => (pos.0, if rel { pos.1 + ch[0] } else { ch[0] }),
                        };
                        cur.push(p);
                        pos = p;
                        last_ctrl = None;
                    }
                    'C' | 'S' => {
                        if cur.is_empty() {
                            cur.push(pos);
                        }
                        let (c1, c2, p) = if up == 'C' {
                            ((o.0 + ch[0], o.1 + ch[1]), (o.0 + ch[2], o.1 + ch[3]), (o.0 + ch[4], o.1 + ch[5]))
                        } else {
                            let refl = match (last_ctrl, last_cmd) {
                                (Some(lc), 'C') | (Some(lc), 'S') => (2.0 * pos.0 - lc.0, 2.0 * pos.1 - lc.1),
                                _ => pos,
                            };
                            (refl, (o.0 + ch[0], o.1 + ch[1]), (o.0 + ch[2], o.1 + ch[3]))
                        };
                        flatten_cubic(&mut cur, pos, c1, c2, p);
                        last_ctrl = Some(c2);
                        pos = p;
                    }
                    'Q' | 'T' => {
                        if cur.is_empty() {
                            cur.push(pos);
                        }
                        let (q, p) = if up == 'Q' {
                            ((o.0 + ch[0], o.1 + ch[1]), (o.0 + ch[2], o.1 + ch[3]))
                        } else {
                            let refl = match (last_ctrl, last_cmd) {
                                (Some(lc), 'Q') | (Some(lc), 'T') => (2.0 * pos.0 - lc.0, 2.0 * pos.1 - lc.1),
                                _ => pos,
                            };
                            (refl, (o.0 + ch[0], o.1 + ch[1]))
                        };
                        let c1 = (pos.0 + 2.0 / 3.0 * (q.0 - pos.0), pos.1 + 2.0 / 3.0 * (q.1 - pos.1));
                        let c2 = (p.0 + 2.0 / 3.0 * (q.0 - p.0), p.1 + 2.0 / 3.0 * (q.1 - p.1));
                        flatten_cubic(&mut cur, pos, c1, c2, p);
                        last_ctrl = Some(q);
                        pos = p;
                    }
                    'A' => {
                        if cur.is_empty() {
                            cur.push(pos);
                        }
                        let p = (o.0 + ch[5], o.1 + ch[6]);
                        flatten_arc(&mut cur, pos, ch[0], ch[1], ch[2], ch[3] != 0.0, ch[4] != 0.0, p);
                        pos = p;
                        last_ctrl = None;
                    }
                    _ => {}
                }
                first = false;
                last_cmd = up;
            }
            if up == 'M' {
                last_cmd = 'L';
            }
        } else {
            i += 1;
        }
    }
    flush(&mut cur, &mut subs, false);
    subs
}

fn arc_numbers(s: &str) -> Vec<f32> {
    // Se separan los indicadores 0/1 de las posiciones 4 y 5 de cada grupo de 7.
    let chars: Vec<char> = s.chars().collect();
    let mut out: Vec<f32> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let pos = out.len() % 7;
        if (pos == 3 || pos == 4) && (chars[i] == '0' || chars[i] == '1') {
            out.push(if chars[i] == '1' { 1.0 } else { 0.0 });
            i += 1;
            continue;
        }
        if chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == '-' || chars[i] == '+' {
            let st = i;
            i += 1;
            let mut dot = chars[st] == '.';
            while i < chars.len() && (chars[i].is_ascii_digit() || (chars[i] == '.' && !dot)) {
                if chars[i] == '.' {
                    dot = true;
                }
                i += 1;
            }
            if let Ok(v) = chars[st..i].iter().collect::<String>().parse::<f32>() {
                out.push(v);
            }
        } else {
            i += 1;
        }
    }
    out
}

fn ellipse_points(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> {
    let n = ((rx.max(ry)) * 1.2).ceil().clamp(16.0, 128.0) as usize;
    (0..n).map(|k| { let t = k as f32 / n as f32 * std::f32::consts::TAU; (cx + rx * t.cos(), cy + ry * t.sin()) }).collect()
}

/// Lee un SVG. `None` si no es un SVG utilizable.
pub fn parse(src: &str) -> Option<Document> {
    let list = tags(src);
    let root = list.iter().find(|t| t.name == "svg" && !t.closing)?;
    let vb = root.get("viewBox").map(numbers).filter(|v| v.len() == 4);
    let wattr = root.get("width").filter(|v| !v.contains('%')).and_then(|v| numbers(v).first().copied());
    let hattr = root.get("height").filter(|v| !v.contains('%')).and_then(|v| numbers(v).first().copied());
    let (vx, vy, vw, vh) = match &vb {
        Some(v) => (v[0], v[1], v[2], v[3]),
        None => (0.0, 0.0, wattr.unwrap_or(512.0), hattr.unwrap_or(512.0)),
    };
    if vw <= 0.0 || vh <= 0.0 {
        return None;
    }
    let (w, h) = (wattr.unwrap_or(vw), hattr.unwrap_or(vh));
    let base: M = [w / vw, 0.0, 0.0, h / vh, -vx * w / vw, -vy * h / vh];
    let mut doc = Document { w, h, shapes: Vec::new(), layer_names: Vec::new() };
    // Pila de (transformación, estilo, nivel de grupo).
    let mut stack: Vec<(M, Style)> = vec![(base, Style::root())];
    let mut skip_depth = 0usize; // dentro de defs/clipPath/mask/symbol…
    let mut depth = 0usize;
    let mut layer_at_depth: Vec<Option<usize>> = Vec::new();
    let mut seen_root = false;
    for t in &list {
        if t.closing {
            depth = depth.saturating_sub(1);
            if skip_depth > 0 && depth < skip_depth {
                skip_depth = 0;
            }
            if stack.len() > 1 {
                stack.pop();
            }
            layer_at_depth.truncate(depth);
            continue;
        }
        let selfclose = t.selfclose;
        let (pm, pstyle) = stack.last().cloned().unwrap_or((base, Style::root()));
        let mut style = pstyle;
        let mut m = pm;
        if t.name == "svg" && !seen_root {
            seen_root = true;
            stack.push((m, style));
            depth += 1;
            layer_at_depth.push(None);
            continue;
        }
        if let Some(tr) = t.get("transform") {
            m = mul(&m, &parse_transform(tr));
        }
        for (k, v) in &t.attrs {
            style.set(k, v);
        }
        if let Some(st) = t.get("style") {
            for decl in st.split(';') {
                if let Some((k, v)) = decl.split_once(':') {
                    style.set(k.trim(), v);
                }
            }
        }
        let structural = matches!(t.name.as_str(), "g" | "defs" | "clipPath" | "mask" | "symbol" | "marker" | "pattern" | "linearGradient" | "radialGradient" | "filter" | "title" | "desc" | "metadata" | "style" | "text" | "switch" | "a");
        if matches!(t.name.as_str(), "defs" | "clipPath" | "mask" | "symbol" | "marker" | "pattern" | "linearGradient" | "radialGradient" | "filter" | "metadata" | "text" | "style") && !selfclose {
            skip_depth = depth + 1;
        }
        if structural {
            let mut layer = None;
            if t.name == "g" && skip_depth == 0 && depth <= 1 && !layer_at_depth.iter().any(|l| l.is_some()) {
                let name = t.get("label").or_else(|| t.get("id")).unwrap_or("").to_string();
                doc.layer_names.push(if name.is_empty() { format!("Capa {}", doc.layer_names.len() + 1) } else { name });
                layer = Some(doc.layer_names.len() - 1);
            }
            if !selfclose {
                stack.push((m, style));
                depth += 1;
                layer_at_depth.push(layer);
            }
            continue;
        }
        if skip_depth == 0 && !style.hidden {
            let layer = layer_at_depth.iter().flatten().next().copied().unwrap_or(usize::MAX);
            let subs: Vec<(Vec<(f32, f32)>, bool)> = match t.name.as_str() {
                "rect" => {
                    let (x, y, rw, rh) = (t.num("x"), t.num("y"), t.num("width"), t.num("height"));
                    vec![(vec![(x, y), (x + rw, y), (x + rw, y + rh), (x, y + rh)], true)]
                }
                "circle" => vec![(ellipse_points(t.num("cx"), t.num("cy"), t.num("r"), t.num("r")), true)],
                "ellipse" => vec![(ellipse_points(t.num("cx"), t.num("cy"), t.num("rx"), t.num("ry")), true)],
                "line" => vec![(vec![(t.num("x1"), t.num("y1")), (t.num("x2"), t.num("y2"))], false)],
                "polyline" | "polygon" => {
                    let n = numbers(t.get("points").unwrap_or(""));
                    let pts: Vec<(f32, f32)> = n.chunks_exact(2).map(|c| (c[0], c[1])).collect();
                    vec![(pts, t.name == "polygon")]
                }
                "path" => path_points(t.get("d").unwrap_or("")),
                _ => Vec::new(),
            };
            if !subs.is_empty() {
                let scale = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
                let subpaths = subs.into_iter().map(|(p, c)| (p.into_iter().map(|q| apply(&m, q)).collect(), c)).collect();
                let rgba = |c: Option<[u8; 3]>, a: f32| c.map(|c| [c[0], c[1], c[2], (a * style.opacity * 255.0).clamp(0.0, 255.0) as u8]);
                doc.shapes.push(Shape {
                    subpaths,
                    fill: rgba(style.fill, style.fill_opacity),
                    stroke: rgba(style.stroke, style.stroke_opacity),
                    stroke_width: style.width * scale,
                    evenodd: style.evenodd,
                    layer,
                });
            }
        }
    }
    Some(doc)
}

/// Lo que puede salir de un documento: cada capa por separado o todo junto.
pub fn layer_count(doc: &Document) -> usize {
    let loose = doc.shapes.iter().any(|s| s.layer == usize::MAX);
    doc.layer_names.len() + loose as usize
}

fn seg_dist2(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 < 1e-9 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) };
    let (qx, qy) = (a.0 + dx * t, a.1 + dy * t);
    (p.0 - qx).powi(2) + (p.1 - qy).powi(2)
}

fn blend(img: &mut [u8], i: usize, c: [u8; 4], cov: f32) {
    let a = c[3] as f32 / 255.0 * cov;
    if a <= 0.0 {
        return;
    }
    let dst_a = img[i * 4 + 3] as f32 / 255.0;
    let out_a = a + dst_a * (1.0 - a);
    for k in 0..3 {
        let d = img[i * 4 + k] as f32 / 255.0;
        let s = c[k] as f32 / 255.0;
        let v = if out_a > 0.0 { (s * a + d * dst_a * (1.0 - a)) / out_a } else { 0.0 };
        img[i * 4 + k] = (v * 255.0).round() as u8;
    }
    img[i * 4 + 3] = (out_a * 255.0).round() as u8;
}

fn fill_shape(img: &mut [u8], w: usize, h: usize, s: &Shape, c: [u8; 4]) {
    // Relleno por barrido con 4 sub-filas por píxel y cobertura horizontal exacta.
    let mut edges: Vec<((f32, f32), (f32, f32))> = Vec::new();
    for (pts, _) in &s.subpaths {
        if pts.len() < 3 {
            continue;
        }
        for k in 0..pts.len() {
            edges.push((pts[k], pts[(k + 1) % pts.len()]));
        }
    }
    if edges.is_empty() {
        return;
    }
    let miny = edges.iter().map(|e| e.0 .1.min(e.1 .1)).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
    let maxy = (edges.iter().map(|e| e.0 .1.max(e.1 .1)).fold(f32::MIN, f32::max).ceil().max(0.0) as usize).min(h);
    const SUB: usize = 4;
    let mut cover = vec![0.0f32; w];
    for y in miny..maxy {
        cover.iter_mut().for_each(|v| *v = 0.0);
        for sy in 0..SUB {
            let yy = y as f32 + (sy as f32 + 0.5) / SUB as f32;
            let mut xs: Vec<(f32, i32)> = Vec::new();
            for (a, b) in &edges {
                if (a.1 <= yy && b.1 > yy) || (b.1 <= yy && a.1 > yy) {
                    let t = (yy - a.1) / (b.1 - a.1);
                    xs.push((a.0 + (b.0 - a.0) * t, if b.1 > a.1 { 1 } else { -1 }));
                }
            }
            xs.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut winding = 0;
            for k in 0..xs.len() {
                winding += xs[k].1;
                let inside = if s.evenodd { (k + 1) % 2 == 1 } else { winding != 0 };
                if inside && k + 1 < xs.len() {
                    let (x0, x1) = (xs[k].0.max(0.0), xs[k + 1].0.min(w as f32));
                    if x1 <= x0 {
                        continue;
                    }
                    let (i0, i1) = (x0.floor() as usize, (x1.ceil() as usize).min(w));
                    for x in i0..i1 {
                        let l = x0.max(x as f32);
                        let r = x1.min(x as f32 + 1.0);
                        if r > l {
                            cover[x] += (r - l) / SUB as f32;
                        }
                    }
                }
            }
        }
        for x in 0..w {
            if cover[x] > 0.0 {
                blend(img, y * w + x, c, cover[x].min(1.0));
            }
        }
    }
}

fn stroke_shape(img: &mut [u8], w: usize, h: usize, s: &Shape, c: [u8; 4]) {
    let half = (s.stroke_width / 2.0).max(0.5);
    // Trazos con color propio: se acumula la cobertura y se mezcla una sola vez.
    let mut segs: Vec<((f32, f32), (f32, f32))> = Vec::new();
    for (pts, closed) in &s.subpaths {
        for k in 0..pts.len().saturating_sub(1) {
            segs.push((pts[k], pts[k + 1]));
        }
        if *closed && pts.len() > 2 {
            segs.push((pts[pts.len() - 1], pts[0]));
        }
    }
    let mut cover: std::collections::HashMap<usize, f32> = std::collections::HashMap::new();
    for (a, b) in segs {
        let x0 = (a.0.min(b.0) - half - 1.0).floor().max(0.0) as usize;
        let x1 = ((a.0.max(b.0) + half + 1.0).ceil().max(0.0) as usize).min(w);
        let y0 = (a.1.min(b.1) - half - 1.0).floor().max(0.0) as usize;
        let y1 = ((a.1.max(b.1) + half + 1.0).ceil().max(0.0) as usize).min(h);
        for y in y0..y1 {
            for x in x0..x1 {
                let d = seg_dist2((x as f32 + 0.5, y as f32 + 0.5), a, b).sqrt();
                let cv = (half + 0.5 - d).clamp(0.0, 1.0);
                if cv > 0.0 {
                    let e = cover.entry(y * w + x).or_insert(0.0);
                    *e = e.max(cv);
                }
            }
        }
    }
    for (i, cv) in cover {
        blend(img, i, c, cv);
    }
}

/// Dibuja las formas de las capas pedidas (`None` = todas) en una imagen RGBA de `w`×`h`.
pub fn render(doc: &Document, w: usize, h: usize, only_layer: Option<usize>) -> Vec<u8> {
    let mut img = vec![0u8; w * h * 4];
    let (sx, sy) = (w as f32 / doc.w, h as f32 / doc.h);
    for s in &doc.shapes {
        if let Some(l) = only_layer {
            if s.layer != l {
                continue;
            }
        }
        let scaled = Shape {
            subpaths: s.subpaths.iter().map(|(p, c)| (p.iter().map(|q| (q.0 * sx, q.1 * sy)).collect(), *c)).collect(),
            stroke_width: s.stroke_width * (sx * sy).sqrt(),
            ..s.clone()
        };
        if let Some(c) = s.fill {
            fill_shape(&mut img, w, h, &scaled, c);
        }
        if let Some(c) = s.stroke {
            stroke_shape(&mut img, w, h, &scaled, c);
        }
    }
    img
}

/// Tamaño de salida: el del SVG, con el lado mayor limitado a `max_side`.
pub fn output_size(doc: &Document, max_side: usize) -> (usize, usize) {
    let (mut w, mut h) = (doc.w.max(1.0), doc.h.max(1.0));
    let k = max_side as f32 / w.max(h);
    // Los SVG suelen ser pequeños: se amplían hasta unos 1024 px para que no salgan pobres.
    let target = if w.max(h) < 1024.0 { 1024.0f32.min(max_side as f32) / w.max(h) } else { k.min(1.0) };
    w *= target;
    h *= target;
    ((w.round() as usize).max(1), (h.round() as usize).max(1))
}

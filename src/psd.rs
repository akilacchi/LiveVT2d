//! Lector mínimo de PSD: RGB o grises de 8 bits, sin comprimir o RLE.

use crate::trf;

pub struct PsdLayer {
    pub name: String,
    pub left: i32,
    pub top: i32,
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
    pub visible: bool,
    pub opacity: f32,
    /// Índice (dentro de `Psd::layers`) del grupo que la contiene.
    pub group: Option<usize>,
    pub is_group: bool,
}

pub struct Psd {
    pub w: usize,
    pub h: usize,
    /// De adelante hacia atrás; un grupo aparece antes que su contenido.
    pub layers: Vec<PsdLayer>,
}

struct R<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.p.checked_add(n).filter(|&e| e <= self.d.len()).ok_or("PSD incompleto")?;
        let s = &self.d[self.p..end];
        self.p = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        let s = self.take(2)?;
        Ok(u16::from_be_bytes([s[0], s[1]]))
    }
    fn u32(&mut self) -> Result<u32, String> {
        let s = self.take(4)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
}

fn unpack_bits(src: &[u8], out: &mut Vec<u8>, row: usize) {
    let end = out.len() + row;
    let mut i = 0;
    while i < src.len() && out.len() < end {
        let n = src[i] as i8;
        i += 1;
        if n >= 0 {
            let c = (n as usize + 1).min(src.len() - i);
            out.extend_from_slice(&src[i..i + c]);
            i += c;
        } else if n != -128 && i < src.len() {
            out.extend(std::iter::repeat(src[i]).take(1 - n as isize as usize));
            i += 1;
        }
    }
    out.resize(end, 0);
}

fn channel(data: &[u8], w: usize, h: usize) -> Result<Vec<u8>, String> {
    let mut r = R { d: data, p: 0 };
    match r.u16()? {
        0 => Ok(r.take(w * h)?.to_vec()),
        1 => {
            let mut lens = Vec::with_capacity(h);
            for _ in 0..h {
                lens.push(r.u16()? as usize);
            }
            let mut out = Vec::with_capacity(w * h);
            for len in lens {
                unpack_bits(r.take(len)?, &mut out, w);
            }
            Ok(out)
        }
        c => Err(trf!("compresión {} no soportada (usa RLE)", c)),
    }
}

struct Record {
    top: i32,
    left: i32,
    w: usize,
    h: usize,
    channels: Vec<(i16, usize)>,
    opacity: u8,
    flags: u8,
    name: String,
    section: u32,
}

pub fn parse(data: &[u8]) -> Result<Psd, String> {
    let mut r = R { d: data, p: 0 };
    if r.take(4)? != b"8BPS" || r.u16()? != 1 {
        return Err("no es un PSD (PSB no está soportado)".into());
    }
    r.take(6)?;
    r.u16()?;
    let h = r.u32()? as usize;
    let w = r.u32()? as usize;
    let depth = r.u16()?;
    let mode = r.u16()?;
    if depth != 8 || (mode != 3 && mode != 1) {
        return Err("solo PSD RGB o escala de grises de 8 bits".into());
    }
    let n = r.u32()? as usize;
    r.take(n)?;
    let n = r.u32()? as usize;
    r.take(n)?;
    let section_len = r.u32()?;
    if section_len == 0 || r.u32()? == 0 {
        return Err("el PSD no tiene capas".into());
    }
    let count = (r.u16()? as i16).unsigned_abs() as usize;

    let mut records = Vec::with_capacity(count);
    for _ in 0..count {
        let top = r.u32()? as i32;
        let left = r.u32()? as i32;
        let bottom = r.u32()? as i32;
        let right = r.u32()? as i32;
        let lw = right.saturating_sub(left).max(0) as usize;
        let lh = bottom.saturating_sub(top).max(0) as usize;
        if lw > 30000 || lh > 30000 {
            return Err("capa con tamaño inválido".into());
        }
        let nch = r.u16()?;
        let mut channels = Vec::new();
        for _ in 0..nch {
            let id = r.u16()? as i16;
            channels.push((id, r.u32()? as usize));
        }
        r.take(8)?;
        let opacity = r.u8()?;
        r.u8()?;
        let flags = r.u8()?;
        r.u8()?;
        let extra_len = r.u32()? as usize;
        let extra = r.take(extra_len)?;
        let mut e = R { d: extra, p: 0 };
        let n = e.u32()? as usize;
        e.take(n)?;
        let n = e.u32()? as usize;
        e.take(n)?;
        let nlen = e.u8()? as usize;
        let mut name = String::from_utf8_lossy(e.take(nlen)?).into_owned();
        e.take((4 - (nlen + 1) % 4) % 4)?;
        let mut section = 0;
        while e.p + 12 <= extra.len() {
            e.take(4)?;
            let key = e.take(4)?;
            let len = e.u32()? as usize;
            let body = e.take(len)?;
            let mut b = R { d: body, p: 0 };
            if key == b"luni" {
                let chars = b.u32()? as usize;
                let mut u = Vec::new();
                for _ in 0..chars {
                    u.push(b.u16()?);
                }
                name = String::from_utf16_lossy(&u).trim_end_matches('\0').to_string();
            } else if key == b"lsct" {
                section = b.u32()?;
            }
        }
        records.push(Record { top, left, w: lw, h: lh, channels, opacity, flags, name, section });
    }

    let mut pixels = Vec::with_capacity(count);
    for rec in &records {
        let size = rec.w * rec.h;
        let mut rgba = vec![255u8; size * 4];
        for &(id, len) in &rec.channels {
            let data = r.take(len)?;
            let slot = match id {
                -1 => 3,
                0..=2 => id as usize,
                _ => continue, // máscaras: se ignoran
            };
            if size == 0 {
                continue;
            }
            let c = channel(data, rec.w, rec.h)?;
            for (i, v) in c.into_iter().enumerate() {
                rgba[i * 4 + slot] = v;
                if mode == 1 && slot == 0 {
                    rgba[i * 4 + 1] = v;
                    rgba[i * 4 + 2] = v;
                }
            }
        }
        pixels.push(rgba);
    }

    let mut layers: Vec<PsdLayer> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for (rec, rgba) in records.into_iter().zip(pixels).rev() {
        if rec.section == 3 {
            stack.pop();
            continue;
        }
        let is_group = rec.section == 1 || rec.section == 2;
        if !is_group && (rec.w == 0 || rec.h == 0) {
            continue;
        }
        layers.push(PsdLayer {
            name: rec.name,
            left: rec.left,
            top: rec.top,
            w: rec.w,
            h: rec.h,
            rgba,
            visible: rec.flags & 2 == 0,
            opacity: rec.opacity as f32 / 255.0,
            group: stack.last().copied(),
            is_group,
        });
        if is_group {
            stack.push(layers.len() - 1);
        }
    }
    Ok(Psd { w, h, layers })
}

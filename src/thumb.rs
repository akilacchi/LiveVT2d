//! Dibujo de triángulos con textura sobre un lienzo RGBA, para las miniaturas
//! de los modelos (sin depender de la tarjeta gráfica).
use crate::math::{v2, V2};

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    /// RGBA sin premultiplicar.
    pub rgba: Vec<u8>,
}

/// Imagen de origen: `w`×`h` píxeles RGBA.
pub struct Texture<'a> {
    pub w: usize,
    pub h: usize,
    pub rgba: &'a [u8],
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        Canvas { w, h, rgba: vec![0; w * h * 4] }
    }

    /// Pinta el triángulo `dst` con la parte de la textura marcada por `uv`
    /// (en píxeles de la textura). `tint` multiplica color y opacidad.
    pub fn triangle(&mut self, dst: [V2; 3], uv: [V2; 3], tex: &Texture, tint: [u8; 4]) {
        if tex.w == 0 || tex.h == 0 || tex.rgba.len() < tex.w * tex.h * 4 {
            return;
        }
        let area = (dst[1].x - dst[0].x) * (dst[2].y - dst[0].y) - (dst[2].x - dst[0].x) * (dst[1].y - dst[0].y);
        if area.abs() < 1e-6 {
            return;
        }
        let min_x = dst.iter().map(|p| p.x).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let max_x = (dst.iter().map(|p| p.x).fold(f32::MIN, f32::max).ceil().max(0.0) as usize).min(self.w);
        let min_y = dst.iter().map(|p| p.y).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let max_y = (dst.iter().map(|p| p.y).fold(f32::MIN, f32::max).ceil().max(0.0) as usize).min(self.h);
        for y in min_y..max_y {
            for x in min_x..max_x {
                let p = v2(x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((dst[1].x - p.x) * (dst[2].y - p.y) - (dst[2].x - p.x) * (dst[1].y - p.y)) / area;
                let w1 = ((dst[2].x - p.x) * (dst[0].y - p.y) - (dst[0].x - p.x) * (dst[2].y - p.y)) / area;
                let w2 = 1.0 - w0 - w1;
                // Un margen mínimo para no dejar rendijas entre triángulos vecinos.
                if w0 < -1e-5 || w1 < -1e-5 || w2 < -1e-5 {
                    continue;
                }
                let u = uv[0].x * w0 + uv[1].x * w1 + uv[2].x * w2;
                let v = uv[0].y * w0 + uv[1].y * w1 + uv[2].y * w2;
                let tx = (u.floor().max(0.0) as usize).min(tex.w - 1);
                let ty = (v.floor().max(0.0) as usize).min(tex.h - 1);
                let s = &tex.rgba[(ty * tex.w + tx) * 4..][..4];
                let alpha = s[3] as u32 * tint[3] as u32 / 255;
                if alpha == 0 {
                    continue;
                }
                let color = [0, 1, 2].map(|c| (s[c] as u32 * tint[c] as u32 / 255) as u8);
                self.over(y * self.w + x, color, alpha as u8);
            }
        }
    }

    fn over(&mut self, i: usize, color: [u8; 3], alpha: u8) {
        let d = &mut self.rgba[i * 4..i * 4 + 4];
        let (sa, da) = (alpha as f32 / 255.0, d[3] as f32 / 255.0);
        let out = sa + da * (1.0 - sa);
        if out <= 0.0 {
            return;
        }
        for c in 0..3 {
            d[c] = ((color[c] as f32 * sa + d[c] as f32 * da * (1.0 - sa)) / out).round().min(255.0) as u8;
        }
        d[3] = (out * 255.0).round() as u8;
    }
}

/// Reduce una imagen por un factor entero promediando bloques (sin manchar con el color de lo transparente).
pub fn shrink(rgba: &[u8], w: usize, h: usize, k: usize) -> (Vec<u8>, usize, usize) {
    if k <= 1 || w == 0 || h == 0 {
        return (rgba.to_vec(), w, h);
    }
    let (nw, nh) = ((w / k).max(1), (h / k).max(1));
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            let (mut sum, mut alpha, mut n) = ([0u32; 3], 0u32, 0u32);
            for yy in y * k..((y + 1) * k).min(h) {
                for xx in x * k..((x + 1) * k).min(w) {
                    let p = &rgba[(yy * w + xx) * 4..][..4];
                    for c in 0..3 {
                        sum[c] += p[c] as u32 * p[3] as u32;
                    }
                    alpha += p[3] as u32;
                    n += 1;
                }
            }
            let o = &mut out[(y * nw + x) * 4..][..4];
            if alpha > 0 {
                for c in 0..3 {
                    o[c] = (sum[c] / alpha) as u8;
                }
            }
            o[3] = (alpha / n.max(1)) as u8;
        }
    }
    (out, nw, nh)
}

/// Ajuste para meter un rectángulo `lo..hi` en un lienzo cuadrado de `size` píxeles
/// con `margin`: devuelve (escala, desplazamiento) de modo que `p * escala + desplazamiento`.
pub fn fit(lo: V2, hi: V2, size: f32, margin: f32) -> (f32, V2) {
    let (w, h) = ((hi.x - lo.x).max(1e-3), (hi.y - lo.y).max(1e-3));
    let scale = (size - 2.0 * margin) / w.max(h);
    let offset = v2((size - w * scale) * 0.5 - lo.x * scale, (size - h * scale) * 0.5 - lo.y * scale);
    (scale, offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn red(w: usize, h: usize) -> Vec<u8> {
        [255u8, 0, 0, 255].repeat(w * h)
    }

    #[test]
    fn un_cuadrado_con_dos_triangulos_no_deja_rendijas() {
        let mut c = Canvas::new(8, 8);
        let data = red(4, 4);
        let t = Texture { w: 4, h: 4, rgba: &data };
        let (a, b, d, e) = (v2(1.0, 1.0), v2(7.0, 1.0), v2(7.0, 7.0), v2(1.0, 7.0));
        let (ua, ub, ud, ue) = (v2(0.0, 0.0), v2(4.0, 0.0), v2(4.0, 4.0), v2(0.0, 4.0));
        c.triangle([a, b, d], [ua, ub, ud], &t, [255; 4]);
        c.triangle([a, d, e], [ua, ud, ue], &t, [255; 4]);
        let painted = c.rgba.chunks_exact(4).filter(|p| p[3] == 255).count();
        assert_eq!(painted, 36);
        assert_eq!(&c.rgba[(3 * 8 + 3) * 4..][..4], &[255, 0, 0, 255]);
        assert_eq!(c.rgba[3], 0);
    }

    #[test]
    fn la_opacidad_mezcla_con_lo_de_atras() {
        let mut c = Canvas::new(2, 2);
        let data = red(1, 1);
        let t = Texture { w: 1, h: 1, rgba: &data };
        let quad = |c: &mut Canvas, tint| {
            c.triangle([v2(0.0, 0.0), v2(2.0, 0.0), v2(2.0, 2.0)], [v2(0.0, 0.0); 3], &t, tint);
            c.triangle([v2(0.0, 0.0), v2(2.0, 2.0), v2(0.0, 2.0)], [v2(0.0, 0.0); 3], &t, tint);
        };
        quad(&mut c, [255, 255, 255, 128]);
        assert!((120..=135).contains(&c.rgba[7]));
        assert_eq!(c.rgba[4], 255);
    }

    #[test]
    fn reducir_promedia_sin_ensuciar_transparentes() {
        let mut img = vec![0u8; 4 * 4 * 4];
        for y in 0..2 {
            for x in 0..2 {
                img[(y * 4 + x) * 4..][..4].copy_from_slice(&[200, 100, 50, 255]);
            }
        }
        let (out, w, h) = shrink(&img, 4, 4, 2);
        assert_eq!((w, h), (2, 2));
        assert_eq!(&out[..4], &[200, 100, 50, 255]);
        assert_eq!(out[7], 0);
    }

    #[test]
    fn ajuste_centra_y_respeta_margen() {
        let (s, o) = fit(v2(0.0, 0.0), v2(200.0, 100.0), 100.0, 10.0);
        assert!((s - 0.4).abs() < 1e-5);
        assert!((o.x - 10.0).abs() < 1e-4 && (o.y - 30.0).abs() < 1e-4);
    }
}

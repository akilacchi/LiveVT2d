//! Tiradores de Seleccionar al estilo de Inkscape: flechas para escalar y, con
//! un segundo clic, flechas curvas para girar.
use crate::app::{App, Drag};
use eframe::egui::{self, Color32, Pos2, Shape, Stroke, Vec2};
use livevt2d::math::{self, v2, V2, Xf};

/// Posición de cada tirador en el rectángulo de la imagen; los pares son esquinas.
const HANDLES: [V2; 8] = [
    v2(0.0, 0.0), v2(0.5, 0.0), v2(1.0, 0.0), v2(1.0, 0.5),
    v2(1.0, 1.0), v2(0.5, 1.0), v2(0.0, 1.0), v2(0.0, 0.5),
];

#[derive(Default)]
pub(crate) struct Gizmo {
    /// Capa que está en modo giro.
    rotating: Option<u32>,
    /// Pulsación sobre la capa ya elegida: si no se arrastra, cambia de modo.
    pub(crate) pending: Option<(u32, Pos2)>,
    start: Option<Start>,
    /// Donde se pulsó, en la mesa.
    pub(crate) origin: V2,
    pub(crate) shift: bool,
    pub(crate) ctrl: bool,
    /// Capas que giran juntas: (id, posición, giro) al empezar.
    many: Vec<(u32, V2, f32)>,
}

#[derive(Clone, Copy)]
struct Start {
    min: V2,
    size: V2,
    world: Xf,
    pos: V2,
    scale: f32,
    stretch: V2,
}

impl Gizmo {
    pub(crate) fn toggle(&mut self, id: u32) {
        self.rotating = if self.rotating == Some(id) { None } else { Some(id) };
    }

    pub(crate) fn reset(&mut self) {
        self.rotating = None;
        self.pending = None;
    }
}

impl App {
    /// Rectángulo del dibujo de la capa en su imagen, donde se ve ahora.
    fn drawn_rect(&self, id: u32) -> Option<(V2, V2)> {
        let (min, size) = self.image_rect(id)?;
        Some((min + self.shape_offset(id), size))
    }

    /// Tiradores en pantalla: (posición, dirección hacia fuera).
    fn gizmo_handles(&self, id: u32, to_screen: &dyn Fn(V2) -> Pos2) -> Option<[(Pos2, Vec2); 8]> {
        let (min, size) = self.drawn_rect(id)?;
        let world = self.world(id);
        let at = |f: V2| to_screen(world.apply(min + v2(size.x * f.x, size.y * f.y)));
        let center = at(v2(0.5, 0.5));
        Some(HANDLES.map(|f| {
            let p = at(f);
            let d = p - center;
            let length = d.x.hypot(d.y).max(1e-3);
            let out = Vec2::new(d.x / length, d.y / length);
            // Un poco separados para no tapar el dibujo.
            (p + out * 11.0, out)
        }))
    }

    /// Un grupo o varias capas elegidas giran juntas con tiradores en las esquinas.
    fn multi_box(&self) -> Option<(V2, V2)> {
        let roots = self.selection_roots();
        let group = roots.len() == 1 && self.model.get(roots[0]).is_some_and(|l| l.is_group);
        if roots.len() > 1 || group {
            self.bounds_of(&roots)
        } else {
            None
        }
    }

    fn multi_corners(&self, to_screen: &dyn Fn(V2) -> Pos2) -> Option<[(Pos2, Vec2); 4]> {
        let (lo, hi) = self.multi_box()?;
        let c = to_screen((lo + hi) * 0.5);
        Some([lo, v2(hi.x, lo.y), hi, v2(lo.x, hi.y)].map(|p| {
            let p = to_screen(p);
            let d = p - c;
            let length = d.x.hypot(d.y).max(1e-3);
            let out = Vec2::new(d.x / length, d.y / length);
            (p + out * 11.0, out)
        }))
    }

    fn press_multi(&mut self, screen: Pos2, p: V2, to_screen: &dyn Fn(V2) -> Pos2) -> bool {
        let (Some(corners), Some((lo, hi))) = (self.multi_corners(to_screen), self.multi_box()) else { return false };
        if !corners.iter().any(|c| c.0.distance(screen) < 12.0) {
            return false;
        }
        let editing = self.editing_target();
        self.gizmo.many = self
            .selection_roots()
            .into_iter()
            .filter_map(|id| {
                let l = self.model.get(id)?;
                Some(match editing {
                    Some(e) => {
                        let pose = self.target_pose(e, id);
                        (id, pose.pos, pose.rot)
                    }
                    None => (id, l.pos, l.rot),
                })
            })
            .collect();
        let center = (lo + hi) * 0.5;
        self.drag = Drag::RotateMany { center, angle: (p - center).angle() };
        true
    }

    pub(crate) fn drag_rotate_many(&mut self, center: V2, angle: f32, p: V2) {
        let mut by = (p - center).angle() - angle;
        if self.gizmo.shift {
            let step = std::f32::consts::TAU / 16.0;
            by = (by / step).round() * step;
        }
        let (sin, cos) = by.sin_cos();
        let editing = self.editing_target();
        for (id, pos, rot) in self.gizmo.many.clone() {
            let driver = self.model.get(id).and_then(|l| l.parent.or(l.group));
            let base = driver.map_or_else(|| self.root_xf(), |d| self.world(d));
            let turn = driver.map_or(1.0, |x| self.world(x).handedness());
            let d = base.apply(pos) - center;
            let moved = base.inverse(center + v2(d.x * cos - d.y * sin, d.x * sin + d.y * cos));
            match editing {
                Some(e) => {
                    let pose = self.target_pose_mut(e, id);
                    pose.pos = moved;
                    pose.rot = rot + by * turn;
                }
                None => {
                    if let Some(l) = self.model.get_mut(id) {
                        l.pos = moved;
                        l.rot = rot + by * turn;
                    }
                }
            }
        }
    }

    fn draw_multi(&self, painter: &egui::Painter, to_screen: &dyn Fn(V2) -> Pos2) -> bool {
        let (Some(corners), Some((lo, hi))) = (self.multi_corners(to_screen), self.multi_box()) else { return false };
        let box_points = [lo, v2(hi.x, lo.y), hi, v2(lo.x, hi.y)].map(to_screen);
        for (width, color) in [(3.0, Color32::BLACK), (1.0, Color32::WHITE)] {
            for n in 0..4 {
                painter.line_segment([box_points[n], box_points[(n + 1) % 4]], Stroke::new(width, color));
            }
        }
        for (at, out) in corners {
            curved_arrow(painter, at, out);
        }
        let c = to_screen((lo + hi) * 0.5);
        for (width, color) in [(4.0, Color32::BLACK), (2.0, Color32::WHITE)] {
            for d in [Vec2::new(7.0, 0.0), Vec2::new(0.0, 7.0)] {
                painter.line_segment([c - d, c + d], Stroke::new(width, color));
            }
        }
        true
    }

    /// Empieza a escalar o girar si se pulsó un tirador de la capa elegida.
    pub(crate) fn press_gizmo(&mut self, screen: Pos2, p: V2, to_screen: &dyn Fn(V2) -> Pos2) -> bool {
        if self.multi_box().is_some() {
            return self.press_multi(screen, p, to_screen);
        }
        let (1, Some(id)) = (self.selection.len(), self.selected()) else { return false };
        let Some(handles) = self.gizmo_handles(id, to_screen) else { return false };
        let rotating = self.gizmo.rotating == Some(id);
        let hit = handles
            .iter()
            .enumerate()
            .filter(|(n, _)| !rotating || n % 2 == 0)
            .map(|(n, h)| (n, h.0.distance(screen)))
            .filter(|h| h.1 < 11.0)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((n, _)) = hit else { return false };
        let Some(l) = self.model.get(id) else { return false };
        // Al editar una expresión o la vista 3/4 se parte de sus valores.
        let (pos, scale, stretch, rot) = match self.editing_target() {
            None => (l.pos, l.scale, l.stretch, l.rot),
            Some(t) => {
                let pose = self.target_pose(t, id);
                (pose.pos, pose.scale, pose.stretch, pose.rot)
            }
        };
        if rotating {
            let center = self.world(id).apply(l.pivot);
            self.drag = Drag::Rotate { center, angle: (p - center).angle(), start: rot };
        } else if let Some((min, size)) = self.drawn_rect(id) {
            self.gizmo.start = Some(Start { min, size, world: self.world(id), pos, scale, stretch });
            self.drag = Drag::Scale(n);
        }
        true
    }

    /// Mayús escala desde el centro; Ctrl deja deformar las proporciones en las esquinas.
    pub(crate) fn drag_scale(&mut self, id: u32, n: usize, p: V2) {
        let Some(s) = self.gizmo.start else { return };
        let aspect = v2(s.world.flip.x.abs(), s.world.flip.y.abs());
        let handle = HANDLES[n];
        let proportional = !self.gizmo.ctrl;
        let cursor = s.world.inverse(p);
        let (k, anchor) = math::scale_factors(s.min, s.size, handle, cursor, self.gizmo.shift, proportional, aspect);
        let uniform = proportional && handle.x != 0.5 && handle.y != 0.5;
        let (scale, stretch) = if uniform {
            (s.scale * k.x, s.stretch)
        } else {
            (s.scale, v2(s.stretch.x * k.x, s.stretch.y * k.y))
        };
        let editing = self.editing_target();
        self.set_size(id, editing, scale, stretch, s.pos);
        // Se recoloca para que el punto de apoyo no se mueva.
        let driver = self.model.get(id).and_then(|l| l.parent.or(l.group));
        let base = driver.map_or_else(|| self.root_xf(), |d| self.world(d));
        let now = self.world(id);
        let step = base.inverse(s.world.apply(anchor)) - base.inverse(now.apply(anchor));
        self.set_size(id, editing, scale, stretch, s.pos + step);
    }

    fn set_size(&mut self, id: u32, editing: Option<usize>, scale: f32, stretch: V2, pos: V2) {
        match editing {
            Some(t) => {
                let pose = self.target_pose_mut(t, id);
                (pose.scale, pose.stretch, pose.pos) = (scale, stretch, pos);
            }
            None => {
                if let Some(l) = self.model.get_mut(id) {
                    (l.scale, l.stretch, l.pos) = (scale, stretch, pos);
                }
            }
        }
    }

    pub(crate) fn draw_gizmo(&self, painter: &egui::Painter, id: u32, to_screen: &dyn Fn(V2) -> Pos2) {
        if self.draw_multi(painter, to_screen) {
            return;
        }
        let (Some((min, size)), Some(handles)) = (self.drawn_rect(id), self.gizmo_handles(id, to_screen)) else {
            return;
        };
        let world = self.world(id);
        let corner = |n: usize| to_screen(world.apply(min + v2(size.x * HANDLES[n].x, size.y * HANDLES[n].y)));
        // Trazo doble, oscuro y claro, para que se vea sobre cualquier color.
        for (width, color) in [(3.0, Color32::BLACK), (1.0, Color32::WHITE)] {
            for n in [0, 2, 4, 6] {
                painter.line_segment([corner(n), corner((n + 2) % 8)], Stroke::new(width, color));
            }
        }
        if self.gizmo.rotating == Some(id) {
            for n in [0, 2, 4, 6] {
                curved_arrow(painter, handles[n].0, handles[n].1);
            }
            if let Some(l) = self.model.get(id) {
                let pivot = to_screen(world.apply(l.pivot));
                for (width, color) in [(4.0, Color32::BLACK), (2.0, Color32::WHITE)] {
                    for d in [Vec2::new(7.0, 0.0), Vec2::new(0.0, 7.0)] {
                        painter.line_segment([pivot - d, pivot + d], Stroke::new(width, color));
                    }
                }
            }
        } else {
            for (at, out) in handles {
                let (a, b) = (at - out * 7.0, at + out * 7.0);
                painter.line_segment([at - out * 3.0, at + out * 3.0], Stroke::new(5.0, Color32::WHITE));
                painter.line_segment([at - out * 3.0, at + out * 3.0], Stroke::new(2.5, Color32::BLACK));
                arrow_head(painter, a, out * -1.0);
                arrow_head(painter, b, out);
            }
        }
    }
}

/// Punta negra con borde blanco.
fn arrow_head(painter: &egui::Painter, tip: Pos2, along: Vec2) {
    let side = Vec2::new(-along.y, along.x);
    let base = tip - along * 6.0;
    let points = vec![tip, base + side * 4.5, base - side * 4.5];
    painter.add(Shape::convex_polygon(points, Color32::BLACK, Stroke::new(1.5, Color32::WHITE)));
}

/// Arco de un cuarto de vuelta con punta en cada extremo.
fn curved_arrow(painter: &egui::Painter, at: Pos2, out: Vec2) {
    let middle = out.y.atan2(out.x);
    let center = at - out * 9.0;
    let point = |a: f32| center + Vec2::new(a.cos(), a.sin()) * 11.0;
    let angle = |k: usize| middle - 0.8 + 1.6 * k as f32 / 8.0;
    for (width, color) in [(5.0, Color32::WHITE), (2.5, Color32::BLACK)] {
        for k in 0..8 {
            painter.line_segment([point(angle(k)), point(angle(k + 1))], Stroke::new(width, color));
        }
    }
    for (k, turn) in [(0, -1.0), (8, 1.0)] {
        let a = angle(k);
        let along = Vec2::new(-a.sin(), a.cos()) * turn;
        arrow_head(painter, point(a) + along * 5.0, along);
    }
}

//! Giro de la cara: vista 3/4 y su espejo (1/4).
use crate::app::{App, Tab};
use crate::input;
use eframe::egui;
use livevt2d::math::{v2, V2};
use livevt2d::model::{Expression, Pose, VAR0};
use livevt2d::rig::LIVE;

/// Destino de edición que representa la vista 3/4.
pub(crate) const TURN_EDIT: usize = usize::MAX;

impl App {
    /// Centro (x) y ancho de la cara en reposo; sin capa de cara, los de todo el dibujo.
    fn face_frame(&self) -> (f32, f32) {
        let face = self.model.layers.iter().find(|l| !l.is_group && self.model.effective(l.id).0.is_face());
        let span = |id: u32| {
            let (min, size) = self.base_rect(id)?;
            let world = self.model.world(id);
            let (a, b) = (world.apply(min).x, world.apply(min + size).x);
            Some((a.min(b), a.max(b)))
        };
        let range = match face {
            Some(f) => span(f.id),
            None => self
                .model
                .layers
                .iter()
                .filter(|l| !l.is_group)
                .filter_map(|l| span(l.id))
                .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))),
        };
        range.map_or((0.0, 0.0), |(a, b)| ((a + b) * 0.5, b - a))
    }

    pub(crate) fn face_width(&self) -> f32 {
        self.face_frame().1
    }

    /// Lee A y D, y deja el giro actual mezclado con las expresiones.
    pub(crate) fn update_turn(&mut self, ctx: &egui::Context) {
        if self.testing {
            let (dt, a, d) = ctx.input(|i| (i.stable_dt.min(0.1), i.key_down(egui::Key::A), i.key_down(egui::Key::D)));
            let held = |vk: u8, fallback: bool| input::key_down(vk).unwrap_or(fallback);
            // Con Ctrl o Alt pueden ser parte de la combinación de una expresión.
            let modified = held(input::VK_CONTROL, false) || held(input::VK_ALT, false);
            let goal = if modified { 0.0 } else { held(b'D', d) as i32 as f32 - held(b'A', a) as i32 as f32 };
            // Las teclas mandan; si no, el rastreo.
            // La zona muerta se descuenta para que no dé un saltito al salir de ella.
            let tracked = self.live_face.map(|c| c.turn.signum() * (c.turn.abs() - 0.05).max(0.0) / 0.95);
            let (goal, step) = match tracked {
                Some(t) if goal == 0.0 => (t, dt / 0.1),
                _ => (goal, dt / 0.18),
            };
            self.turn += (goal - self.turn).clamp(-step, step);
        } else {
            self.turn = if self.view == 1 { 1.0 } else { 0.0 };
        }

        // El margen evita que el dibujo parpadee al quedarse justo a medias.
        if self.turn.abs() > 0.55 {
            self.turned = true;
        } else if self.turn.abs() < 0.45 {
            self.turned = false;
        }
        // Hacia 1/4 se refleja la escena entera solo si hay dibujos 3/4 que reflejar:
        // sin ellos el salto se vería como un tirón y basta con mover las partes.
        let drawings = self.model.layers.iter().any(|l| l.images[1].is_some());
        self.mirrored = drawings && self.turned && self.turn < 0.0 && !self.positions_only;
        let (center, width) = self.face_frame();
        self.axis = center;
        let weight = self.turn.abs();
        if weight > 0.0 {
            let delta_mirror = self.turn < 0.0 && !self.mirrored;
            self.model.live.0 = self.model.turn_expression(width, delta_mirror);
            self.blend.push((LIVE, weight));
        } else {
            self.model.live.0 = Expression::default();
        }
    }

    /// ¿Toca el dibujo 3/4?
    pub(crate) fn turned_images(&self) -> bool {
        if !self.testing {
            return self.view == 1;
        }
        (self.turned && self.turn > 0.0) || self.mirrored
    }

    /// Lo que están editando Seleccionar y Deformar en vez de la capa base.
    pub(crate) fn editing_target(&self) -> Option<usize> {
        self.editing_variation()
            .map(|k| VAR0 + k)
            .or(self.editing_expression())
            .or((!self.testing && self.view == 1).then_some(TURN_EDIT))
    }

    /// Los cambios guardados de una capa en ese destino.
    pub(crate) fn target_pose(&self, target: usize, id: u32) -> Pose {
        if target == TURN_EDIT {
            return self.model.turn_pose(id, self.face_width());
        }
        if target >= VAR0 {
            return self.model.variations.get(target - VAR0).and_then(|v| v.expr.pose(id).cloned()).unwrap_or_default();
        }
        self.model.expressions[target].pose(id).cloned().unwrap_or_default()
    }

    pub(crate) fn target_pose_mut(&mut self, target: usize, id: u32) -> &mut Pose {
        if target >= VAR0 && target != TURN_EDIT {
            return self.model.variations[target - VAR0].expr.pose_mut(id);
        }
        if target != TURN_EDIT {
            return self.model.expressions[target].pose_mut(id);
        }
        // El primer ajuste parte del giro automático para que nada salte.
        if self.model.turn.pose(id).is_none() {
            let auto = self.model.turn_pose(id, self.face_width());
            *self.model.turn.pose_mut(id) = auto;
        }
        self.model.turn.pose_mut(id)
    }

    /// Refleja los vértices cuando se mira hacia 1/4.
    pub(crate) fn mirror_view(&self, verts: &mut [V2]) {
        if self.mirrored {
            let axis = self.axis + self.root_xf().apply(v2(0.0, 0.0)).x;
            for v in verts {
                v.x = 2.0 * axis - v.x;
            }
        }
    }

    pub(crate) fn bones_active(&self) -> bool {
        self.testing || self.tab == Tab::Bones
    }
}

//! Pestaña de huesos: los controles que moverá el rastreo facial.
use livevt2d::trf;
use livevt2d::i18n::tr;
use crate::app::{App, Drag};
use eframe::egui::{self, Color32, Pos2, Stroke};
use livevt2d::math::{v2, V2};
use livevt2d::rig::{Bone, BoneKind};

impl App {
    /// Rectángulo que ocupa cada capa de imagen en la mesa, en reposo.
    pub(crate) fn layer_rects(&self) -> Vec<(u32, V2, V2)> {
        self.model
            .layers
            .iter()
            .filter(|l| !l.is_group)
            .filter_map(|l| {
                // Con el fondo quitado o recortada, cuenta solo lo que se ve (no la foto entera).
                let (min, size) = self.content_rect(l.id).or_else(|| self.base_rect(l.id))?;
                let world = self.model.world(l.id);
                let corners = [v2(0.0, 0.0), v2(size.x, 0.0), size, v2(0.0, size.y)].map(|p| world.apply(min + p));
                let mut lo = corners[0];
                let mut hi = corners[0];
                for c in corners {
                    lo = v2(lo.x.min(c.x), lo.y.min(c.y));
                    hi = v2(hi.x.max(c.x), hi.y.max(c.y));
                }
                Some((l.id, lo, hi))
            })
            .collect()
    }

    /// Valor de prueba del hueso de la mandíbula.
    pub(crate) fn jaw_bone(&self) -> f32 {
        if !self.bones_active() {
            return 0.0;
        }
        self.model
            .bones
            .iter()
            .zip(&self.bone_values)
            .filter(|(b, _)| b.kind == BoneKind::Jaw)
            .fold(0.0, |a, (_, &v)| a.max(v))
    }

    /// Aplica los huesos a los vértices de una capa (el primero de la lista, al final).
    pub(crate) fn apply_bones(&self, id: u32, verts: &mut [V2]) {
        if !self.bones_active() {
            return;
        }
        let bends = livevt2d::rig::bends(self.model.effective(id).0);
        let (top, bottom) = verts.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v.y), a.1.max(v.y)));
        for (bone, &value) in self.model.bones.iter().zip(&self.bone_values).rev() {
            let weight = self.model.bone_weight(bone, id);
            if value != 0.0 && weight > 0.0 {
                let gradient = bends && bone.kind == BoneKind::Head && bottom - top > 1.0;
                for v in verts.iter_mut() {
                    // Arriba pesa todo; abajo, nada.
                    let w = if gradient { weight * (1.0 - ((v.y - top) / (bottom - top)).clamp(0.0, 1.0)) } else { weight };
                    *v = bone.apply(value * w, *v);
                }
            }
        }
    }

    pub(crate) fn draw_bones(&self, painter: &egui::Painter, to_screen: &dyn Fn(V2) -> Pos2) {
        for (n, bone) in self.model.bones.iter().enumerate() {
            let chosen = self.selected_bone == Some(n);
            let color = if chosen { Color32::from_rgb(255, 210, 80) } else { Color32::from_rgb(200, 200, 215) };
            let value = self.bone_values.get(n).copied().unwrap_or(0.0);
            let (joint, tip) = (to_screen(bone.joint), to_screen(bone.apply(value, bone.tip)));
            painter.line_segment([joint, tip], Stroke::new(if chosen { 4.0 } else { 2.0 }, color));
            painter.circle(joint, 6.0, color, Stroke::new(1.0, Color32::BLACK));
            painter.circle(tip, 4.0, Color32::BLACK, Stroke::new(2.0, color));
        }
    }

    /// Arrastre de los extremos de un hueso. Devuelve `true` si el ratón es suyo.
    pub(crate) fn press_bone(&mut self, screen: Pos2, to_screen: &dyn Fn(V2) -> Pos2) -> bool {
        let near = |p: V2| to_screen(p).distance(screen) < 9.0;
        let hit = self.model.bones.iter().enumerate().find_map(|(n, b)| {
            if near(b.tip) {
                Some((n, true))
            } else if near(b.joint) {
                Some((n, false))
            } else {
                None
            }
        });
        if let Some((n, tip)) = hit {
            self.selected_bone = Some(n);
            self.drag = Drag::BoneEnd(n, tip);
        }
        hit.is_some()
    }

    pub(crate) fn drag_bone(&mut self, n: usize, tip: bool, p: V2) {
        if let Some(b) = self.model.bones.get_mut(n) {
            if tip {
                b.tip = p;
            } else {
                b.tip = b.tip + (p - b.joint);
                b.joint = p;
            }
        }
    }

    pub(crate) fn bones_tab(&mut self, ui: &mut egui::Ui) {
        ui.label(tr("Son los controles que moverá el rastreo facial. Por ahora se prueban con los deslizadores."));
        let create = if self.model.bones.is_empty() { "Crear desde las partes marcadas" } else { "Volver a crear" };
        ui.horizontal_wrapped(|ui| {
            if ui.button(create).clicked() {
                let bones = self.model.auto_bones(&self.layer_rects());
                if bones.is_empty() {
                    self.status = "Marca antes las partes del cuerpo (cara, ojos, cejas, boca…).".into();
                } else {
                    self.model.bones = bones;
                    self.bone_values.clear();
                    self.selected_bone = None;
                }
            }
            if ui.button(crate::dec::dec("+ Hueso libre")).clicked() {
                let layers: Vec<u32> = self.selection.clone();
                let center = self
                    .layer_rects()
                    .iter()
                    .find(|r| layers.contains(&r.0))
                    .map_or(v2(0.0, 0.0), |r| (r.1 + r.2) * 0.5);
                self.model.bones.push(Bone {
                    name: trf!("Hueso {}", self.model.bones.len() + 1),
                    kind: BoneKind::Free,
                    joint: center,
                    tip: center - v2(0.0, 100.0),
                    layers,
                });
                self.selected_bone = Some(self.model.bones.len() - 1);
            }
            if ui.button(crate::dec::dec("Restablecer")).clicked() {
                self.bone_values.clear();
            }
        });
        self.bone_values.resize(self.model.bones.len(), 0.0);
        ui.separator();
        for n in 0..self.model.bones.len() {
            ui.horizontal(|ui| {
                let name = tr(&self.model.bones[n].name);
                if ui.selectable_label(self.selected_bone == Some(n), name).clicked() {
                    self.selected_bone = Some(n);
                }
                let low = if self.model.bones[n].kind == BoneKind::Jaw { 0.0 } else { -1.0 };
                ui.add(egui::Slider::new(&mut self.bone_values[n], low..=1.0));
            });
        }
        let Some(n) = self.selected_bone.filter(|&n| n < self.model.bones.len()) else { return };
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(tr("Nombre"));
            ui.text_edit_singleline(&mut self.model.bones[n].name);
        });
        let kind = &mut self.model.bones[n].kind;
        ui.horizontal(|ui| {
            ui.label(tr("Tipo"));
            egui::ComboBox::from_id_salt("tipo_de_hueso").selected_text(tr(kind.name())).show_ui(ui, |ui| {
                for k in BoneKind::ALL {
                    ui.selectable_value(kind, k, tr(k.name()));
                }
            });
        });
        if self.model.bones[n].kind == BoneKind::Jaw {
            ui.label(tr("La zona que baja se marca en la capa Cara, con su botón de pluma."));
        } else {
            ui.label(tr("Mueve estas capas:"));
            let mut remove = None;
            for &id in &self.model.bones[n].layers {
                let name = self.model.get(id).map(|l| l.name.clone()).unwrap_or_default();
                ui.horizontal(|ui| {
                    if ui.button(crate::dec::dec("x")).clicked() {
                        remove = Some(id);
                    }
                    ui.label(name);
                });
            }
            if let Some(id) = remove {
                self.model.bones[n].layers.retain(|&x| x != id);
            }
            if ui.button(crate::dec::dec("Añadir las capas elegidas")).clicked() {
                for id in self.selection.clone() {
                    if !self.model.bones[n].layers.contains(&id) {
                        self.model.bones[n].layers.push(id);
                    }
                }
            }
        }
        if ui.button(crate::dec::dec("Eliminar hueso")).clicked() {
            self.model.bones.remove(n);
            self.bone_values.clear();
            self.selected_bone = None;
        }
    }
}

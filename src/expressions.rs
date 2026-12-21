//! Pestaña de expresiones: crearlas, editarlas y asignarles teclas.
use livevt2d::trf;
use livevt2d::i18n::tr;
use crate::app::{App, Tool};
use crate::input;
use eframe::egui;
use livevt2d::keys;
use livevt2d::model::Expression;

impl App {
    /// Expresión que se está editando (nunca durante la prueba).
    pub(crate) fn editing_expression(&self) -> Option<usize> {
        self.editing.filter(|&i| !self.testing && i < self.model.expressions.len())
    }

    /// Lee las teclas asignadas y suaviza el paso de una expresión a otra.
    pub(crate) fn update_expressions(&mut self, ctx: &egui::Context) {
        let count = self.model.expressions.len();
        self.editing = self.editing.filter(|&i| i < count);
        self.active = self.active.filter(|&i| i < count);
        self.weights.resize(count, 0.0);
        self.key_held.resize(count, false);

        if self.testing {
            for n in 0..count {
                let e = &self.model.expressions[n];
                let down = e.key != 0 && pressed(ctx, e.key, e.mods);
                if down && !self.key_held[n] {
                    self.active = if self.active == Some(n) { None } else { Some(n) };
                }
                self.key_held[n] = down;
            }
        }

        let target = if self.testing { self.active } else { self.editing };
        let mut expression_blend: Vec<(usize, f32)> = Vec::new();
        let step = ctx.input(|i| i.stable_dt.min(0.1)) / 0.12;
        self.blend.clear();
        let mut moving = false;
        for (n, w) in self.weights.iter_mut().enumerate() {
            let goal = if target == Some(n) { 1.0 } else { 0.0 };
            if self.testing {
                *w += (goal - *w).clamp(-step, step);
            } else {
                // Al editar se ve de inmediato.
                *w = goal;
            }
            moving |= *w != goal;
            if *w > 0.0 {
                expression_blend.push((n, *w));
            }
        }
        // Primero las variaciones: así la visibilidad de una expresión manda sobre la suya.
        let mut all = self.model.variation_blend_live(&expression_blend, self.live_face.as_ref());
        all.extend(expression_blend);
        self.blend = all;
        if moving {
            ctx.request_repaint();
        }
    }

    /// Recoge la tecla que se quiere asignar. Devuelve `true` mientras espera.
    pub(crate) fn capture_key(&mut self, ctx: &egui::Context) -> bool {
        let Some(index) = self.capturing else { return false };
        let pressed = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key { key, physical_key, pressed: true, modifiers, .. } => Some((*key, *physical_key, *modifiers)),
                _ => None,
            })
        });
        let Some((key, physical, m)) = pressed else { return true };
        if key == egui::Key::Escape {
            self.capturing = None;
            return true;
        }
        let Some(code) = keys::code(key.name()).or_else(|| keys::code(physical?.name())) else {
            self.status = "Usa una letra, un número o F1–F12 (con o sin Ctrl, Alt, Mayús).".into();
            return true;
        };
        let mods = m.ctrl as u8 * keys::CTRL + m.shift as u8 * keys::SHIFT + m.alt as u8 * keys::ALT;
        if keys::reserved(code, mods) {
            self.status = trf!("{} ya la usa la prueba de animación.", keys::label(code, mods));
            return true;
        }
        // Una combinación solo puede tener una expresión.
        for e in &mut self.model.expressions {
            if (e.key, e.mods) == (code, mods) {
                (e.key, e.mods) = (0, 0);
            }
        }
        if let Some(e) = self.model.expressions.get_mut(index) {
            (e.key, e.mods) = (code, mods);
            self.status = trf!("«{}» asignada a {}.", e.name, keys::label(code, mods));
        }
        self.capturing = None;
        true
    }

    fn edit_expression(&mut self, index: Option<usize>) {
        self.editing = index;
        self.editing_shape = None;
        self.capturing = None;
        self.cancel_pen();
        if index.is_some() && !matches!(self.tool, Tool::Select | Tool::Deform) {
            self.tool = Tool::Deform;
        }
    }

    pub(crate) fn expressions_tab(&mut self, ui: &mut egui::Ui) {
        self.expressions_list(ui);
        ui.add_space(8.0);
        egui::CollapsingHeader::new(tr("Avanzado")).id_salt("expresiones_avanzado").show(ui, |ui| {
            ui.label(tr("Fuerza de la sonrisa sobre la boca"));
            ui.add(egui::Slider::new(&mut self.model.tune.smile, 0.0..=1.5));
            ui.weak(tr("Cuánto curva la boca la sonrisa que ve la cámara."));
        });
    }

    fn expressions_list(&mut self, ui: &mut egui::Ui) {
        if ui.button(crate::dec::dec("+ Nueva expresión")).clicked() {
            let name = trf!("Expresión {}", self.model.expressions.len() + 1);
            self.model.expressions.push(Expression { name, ..Expression::default() });
            self.edit_expression(Some(self.model.expressions.len() - 1));
        }
        if ui
            .button(crate::dec::dec("Crear expresiones básicas"))
            .on_hover_text(tr("Alegría, enojo, tristeza, sorpresa y miedo, a partir de las cejas y la boca en reposo"))
            .clicked()
        {
            let sizes = self.drawing_sizes();
            let rects = self.layer_rects();
            self.status = match self.model.add_preset_expressions(&sizes, &rects) {
                0 => "Marca antes las cejas o la boca cerrada (o ya estaban creadas).".into(),
                n => trf!("Expresiones creadas: {}. Asígnales una tecla.", n),
            };
        }
        if ui
            .button(crate::dec::dec("Calibración avanzada…"))
            .on_hover_text(tr("Graba tus ojos abiertos y cerrados, la boca, las cejas y el giro para que el rastreo llegue a todas tus expresiones"))
            .clicked()
        {
            self.show_tracking = true;
            self.open_calibration = true;
        }
        if self.model.expressions.is_empty() {
            ui.label(tr("Crea una, deforma o mueve las capas y asígnale una tecla."));
            return;
        }
        ui.separator();
        let current = if self.testing { self.active } else { self.editing };
        let mut chosen = None;
        for (n, e) in self.model.expressions.iter().enumerate() {
            let text = trf!("{}   [{}]", e.name, keys::label(e.key, e.mods));
            if ui.selectable_label(current == Some(n), text).clicked() {
                chosen = Some(n);
            }
        }
        if let Some(n) = chosen {
            let next = (current != Some(n)).then_some(n);
            if self.testing {
                self.active = next;
            } else {
                self.edit_expression(next);
            }
        }
        let Some(index) = self.editing_expression() else { return };

        ui.separator();
        ui.label(tr("Los cambios con Seleccionar y Deformar se guardan en esta expresión."));
        ui.horizontal(|ui| {
            ui.label(tr("Nombre"));
            ui.text_edit_singleline(&mut self.model.expressions[index].name);
        });
        self.expression_variants(ui, index);
        ui.horizontal(|ui| {
            let waiting = self.capturing == Some(index);
            let text = if waiting { "Pulsa una tecla… (Esc)" } else { "Asignar tecla" };
            if ui.button(text).clicked() {
                self.capturing = Some(index);
            }
            if ui.button(crate::dec::dec("Quitar tecla")).clicked() {
                let e = &mut self.model.expressions[index];
                (e.key, e.mods) = (0, 0);
            }
        });

        if let Some(id) = self.selected() {
            let name = self.model.get(id).map(|l| l.name.clone()).unwrap_or_default();
            ui.separator();
            ui.label(trf!("Capa: {}", name));
            let before = self.model.expressions[index].pose(id).and_then(|p| p.visible);
            let mut visible = before;
            ui.horizontal(|ui| {
                ui.selectable_value(&mut visible, None, tr("Sin cambio"));
                ui.selectable_value(&mut visible, Some(true), tr("Mostrar"));
                ui.selectable_value(&mut visible, Some(false), tr("Ocultar"));
            });
            if visible != before {
                self.model.expressions[index].pose_mut(id).visible = visible;
            }
            if self.model.expressions[index].pose(id).is_some() && ui.button(crate::dec::dec("Quitar sus cambios")).clicked() {
                self.model.expressions[index].poses.retain(|p| p.0 != id);
            }
        }

        let changed: Vec<String> = self.model.expressions[index]
            .poses
            .iter()
            .filter_map(|p| self.model.get(p.0).map(|l| l.name.clone()))
            .collect();
        ui.separator();
        ui.label(if changed.is_empty() { "Todavía no cambia ninguna capa.".to_string() } else { trf!("Cambia: {}", changed.join(", ")) });

        ui.horizontal(|ui| {
            if ui.button(crate::dec::dec("Terminar")).clicked() {
                self.edit_expression(None);
            }
            if ui.button(crate::dec::dec("Duplicar")).clicked() {
                let mut copy = self.model.expressions[index].clone();
                copy.name += " copia";
                (copy.key, copy.mods) = (0, 0);
                self.model.expressions.push(copy);
                self.edit_expression(Some(self.model.expressions.len() - 1));
            }
            if ui.button(crate::dec::dec("Eliminar")).clicked() {
                self.model.expressions.remove(index);
                self.weights.clear();
                self.active = None;
                self.edit_expression(None);
            }
        });
    }
}

/// ¿Está pulsada la combinación? En Windows, aunque la ventana no tenga el foco.
fn pressed(ctx: &egui::Context, code: u8, mods: u8) -> bool {
    let (egui_key, m) = ctx.input(|i| {
        (egui::Key::from_name(&keys::name(code)).is_some_and(|k| i.key_down(k)), i.modifiers)
    });
    let key = input::key_down(code).unwrap_or(egui_key);
    let has = |vk, fallback: bool| input::key_down(vk).unwrap_or(fallback);
    key && has(input::VK_CONTROL, m.ctrl) == (mods & keys::CTRL != 0)
        && has(input::VK_SHIFT, m.shift) == (mods & keys::SHIFT != 0)
        && has(input::VK_ALT, m.alt) == (mods & keys::ALT != 0)
}

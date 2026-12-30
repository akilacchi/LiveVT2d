//! Pestaña de variaciones: versiones con nombre de una capa o grupo
//! (un ojo a medio cerrar, una boca en «o»...) para usar en expresiones y rastreo.
use livevt2d::trf;
use livevt2d::i18n::tr;
use crate::app::{App, Tab};
use eframe::egui;
use livevt2d::model::{VarUse, VAR0};

impl App {
    /// Qué expresión facial es la variación: tipo de gesto, expresión nueva o ya creada.
    fn face_options(&mut self, ui: &mut egui::Ui, k: usize) {
        let root = self.model.variations[k].root;
        ui.label(tr("Elige cómo se usa:"));
        let mut kind = self.model.variations[k].kind;
        let current = kind;
        let roles: Vec<livevt2d::model::Role> =
            self.model.layers.iter().filter(|l| self.model.depends_on(l.id, root)).map(|l| self.model.effective(l.id).0).collect();
        egui::ComboBox::from_label(tr("Tipo de gesto"))
            .selected_text(tr(kind.label()))
            .width(200.0)
            .show_ui(ui, |ui| {
                for c in livevt2d::model::VarKind::ALL.into_iter().filter(|c| c.fits(&roles) || *c == current) {
                    ui.selectable_value(&mut kind, c, tr(c.label()));
                }
            });
        self.model.variations[k].kind = kind;
        if kind != livevt2d::model::VarKind::None {
            ui.weak(tr("Con el rastreo en marcha se activa sola cuando haces ese gesto (y no hay una expresión que elija otra variación)."));
        }
        ui.add_space(4.0);
        let using = self.model.expressions_using(k);
        for &e in &using {
            ui.label(trf!("✔ Es la variación de «{}» en la expresión «{}».", self.model.get(root).map(|l| l.name.clone()).unwrap_or_default(), self.model.expressions[e].name));
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(crate::dec::dec("Crear expresión con este nombre")).on_hover_text(tr("Su tecla se elige en la pestaña Expresiones")).clicked() {
                if let Some(e) = self.model.expression_for_variation(k) {
                    self.status = trf!("Expresión «{}» lista: elige su tecla en la pestaña Expresiones.", self.model.expressions[e].name);
                }
            }
        });
        if !self.model.expressions.is_empty() {
            let name = self.model.get(root).map(|l| l.name.clone()).unwrap_or_default();
            let mut pick = None;
            ui.horizontal_wrapped(|ui| {
                ui.label(trf!("Guardar «{}» en la expresión", name));
                egui::ComboBox::from_id_salt(("var_expr", k)).selected_text(tr("elige…")).show_ui(ui, |ui| {
                    for (e, ex) in self.model.expressions.iter().enumerate() {
                        if ui.selectable_label(false, &ex.name).clicked() {
                            pick = Some(e);
                        }
                    }
                });
            });
            if let Some(e) = pick {
                self.model.assign_variation_to_expression(k, e);
                self.status = format!("En «{}», «{name}» usará esta variación en lugar de la que tenía.", self.model.expressions[e].name);
            }
        }
    }

    /// Ata las fases del elemento a una medida del rastreo (ojo, boca, sonrisa…).
    fn param_section(&mut self, ui: &mut egui::Ui, root: u32) {
        let phases = self.model.phases_of(root).len();
        ui.add_space(4.0);
        egui::CollapsingHeader::new(tr("Parámetro del rastreo (mezclar fases)")).id_salt(("param", root)).show(ui, |ui| {
            if phases == 0 {
                ui.label(tr("Primero crea variaciones y, en el paso 2, elige «Por fases». Después podrás atarlas a una medida del rastreo."));
                return;
            }
            ui.label(format!(
                "La base y las {phases} fases se reparten de 0 a 1 en la medida elegida y se mezclan las vecinas. Ejemplo: ojo con medio abierto y cerrado."
            ));
            let at = self.model.params.iter().position(|p| p.root == root);
            let mut on = at.is_some();
            if ui.checkbox(&mut on, tr("Controlar con el rastreo")).changed() {
                if on {
                    self.model.params.push(livevt2d::model::Param { root, ..Default::default() });
                } else if let Some(i) = at {
                    self.model.params.remove(i);
                }
            }
            if let Some(p) = self.model.params.iter_mut().find(|p| p.root == root) {
                egui::ComboBox::from_id_salt(("param_canal", root)).selected_text(tr(p.channel.label())).width(240.0).show_ui(ui, |ui| {
                    for c in livevt2d::tracking::Channel::ALL {
                        ui.selectable_value(&mut p.channel, c, tr(c.label()));
                    }
                });
                ui.checkbox(&mut p.invert, tr("Invertir (0 ↔ 1)"));
            }
        });
    }

    /// Variación que se está editando (solo con la pestaña abierta y fuera de la prueba).
    pub(crate) fn editing_variation(&self) -> Option<usize> {
        self.var_edit.filter(|&k| !self.testing && self.tab == Tab::Variations && k < self.model.variations.len())
    }

    /// Clic derecho > «Preparar para variaciones».
    pub(crate) fn prepare_selection_for_variations(&mut self) {
        let roots = self.selection_roots();
        for &id in &roots {
            self.model.prepare_variations(id);
        }
        if let Some(&first) = roots.first() {
            self.var_root = Some(first);
            self.var_edit = None;
            self.tab = Tab::Variations;
            self.status = "Preparada para variaciones: crea una con «+ Nueva variación».".into();
        }
    }

    pub(crate) fn select_variation(&mut self, root: u32, k: Option<usize>) {
        self.var_root = Some(root);
        self.var_edit = k;
        self.model.set_active_variation(root, k);
        self.cancel_pen();
    }

    pub(crate) fn variations_tab(&mut self, ui: &mut egui::Ui) {
        let alive: Vec<u32> = self.model.prepared.iter().copied().filter(|&r| self.model.get(r).is_some()).collect();
        self.model.prepared = alive;
        if self.model.prepared.is_empty() {
            ui.label(tr("Haz clic derecho sobre una capa o un grupo (en Capas o en el lienzo) y elige «Preparar para variaciones»."));
            return;
        }
        if !self.var_root.is_some_and(|r| self.model.prepared.contains(&r)) {
            self.var_root = self.model.prepared.first().copied();
        }
        let Some(root) = self.var_root else { return };
        let name_of = |m: &livevt2d::model::Model, id: u32| m.get(id).map(|l| l.name.clone()).unwrap_or_default();

        ui.horizontal(|ui| {
            ui.label(tr("Elemento"));
            let text = name_of(&self.model, root);
            let mut chosen = None;
            egui::ComboBox::from_id_salt("var_raiz").selected_text(text).width(170.0).show_ui(ui, |ui| {
                for &r in &self.model.prepared {
                    if ui.selectable_label(r == root, name_of(&self.model, r)).clicked() {
                        chosen = Some(r);
                    }
                }
            });
            if let Some(r) = chosen {
                self.select_variation(r, self.model.active_variation(r));
            }
            if ui.button(crate::dec::dec("Quitar")).on_hover_text(tr("Deja de preparar este elemento y borra sus variaciones")).clicked() {
                self.model.unprepare_variations(root);
                self.var_edit = None;
            }
        });
        ui.separator();

        // Variaciones del elemento.
        ui.strong(tr("Variaciones"));
        let list = self.model.variations_of(root);
        let active = self.model.active_variation(root);
        if ui.selectable_label(active.is_none(), "Base (sin cambios)").clicked() {
            self.select_variation(root, None);
        }
        for &k in &list {
            let label = self.model.variations[k].expr.name.clone();
            if ui.selectable_label(active == Some(k), label).clicked() {
                self.select_variation(root, Some(k));
            }
        }
        ui.horizontal(|ui| {
            if ui.button(crate::dec::dec("+ Nueva variación")).on_hover_text(tr("Copia la que estás viendo y la deja lista para editar")).clicked() {
                let name = trf!("Variación {}", list.len() + 1);
                let k = self.model.add_variation(root, &name, active);
                self.select_variation(root, Some(k));
            }
            if let Some(k) = active {
                if ui.button(crate::dec::dec("Borrar")).clicked() {
                    self.model.remove_variation(k);
                    self.var_edit = None;
                }
            }
        });
        self.param_section(ui, root);
        let Some(k) = active.filter(|&k| k < self.model.variations.len()) else {
            ui.label(tr("Elige o crea una variación para editarla. Lo que muevas, escales, deformes o ocultes se guarda en ella."));
            self.variation_layers(ui, root, None);
            return;
        };
        ui.add_space(4.0);
        ui.strong(tr("Paso 1 · Edita la variación"));
        ui.horizontal(|ui| {
            ui.label(tr("Nombre"));
            ui.text_edit_singleline(&mut self.model.variations[k].expr.name);
        });
        ui.label(tr("Usa Seleccionar y Deformar en el lienzo, o los valores de abajo. Lo que cambies se guarda en esta variación."));
        self.variation_layers(ui, root, Some(k));
        ui.separator();
        self.variation_quick_props(ui, k);
        ui.separator();

        ui.strong(tr("Paso 2 · ¿Para qué sirve?"));
        let function = self.model.variations[k].function;
        let mut chosen = function;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut chosen, VarUse::Face, tr("Expresión facial"))
                .on_hover_text(tr("Crea una expresión con este nombre que usa esta variación (su tecla se elige en Expresiones)."));
            ui.selectable_value(&mut chosen, VarUse::Phase, tr("Parte del cuerpo por fases"))
                .on_hover_text(tr("Un paso más de algo que cambia por etapas: ojo abierto, entrecerrado, cerrado; boca, etc."));
        });
        if chosen != function {
            self.model.set_variation_use(k, chosen);
        }
        match self.model.variations[k].function {
            VarUse::None => {
                ui.weak(tr("Elige una función para poder mostrarla como capa."));
            }
            VarUse::Face => self.face_options(ui, k),
            VarUse::Phase => {
                if let Some((n, total)) = self.model.phase_of(k) {
                    ui.label(trf!("Fase {} de {} (la base es la fase 1; el orden es el de la lista).", n, total));
                }
            }
        }
        ui.separator();

        ui.strong(tr("Paso 3 · Mostrar como capa"));
        let is_group = self.model.get(root).is_some_and(|l| l.is_group);
        let label = if is_group { "Mostrar variación como nuevo grupo" } else { "Mostrar variación como nueva capa" };
        let ready = self.model.variations[k].function != VarUse::None;
        let hint = if ready { "Crea una copia con los cambios aplicados y la deja en la lista de capas" } else { "Primero elige para qué sirve (paso 2)" };
        if ui.add_enabled(ready, egui::Button::new(tr(label))).on_hover_text(tr(hint)).clicked() {
            match self.model.variation_as_layers(k) {
                Some(new) => {
                    // La capa original vuelve a verse como base.
                    self.select_variation(root, None);
                    self.selection = vec![new];
                    let name = self.model.get(new).map(|l| l.name.clone()).unwrap_or_default();
                    self.status = trf!("«{}» añadida a la lista de capas.", name);
                }
                None => self.status = "No se pudo crear la copia de la variación.".into(),
            }
        }
    }

    /// Capas del elemento con su ojo: oculta las que no sirven en esta variación.
    fn variation_layers(&mut self, ui: &mut egui::Ui, root: u32, editing: Option<usize>) {
        ui.strong(tr("Capas incluidas"));
        let rows: Vec<(u32, usize)> = self.model.tree().into_iter().filter(|&(id, _)| self.model.depends_on(id, root)).collect();
        let base = rows.iter().find(|r| r.0 == root).map_or(0, |r| r.1);
        egui::ScrollArea::vertical().id_salt("var_capas").max_height(170.0).show(ui, |ui| {
            for (id, depth) in rows {
                let Some(l) = self.model.get(id) else { continue };
                let (name, own, is_group) = (l.name.clone(), l.visible, l.is_group);
                let seen = self.model.visible_in(id, &self.blend);
                ui.horizontal(|ui| {
                    ui.add_space(depth.saturating_sub(base) as f32 * 14.0);
                    let eye = if seen { "👁" } else { "—" };
                    if ui.small_button(eye).on_hover_text(tr("Mostrar u ocultar en esta variación")).clicked() {
                        match editing {
                            Some(k) => {
                                let pose = self.target_pose_mut(VAR0 + k, id);
                                pose.visible = Some(!pose.visible.unwrap_or(own));
                            }
                            None => {
                                if let Some(l) = self.model.get_mut(id) {
                                    l.visible = !l.visible;
                                }
                            }
                        }
                    }
                    if is_group {
                        crate::app::folder_icon(ui);
                    }
                    if ui.selectable_label(self.selection == vec![id], name).clicked() {
                        self.selection = vec![id];
                    }
                });
            }
        });
    }

    /// Valores de la capa elegida, como una versión corta de Propiedades.
    fn variation_quick_props(&mut self, ui: &mut egui::Ui, k: usize) {
        ui.strong(tr("Propiedades rápidas"));
        let Some(id) = self.selected().filter(|&id| self.model.depends_on(id, self.model.variations[k].root)) else {
            ui.label(tr("Elige una capa de la lista para ajustarla aquí."));
            return;
        };
        let pose = self.target_pose_mut(VAR0 + k, id);
        egui::Grid::new("var_props").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label(tr("Mover"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut pose.pos.x).speed(0.5).prefix("x "));
                ui.add(egui::DragValue::new(&mut pose.pos.y).speed(0.5).prefix("y "));
            });
            ui.end_row();
            ui.label(tr("Girar (°)"));
            let mut degrees = pose.rot.to_degrees();
            if ui.add(egui::DragValue::new(&mut degrees).speed(0.5)).changed() {
                pose.rot = degrees.to_radians();
            }
            ui.end_row();
            ui.label(tr("Escala"));
            ui.add(egui::DragValue::new(&mut pose.scale).speed(0.01).range(0.05..=10.0));
            ui.end_row();
            ui.label(tr("Estirar"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut pose.stretch.x).speed(0.01).range(0.05..=10.0).prefix("↔ "));
                ui.add(egui::DragValue::new(&mut pose.stretch.y).speed(0.01).range(0.05..=10.0).prefix("↕ "));
            });
            ui.end_row();
        });
        if ui.button(crate::dec::dec("Quitar los cambios de esta capa")).clicked() {
            self.model.variations[k].expr.poses.retain(|p| p.0 != id);
        }
        ui.separator();
        if let Some(l) = self.model.get(id) {
            let current = (l.role, l.side);
            ui.label(tr("Parte del cuerpo:"));
            if let Some((role, side)) = crate::app::parts_picker(ui, current) {
                self.set_roles(role, side);
            }
        }
    }

    /// En una expresión: qué variación usa cada elemento preparado.
    pub(crate) fn expression_variants(&mut self, ui: &mut egui::Ui, index: usize) {
        let prepared: Vec<u32> = self.model.prepared.iter().copied().filter(|&r| self.model.get(r).is_some()).collect();
        if prepared.is_empty() {
            return;
        }
        ui.separator();
        ui.strong(tr("Variaciones que usa"));
        egui::Grid::new("expr_variaciones").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            for root in prepared {
                let name = self.model.get(root).map(|l| l.name.clone()).unwrap_or_default();
                let list = self.model.variations_of(root);
                let current = self.model.expressions[index].variants.iter().find(|v| v.0 == root).map(|v| v.1);
                let text = match current.and_then(|k| self.model.variations.get(k)) {
                    Some(v) => v.expr.name.clone(),
                    None => "La que esté activa".to_string(),
                };
                ui.label(name);
                let mut pick: Option<Option<usize>> = None;
                egui::ComboBox::from_id_salt(("expr_var", root)).selected_text(text).width(160.0).show_ui(ui, |ui| {
                    if ui.selectable_label(current.is_none(), "La que esté activa").clicked() {
                        pick = Some(None);
                    }
                    for k in list {
                        if ui.selectable_label(current == Some(k), self.model.variations[k].expr.name.as_str()).clicked() {
                            pick = Some(Some(k));
                        }
                    }
                });
                if let Some(p) = pick {
                    let variants = &mut self.model.expressions[index].variants;
                    variants.retain(|v| v.0 != root);
                    if let Some(k) = p {
                        variants.push((root, k));
                    }
                }
                ui.end_row();
            }
        });
    }
}

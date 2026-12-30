//! Pestaña de huesos: los controles que moverá el rastreo facial.
use livevt2d::trf;
use livevt2d::i18n::tr;
use crate::app::{App, Drag};
use eframe::egui::{self, Color32, Pos2, Stroke};
use livevt2d::math::{v2, V2};
use livevt2d::model::{Role, Side, Tuning};
use livevt2d::rig::{Bone, BoneKind, BONE_COLORS, CONTOUR_ZONES, TRACK_CHANNELS};
use livevt2d::tracking;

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
        for (n, weight) in self.model.bone_stack(id) {
            let (Some(bone), Some(&value)) = (self.model.bones.get(n), self.bone_values.get(n)) else { continue };
            if bone.kind == BoneKind::Contour {
                if let Some(deltas) = self.contour_live.get(n).filter(|d| !d.is_empty()) {
                    for v in verts.iter_mut() {
                        *v = *v + bone.contour_shift(*v, deltas) * weight;
                    }
                }
                continue;
            }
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

    /// Franja (en la mesa) entre el párpado de arriba y el de abajo, ya movidos por los
    /// huesos: es lo único que se ve de la pupila. `None` si esa pupila no usa párpados.
    pub(crate) fn lid_band(&self, pupil: u32) -> Option<Vec<V2>> {
        let &(_, up, low) = self.model.lids.iter().find(|l| l.0 == pupil)?;
        if up.is_none() && low.is_none() {
            return None;
        }
        // Borde de un párpado ya movido: (izquierda, derecha).
        let edge = |id: u32, bottom: bool| -> Option<[V2; 2]> {
            self.model.get(id)?;
            let (min, size) = self.content_rect(id).or_else(|| self.base_rect(id))?;
            let y = if bottom { min.y + size.y } else { min.y };
            let world = self.model.world(id);
            let mut pts = [world.apply(v2(min.x, y)), world.apply(v2(min.x + size.x, y))];
            self.apply_bones(id, &mut pts);
            Some(pts)
        };
        let upper = up.and_then(|id| edge(id, true));
        let lower = low.and_then(|id| edge(id, false));
        const FAR: f32 = 4000.0;
        let (mut u, mut l) = match (upper, lower) {
            (Some(u), Some(l)) => (u, l),
            (Some(u), None) => (u, [u[0] + v2(0.0, FAR), u[1] + v2(0.0, FAR)]),
            (None, Some(l)) => ([l[0] - v2(0.0, FAR), l[1] - v2(0.0, FAR)], l),
            (None, None) => return None,
        };
        // Ojo cerrado: el párpado de arriba pasa al de abajo y no queda nada que ver.
        if (u[0].y + u[1].y) > (l[0].y + l[1].y) {
            let mid = [(u[0] + l[0]) * 0.5, (u[1] + l[1]) * 0.5];
            (u, l) = (mid, mid);
        }
        let widen = |e: [V2; 2]| [e[0] - (e[1] - e[0]) * 0.5, e[1] + (e[1] - e[0]) * 0.5];
        let (u, l) = (widen(u), widen(l));
        Some(vec![u[0], u[1], l[1], l[0]])
    }

    /// Pestaña «Rastreo»: ajustes que antes estaban fijos en el programa.
    pub(crate) fn tracking_tab(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.label(tr("Ajustes finos de cómo el modelo sigue a la cara. Se guardan con el modelo."));
        ui.add_space(6.0);
        ui.separator();
        ui.heading(tr("Cabeza"));
        match self.head_bone() {
            Some(h) => {
                let bone = &mut self.model.bones[h];
                let mut degrees = bone.limit().to_degrees();
                ui.label(tr("Ángulo máximo de la cabeza"));
                if ui.add(egui::Slider::new(&mut degrees, 5.0..=90.0).suffix("°")).changed() {
                    bone.reach = degrees.to_radians();
                }
                ui.weak(tr("Hasta dónde inclina la cara cuando tú inclinas la cabeza al máximo (por defecto 15°)."));
            }
            None => {
                ui.weak(tr("Crea los huesos (pestaña Huesos) para ajustar el ángulo de la cabeza."));
            }
        }
        ui.add_space(6.0);
        ui.heading(tr("Cuello y torso"));
        let t = &mut self.model.tune;
        ui.label(tr("Cuánto sigue el cuello a la cabeza"));
        ui.add(egui::Slider::new(&mut t.neck, 0.0..=1.0));
        ui.label(tr("Cuánto siguen el torso y el pecho"));
        ui.add(egui::Slider::new(&mut t.torso, 0.0..=1.0));
        ui.add_space(6.0);
        ui.heading(tr("Cabeceo"));
        ui.label(tr("Fuerza del cabeceo"));
        ui.add(egui::Slider::new(&mut t.nod, 0.0..=1.5));
        ui.weak(tr("Cuánto suben o bajan las partes de la cara al asentir."));
        ui.add_space(6.0);
        egui::CollapsingHeader::new(tr("Avanzado")).id_salt("rastreo_avanzado").show(ui, |ui| {
            ui.label(tr("Cuánto siguen a la cabeza los accesorios del cuello"));
            ui.add(egui::Slider::new(&mut t.acc_neck, 0.0..=1.0));
            ui.label(tr("Cuánto siguen a la cabeza los accesorios del cuerpo"));
            ui.add(egui::Slider::new(&mut t.acc_body, 0.0..=1.0));
        });
        ui.add_space(6.0);
        if ui.button(crate::dec::dec("Restablecer")).clicked() {
            let (neck, torso, nod) = (Tuning::default().neck, Tuning::default().torso, Tuning::default().nod);
            let t = &mut self.model.tune;
            (t.neck, t.torso, t.nod, t.acc_neck, t.acc_body) = (neck, torso, nod, Tuning::default().acc_neck, Tuning::default().acc_body);
            if let Some(h) = self.head_bone() {
                self.model.bones[h].reach = 0.0;
            }
        }
    }

    /// Pestaña «Paralaje»: cuánto se deslizan las partes de la cara al girar y cabecear.
    pub(crate) fn parallax_tab(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.label(tr("Al girar o cabecear, ojos, cejas, nariz y boca se deslizan sobre la cara para dar sensación de volumen. Aquí decides cuánto."));
        ui.add_space(6.0);
        ui.separator();
        ui.heading(tr("Profundidad de las partes"));
        let mut depth = 1.0 - self.model.flat;
        if ui.add(egui::Slider::new(&mut depth, 0.0..=1.0)).changed() {
            self.model.flat = 1.0 - depth;
        }
        ui.weak(tr("0 = todo rígido, 1 = deslizamiento completo."));
        ui.add_space(6.0);
        ui.heading(tr("Anclar los costados"));
        ui.add(egui::Slider::new(&mut self.model.anchor, 0.0..=1.0));
        ui.weak(tr("Al cabecear, el centro de cada parte se mueve y sus bordes se quedan en la cara (la comisura del ojo no sube ni baja)."));
        ui.add_space(6.0);
        egui::CollapsingHeader::new(tr("Avanzado")).id_salt("paralaje_avanzado").show(ui, |ui| {
            ui.label(tr("Profundidad de cada parte (1 = la de siempre)"));
            for (i, name) in ["Nariz", "Ojos", "Cejas", "Boca", "Pelo", "Orejas y accesorios"].iter().enumerate() {
                ui.label(tr(name));
                ui.add(egui::Slider::new(&mut self.model.tune.part[i], 0.0..=2.0));
            }
        });
        ui.add_space(6.0);
        ui.separator();
        if ui.button(crate::dec::dec("Restablecer")).clicked() {
            self.model.flat = 0.0;
            self.model.anchor = 0.0;
            self.model.tune.part = [1.0; 6];
        }
        ui.weak(tr("Se prueba con el modo de prueba (F5): asiente y gira con A y D."));
    }

    /// Primer hueso de cabeza: de él cuelgan los huesos nuevos de la cara.
    fn head_bone(&self) -> Option<usize> {
        self.model.bones.iter().position(|b| b.kind == BoneKind::Head)
    }

    /// Centro entre los ojos y distancia entre ellos, en la mesa. Con las dos capas de
    /// ojo se miden; si no, se estiman con la cara.
    fn model_face_frame(&self) -> Option<(V2, f32)> {
        let rects = self.layer_rects();
        let (mut left, mut right) = (None, None);
        let (mut lo, mut hi, mut any) = (v2(f32::MAX, f32::MAX), v2(f32::MIN, f32::MIN), false);
        for &(id, a, b) in &rects {
            let role = self.model.effective(id).0;
            if matches!(role, Role::EyeOpen | Role::EyeClosed | Role::EyeHalf1 | Role::EyeHalf2) {
                let c = (a + b) * 0.5;
                match self.model.screen_side(id, &rects) {
                    Side::Left if left.is_none() => left = Some(c),
                    Side::Right if right.is_none() => right = Some(c),
                    _ => {}
                }
            }
            if role.is_face() {
                any = true;
                lo = v2(lo.x.min(a.x), lo.y.min(a.y));
                hi = v2(hi.x.max(b.x), hi.y.max(b.y));
            }
        }
        if let (Some(l), Some(r)) = (left, right) {
            if (r - l).len() > 10.0 {
                return Some(((l + r) * 0.5, (r - l).len()));
            }
        }
        any.then(|| (v2((lo.x + hi.x) * 0.5, lo.y + (hi.y - lo.y) * 0.38), (hi.x - lo.x) * 0.45))
    }

    /// Crea (o rehace) los puntos de un contorno a partir de la cara que ve la cámara.
    fn contour_points(&self, zone: u8) -> Result<(Vec<V2>, Vec<u16>, f32, Vec<V2>), String> {
        let outline = self.tracker.outline.as_ref().ok_or(tr("Para crear un contorno, inicia el rastreo y mira de frente a la cámara."))?;
        let local = tracking::face_local(&outline.points).ok_or(tr("No se ve bien la cara."))?;
        let (origin, apart) = self.model_face_frame().ok_or(tr("Marca antes las partes del cuerpo (cara, ojos, cejas, boca…)."))?;
        let sx = if self.mirrored { -1.0 } else { 1.0 };
        let marks = livevt2d::rig::zone_marks(zone, self.mirrored);
        let points = marks.iter().map(|&m| origin + v2(local[m as usize].x * sx, local[m as usize].y) * apart).collect();
        Ok((points, marks, apart, local))
    }

    /// Nombre por defecto de un hueso nuevo: el de la capa o grupo elegido (si es una sola).
    fn default_bone_name(&self, layers: &[u32], fallback: String) -> String {
        match layers {
            [id] => self.model.get(*id).map(|l| l.name.clone()).filter(|n| !n.is_empty()).unwrap_or(fallback),
            _ => fallback,
        }
    }

    fn add_contour(&mut self, zone: u8) {
        match self.contour_points(zone) {
            Ok((points, marks, scale, local)) => {
                self.marks_rest = Some(local);
                let layers = self.selection.clone();
                self.model.bones.push(Bone {
                    name: self.default_bone_name(&layers, tr(CONTOUR_ZONES[zone as usize])),
                    kind: BoneKind::Contour,
                    layers,
                    parent: self.head_bone(),
                    color: 5,
                    channel: zone,
                    joint: points[0],
                    tip: points[0],
                    points,
                    marks,
                    scale,
                    ..Bone::default()
                });
                self.selected_bone = Some(self.model.bones.len() - 1);
            }
            Err(e) => self.status = e,
        }
    }

    /// Dónde queda un punto del hueso `n` al moverse él y sus padres.
    fn bone_point(&self, n: usize, p: V2, own: bool) -> V2 {
        let mut p = p;
        let mut cur = Some(n);
        let mut first = true;
        let mut guard = 0;
        while let Some(c) = cur.filter(|&c| c < self.model.bones.len()) {
            if own || !first {
                p = self.model.bones[c].apply(self.bone_values.get(c).copied().unwrap_or(0.0), p);
            }
            first = false;
            cur = self.model.bones[c].parent;
            guard += 1;
            if guard > self.model.bones.len() {
                break;
            }
        }
        p
    }

    pub(crate) fn draw_bones(&self, painter: &egui::Painter, to_screen: &dyn Fn(V2) -> Pos2) {
        for (n, bone) in self.model.bones.iter().enumerate() {
            let chosen = self.selected_bone == Some(n);
            let [r, g, b] = BONE_COLORS[bone.color as usize % BONE_COLORS.len()];
            let color = if chosen { Color32::from_rgb(255, 210, 80) } else { Color32::from_rgb(r, g, b) };
            let (joint, tip) = (to_screen(self.bone_point(n, bone.joint, false)), to_screen(self.bone_point(n, bone.tip, true)));
            if bone.kind == BoneKind::Contour {
                let pts: Vec<Pos2> = bone.points.iter().map(|&p| to_screen(self.bone_point(n, p, false))).collect();
                for pair in pts.windows(2) {
                    painter.line_segment([pair[0], pair[1]], Stroke::new(1.5, color));
                }
                for p in &pts {
                    painter.circle(*p, if chosen { 5.0 } else { 3.5 }, color, Stroke::new(1.0, Color32::BLACK));
                }
                continue;
            }
            if chosen && bone.kind == BoneKind::Track && bone.reach > 0.0 {
                // Alcance: hasta aquí se mueve la imagen (se desvanece hacia el borde).
                let radius = (to_screen(bone.joint + v2(bone.reach, 0.0)) - to_screen(bone.joint)).length();
                painter.circle(joint, radius, Color32::TRANSPARENT, Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 210, 80, 150)));
            }
            painter.line_segment([joint, tip], Stroke::new(if chosen { 4.0 } else { 2.0 }, color));
            painter.circle(joint, 6.0, color, Stroke::new(1.0, Color32::BLACK));
            painter.circle(tip, 4.0, Color32::BLACK, Stroke::new(2.0, color));
        }
    }

    /// Arrastre de los extremos de un hueso. Devuelve `true` si el ratón es suyo.
    pub(crate) fn press_bone(&mut self, screen: Pos2, to_screen: &dyn Fn(V2) -> Pos2) -> bool {
        let near = |p: V2| to_screen(p).distance(screen) < 9.0;
        let point_hit = self.model.bones.iter().enumerate().find_map(|(n, b)| {
            (b.kind == BoneKind::Contour).then(|| b.points.iter().position(|&p| near(p)).map(|i| (n, i))).flatten()
        });
        if let Some((n, i)) = point_hit {
            self.selected_bone = Some(n);
            self.drag = Drag::BonePoint(n, i);
            return true;
        }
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
                    name: self.default_bone_name(&layers, trf!("Hueso {}", self.model.bones.len() + 1)),
                    kind: BoneKind::Free,
                    joint: center,
                    tip: center - v2(0.0, 100.0),
                    layers,
                    parent: None,
                    color: 4,
                    channel: 0,
                    reach: 0.0,
                    ..Bone::default()
                });
                self.selected_bone = Some(self.model.bones.len() - 1);
            }
            if ui.button(crate::dec::dec("+ Hueso de rastreo")).on_hover_text(tr("Para labios y comisuras: se deforma con la boca o la sonrisa de la cámara.")).clicked() {
                let layers: Vec<u32> = self.selection.clone();
                let center = self
                    .layer_rects()
                    .iter()
                    .find(|r| layers.contains(&r.0))
                    .map_or(v2(0.0, 0.0), |r| (r.1 + r.2) * 0.5);
                self.model.bones.push(Bone {
                    name: self.default_bone_name(&layers, trf!("Rastreo {}", self.model.bones.len() + 1)),
                    kind: BoneKind::Track,
                    joint: center,
                    tip: center + v2(0.0, 30.0),
                    layers,
                    parent: self.head_bone(),
                    color: 2,
                    ..Bone::default()
                });
                self.selected_bone = Some(self.model.bones.len() - 1);
            }
            ui.menu_button(crate::dec::dec("+ Contorno de rastreo"), |ui| {
                ui.label(tr("Puntos que siguen los de la cara (labios, ojos, cejas). Pon la cara en reposo frente a la cámara."));
                for (zone, name) in CONTOUR_ZONES.iter().enumerate() {
                    if ui.button(tr(name)).clicked() {
                        self.add_contour(zone as u8);
                        ui.close_menu();
                    }
                }
            });
            if ui.button(crate::dec::dec("Ordenar por color")).on_hover_text(tr("Agrupa los huesos del mismo color, conservando el orden dentro de cada uno.")).clicked() {
                let mut order: Vec<usize> = (0..self.model.bones.len()).collect();
                order.sort_by_key(|&i| self.model.bones[i].color);
                let chosen = self.selected_bone.and_then(|s| order.iter().position(|&o| o == s));
                self.model.reorder_bones(&order);
                self.bone_values.clear();
                self.selected_bone = chosen;
            }
            if ui.button(crate::dec::dec("Restablecer")).clicked() {
                self.bone_values.clear();
            }
        });
        self.bone_values.resize(self.model.bones.len(), 0.0);
        ui.separator();
        let count = self.model.bones.len();
        let mut swap = None;
        for n in 0..count {
            let depth = self.model.bone_depth(n);
            ui.horizontal(|ui| {
                ui.add_space(depth as f32 * 14.0);
                let [r, g, b] = BONE_COLORS[self.model.bones[n].color as usize % BONE_COLORS.len()];
                let chip = egui::RichText::new("■").color(Color32::from_rgb(r, g, b));
                ui.menu_button(chip, |ui| {
                    ui.label(tr("Color del hueso"));
                    ui.horizontal(|ui| {
                        for (i, [r, g, b]) in BONE_COLORS.iter().enumerate() {
                            let swatch = egui::RichText::new("■").size(20.0).color(Color32::from_rgb(*r, *g, *b));
                            if ui.add(egui::Button::new(swatch).frame(false)).clicked() {
                                self.model.bones[n].color = i as u8;
                                ui.close_menu();
                            }
                        }
                    });
                });
                let name = egui::RichText::new(tr(&self.model.bones[n].name)).color(Color32::from_rgb(r, g, b));
                if ui.selectable_label(self.selected_bone == Some(n), name).clicked() {
                    self.selected_bone = Some(n);
                }
                let bone = &self.model.bones[n];
                if bone.kind == BoneKind::Contour {
                    ui.weak(tr("sigue a la cara"));
                } else {
                    let low = if bone.kind == BoneKind::Jaw || (bone.kind == BoneKind::Track && matches!(bone.channel, 0 | 2 | 3)) { 0.0 } else { -1.0 };
                    ui.add(egui::Slider::new(&mut self.bone_values[n], low..=1.0));
                }
                if n > 0 && ui.small_button("^").on_hover_text(tr("Subir en la lista")).clicked() {
                    swap = Some((n, n - 1));
                }
                if n + 1 < count && ui.small_button("v").on_hover_text(tr("Bajar en la lista")).clicked() {
                    swap = Some((n, n + 1));
                }
            });
        }
        if let Some((i, j)) = swap {
            self.model.swap_bones(i, j);
            self.bone_values.swap(i, j);
            if self.selected_bone == Some(i) {
                self.selected_bone = Some(j);
            } else if self.selected_bone == Some(j) {
                self.selected_bone = Some(i);
            }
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
        // Deslizador de prueba: mueve el hueso para ver en vivo qué cambia cada ajuste.
        if self.model.bones[n].kind != BoneKind::Contour {
            let b = &self.model.bones[n];
            let low = if b.kind == BoneKind::Jaw || (b.kind == BoneKind::Track && matches!(b.channel, 0 | 2 | 3)) { 0.0 } else { -1.0 };
            ui.horizontal(|ui| {
                ui.label(crate::dec::dec("Probar"));
                ui.add(egui::Slider::new(&mut self.bone_values[n], low..=1.0))
                    .on_hover_text(tr("Mueve el hueso como lo haría el rastreo, para ver el efecto de los ajustes mientras los cambias."));
            });
        }
        if self.model.bones[n].kind == BoneKind::Track {
            let bone = &mut self.model.bones[n];
            ui.horizontal(|ui| {
                ui.label(tr("Se activa cuando"));
                egui::ComboBox::from_id_salt("canal_de_hueso")
                    .selected_text(tr(channel_label(bone.channel)))
                    .show_ui(ui, |ui| {
                        for (i, _) in TRACK_CHANNELS.iter().enumerate() {
                            ui.selectable_value(&mut bone.channel, i as u8, tr(channel_label(i as u8)));
                        }
                    });
            });
            let mut soft = bone.reach > 0.0;
            if ui
                .checkbox(&mut soft, tr("Mover solo la zona cercana"))
                .on_hover_text(tr("Apagado: se mueve la capa entera. Encendido: solo se mueve lo que está cerca de la articulación y el efecto se desvanece hacia fuera."))
                .changed()
            {
                bone.reach = if soft { (bone.tip - bone.joint).len() * 2.0 + 20.0 } else { 0.0 };
            }
            if soft {
                ui.add(egui::Slider::new(&mut bone.reach, 10.0..=600.0).text(tr("Alcance")))
                    .on_hover_text(tr("Hasta qué distancia de la articulación se mueve la imagen. Prueba con el deslizador de arriba."));
                ui.weak(tr("El círculo del lienzo muestra el alcance."));
            }
            ui.label(tr("Arrastra la punta a donde debe llegar la parte con el valor máximo."));
        }
        if self.model.bones[n].kind == BoneKind::Contour {
            let zone = self.model.bones[n].channel;
            ui.label(format!("{}: {} {}", tr(CONTOUR_ZONES[zone as usize % 6]), self.model.bones[n].points.len(), tr("puntos")));
            ui.label(tr("Arrastra los puntos en el lienzo a su sitio sobre la capa. Cada uno sigue un punto de la cara."));
            ui.horizontal_wrapped(|ui| {
                if ui.button(crate::dec::dec("Fijar reposo ahora")).on_hover_text(tr("Toma la cara actual como la cara en reposo.")).clicked() {
                    self.marks_rest = self.tracker.outline.as_ref().and_then(|o| tracking::face_local(&o.points));
                }
                if ui.button(crate::dec::dec("Rehacer los puntos")).on_hover_text(tr("Vuelve a colocarlos según la cara de la cámara.")).clicked() {
                    match self.contour_points(zone) {
                        Ok((points, marks, scale, local)) => {
                            let bone = &mut self.model.bones[n];
                            (bone.points, bone.marks, bone.scale) = (points, marks, scale);
                            self.marks_rest = Some(local);
                        }
                        Err(e) => self.status = e,
                    }
                }
            });
            let bone = &mut self.model.bones[n];
            let mut soft = bone.reach > 0.0;
            if ui
                .checkbox(&mut soft, tr("Mover solo la zona cercana"))
                .on_hover_text(tr("Apagado: se mueve la capa entera. Encendido: solo se mueve lo que está cerca de los puntos y el efecto se desvanece hacia fuera."))
                .changed()
            {
                bone.reach = if soft { bone.scale * 0.6 } else { 0.0 };
            }
            if soft {
                ui.add(egui::Slider::new(&mut bone.reach, 5.0..=600.0).text(tr("Alcance")));
            }
        }
        {
            let bone = &mut self.model.bones[n];
            if matches!(bone.kind, BoneKind::Head | BoneKind::Free | BoneKind::Brow) {
                egui::CollapsingHeader::new(tr("Avanzado")).id_salt("hueso_avanzado").show(ui, |ui| {
                    if bone.kind == BoneKind::Brow {
                        let mut amount = bone.limit();
                        ui.label(tr("Recorrido de la ceja (fracción del camino a la punta)"));
                        if ui.add(egui::Slider::new(&mut amount, 0.1..=1.0)).changed() {
                            bone.reach = amount;
                        }
                    } else {
                        let mut degrees = bone.limit().to_degrees();
                        ui.label(tr("Ángulo máximo"));
                        if ui.add(egui::Slider::new(&mut degrees, 5.0..=180.0).suffix("°")).changed() {
                            bone.reach = degrees.to_radians();
                        }
                    }
                    if ui.button(crate::dec::dec("Valor original")).clicked() {
                        bone.reach = 0.0;
                    }
                });
            }
        }
        let parent_name = match self.model.bones[n].parent.and_then(|p| self.model.bones.get(p)) {
            Some(p) => tr(&p.name),
            None => tr("Ninguno"),
        };
        ui.horizontal(|ui| {
            ui.label(tr("Hueso padre"));
            let mut parent = self.model.bones[n].parent;
            egui::ComboBox::from_id_salt("padre_de_hueso").selected_text(parent_name).show_ui(ui, |ui| {
                ui.selectable_value(&mut parent, None, tr("Ninguno"));
                for p in 0..self.model.bones.len() {
                    // Un hueso no puede colgar de sí mismo ni de uno de sus hijos.
                    if !self.model.bone_under(p, n) {
                        ui.selectable_value(&mut parent, Some(p), tr(&self.model.bones[p].name));
                    }
                }
            });
            self.model.bones[n].parent = parent;
        });
        if self.model.bones[n].kind == BoneKind::Contour {
        } else if self.model.bones[n].kind == BoneKind::Jaw {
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
            self.model.remove_bone(n);
            self.bone_values.clear();
            self.selected_bone = None;
        }
    }
}

/// Frase que explica qué mide cada canal del rastreo.
fn channel_label(channel: u8) -> &'static str {
    ["Cuando abres la boca", "Cuando sonríes", "Cuando cierras el ojo izquierdo", "Cuando cierras el ojo derecho"][channel as usize % 4]
}

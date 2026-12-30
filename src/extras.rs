//! Zona de la pupila, mandíbula, formas de boca y máscaras.
use livevt2d::trf;
use livevt2d::i18n::tr;
use crate::app::{App, Drag, Tool};
use eframe::egui::{self, Color32, Pos2, Stroke, Vec2};
use livevt2d::math::{v2, V2};
use livevt2d::rig::Preset;
use livevt2d::model::{Layer, Mask, Role, Side, SHAPES};
use livevt2d::zone;

/// La mandíbula en este instante.
#[derive(Clone)]
pub(crate) struct Jaw {
    face: u32,
    faces: Vec<u32>,
    /// Desplazamiento de la barbilla en la mesa.
    drop: V2,
    /// Altura de la boca en la imagen de la cara, medida desde arriba del dibujo.
    line: f32,
    height: f32,
    top: f32,
}

impl App {
    /// Capa que se está editando como forma de boca, si sigue elegida.
    pub(crate) fn shape_edit(&self) -> Option<(u32, u8)> {
        self.editing_shape.filter(|e| !self.testing && self.selected() == Some(e.0) && self.editing_expression().is_none())
    }

    /// Calcula cuánto baja la mandíbula según la forma de la boca.
    pub(crate) fn update_jaw(&mut self, dt: f32) {
        // Con rastreo la mandíbula sigue la apertura real, no solo la vocal.
        let target = match self.live_face {
            Some(c) if self.forced_shape.is_none() => c.mouth,
            _ => self.face.openness(),
        }
        .max(self.jaw_bone());
        let step = if self.testing { dt / 0.08 } else { 1.0 };
        self.jaw_open += (target - self.jaw_open).clamp(-step, step);
        self.jaw = None;
        let layers = &self.model.layers;
        let visible = |l: &&Layer| !l.is_group && self.model.is_visible(l.id);
        let faces: Vec<u32> = layers.iter().filter(visible).filter(|l| self.model.effective(l.id).0 == Role::Face).map(|l| l.id).collect();
        // La que tiene la mandíbula marcada manda; las demás se miden respecto de ella.
        let marked = |id: &u32| self.model.get(*id).is_some_and(|l| l.jaw_area.len() > 2);
        let Some(face) = faces.iter().copied().find(marked).or(faces.first().copied()) else { return };
        let world = self.world(face);
        let (mut top, mut bottom) = (f32::MAX, f32::MIN);
        for &f in &faces {
            let Some((min, size)) = self.image_rect(f) else { continue };
            let other = self.world(f);
            for corner in [min, min + v2(size.x, 0.0), min + size, min + v2(0.0, size.y)] {
                let y = world.inverse(other.apply(corner)).y;
                (top, bottom) = (top.min(y), bottom.max(y));
            }
        }
        if bottom <= top {
            return;
        }
        let height = bottom - top;
        let mouth = layers
            .iter()
            .filter(visible)
            .find(|l| matches!(self.model.effective(l.id).0, Role::MouthClosed | Role::MouthOpen))
            .and_then(|l| {
                let (m, s) = self.base_rect(l.id)?;
                Some(world.inverse(self.world(l.id).apply(m + s * 0.5)).y - top)
            });
        let amount = self.model.get(self.model.unit(face)).map_or(0.0, |l| l.range);
        let amount = if amount > 0.0 { amount } else { 1.0 };
        let length = self.jaw_open * 0.035 * amount * height * world.scale;
        self.jaw = Some(Jaw {
            face,
            faces,
            drop: v2(0.0, length).rot(world.rot),
            line: mouth.unwrap_or(height * 0.6),
            height,
            top,
        });
    }

    /// Mueve los vértices de la cara y de lo que sigue a la mandíbula.
    /// `local` son los vértices en la imagen; `verts`, los mismos en la mesa.
    pub(crate) fn apply_jaw(&self, id: u32, local: &[V2], verts: &mut [V2]) {
        let Some(jaw) = &self.jaw else { return };
        if jaw.faces.contains(&id) {
            let area = self.model.get(jaw.face).map_or(&[][..], |l| l.jaw_area.as_slice());
            let (main, own) = (self.world(jaw.face), self.world(id));
            for (v, p) in verts.iter_mut().zip(local) {
                let p = if id == jaw.face { *p } else { main.inverse(own.apply(*p)) };
                let weight = if area.len() > 2 {
                    zone::jaw_area_weight(area, p, jaw.height * 0.05)
                } else {
                    zone::jaw_weight(p.y - jaw.top, jaw.line, jaw.height)
                };
                *v = *v + jaw.drop * weight;
            }
        } else if self.model.follows_jaw(id) {
            for v in verts {
                *v = *v + jaw.drop;
            }
        }
    }

    /// Zona segura de una pupila, propia o calculada con su ojo abierto.
    pub(crate) fn pupil_safe(&self, id: u32) -> Option<(V2, V2, f32)> {
        if let Some(safe) = self.model.get(id)?.safe {
            return Some(safe);
        }
        let (min, size) = self.image_rect(id)?;
        let eye = self.model.mask_of(id).first().copied();
        Some(match eye.and_then(|e| Some((e, self.image_rect(e)?))) {
            Some((e, (emin, esize))) => {
                let (world, eye_world) = (self.world(id), self.world(e));
                let center = world.inverse(eye_world.apply(emin + esize * 0.5)) - (min + size * 0.5);
                zone::default_safe(center, esize * (eye_world.scale / world.scale), size)
            }
            None => (v2(0.0, 0.0), size * 0.35, 0.0),
        })
    }

    /// Tiradores de la zona en la imagen de la pupila: arriba (mueve), derecha
    /// (ancho), abajo (alto) e izquierda (gira).
    pub(crate) fn safe_handles(&self, id: u32) -> Option<[V2; 4]> {
        if self.model.effective(id).0 != Role::Pupil {
            return None;
        }
        let (min, size) = self.image_rect(id)?;
        let (center, radius, angle) = self.pupil_safe(id)?;
        let c = min + size * 0.5 + center;
        Some([v2(0.0, -radius.y), v2(radius.x, 0.0), v2(0.0, radius.y), v2(-radius.x, 0.0)].map(|h| c + h.rot(angle)))
    }

    pub(crate) fn drag_safe(&mut self, id: u32, n: usize, p: V2) {
        let (Some((min, size)), Some((mut center, mut radius, mut angle))) = (self.image_rect(id), self.pupil_safe(id))
        else {
            return;
        };
        let q = self.world(id).inverse(p) - (min + size * 0.5);
        let local = (q - center).rot(-angle);
        match n {
            0 => center = q + v2(0.0, radius.y).rot(angle),
            1 => radius.x = local.x.abs(),
            2 => radius.y = local.y.abs(),
            _ => angle = (q - center).angle() - std::f32::consts::PI,
        }
        if let Some(l) = self.model.get_mut(id) {
            l.safe = Some((center, radius, angle));
        }
    }

    pub(crate) fn draw_safe_zone(&self, painter: &egui::Painter, id: u32, at: &dyn Fn(V2) -> Pos2) {
        let (Some(handles), Some((_, size))) = (self.safe_handles(id), self.image_rect(id)) else { return };
        let color = Color32::from_rgb(60, 210, 220);
        let c = (handles[0] + handles[2]) * 0.5;
        let (u, v) = (handles[1] - c, handles[2] - c);
        let ring = |grow_u: f32, grow_v: f32| -> Vec<Pos2> {
            (0..=48)
                .map(|k| {
                    let a = k as f32 / 48.0 * std::f32::consts::TAU;
                    at(c + u * (grow_u * a.cos()) + v * (grow_v * a.sin()))
                })
                .collect()
        };
        for pair in ring(1.0, 1.0).windows(2) {
            painter.line_segment([pair[0], pair[1]], Stroke::new(4.0, Color32::BLACK));
            painter.line_segment([pair[0], pair[1]], Stroke::new(2.0, color));
        }
        // Hasta donde llegará el borde de la pupila (lo que sobre lo recorta el ojo).
        let grow = |r: V2, half: f32| 1.0 + half / r.len().max(1.0);
        for pair in ring(grow(u, size.x * 0.5), grow(v, size.y * 0.5)).chunks(2) {
            if let [a, b] = pair {
                painter.line_segment([*a, *b], Stroke::new(3.0, Color32::BLACK));
                painter.line_segment([*a, *b], Stroke::new(1.0, color));
            }
        }
        let edge = Stroke::new(1.0, Color32::BLACK);
        painter.rect_filled(egui::Rect::from_center_size(at(handles[0]), egui::Vec2::splat(9.0)), 1.0, color);
        painter.circle(at(handles[1]), 4.5, color, edge);
        painter.circle(at(handles[2]), 4.5, color, edge);
        painter.circle(at(handles[3]), 5.5, Color32::WHITE, Stroke::new(2.0, color));
    }

    /// Trazo a mano alzada de la máscara. Devuelve `true` si el ratón es suyo.
    pub(crate) fn draw_mask_stroke(&mut self, pressed: bool, down: bool, pointer: Option<V2>, spacing: f32) -> bool {
        let Some(id) = self.drawing_mask else { return false };
        if self.selected() != Some(id) || self.model.get(id).is_none() {
            self.drawing_mask = None;
            self.stroke.clear();
            return false;
        }
        let world = self.world(id);
        if let Some(p) = pointer.map(|p| world.inverse(p)) {
            if pressed {
                self.stroke = vec![p];
                self.drag = Drag::Stroke;
            } else if down && matches!(self.drag, Drag::Stroke) {
                if self.stroke.last().is_some_and(|&q| (p - q).len() > spacing / world.scale) {
                    self.stroke.push(p);
                }
            }
        }
        if !down && matches!(self.drag, Drag::Stroke) {
            self.drag = Drag::None;
            let stroke = std::mem::take(&mut self.stroke);
            if stroke.len() > 2 {
                if let Some(Mask::Draw(polys)) = self.model.get_mut(id).and_then(|l| l.mask.as_mut()) {
                    polys.push(stroke);
                }
            }
        }
        true
    }

    pub(crate) fn draw_mask_guides(&self, painter: &egui::Painter, id: u32, at: &dyn Fn(V2) -> Pos2) {
        if self.drawing_mask != Some(id) {
            return;
        }
        let line = Stroke::new(2.0, Color32::from_rgb(255, 90, 200));
        let done = match self.model.get(id).and_then(|l| l.mask.as_ref()) {
            Some(Mask::Draw(polys)) => polys.as_slice(),
            _ => &[],
        };
        for poly in done {
            for n in 0..poly.len() {
                painter.line_segment([at(poly[n]), at(poly[(n + 1) % poly.len()])], line);
            }
        }
        for pair in self.stroke.windows(2) {
            painter.line_segment([at(pair[0]), at(pair[1])], line);
        }
    }

    /// Contorno de la máscara que tiene la capa elegida, con una línea intermitente
    /// verde lima (ningún otro trazo usa ese color).
    pub(crate) fn draw_mask_outline(&self, painter: &egui::Painter, id: u32, to_screen: &dyn Fn(V2) -> Pos2) {
        if self.drawing_mask == Some(id) {
            return;
        }
        let Some(mask) = self.model.get(id).and_then(|l| l.mask.clone()) else { return };
        let stroke = Stroke::new(2.0, MASK_OUTLINE);
        match mask {
            Mask::Layer(target) => {
                for m in self.model.mask_layers(target) {
                    let Some(v) = self.vertices(m) else { continue };
                    let (nx, ny) = self.grid_of(m);
                    let w = nx + 1;
                    let mut ring: Vec<Pos2> = Vec::new();
                    ring.extend((0..=nx).map(|i| to_screen(v[i])));
                    ring.extend((1..=ny).map(|j| to_screen(v[j * w + nx])));
                    ring.extend((0..nx).rev().map(|i| to_screen(v[ny * w + i])));
                    ring.extend((1..ny).rev().map(|j| to_screen(v[j * w])));
                    dashed_loop(painter, &ring, stroke);
                }
            }
            Mask::Draw(polys) => {
                let world = self.world(id);
                for poly in polys {
                    let ring: Vec<Pos2> = poly.iter().map(|&p| to_screen(world.apply(p))).collect();
                    dashed_loop(painter, &ring, stroke);
                }
            }
            Mask::File(_) => {}
        }
    }

    /// Controles de la capa elegida; `l` es la copia que se guarda al terminar.
    pub(crate) fn extra_props(&mut self, ui: &mut egui::Ui, id: u32, l: &mut Layer, role: Role) {
        let names: Vec<(usize, String)> = self
            .sources
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.removed)
            .map(|(i, s)| (i, s.name.clone()))
            .collect();

        if role == Role::Pupil {
            ui.separator();
            ui.label(tr("Zona segura (elipse celeste), con Seleccionar: cuadrado = mover, círculos = tamaño, blanco = girar."));
            ui.checkbox(&mut self.preview_look, tr("Previsualizar recorrido"));
            let mut hide = self.model.lids.iter().any(|x| x.0 == id);
            if ui.checkbox(&mut hide, tr("Ocultar bajo los párpados")).on_hover_text(tr("La pupila solo se ve entre el párpado de arriba y el de abajo, siguiendo su movimiento.")).changed() {
                self.model.lids.retain(|x| x.0 != id);
                if hide {
                    self.model.lids.push((id, None, None));
                }
            }
            if let Some(at) = self.model.lids.iter().position(|x| x.0 == id) {
                let options: Vec<(u32, String)> =
                    self.model.layers.iter().filter(|o| !o.is_group && o.id != id).map(|o| (o.id, o.name.clone())).collect();
                for upper in [true, false] {
                    let current = if upper { self.model.lids[at].1 } else { self.model.lids[at].2 };
                    let shown = current.and_then(|c| options.iter().find(|o| o.0 == c)).map_or(tr("Ninguno"), |o| o.1.clone());
                    let mut choice = current;
                    ui.horizontal(|ui| {
                        ui.label(tr(if upper { "Párpado superior" } else { "Párpado inferior" }));
                        egui::ComboBox::from_id_salt(("parpado", upper)).selected_text(shown).show_ui(ui, |ui| {
                            ui.selectable_value(&mut choice, None, tr("Ninguno"));
                            for (oid, name) in &options {
                                ui.selectable_value(&mut choice, Some(*oid), name.as_str());
                            }
                        });
                    });
                    if upper {
                        self.model.lids[at].1 = choice;
                    } else {
                        self.model.lids[at].2 = choice;
                    }
                }
            }
            if l.safe.is_some() && ui.button(crate::dec::dec("Zona automática")).clicked() {
                l.safe = None;
            }
        }
        if role == Role::Face {
            let mut amount = if l.range > 0.0 { l.range } else { 1.0 };
            ui.horizontal(|ui| {
                if ui.add(egui::Slider::new(&mut amount, 0.1..=3.0).text("Apertura")).changed() {
                    l.range = amount;
                }
            });
            ui.horizontal(|ui| {
                if !l.is_group && ui.button(crate::dec::dec("Pluma: marcar mandíbula")).clicked() {
                    self.cancel_pen();
                    self.tool = Tool::Pen;
                    self.jaw_pen = Some(id);
                }
                if !l.jaw_area.is_empty() && ui.button(crate::dec::dec("Volver a automático")).clicked() {
                    l.jaw_area.clear();
                }
            });
        } else if role != Role::FaceStill {
            ui.checkbox(&mut l.jaw_follow, tr("Sigue la mandíbula (dientes, lengua)"));
        }
        if !l.is_group {
            let mut ignore = self.model.no_bones.contains(&id);
            if ui.checkbox(&mut ignore, tr("Ignorar huesos")).on_hover_text(tr("Ningún hueso mueve esta capa.")).changed() {
                self.model.no_bones.retain(|&x| x != id);
                if ignore {
                    self.model.no_bones.push(id);
                }
            }
        }
        if self.view == 1 && self.model.turn.pose(id).is_some() && ui.button(crate::dec::dec("Quitar su ajuste de la vista 3/4")).clicked() {
            self.model.turn.poses.retain(|p| p.0 != id);
        }
        if l.is_group {
            return;
        }
        if matches!(role, Role::Brow | Role::MouthClosed | Role::MouthOpen) {
            self.preset_buttons(ui, id, l, role);
        }

        if matches!(role, Role::MouthClosed | Role::MouthOpen) || !l.shapes.is_empty() {
            ui.separator();
            ui.label(tr("Formas de boca:"));
            let editing = self.shape_edit().map(|e| e.1);
            ui.horizontal_wrapped(|ui| {
                for (kind, (name, _)) in SHAPES.iter().enumerate() {
                    let kind = kind as u8;
                    let mark = if l.shape(kind).is_some() { " •" } else { "" };
                    if ui.selectable_label(editing == Some(kind), format!("{name}{mark}")).clicked() {
                        if editing == Some(kind) {
                            self.editing_shape = None;
                        } else {
                            l.shape_mut(kind);
                            self.editing_shape = Some((id, kind));
                            self.editing = None;
                            self.tool = Tool::Deform;
                        }
                    }
                }
            });
            if ui.button(crate::dec::dec("Generar A, E, I, O, U básicas")).clicked() {
                if let Some((_, size)) = self.base_rect(id) {
                    let basic = [(Preset::Open, 1.0), (Preset::Wide, 0.5), (Preset::Wide, 1.0), (Preset::Round, 1.0), (Preset::Pucker, 1.0)];
                    for (kind, (preset, amount)) in basic.into_iter().enumerate() {
                        // No pisa las que ya se hicieron a mano.
                        if l.shape(kind as u8).is_none() {
                            l.shape_mut(kind as u8).warp = preset.warp(Side::Both, size, amount * self.preset_amount);
                        }
                    }
                }
            }
            if let Some(kind) = editing {
                let name = SHAPES[kind as usize].0;
                ui.label(trf!("Editando «{}»: deforma con la rejilla o elige otro dibujo.", name));
                let shape = l.shape_mut(kind);
                let text = shape
                    .image
                    .and_then(|i| names.iter().find(|n| n.0 == i))
                    .map(|n| n.1.clone())
                    .unwrap_or_else(|| "El de la capa".into());
                ui.horizontal(|ui| {
                    ui.label(tr("Dibujo"));
                    egui::ComboBox::from_id_salt("dibujo_de_forma").selected_text(text).show_ui(ui, |ui| {
                        ui.selectable_value(&mut shape.image, None, tr("El de la capa"));
                        for (i, n) in &names {
                            ui.selectable_value(&mut shape.image, Some(*i), n.as_str());
                        }
                    });
                });
                let mut remove = false;
                ui.horizontal(|ui| {
                    if ui.button(crate::dec::dec("Quitar deformación")).clicked() {
                        shape.warp.clear();
                    }
                    remove = ui.button(crate::dec::dec("Borrar forma")).clicked();
                    if ui.button(crate::dec::dec("Terminar")).clicked() {
                        self.editing_shape = None;
                    }
                });
                if remove {
                    l.shapes.retain(|s| s.kind != kind);
                    self.editing_shape = None;
                }
            }
        }

        ui.separator();
        let nodes: Vec<crate::app::Entry> =
            self.model.layers.iter().filter(|o| o.id != id).map(|o| (o.id, o.name.clone(), o.is_group, o.group)).collect();
        let listed: Vec<(u32, String)> =
            self.model.layers.iter().filter(|o| o.id != id && o.is_mask).map(|o| (o.id, o.name.clone())).collect();
        ui.checkbox(&mut l.is_mask, tr("Usar como máscara (la añade a la lista de máscaras)"));
        let text = match &l.mask {
            None => "Ninguna".into(),
            Some(Mask::Draw(_)) => "Dibujada a mano".into(),
            Some(Mask::Layer(t)) => crate::app::path_label(&nodes, Some(*t)),
            Some(Mask::File(i)) => names.iter().find(|n| n.0 == *i).map(|n| trf!("Archivo: {}", n.1)).unwrap_or_default(),
        };
        let mut choice = l.mask.clone();
        ui.horizontal(|ui| {
            ui.label(tr("Máscara"));
            egui::ComboBox::from_id_salt("mascara_de_la_capa").selected_text(text).width(200.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut choice, None, tr("Ninguna"));
                let drawn = matches!(choice, Some(Mask::Draw(_)));
                if ui.selectable_label(drawn, tr("Dibujar a mano")).clicked() && !drawn {
                    choice = Some(Mask::Draw(Vec::new()));
                }
                ui.separator();
                ui.label(tr("Lista de máscaras:"));
                if listed.is_empty() {
                    ui.weak(tr("(marca una capa con «Usar como máscara»)"));
                }
                for o in &listed {
                    ui.selectable_value(&mut choice, Some(Mask::Layer(o.0)), o.1.as_str());
                }
                ui.separator();
                ui.menu_button(tr("Cualquier otra capa o grupo"), |ui| {
                    let mut other = None;
                    pick_other(ui, &nodes, &mut other);
                    if let Some(t) = other {
                        choice = Some(Mask::Layer(t));
                    }
                });
                if !names.is_empty() {
                    ui.menu_button(tr("Archivo importado"), |ui| {
                        for (i, n) in &names {
                            if ui.selectable_label(choice == Some(Mask::File(*i)), n.as_str()).clicked() {
                                choice = Some(Mask::File(*i));
                                ui.close_menu();
                            }
                        }
                    });
                }
            });
        });
        if choice != l.mask {
            self.drawing_mask = matches!(choice, Some(Mask::Draw(_))).then_some(id);
            self.stroke.clear();
            l.mask = choice;
        }
        if l.mask.is_some() {
            ui.checkbox(&mut l.mask_invert, tr("Invertir (ocultar lo de dentro)"));
        }
        if let Some(Mask::Draw(polys)) = &mut l.mask {
            let drawing = self.drawing_mask == Some(id);
            ui.horizontal(|ui| {
                if ui.button(if drawing { "Terminar dibujo" } else { "Dibujar" }).clicked() {
                    self.drawing_mask = (!drawing).then_some(id);
                }
                if ui.button(crate::dec::dec("Borrar dibujo")).clicked() {
                    polys.clear();
                }
            });
        }
    }

    /// Los tamaños de dibujo, para las deformaciones predefinidas.
    pub(crate) fn drawing_sizes(&self) -> Vec<(u32, V2)> {
        self.model.layers.iter().filter(|l| !l.is_group).filter_map(|l| Some((l.id, self.base_rect(l.id)?.1))).collect()
    }

    fn preset_buttons(&mut self, ui: &mut egui::Ui, id: u32, l: &mut Layer, role: Role) {
        let Some((_, size)) = self.base_rect(id) else { return };
        let list: &[Preset] = if role == Role::Brow { &Preset::BROW } else { &Preset::MOUTH };
        let shape = self.shape_edit().map(|e| e.1);
        let expression = self.editing_expression();
        ui.separator();
        ui.label(match (shape, expression) {
            (Some(k), _) => trf!("Deformación rápida, en la forma «{}»:", SHAPES[k as usize].0),
            (None, Some(e)) => trf!("Deformación rápida, en «{}»:", self.model.expressions[e].name),
            _ => "Deformación rápida, en la capa base:".to_string(),
        });
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            for &preset in list {
                if ui.button(tr(preset.name())).clicked() {
                    chosen = Some(preset);
                }
            }
        });
        ui.add(egui::Slider::new(&mut self.preset_amount, 0.2..=2.0).text("Intensidad"));
        let Some(preset) = chosen else { return };
        // El lado puede venir del grupo o deducirse de la posición.
        let side = if role == Role::Brow { self.model.screen_side(id, &self.layer_rects()) } else { Side::Both };
        let warp = preset.warp(side, size, self.preset_amount);
        match (shape, expression) {
            (Some(k), _) => l.shape_mut(k).warp = warp,
            (None, Some(e)) => self.model.expressions[e].pose_mut(id).warp = warp,
            _ => l.warp = warp,
        }
    }

    /// Botones de la prueba para ver cada forma de boca sin rastreo facial.
    pub(crate) fn shape_buttons(&mut self, ui: &mut egui::Ui) {
        let defined: Vec<u8> =
            (0..SHAPES.len() as u8).filter(|&k| self.model.layers.iter().any(|l| l.shape(k).is_some())).collect();
        if defined.is_empty() {
            return;
        }
        ui.label(tr("Forma:"));
        ui.selectable_value(&mut self.forced_shape, None, tr("Micrófono"));
        for k in defined {
            ui.selectable_value(&mut self.forced_shape, Some(k), SHAPES[k as usize].0);
        }
    }
}

/// Color del contorno de la máscara activa.
pub(crate) const MASK_OUTLINE: Color32 = Color32::from_rgb(200, 255, 70);

/// Trazo intermitente a lo largo de una línea cerrada.
fn dashed_loop(painter: &egui::Painter, ring: &[Pos2], stroke: Stroke) {
    if ring.len() < 2 {
        return;
    }
    const DASH: f32 = 8.0;
    const GAP: f32 = 5.0;
    let mut phase = 0.0_f32;
    for n in 0..ring.len() {
        let (a, b) = (ring[n], ring[(n + 1) % ring.len()]);
        let d = b - a;
        let length = d.x.hypot(d.y);
        if length < 1e-3 {
            continue;
        }
        let dir = Vec2::new(d.x / length, d.y / length);
        let mut at = 0.0_f32;
        while at < length {
            let cycle = phase % (DASH + GAP);
            if cycle < DASH {
                let end = (at + (DASH - cycle)).min(length);
                painter.line_segment([a + dir * at, a + dir * end], stroke);
                phase += end - at;
                at = end;
            } else {
                let skip = (DASH + GAP) - cycle;
                let end = (at + skip).min(length);
                phase += end - at;
                at = end;
            }
        }
    }
}

fn pick_other(ui: &mut egui::Ui, nodes: &[crate::app::Entry], value: &mut Option<u32>) {
    crate::app::pick_node(ui, nodes, None, value, true);
}

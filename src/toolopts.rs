//! Menú de la herramienta elegida y selección de varios puntos al deformar.
use livevt2d::trf;
use livevt2d::i18n::tr;
use crate::app::{App, Drag, Tool};
use eframe::egui::{self, Pos2};
use livevt2d::math::{v2, V2};
use livevt2d::model::{Role, SHAPES};
use livevt2d::math;
use livevt2d::zone;

const COUNT: usize = zone::WARP_COLS * zone::WARP_ROWS;

/// Puntos de la rejilla elegidos en la herramienta Deformar.
#[derive(Default)]
pub(crate) struct Picked {
    layer: Option<u32>,
    points: Vec<usize>,
    /// Los que ya estaban elegidos al empezar un recuadro.
    before: Vec<usize>,
    /// Esquina móvil del recuadro, en la mesa.
    pub(crate) corner: V2,
    /// Del cursor al punto agarrado, en la imagen: así no salta al pulsar.
    pub(crate) grab: V2,
    /// Lo que se hace a un lado se repite en espejo al otro.
    pub(crate) symmetric: bool,
    /// Las zonas cortadas con la pluma no quedan unidas a la original.
    pub(crate) loose: bool,
}

impl Picked {
    pub(crate) fn of(&self, id: u32) -> &[usize] {
        if self.layer == Some(id) { &self.points } else { &[] }
    }

    pub(crate) fn clear(&mut self) {
        self.points.clear();
    }

    fn attach(&mut self, id: u32) {
        if self.layer != Some(id) {
            self.layer = Some(id);
            self.points.clear();
        }
    }
}

impl App {
    /// Casilla y ajustes de la cadena como huesos faciales.
    fn chain_face_menu(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.selected().filter(|&id| self.model.get(id).is_some_and(|l| !l.is_group)) else { return };
        let chosen = self.chain_sel.filter(|&(sid, _)| sid == id).map(|(_, i)| i);
        let mut test = self.chain_test;
        if let Some(l) = self.model.get_mut(id) {
            ui.checkbox(&mut l.chain_face, tr("Usar la cadena como huesos faciales"))
                .on_hover_text(tr("Cada punto de la cadena queda fijo o se mueve con el rastreo facial hacia un destino que tú marcas."));
            if l.chain_face {
                l.chain_drive.resize(l.rest.len(), (0, v2(0.0, 0.0)));
                match chosen.filter(|&i| i < l.rest.len()) {
                    None => {
                        ui.weak(tr("Elige un punto de la cadena en el lienzo."));
                    }
                    Some(i) => {
                        let (mut channel, mut target) = l.chain_drive[i];
                        ui.label(trf!("Punto {}", i + 1));
                        egui::ComboBox::from_id_salt("canal_punto_cadena")
                            .selected_text(if channel == 0 { tr("Fijo (ancla)") } else { tr(livevt2d::rig::TRACK_CHANNELS[(channel as usize - 1) % 4]) })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut channel, 0, tr("Fijo (ancla)"));
                                for (k, name) in livevt2d::rig::TRACK_CHANNELS.iter().enumerate() {
                                    ui.selectable_value(&mut channel, k as u8 + 1, tr(name));
                                }
                            });
                        if channel > 0 && l.chain_drive[i].0 == 0 {
                            // Al hacerlo móvil, el destino empieza un poco más abajo.
                            target = l.pose[i] + v2(0.0, 30.0);
                        }
                        l.chain_drive[i] = (channel, target);
                        if channel > 0 {
                            ui.weak(tr("Arrastra el rombo naranja a donde debe llegar el punto con el valor máximo."));
                        }
                    }
                }
                ui.separator();
                ui.label(tr("Probar"));
                for (k, name) in livevt2d::rig::TRACK_CHANNELS.iter().enumerate() {
                    ui.add(egui::Slider::new(&mut test[k], 0.0..=1.0).text(tr(name)));
                }
            }
        }
        self.chain_test = test;
        ui.separator();
    }
}

fn tool_name(tool: Tool) -> &'static str {
    match tool {
        Tool::Select => "Seleccionar",
        Tool::Anchor => "Anclaje",
        Tool::Chain => "Cadena",
        Tool::Physics => "Físicas",
        Tool::Pen => "Pluma",
        Tool::Deform => "Deformar",
        Tool::Magic => "Varita",
    }
}

impl App {
    pub(crate) fn press_deform(&mut self, screen: Pos2, p: V2, ctrl: bool, alt: bool, to_screen: &dyn Fn(V2) -> Pos2) {
        if alt && self.selected().is_none() {
            let hit = self.pick(p);
            self.select(hit);
        }
        if let Some(id) = self.selected() {
            self.picked.attach(id);
            // Alt: recuadro sobre la capa elegida, haya lo que haya debajo del cursor.
            if alt {
                self.select(Some(id));
                self.picked.before = if ctrl { self.picked.points.clone() } else { Vec::new() };
                self.picked.points = self.picked.before.clone();
                self.picked.corner = p;
                self.drag = Drag::Box(p);
                return;
            }
            let world = self.world(id);
            let handles = self.warp_handles(id);
            if let Some(n) = handles.iter().position(|&q| to_screen(world.apply(q)).distance(screen) < 10.0) {
                self.select(Some(id));
                let chosen = self.picked.points.iter().position(|&x| x == n);
                match (ctrl, chosen) {
                    (true, Some(i)) => {
                        self.picked.points.remove(i);
                        return;
                    }
                    (true, None) => self.picked.points.push(n),
                    (false, None) => self.picked.points = vec![n],
                    (false, Some(_)) => {}
                }
                self.picked.grab = handles[n] - world.inverse(p);
                self.drag = Drag::Warp(n);
                return;
            }
        }
        // Con Ctrl o Alt no se cambia de capa por error.
        if ctrl || alt {
            return;
        }
        self.picked.clear();
        if let Some(hit) = self.pick(p) {
            self.select(Some(hit));
        }
    }

    /// Con Mayús el arrastre sigue una de 16 direcciones; un clic sin apenas
    /// movimiento no desplaza nada.
    pub(crate) fn constrain(&self, p: V2) -> V2 {
        let origin = self.gizmo.origin;
        match self.drag {
            Drag::Move { .. } if (p - origin).len() * self.zoom < 3.0 => origin,
            Drag::Move { .. } | Drag::Warp(_) | Drag::Point(_) | Drag::PhysAnchor(_) | Drag::PhysTip(_) | Drag::Handle(_) | Drag::Safe(_)
                if self.gizmo.shift =>
            {
                origin + math::snap16(p - origin)
            }
            _ => p,
        }
    }

    pub(crate) fn drag_box(&mut self, id: u32, start: V2, end: V2) {
        self.picked.corner = end;
        let world = self.world(id);
        let inside = |q: V2| {
            q.x >= start.x.min(end.x) && q.x <= start.x.max(end.x) && q.y >= start.y.min(end.y) && q.y <= start.y.max(end.y)
        };
        let mut points = self.picked.before.clone();
        for (n, q) in self.warp_handles(id).into_iter().enumerate() {
            if inside(world.apply(q)) && !points.contains(&n) {
                points.push(n);
            }
        }
        self.picked.points = points;
    }

    /// La deformación de una capa en lo que se esté editando ahora: forma de
    /// boca, expresión, vista 3/4 o la capa base.
    fn offsets(&self, id: u32) -> Vec<V2> {
        let mut out = match (self.shape_edit(), self.editing_target()) {
            (Some((_, kind)), _) => self.model.get(id).and_then(|l| l.shape(kind)).map(|s| s.warp.clone()).unwrap_or_default(),
            (None, Some(t)) => self.target_pose(t, id).warp,
            (None, None) => self.model.get(id).map(|l| l.warp.clone()).unwrap_or_default(),
        };
        out.resize(COUNT, V2::default());
        out
    }

    fn set_offsets(&mut self, id: u32, value: Vec<V2>) {
        match (self.shape_edit(), self.editing_target()) {
            (Some((_, kind)), _) => {
                if let Some(l) = self.model.get_mut(id) {
                    l.shape_mut(kind).warp = value;
                }
            }
            (None, Some(t)) => self.target_pose_mut(t, id).warp = value,
            (None, None) => {
                if let Some(l) = self.model.get_mut(id) {
                    l.warp = value;
                }
            }
        }
    }

    /// Traduce un punto de la imagen de `from` al mismo sitio en la de `to`.
    fn transfer(&self, from: u32, to: u32, p: V2, mirrored: bool) -> Option<V2> {
        let ((a, sa), (b, sb)) = (self.base_rect(from)?, self.base_rect(to)?);
        let mut f = v2((p.x - a.x) / sa.x.max(1.0), (p.y - a.y) / sa.y.max(1.0));
        if self.needs_mirror(from, to, mirrored) {
            f.x = 1.0 - f.x;
        }
        Some(b + v2(f.x * sb.x, f.y * sb.y))
    }

    /// Una capa ya volteada respecto de la otra no necesita reflejar su imagen.
    fn needs_mirror(&self, from: u32, to: u32, mirrored: bool) -> bool {
        let flipped = |id: u32| self.world(id).flip.x < 0.0;
        mirrored != (flipped(from) != flipped(to))
    }

    fn copy_warp(&mut self, from: u32, to: u32, mirrored: bool) {
        let mut value = self.offsets(from);
        if self.needs_mirror(from, to, mirrored) {
            value = zone::mirror_warp(&value, true);
        }
        if let (Some((_, sa)), Some((_, sb))) = (self.base_rect(from), self.base_rect(to)) {
            for d in &mut value {
                *d = v2(d.x * sb.x / sa.x.max(1.0), d.y * sb.y / sa.y.max(1.0));
            }
        }
        self.set_offsets(to, value);
    }

    pub(crate) fn tool_menu(&mut self, ui: &mut egui::Ui) {
        let title = trf!("Herramienta: {}", tool_name(self.tool));
        ui.menu_button(title, |ui| {
            let at = self.view_center;
            self.tool_items(ui, at);
        });
    }

    /// Contenido del menú de la herramienta; `at` es el punto de «aquí».
    pub(crate) fn tool_items(&mut self, ui: &mut egui::Ui, at: V2) {
        {
            // Cambios temporales en el comportamiento de la herramienta.
            match self.tool {
                Tool::Physics => {
                    ui.checkbox(&mut self.phys_freehand, tr("Dibujar zona inmune a mano"))
                        .on_hover_text(tr("Arrastra sobre la capa para trazar el contorno de una zona donde las físicas no actúan."));
                    ui.checkbox(&mut self.phys_click_adds, tr("Un clic añade un punto (en vez de doble clic)"));
                    ui.separator();
                }
                Tool::Chain => {
                    self.chain_face_menu(ui);
                }
                _ => {}
            }
            if self.tool == Tool::Select {
                self.clipboard_items(ui, at);
                ui.separator();
            }
            // Mover vale para capas, grupos y varias a la vez.
            if self.tool == Tool::Select && self.selected().is_some() {
                self.rotate_menu(ui);
                if ui.button(crate::dec::dec("Llevar al centro de la pantalla  (Mayús+M)")).clicked() {
                    ui.close_menu();
                    self.center_selection();
                }
                ui.checkbox(&mut self.move_anywhere, tr("Arrastrar desde cualquier parte  (mantener M)"));
                ui.label(tr("Las flechas del teclado mueven de 1 en 1 (Mayús: de 10 en 10)."));
                ui.separator();
            }
            let Some(id) = self.selected().filter(|&id| self.model.get(id).is_some_and(|l| !l.is_group)) else {
                ui.label(tr("Selecciona una capa con imagen."));
                return;
            };
            let name = |app: &App, id: u32| app.model.get(id).map(|l| l.name.clone()).unwrap_or_default();
            ui.label(trf!("Capa: {}", name(self, id)));
            // La pareja: la misma parte al otro lado de la cara.
            let pair = self.model.pair_of(id, &self.layer_rects());
            let from = pair.map(|other| {
                let group = self.model.get(other).and_then(|l| l.group).map(|g| format!(" ({})", name(self, g)));
                (other, format!("«{}»{}", name(self, other), group.unwrap_or_default()))
            });
            if from.is_none() && self.tool != Tool::Pen {
                ui.label(tr("Sin pareja: marca las dos partes del cuerpo para copiar de una a otra."));
            }
            ui.separator();
            if self.editing_target().is_some() && !matches!(self.tool, Tool::Select | Tool::Deform) {
                ui.label(tr("En una expresión o en la vista 3/4 usa Seleccionar o Deformar."));
                return;
            }
            match self.tool {
                Tool::Deform => {
                    self.deform_menu(ui, id, from);
                }
                Tool::Select => self.select_menu(ui, id, from),
                Tool::Anchor => {
                    if ui.button(crate::dec::dec("Centrar el anclaje")).clicked() {
                        ui.close_menu();
                        if let Some((min, size)) = self.base_rect(id) {
                            if let Some(l) = self.model.get_mut(id) {
                                l.set_pivot(min + size * 0.5);
                            }
                        }
                    }
                    if let Some((other, label)) = from {
                        if ui.button(trf!("Copiar de {} en espejo", label)).clicked() {
                            ui.close_menu();
                            let pivot = self.model.get(other).and_then(|l| self.transfer(other, id, l.pivot, true));
                            if let (Some(q), Some(l)) = (pivot, self.model.get_mut(id)) {
                                l.set_pivot(q);
                            }
                        }
                    }
                }
                Tool::Chain => {
                    if ui.button(crate::dec::dec("Volver a la pose de reposo")).clicked() {
                        ui.close_menu();
                        if let Some(l) = self.model.get_mut(id) {
                            l.pose = l.rest.clone();
                        }
                    }
                    if ui.button(crate::dec::dec("Quitar la cadena")).clicked() {
                        ui.close_menu();
                        if let Some(l) = self.model.get_mut(id) {
                            l.rest.clear();
                            l.pose.clear();
                            l.chain_drive.clear();
                        }
                    }
                    if let Some((other, label)) = from {
                        if ui.button(trf!("Copiar de {} en espejo", label)).clicked() {
                            ui.close_menu();
                            let Some(source) = self.model.get(other) else { return };
                            let map = |points: &[V2]| points.iter().filter_map(|&p| self.transfer(other, id, p, true)).collect::<Vec<_>>();
                            let (rest, pose) = (map(&source.rest), map(&source.pose));
                            if let Some(l) = self.model.get_mut(id) {
                                (l.rest, l.pose) = (rest, pose);
                            }
                        }
                    }
                }
                Tool::Physics => {
                    if self.model.get(id).and_then(|l| l.physics.as_ref()).is_some_and(|ph| !ph.frozen.is_empty())
                        && ui.button(crate::dec::dec("Quitar las zonas inmunes")).clicked()
                    {
                        ui.close_menu();
                        if let Some(ph) = self.model.get_mut(id).and_then(|l| l.physics.as_mut()) {
                            ph.frozen.clear();
                        }
                    }
                    if ui.button(crate::dec::dec("Quitar las físicas")).clicked() {
                        ui.close_menu();
                        if let Some(l) = self.model.get_mut(id) {
                            l.physics = None;
                        }
                        self.ropes.remove(&id);
                    }
                    if let Some((other, label)) = from {
                        if ui.button(trf!("Copiar de {} en espejo", label)).clicked() {
                            ui.close_menu();
                            let mut physics = self.model.get(other).and_then(|l| l.physics.clone());
                            if let Some(ph) = &mut physics {
                                for zone in &mut ph.frozen {
                                    if let Some(c) = self.transfer(other, id, zone.0, true) {
                                        zone.0 = c;
                                    }
                                }
                                for point in &mut ph.points {
                                    let a = self.transfer(other, id, point.0, true);
                                    let b = self.transfer(other, id, point.1, true);
                                    if let (Some(a), Some(b)) = (a, b) {
                                        *point = (a, b);
                                    }
                                }
                            }
                            if let Some(l) = self.model.get_mut(id) {
                                l.physics = physics;
                            }
                            self.ropes.remove(&id);
                        }
                    }
                }
                Tool::Magic => self.smart_menu(ui, id),
                Tool::Pen => {
                    ui.checkbox(&mut self.picked.loose, tr("La parte nueva queda suelta (no unida)"));
                    self.split_menu(ui);
                    if ui.button(crate::dec::dec("Cerrar el contorno  (Intro)")).clicked() {
                        ui.close_menu();
                        self.close_pen();
                    }
                    if ui.button(crate::dec::dec("Descartar el dibujo  (Esc)")).clicked() {
                        ui.close_menu();
                        self.cancel_pen();
                    }
                }
            }
        }
    }

    /// Copiar, cortar y pegar sobre la mesa.
    fn clipboard_items(&mut self, ui: &mut egui::Ui, at: V2) {
        let any = !self.selection.is_empty();
        if any && ui.button(crate::dec::dec("Copiar  (Ctrl+C)")).clicked() {
            ui.close_menu();
            self.copy_selection(false);
        }
        if any && ui.button(crate::dec::dec("Cortar  (Ctrl+X)")).clicked() {
            ui.close_menu();
            self.copy_selection(true);
        }
        if !self.live_clip().is_empty() && ui.button(crate::dec::dec("Pegar aquí  (Ctrl+V)")).clicked() {
            ui.close_menu();
            self.paste_at(Some(at));
        }
        if any && ui.button(crate::dec::dec("Mover aquí")).clicked() {
            ui.close_menu();
            self.move_selection_to(at);
        }
    }

    /// Las demás capas con dibujo, para copiar de cualquiera. Devuelve la elegida.
    fn source_menu(&mut self, ui: &mut egui::Ui, id: u32, title: &str) -> Option<u32> {
        let mut chosen = None;
        ui.menu_button(title, |ui| {
            for l in self.model.layers.iter().filter(|l| !l.is_group && l.id != id) {
                let group = l.group.and_then(|g| self.model.get(g)).map(|g| format!(" ({})", g.name));
                if ui.button(format!("{}{}", l.name, group.unwrap_or_default())).clicked() {
                    ui.close_menu();
                    chosen = Some(l.id);
                }
            }
        });
        chosen
    }

    /// Variación de la capa elegida (o de lo que la contiene), o el botón para preparar.
    fn variation_row(&mut self, ui: &mut egui::Ui, id: u32) {
        let root = self.model.prepared.iter().copied().find(|&r| r == id).or_else(|| {
            self.model.prepared.iter().copied().find(|&r| self.model.depends_on(id, r))
        });
        let Some(root) = root else {
            ui.horizontal(|ui| {
                ui.label(tr("Variación"));
                if ui.button(crate::dec::dec("Preparar para variaciones")).on_hover_text(tr("Te lleva a la pestaña Variaciones")).clicked() {
                    self.selection = vec![id];
                    self.prepare_selection_for_variations();
                }
            });
            return;
        };
        let active = self.model.active_variation(root);
        let list = self.model.variations_of(root);
        let text = active.map_or_else(|| "Base".to_string(), |k| self.model.variations[k].expr.name.clone());
        let mut chosen: Option<Option<usize>> = None;
        let mut open = false;
        ui.horizontal(|ui| {
            ui.label(tr("Variación"));
            egui::ComboBox::from_id_salt("variacion_de_capa").selected_text(text).show_ui(ui, |ui| {
                if ui.selectable_label(active.is_none(), "Base").clicked() {
                    chosen = Some(None);
                }
                for &k in &list {
                    if ui.selectable_label(active == Some(k), &self.model.variations[k].expr.name).clicked() {
                        chosen = Some(Some(k));
                    }
                }
            });
            open = ui.small_button(tr("Abrir")).on_hover_text(tr("Ir a la pestaña Variaciones")).clicked();
        });
        if let Some(k) = chosen {
            self.select_variation(root, k);
        }
        if open {
            self.var_root = Some(root);
            self.tab = crate::app::Tab::Variations;
        }
    }

    /// Desplegable para pasar entre los estados de un ojo o de la boca sin salir
    /// de la pestaña: al elegir uno se selecciona su capa y la cara lo muestra.
    pub(crate) fn state_menu(&mut self, ui: &mut egui::Ui) {
        if self.testing {
            return;
        }
        let Some(id) = self.selected() else { return };
        self.variation_row(ui, id);
        let (role, side) = self.model.effective(id);
        let images = || self.model.layers.iter().filter(|l| !l.is_group);
        // (texto, capa, forma de boca)
        let mut list: Vec<(String, u32, Option<u8>)> = Vec::new();
        let mouth = matches!(role, Role::MouthClosed | Role::MouthOpen);
        let states: &[Role] = if mouth {
            &[Role::MouthClosed, Role::MouthOpen]
        } else if role.is_eye() && role != Role::Pupil {
            &[Role::EyeOpen, Role::EyeHalf1, Role::EyeHalf2, Role::EyeClosed]
        } else {
            return;
        };
        for &state in states {
            for l in images() {
                let (r, s) = self.model.effective(l.id);
                if r == state && (mouth || s == side) {
                    list.push((trf!("{} — {}", tr(state.name()), l.name), l.id, None));
                }
            }
        }
        if mouth && self.editing_expression().is_none() {
            for l in images().filter(|l| states.contains(&self.model.effective(l.id).0)) {
                for shape in &l.shapes {
                    if let Some((name, _)) = SHAPES.get(shape.kind as usize) {
                        list.push((format!("Forma {name} — {}", l.name), l.id, Some(shape.kind)));
                    }
                }
            }
        }
        if list.len() < 2 {
            return;
        }
        let shape = self.shape_edit().map(|e| e.1);
        let current = list.iter().position(|e| e.1 == id && e.2 == shape);
        let mut chosen = None;
        let text = current.map_or_else(|| "—".to_string(), |n| list[n].0.clone());
        ui.horizontal(|ui| {
            ui.label(tr("Estado"));
            egui::ComboBox::from_id_salt("estado_de_capa").selected_text(text).show_ui(ui, |ui| {
                for (n, entry) in list.iter().enumerate() {
                    if ui.selectable_label(current == Some(n), &entry.0).clicked() {
                        chosen = Some(n);
                    }
                }
            });
        });
        if let Some(n) = chosen {
            let (_, target, shape) = list[n];
            self.select(Some(target));
            self.editing_shape = shape.map(|k| (target, k));
            if shape.is_some() {
                self.editing = None;
                self.tool = Tool::Deform;
            }
        }
        ui.separator();
    }

    fn deform_menu(&mut self, ui: &mut egui::Ui, id: u32, from: Option<(u32, String)>) {
        ui.checkbox(&mut self.picked.symmetric, tr("Deformar con simetría (izquierda y derecha)"));
        // Con la capa volteada, la izquierda de la pantalla es la derecha de la imagen.
        let flipped = self.world(id).flip.x < 0.0;
        for (label, left) in [("Hacer simétrica: copiar izquierda a derecha", true), ("Hacer simétrica: copiar derecha a izquierda", false)] {
            if ui.button(label).clicked() {
                ui.close_menu();
                let value = zone::mirror_half(&self.offsets(id), left != flipped);
                self.set_offsets(id, value);
            }
        }
        ui.separator();
        if let Some((other, label)) = from {
            if ui.button(trf!("Copiar deformación de {} en espejo", label)).clicked() {
                ui.close_menu();
                self.copy_warp(other, id, true);
            }
            if ui.button(trf!("Copiar deformación de {} tal cual", label)).clicked() {
                ui.close_menu();
                self.copy_warp(other, id, false);
            }
        }
        if let Some(other) = self.source_menu(ui, id, "Copiar en espejo de otra capa") {
            self.copy_warp(other, id, true);
        }
        if let Some(other) = self.source_menu(ui, id, "Copiar tal cual de otra capa") {
            self.copy_warp(other, id, false);
        }
        ui.separator();
        for (label, horizontal) in [("Reflejar deformación en horizontal", true), ("Reflejar deformación en vertical", false)] {
            if ui.button(label).clicked() {
                ui.close_menu();
                let value = zone::mirror_warp(&self.offsets(id), horizontal);
                self.set_offsets(id, value);
            }
        }
        ui.separator();
        if ui.button(crate::dec::dec("Elegir todos los puntos")).clicked() {
            ui.close_menu();
            self.picked.attach(id);
            self.picked.points = (0..COUNT).collect();
        }
        let chosen = self.picked.of(id).to_vec();
        if !chosen.is_empty() {
            if ui.button(crate::dec::dec("Soltar los puntos  (Esc)")).clicked() {
                ui.close_menu();
                self.picked.clear();
            }
            if ui.button(trf!("Restablecer los {} puntos elegidos", chosen.len())).clicked() {
                ui.close_menu();
                let mut value = self.offsets(id);
                for n in chosen {
                    value[n] = V2::default();
                }
                self.set_offsets(id, value);
            }
        }
        if ui.button(crate::dec::dec("Quitar toda la deformación")).clicked() {
            ui.close_menu();
            self.set_offsets(id, vec![V2::default(); COUNT]);
        }
        ui.separator();
        ui.label(tr("Ctrl+clic: elegir varios puntos"));
        ui.label(tr("Alt+arrastrar: elegir con un recuadro"));
    }

    fn select_menu(&mut self, ui: &mut egui::Ui, id: u32, from: Option<(u32, String)>) {
        if let Some(t) = self.editing_target() {
            if ui.button(crate::dec::dec("Quitar los cambios de esta capa aquí")).clicked() {
                ui.close_menu();
                *self.target_pose_mut(t, id) = Default::default();
            }
            return;
        }
        for (label, horizontal) in [("Reflejar capa en horizontal", true), ("Reflejar capa en vertical", false)] {
            if ui.button(label).clicked() {
                ui.close_menu();
                if let Some(l) = self.model.get_mut(id) {
                    l.set_flip(l.flip_x ^ horizontal, l.flip_y ^ !horizontal);
                }
            }
        }
        self.split_menu(ui);
        ui.separator();
        let pupil = self.model.effective(id).0 == Role::Pupil;
        if let Some((other, label)) = from {
            if ui.button(trf!("Colocar en espejo de {}", label)).clicked() {
                ui.close_menu();
                self.mirror_placement(other, id);
            }
            if pupil && ui.button(trf!("Copiar zona segura de {} en espejo", label)).clicked() {
                ui.close_menu();
                self.copy_safe(other, id);
            }
        }
        if let Some(other) = self.source_menu(ui, id, "Colocar en espejo de otra capa") {
            self.mirror_placement(other, id);
        }
        if ui.button(crate::dec::dec("Restablecer giro y tamaño")).clicked() {
            ui.close_menu();
            if let Some(l) = self.model.get_mut(id) {
                (l.rot, l.scale, l.stretch) = (0.0, 1.0, v2(1.0, 1.0));
            }
        }
    }

    fn copy_safe(&mut self, from: u32, to: u32) {
        let (Some((center, radius, angle)), Some((_, sa)), Some((_, sb))) =
            (self.pupil_safe(from), self.base_rect(from), self.base_rect(to))
        else {
            return;
        };
        let k = v2(sb.x / sa.x.max(1.0), sb.y / sa.y.max(1.0));
        let side = if self.needs_mirror(from, to, true) { -1.0 } else { 1.0 };
        if let Some(l) = self.model.get_mut(to) {
            l.safe = Some((v2(side * center.x * k.x, center.y * k.y), v2(radius.x * k.x, radius.y * k.y), side * angle));
        }
    }

    /// Mismo tamaño que la pareja, giro opuesto y posición reflejada.
    fn mirror_placement(&mut self, from: u32, to: u32) {
        let rects = self.layer_rects();
        let Some(source) = self.model.get(from) else { return };
        let (rot, scale, stretch) = (-source.rot, source.scale, source.stretch);
        if let Some(l) = self.model.get_mut(to) {
            (l.rot, l.scale, l.stretch) = (rot, scale, stretch);
        }
        let face: Vec<_> = rects.iter().filter(|r| self.model.effective(r.0).0.is_face()).collect();
        let around: Vec<_> = if face.is_empty() { rects.iter().collect() } else { face };
        let left = around.iter().fold(f32::MAX, |m, r| m.min(r.1.x));
        let right = around.iter().fold(f32::MIN, |m, r| m.max(r.2.x));
        let center = |id: u32| {
            let (min, size) = self.base_rect(id)?;
            Some(self.model.world(id).apply(min + size * 0.5))
        };
        let (Some(a), Some(b)) = (center(from), center(to)) else { return };
        let goal = v2(left + right - a.x, a.y);
        let driver = self.model.get(to).and_then(|l| l.parent.or(l.group));
        let base = driver.map_or(livevt2d::math::Xf::ID, |d| self.model.world(d));
        let step = base.inverse(goal) - base.inverse(b);
        if let Some(l) = self.model.get_mut(to) {
            l.pos = l.pos + step;
        }
    }
}

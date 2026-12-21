//! Giro de la cara, huesos y deformaciones predefinidas.
use crate::math::{v2, V2};
use crate::model::{Expression, Model, Pose, Role, Side};
use crate::zone::{WARP_COLS, WARP_ROWS};

/// Entrada de `Blend` que apunta a `Model::live` (el giro calculado).
pub const LIVE: usize = usize::MAX;

/// Datos recalculados en cada cuadro: no cuentan como cambios del modelo.
#[derive(Clone, Debug, Default)]
pub struct Transient(pub Expression);

impl PartialEq for Transient {
    fn eq(&self, _: &Transient) -> bool {
        true
    }
}

/// Cuánto se desplaza hacia el lado del giro cada parte, respecto del ancho de la cara.
fn depth(role: Role) -> Option<f32> {
    Some(match role {
        Role::Nose => 0.10,
        Role::MouthClosed | Role::MouthOpen | Role::TeethTop | Role::TeethBottom | Role::Tongue => 0.07,
        Role::Brow => 0.07,
        r if r.is_eye() => 0.07,
        Role::HairFront => 0.05,
        Role::Face | Role::FaceStill => 0.0,
        Role::Ear => -0.04,
        Role::HairBack => -0.04,
        Role::HairBangs | Role::HairSideBangs | Role::HairShine | Role::HairTop => 0.05,
        Role::HairAhoge => 0.04,
        Role::HairSides => 0.0,
        Role::HairPonytail => -0.04,
        Role::HairAsym => 0.03,
        Role::AccFace => 0.07,
        Role::AccHead => 0.04,
        Role::AccEar => -0.04,
        _ => return None,
    })
}

/// Cuánto sigue al giro de la cabeza una parte que no es de la cara: el cuello
/// la mayor parte y el torso una parte de lo que hace el cuello.
/// Grupo de profundidad de un papel (para ajustarlo aparte): nariz, ojos, cejas, boca, pelo, orejas y accesorios.
fn part_group(role: Role) -> Option<usize> {
    Some(match role {
        Role::Nose => 0,
        r if r.is_eye() => 1,
        Role::Brow => 2,
        Role::MouthClosed | Role::MouthOpen | Role::TeethTop | Role::TeethBottom | Role::Tongue => 3,
        Role::HairFront | Role::HairBangs | Role::HairSideBangs | Role::HairShine | Role::HairTop | Role::HairAhoge
        | Role::HairAsym | Role::HairSides | Role::HairBack | Role::HairPonytail => 4,
        Role::Ear | Role::AccEar | Role::AccFace | Role::AccHead => 5,
        _ => return None,
    })
}

fn follow(role: Role, t: &crate::model::Tuning) -> f32 {
    match role {
        Role::Neck => t.neck,
        Role::Torso | Role::Chest => t.torso,
        Role::AccNeck => t.acc_neck,
        Role::AccBody => t.acc_body,
        _ => 0.0,
    }
}

/// Partes que se doblan en vez de girar enteras: el borde de arriba sigue a la cabeza
/// del todo y el de abajo se queda quieto (el cuello une la cabeza con el cuerpo).
pub fn bends(role: Role) -> bool {
    matches!(role, Role::Neck | Role::Torso | Role::Chest)
}

/// Desplazamiento lateral y de cabeceo de las partes del cuerpo, mucho menor que el de la cara.
fn body_depth(role: Role) -> Option<f32> {
    match role {
        Role::Neck | Role::AccNeck => Some(0.03),
        Role::Torso | Role::Chest | Role::AccBody => Some(0.012),
        _ => None,
    }
}

/// Refleja los cambios de una pose en horizontal.
pub fn mirror_pose(p: &Pose) -> Pose {
    let mut out = p.clone();
    out.pos.x = -p.pos.x;
    out.rot = -p.rot;
    if p.warp.len() == WARP_COLS * WARP_ROWS {
        for row in 0..WARP_ROWS {
            for col in 0..WARP_COLS {
                let from = p.warp[row * WARP_COLS + WARP_COLS - 1 - col];
                out.warp[row * WARP_COLS + col] = v2(-from.x, from.y);
            }
        }
    }
    out
}

impl Model {
    /// Desplazamiento en la mesa que da a una capa el giro automático.
    pub fn turn_shift(&self, id: u32, width: f32) -> f32 {
        let mut cur = self.get(id);
        let mut guard = 0;
        while let Some(l) = cur {
            let role = self.effective(l.id).0;
            if let Some(d) = depth(role).or_else(|| body_depth(role)) {
                let group = part_group(role).map_or(1.0, |g| self.tune.part[g]);
                return d * group * width * (1.0 - self.flat.clamp(0.0, 1.0));
            }
            cur = l.parent.or(l.group).and_then(|p| self.get(p));
            guard += 1;
            if guard > self.layers.len() {
                break;
            }
        }
        0.0
    }

    /// Cambio de una capa en la vista 3/4: el que haya puesto el usuario o el automático.
    pub fn turn_pose(&self, id: u32, width: f32) -> Pose {
        if let Some(p) = self.turn.pose(id) {
            return p.clone();
        }
        let mut pose = Pose::default();
        let Some(l) = self.get(id) else { return pose };
        // Con dibujo propio de 3/4, el dibujo ya trae las partes en su sitio.
        if l.images[1].is_some() {
            return pose;
        }
        let driver = l.parent.or(l.group);
        let own = self.turn_shift(id, width) - driver.map_or(0.0, |d| self.turn_shift(d, width));
        if own != 0.0 {
            let base = driver.map_or(crate::math::Xf::ID, |d| self.world(d));
            pose.pos = base.inverse(v2(own, 0.0)) - base.inverse(v2(0.0, 0.0));
        }
        pose
    }

    /// La capa equivalente del otro lado (ojo, ceja, oreja…).
    fn partner(&self, id: u32) -> Option<u32> {
        let (role, side) = self.effective(id);
        let other = match side {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
            Side::Both => return None,
        };
        let group = self.get(id)?.is_group;
        self.layers.iter().find(|l| l.is_group == group && self.effective(l.id) == (role, other)).map(|l| l.id)
    }

    /// El giro completo. Con `mirrored` (hacia 1/4) se reflejan los cambios, y
    /// cada parte con pareja toma los de la otra, sin reflejar su dibujo.
    pub fn turn_expression(&self, width: f32, mirrored: bool) -> Expression {
        let mut out = Expression::default();
        for l in &self.layers {
            let pose = if mirrored {
                mirror_pose(&self.turn_pose(self.partner(l.id).unwrap_or(l.id), width))
            } else {
                self.turn_pose(l.id, width)
            };
            if pose != Pose::default() {
                out.poses.push((l.id, pose));
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoneKind {
    Head,
    Brow,
    Jaw,
    Free,
    /// Se desliza hacia su punta según una medida del rastreo (labios, comisuras).
    Track,
    /// Una nube de puntos que siguen puntos de la cara (labios, ojos, cejas).
    Contour,
}

impl BoneKind {
    /// El orden fija los números del archivo de proyecto.
    pub const ALL: [BoneKind; 6] =
        [BoneKind::Head, BoneKind::Brow, BoneKind::Jaw, BoneKind::Free, BoneKind::Track, BoneKind::Contour];

    pub fn name(self) -> &'static str {
        match self {
            BoneKind::Head => "Cabeza (inclina)",
            BoneKind::Brow => "Ceja (sube y baja)",
            BoneKind::Jaw => "Mandíbula (abre)",
            BoneKind::Free => "Libre (gira)",
            BoneKind::Track => "Rastreo (se desliza)",
            BoneKind::Contour => "Contorno (puntos del rastreo)",
        }
    }
}

/// Un control que el rastreo facial podrá mover. Coordenadas de la mesa.
#[derive(Clone, Debug, PartialEq)]
pub struct Bone {
    pub name: String,
    pub kind: BoneKind,
    pub joint: V2,
    pub tip: V2,
    pub layers: Vec<u32>,
    /// Hueso del que cuelga: si se mueve, este lo acompaña.
    pub parent: Option<usize>,
    /// Color de la lista (índice de `BONE_COLORS`).
    pub color: u8,
    /// Solo para `Track`: qué medida del rastreo lo mueve (`TRACK_CHANNELS`).
    pub channel: u8,
    /// Solo para `Track`: radio alrededor de la articulación donde deforma, que se
    /// desvanece hacia fuera. 0 = mueve la capa entera.
    pub reach: f32,
    /// Solo para `Contour`: posición en reposo de cada punto (coordenadas de la mesa).
    pub points: Vec<V2>,
    /// Solo para `Contour`: punto de la cara (0..68) que sigue cada punto.
    pub marks: Vec<u16>,
    /// Solo para `Contour`: distancia entre los ojos en la mesa (para pasar del rastreo a la mesa).
    pub scale: f32,
}

/// Medidas del rastreo que pueden mover un hueso de rastreo.
pub const TRACK_CHANNELS: [&str; 4] = ["Boca abierta", "Sonrisa", "Ojo izquierdo cerrado", "Ojo derecho cerrado"];

/// Zonas de la cara que un contorno puede seguir.
pub const CONTOUR_ZONES: [&str; 6] = [
    "Labios (exterior)",
    "Boca (interior)",
    "Ojo izquierdo",
    "Ojo derecho",
    "Ceja izquierda",
    "Ceja derecha",
];

/// Puntos de la cara (0..68) de una zona. Izquierda y derecha son las de la pantalla;
/// con el reflejo activado, la izquierda de la pantalla es la derecha de la persona.
pub fn zone_marks(zone: u8, mirrored: bool) -> Vec<u16> {
    let range = |a: u16, b: u16| (a..=b).collect::<Vec<u16>>();
    let (screen_left, screen_right) = if mirrored { (1, 0) } else { (0, 1) };
    let pick = |side: u8, a: [u16; 2], b: [u16; 2]| {
        let r = if side == 0 { a } else { b };
        range(r[0], r[1])
    };
    match zone {
        0 => range(48, 57),
        1 => range(58, 65),
        2 => pick(screen_left, [36, 41], [42, 47]),
        3 => pick(screen_right, [36, 41], [42, 47]),
        4 => pick(screen_left, [17, 21], [22, 26]),
        _ => pick(screen_right, [17, 21], [22, 26]),
    }
}

impl Default for Bone {
    fn default() -> Bone {
        Bone {
            name: String::new(),
            kind: BoneKind::Free,
            joint: V2 { x: 0.0, y: 0.0 },
            tip: V2 { x: 0.0, y: 0.0 },
            layers: Vec::new(),
            parent: None,
            color: 0,
            channel: 0,
            reach: 0.0,
            points: Vec::new(),
            marks: Vec::new(),
            scale: 0.0,
        }
    }
}


/// Colores para reconocer los huesos de un vistazo.
pub const BONE_COLORS: [[u8; 3]; 8] = [
    [200, 200, 215],
    [235, 100, 100],
    [240, 160, 70],
    [235, 215, 80],
    [110, 210, 120],
    [90, 200, 220],
    [110, 140, 240],
    [200, 120, 230],
];

impl Bone {
    /// Cuánto se mueve un vértice de la capa según lo que se movieron los puntos
    /// del contorno (`deltas`, uno por punto, en la mesa).
    pub fn contour_shift(&self, v: V2, deltas: &[V2]) -> V2 {
        if deltas.is_empty() || deltas.len() != self.points.len() {
            return v2(0.0, 0.0);
        }
        let (mut sum, mut total, mut near) = (v2(0.0, 0.0), 0.0f32, f32::MAX);
        for (p, d) in self.points.iter().zip(deltas) {
            let dist2 = (v - *p).len().powi(2);
            near = near.min(dist2);
            let w = 1.0 / (dist2 + 16.0);
            sum = sum + *d * w;
            total += w;
        }
        let influence = if self.reach > 0.0 {
            let t = (1.0 - near.sqrt() / self.reach).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        } else {
            1.0
        };
        sum * (influence / total)
    }

    /// Recorrido máximo del hueso: ángulo (en radianes) de cabeza y libre, o fracción del
    /// camino a la punta en las cejas. Con `reach` en 0 vale el de siempre.
    pub fn limit(&self) -> f32 {
        if self.reach > 0.0 {
            return self.reach;
        }
        match self.kind {
            BoneKind::Head => 0.26,
            BoneKind::Free => 0.8,
            _ => 0.5,
        }
    }

    /// Mueve un punto según el valor del hueso (-1..1). La mandíbula va aparte.
    pub fn apply(&self, value: f32, p: V2) -> V2 {
        let turn = |limit: f32| self.joint + (p - self.joint).rot(value * limit);
        match self.kind {
            BoneKind::Head | BoneKind::Free => turn(self.limit()),
            BoneKind::Brow => p + (self.tip - self.joint) * (value * self.limit()),
            BoneKind::Jaw => p,
            BoneKind::Contour => p,
            BoneKind::Track => {
                let w = if self.reach > 0.0 {
                    let t = (1.0 - (p - self.joint).len() / self.reach).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                } else {
                    1.0
                };
                p + (self.tip - self.joint) * (value * w)
            }
        }
    }
}

impl Model {
    /// Fracción del movimiento del hueso que recibe la capa: 1 si lo sigue del todo,
    /// menos si solo lo acompaña (cuello y torso con la cabeza), 0 si no se mueve.
    pub fn bone_weight(&self, bone: &Bone, id: u32) -> f32 {
        if self.no_bones.contains(&id) {
            return 0.0;
        }
        if self.bone_moves(bone, id) {
            1.0
        } else if bone.kind == BoneKind::Head {
            // Lo que va unido a una parte del cuerpo (un collar al cuello) la acompaña.
            let mut cur = self.get(id);
            let mut guard = 0;
            while let Some(l) = cur {
                let w = follow(self.effective(l.id).0, &self.tune);
                if w > 0.0 {
                    return w;
                }
                cur = l.parent.and_then(|p| self.get(p));
                guard += 1;
                if guard > self.layers.len() {
                    break;
                }
            }
            0.0
        } else {
            0.0
        }
    }

    /// Huesos que mueven una capa, en el orden de aplicarlos: primero los hijos y
    /// al final sus padres (así el padre arrastra lo que ya movió el hijo).
    /// Cada uno lleva su peso; un padre recibe al menos el peso de su hijo.
    pub fn bone_stack(&self, id: u32) -> Vec<(usize, f32)> {
        let n = self.bones.len();
        let mut weight = vec![0.0f32; n];
        for (i, b) in self.bones.iter().enumerate() {
            let w = self.bone_weight(b, id);
            let mut cur = Some(i);
            let mut guard = 0;
            while let Some(c) = cur.filter(|&c| c < n) {
                if w <= 0.0 {
                    break;
                }
                weight[c] = weight[c].max(w);
                cur = self.bones[c].parent;
                guard += 1;
                if guard > n {
                    break;
                }
            }
        }
        let mut out: Vec<(usize, f32)> = (0..n).filter(|&i| weight[i] > 0.0).map(|i| (i, weight[i])).collect();
        out.sort_by_key(|&(i, _)| (std::cmp::Reverse(self.bone_depth(i)), std::cmp::Reverse(i)));
        out
    }

    /// Niveles de padres que tiene un hueso (0 si no cuelga de nadie).
    pub fn bone_depth(&self, i: usize) -> usize {
        let mut d = 0;
        let mut cur = self.bones.get(i).and_then(|b| b.parent);
        while let Some(p) = cur.filter(|&p| p < self.bones.len()) {
            d += 1;
            cur = self.bones[p].parent;
            if d > self.bones.len() {
                break;
            }
        }
        d
    }

    /// ¿Es `anc` el propio hueso `i` o uno de sus antepasados?
    pub fn bone_under(&self, i: usize, anc: usize) -> bool {
        let mut cur = Some(i);
        let mut guard = 0;
        while let Some(c) = cur.filter(|&c| c < self.bones.len()) {
            if c == anc {
                return true;
            }
            cur = self.bones[c].parent;
            guard += 1;
            if guard > self.bones.len() {
                break;
            }
        }
        false
    }

    /// Reordena los huesos: el nuevo puesto `i` lo ocupa el hueso `order[i]` de antes.
    pub fn reorder_bones(&mut self, order: &[usize]) {
        let n = self.bones.len();
        let mut seen = vec![false; n];
        if order.len() != n || order.iter().any(|&o| o >= n || std::mem::replace(&mut seen[o], true)) {
            return;
        }
        let mut new_pos = vec![0; n];
        for (i, &o) in order.iter().enumerate() {
            new_pos[o] = i;
        }
        let old = std::mem::take(&mut self.bones);
        self.bones = order.iter().map(|&o| old[o].clone()).collect();
        for b in &mut self.bones {
            b.parent = b.parent.filter(|&p| p < n).map(|p| new_pos[p]);
        }
    }

    /// Quita un hueso y arregla los padres de los demás.
    pub fn remove_bone(&mut self, i: usize) {
        if i >= self.bones.len() {
            return;
        }
        let up = self.bones[i].parent.filter(|&u| u != i);
        self.bones.remove(i);
        let shift = |p: usize| if p > i { p - 1 } else { p };
        for b in &mut self.bones {
            b.parent = match b.parent {
                Some(p) if p == i => up.map(shift),
                Some(p) => Some(shift(p)),
                None => None,
            };
        }
    }

    /// Cambia de sitio dos huesos vecinos (`i` con `j`), conservando los padres.
    pub fn swap_bones(&mut self, i: usize, j: usize) {
        if i >= self.bones.len() || j >= self.bones.len() || i == j {
            return;
        }
        self.bones.swap(i, j);
        for b in &mut self.bones {
            b.parent = b.parent.map(|p| if p == i { j } else if p == j { i } else { p });
        }
    }

    pub fn bone_moves(&self, bone: &Bone, id: u32) -> bool {
        // La cabeza arrastra todas las partes de la cara, aunque se marcaran después.
        bone.layers.iter().any(|&b| self.depends_on(id, b))
            || (bone.kind == BoneKind::Head && depth(self.effective(id).0).is_some())
    }

    /// Huesos de la cara a partir de las partes marcadas. `rects` son los
    /// rectángulos (mínimo, máximo) que ocupa cada capa de imagen en la mesa.
    pub fn auto_bones(&self, rects: &[(u32, V2, V2)]) -> Vec<Bone> {
        let pick = |f: &dyn Fn(Role, Side) -> bool| -> (Vec<u32>, Option<(V2, V2)>) {
            let mut ids = Vec::new();
            let mut area: Option<(V2, V2)> = None;
            for &(id, lo, hi) in rects {
                let (role, mut side) = self.effective(id);
                if role == Role::Brow {
                    side = self.screen_side(id, rects);
                }
                if f(role, side) {
                    ids.push(id);
                    let (a, b) = area.unwrap_or((lo, hi));
                    area = Some((v2(a.x.min(lo.x), a.y.min(lo.y)), v2(b.x.max(hi.x), b.y.max(hi.y))));
                }
            }
            (ids, area)
        };
        let mut out = Vec::new();
        let head = pick(&|r, _| depth(r).is_some());
        let Some((lo, hi)) = head.1 else { return out };
        let (middle, height) = ((lo.x + hi.x) * 0.5, hi.y - lo.y);
        out.push(Bone {
            name: "Cabeza".into(),
            kind: BoneKind::Head,
            joint: v2(middle, hi.y),
            tip: v2(middle, lo.y + height * 0.25),
            layers: head.0,
            parent: None,
            color: 1,
            channel: 0,
            reach: 0.0,
            ..Bone::default()
        });
        for (side, name) in [(Side::Left, "Ceja izquierda"), (Side::Right, "Ceja derecha"), (Side::Both, "Cejas")] {
            if let (ids, Some((a, b))) = pick(&|r, s| r == Role::Brow && s == side) {
                let joint = (a + b) * 0.5;
                let tip = joint - v2(0.0, height * 0.1);
                out.push(Bone { name: name.into(), kind: BoneKind::Brow, joint, tip, layers: ids, parent: Some(0), color: 3, channel: 0, reach: 0.0, ..Bone::default() });
            }
        }
        out.push(Bone {
            name: "Mandíbula".into(),
            kind: BoneKind::Jaw,
            joint: v2(middle, lo.y + height * 0.6),
            tip: v2(middle, hi.y - height * 0.05),
            layers: Vec::new(),
            parent: Some(0),
            color: 5,
            channel: 0,
            reach: 0.0,
            ..Bone::default()
        });
        out
    }
}

/// Deformaciones listas para usar sobre un dibujo en expresión relajada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    BrowAngry,
    BrowSad,
    BrowSurprise,
    BrowFear,
    BrowDoubt,
    Smile,
    Frown,
    Wavy,
    Wide,
    Pucker,
    Open,
    Round,
}

impl Preset {
    pub const BROW: [Preset; 5] = [Preset::BrowAngry, Preset::BrowSad, Preset::BrowSurprise, Preset::BrowFear, Preset::BrowDoubt];
    pub const MOUTH: [Preset; 7] =
        [Preset::Smile, Preset::Frown, Preset::Wavy, Preset::Wide, Preset::Pucker, Preset::Open, Preset::Round];

    pub fn name(self) -> &'static str {
        match self {
            Preset::BrowAngry => "Enojo",
            Preset::BrowSad => "Tristeza",
            Preset::BrowSurprise => "Sorpresa",
            Preset::BrowFear => "Miedo",
            Preset::BrowDoubt => "Duda",
            Preset::Smile => "Sonrisa",
            Preset::Frown => "Triste",
            Preset::Wavy => "Mueca",
            Preset::Wide => "Estirada (I)",
            Preset::Pucker => "Fruncida (U)",
            Preset::Open => "Abierta (A)",
            Preset::Round => "Redonda (O)",
        }
    }

    /// Desplazamientos de la rejilla para un dibujo de tamaño `size`.
    /// El lado dice cuál es el extremo interior de una ceja.
    pub fn warp(self, side: Side, size: V2, amount: f32) -> Vec<V2> {
        let (w, h) = (size.x, size.y);
        (0..WARP_COLS * WARP_ROWS)
            .map(|n| {
                let t = (n % WARP_COLS) as f32 / (WARP_COLS - 1) as f32;
                let row = (n / WARP_COLS) as f32 - 1.0;
                // 1 en el extremo interior de la ceja.
                let inner = match side {
                    Side::Left => t,
                    Side::Right => 1.0 - t,
                    Side::Both => 1.0 - (2.0 * t - 1.0).abs(),
                };
                let brow = w * if side == Side::Both { 0.06 } else { 0.12 };
                let mouth = w * 0.12;
                let corner = (2.0 * t - 1.0) * (2.0 * t - 1.0);
                let across = t - 0.5;
                let arch = (t * std::f32::consts::PI).sin();
                let d = match self {
                    Preset::BrowAngry => v2(0.0, brow * (inner * 1.2 - 0.4)),
                    Preset::BrowSad => v2(0.0, -brow * (inner * 1.2 - 0.4)),
                    Preset::BrowSurprise => v2(0.0, -brow * (0.6 + 0.6 * arch)),
                    Preset::BrowFear => v2(0.0, -brow * (0.3 + inner * 0.9)),
                    Preset::BrowDoubt => match side {
                        Side::Left => v2(0.0, -brow * (0.5 + 0.6 * arch)),
                        Side::Right => v2(0.0, brow * 0.3),
                        Side::Both => v2(0.0, brow * if t < 0.5 { -1.5 } else { 0.5 }),
                    },
                    Preset::Smile => v2(0.0, mouth * (0.4 - 1.2 * corner)),
                    Preset::Frown => v2(0.0, -mouth * (0.4 - 1.2 * corner)),
                    Preset::Wavy => v2(0.0, mouth * 0.6 * (t * std::f32::consts::TAU).sin()),
                    Preset::Wide => v2(across * w * 0.25, -row * h * 0.2),
                    Preset::Pucker => v2(-across * w * 0.4, row * h * 0.15),
                    Preset::Open => v2(-across * w * 0.1, row * h * 0.5 * (1.0 - corner)),
                    Preset::Round => v2(-across * w * 0.4, row * h * 0.7 * (1.0 - corner * 0.6)),
                };
                d * amount
            })
            .collect()
    }
}

impl Model {
    /// Lado en pantalla de una parte: el marcado y, si dice «ambos», el que se
    /// deduce de dónde está respecto del centro de la cara.
    pub fn screen_side(&self, id: u32, rects: &[(u32, V2, V2)]) -> Side {
        let side = self.effective(id).1;
        if side != Side::Both {
            return side;
        }
        let Some(&(_, lo, hi)) = rects.iter().find(|r| r.0 == id) else { return side };
        let face: Vec<_> = rects.iter().filter(|r| self.effective(r.0).0.is_face()).collect();
        let around: Vec<_> = if face.is_empty() { rects.iter().collect() } else { face };
        let left = around.iter().fold(f32::MAX, |m, r| m.min(r.1.x));
        let right = around.iter().fold(f32::MIN, |m, r| m.max(r.2.x));
        let off = (lo.x + hi.x - left - right) * 0.5;
        // Una sola ceja que cruza la cara sigue siendo «ambas».
        if off.abs() < (right - left) * 0.08 {
            Side::Both
        } else if off < 0.0 {
            Side::Left
        } else {
            Side::Right
        }
    }

    /// La pareja de una parte: la capa con la misma función cuyo dibujo está
    /// donde quedaría el reflejo de esta. No depende de cómo se marcó el lado.
    pub fn pair_of(&self, id: u32, rects: &[(u32, V2, V2)]) -> Option<u32> {
        let role = self.effective(id).0;
        let &(_, lo, hi) = rects.iter().find(|r| r.0 == id)?;
        let face: Vec<_> = rects.iter().filter(|r| self.effective(r.0).0.is_face()).collect();
        let around: Vec<_> = if face.is_empty() { rects.iter().collect() } else { face };
        let left = around.iter().fold(f32::MAX, |m, r| m.min(r.1.x));
        let right = around.iter().fold(f32::MIN, |m, r| m.max(r.2.x));
        let (axis, width) = ((left + right) * 0.5, right - left);
        let center = (lo + hi) * 0.5;
        // Lo que está en el medio no tiene pareja.
        if (center.x - axis).abs() < width * 0.03 {
            return None;
        }
        let goal = v2(2.0 * axis - center.x, center.y);
        let name = &self.get(id)?.name;
        rects
            .iter()
            .filter(|r| r.0 != id && self.effective(r.0).0 == role)
            // Sin parte marcada, solo se empareja lo que se llama igual.
            .filter(|r| role != Role::None || self.get(r.0).is_some_and(|l| &l.name == name))
            .map(|r| (r.0, (r.1 + r.2) * 0.5))
            .filter(|&(_, c)| (c.x - axis) * (center.x - axis) < 0.0)
            .map(|(o, c)| (o, (c - goal).len()))
            .filter(|&(_, d)| d < width * 0.25)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(o, _)| o)
    }

    /// Rehace los huesos de las cejas si alguna capa marcada como ceja no tiene
    /// uno de su lado. Devuelve `true` si cambió algo.
    pub fn sync_brow_bones(&mut self, rects: &[(u32, V2, V2)]) -> bool {
        let brows: Vec<u32> = rects.iter().map(|r| r.0).filter(|&id| self.effective(id).0 == Role::Brow).collect();
        let fine = brows.iter().all(|&id| {
            let side = self.screen_side(id, rects);
            self.bones.iter().any(|b| {
                b.kind == BoneKind::Brow
                    && self.bone_moves(b, id)
                    && brows.iter().filter(|&&o| self.bone_moves(b, o)).all(|&o| self.screen_side(o, rects) == side)
            })
        });
        if fine {
            return false;
        }
        let fresh = self.auto_bones(rects).into_iter().filter(|b| b.kind == BoneKind::Brow);
        let fresh: Vec<Bone> = fresh.collect();
        self.bones.retain(|b| b.kind != BoneKind::Brow);
        self.bones.extend(fresh);
        true
    }

    /// Crea expresiones básicas para las cejas y la boca marcadas.
    /// `sizes` es el tamaño del dibujo de cada capa. Devuelve cuántas creó.
    pub fn add_preset_expressions(&mut self, sizes: &[(u32, V2)], rects: &[(u32, V2, V2)]) -> usize {
        let table = [
            ("Alegría", None, Preset::Smile),
            ("Enojo", Some(Preset::BrowAngry), Preset::Frown),
            ("Tristeza", Some(Preset::BrowSad), Preset::Frown),
            ("Sorpresa", Some(Preset::BrowSurprise), Preset::Round),
            ("Miedo", Some(Preset::BrowFear), Preset::Wavy),
        ];
        let mut added = 0;
        for (name, brow, mouth) in table {
            if self.expressions.iter().any(|e| e.name == name) {
                continue;
            }
            let mut e = Expression { name: name.into(), ..Expression::default() };
            for &(id, size) in sizes {
                let (role, side) = (self.effective(id).0, self.screen_side(id, rects));
                let side = if role == Role::Brow { side } else { Side::Both };
                let preset = match role {
                    Role::Brow => brow,
                    Role::MouthClosed => Some(mouth),
                    _ => None,
                };
                if let Some(p) = preset {
                    e.pose_mut(id).warp = p.warp(side, size, 1.0);
                }
            }
            if !e.poses.is_empty() {
                self.expressions.push(e);
                added += 1;
            }
        }
        added
    }
}

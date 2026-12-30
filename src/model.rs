use crate::trf;
use crate::math::{mirror, v2, V2, Xf};
use crate::rig::{Bone, Transient, LIVE};

/// Una imagen importada. `psd_layer` indica qué capa de un PSD es.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceRef {
    pub path: String,
    pub psd_layer: Option<usize>,
}

/// Parte del cuerpo que representa una capa en la animación.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    None,
    EyeOpen,
    EyeClosed,
    Pupil,
    MouthClosed,
    MouthOpen,
    EyeHalf1,
    EyeHalf2,
    Chest,
    Face,
    Brow,
    Nose,
    Ear,
    HairFront,
    HairBack,
    Neck,
    Torso,
    Arm,
    Hand,
    TeethTop,
    TeethBottom,
    Tongue,
    /// Cara que no abre la mandíbula.
    FaceStill,
    // Pelo y accesorios (0.15): se añaden siempre al final.
    HairBangs,
    HairSideBangs,
    HairShine,
    HairPonytail,
    HairAhoge,
    HairTop,
    HairSides,
    HairAsym,
    AccHead,
    AccFace,
    AccEar,
    AccNeck,
    AccBody,
}

/// Formas de boca y cuánto baja la mandíbula con cada una.
/// El orden fija los números del archivo de proyecto: añadir solo al final.
pub const SHAPES: [(&str, f32); 8] =
    [("A", 1.0), ("E", 0.55), ("I", 0.3), ("O", 0.8), ("U", 0.4), ("M B P", 0.0), ("F V", 0.15), ("S T", 0.2)];
/// La que corresponde a la boca abierta sin más datos.
pub const SHAPE_A: u8 = 0;

/// Aspecto de la boca para un sonido: otro dibujo, una deformación o ambos.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct MouthShape {
    pub kind: u8,
    pub image: Option<usize>,
    pub warp: Vec<V2>,
}

/// De dónde sale la máscara de una capa.
#[derive(Clone, Debug, PartialEq)]
pub enum Mask {
    /// Otra capa o un grupo.
    Layer(u32),
    /// Un archivo importado.
    File(usize),
    /// Contornos dibujados a mano, en coordenadas de la imagen.
    Draw(Vec<Vec<V2>>),
}

/// Lado de un ojo, tal como se ve en pantalla.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Both,
    Left,
    Right,
}

impl Side {
    pub const ALL: [Side; 3] = [Side::Left, Side::Right, Side::Both];

    pub fn eye_name(self) -> &'static str {
        match self {
            Side::Both => "Ambos ojos",
            Side::Left => "Ojo izquierdo",
            Side::Right => "Ojo derecho",
        }
    }
}

impl Role {
    /// El orden fija los números del archivo de proyecto: añadir solo al final.
    pub const ALL: [Role; 36] = [
        Role::None,
        Role::EyeOpen,
        Role::EyeClosed,
        Role::Pupil,
        Role::MouthClosed,
        Role::MouthOpen,
        Role::EyeHalf1,
        Role::EyeHalf2,
        Role::Chest,
        Role::Face,
        Role::Brow,
        Role::Nose,
        Role::Ear,
        Role::HairFront,
        Role::HairBack,
        Role::Neck,
        Role::Torso,
        Role::Arm,
        Role::Hand,
        Role::TeethTop,
        Role::TeethBottom,
        Role::Tongue,
        Role::FaceStill,
        Role::HairBangs,
        Role::HairSideBangs,
        Role::HairShine,
        Role::HairPonytail,
        Role::HairAhoge,
        Role::HairTop,
        Role::HairSides,
        Role::HairAsym,
        Role::AccHead,
        Role::AccFace,
        Role::AccEar,
        Role::AccNeck,
        Role::AccBody,
    ];
    /// Partes de un ojo, en el orden en que se muestran.
    pub const EYE: [Role; 5] = [Role::EyeOpen, Role::EyeHalf1, Role::EyeHalf2, Role::EyeClosed, Role::Pupil];

    pub fn name(self) -> &'static str {
        match self {
            Role::None => "Ninguna",
            Role::EyeOpen => "Abierto",
            Role::EyeHalf1 => "Intermedio 1",
            Role::EyeHalf2 => "Intermedio 2",
            Role::EyeClosed => "Cerrado",
            Role::Pupil => "Pupila",
            Role::MouthClosed => "Boca cerrada",
            Role::MouthOpen => "Boca abierta",
            Role::Chest => "Pecho (respira)",
            Role::Face => "Cara (mandíbula)",
            Role::FaceStill => "Cara (sin mandíbula)",
            Role::Brow => "Ceja",
            Role::Nose => "Nariz",
            Role::Ear => "Oreja",
            Role::HairFront => "Pelo delantero",
            Role::HairBack => "Pelo trasero",
            Role::Neck => "Cuello",
            Role::Torso => "Torso",
            Role::Arm => "Brazo",
            Role::Hand => "Mano",
            Role::TeethTop => "Dientes superiores",
            Role::TeethBottom => "Dientes inferiores",
            Role::Tongue => "Lengua",
            Role::HairBangs => "Flequillo",
            Role::HairSideBangs => "Flequillo lateral",
            Role::HairShine => "Brillo del pelo",
            Role::HairPonytail => "Coleta",
            Role::HairAhoge => "Ahoge",
            Role::HairTop => "Pelo superior",
            Role::HairSides => "Pelo lateral",
            Role::HairAsym => "Mechón asimétrico",
            Role::AccHead => "Accesorio de cabeza",
            Role::AccFace => "Accesorio de cara",
            Role::AccEar => "Pendiente / auricular",
            Role::AccNeck => "Accesorio de cuello",
            Role::AccBody => "Accesorio de cuerpo",
        }
    }

    /// Cualquier parte del pelo.
    pub fn is_hair(self) -> bool {
        matches!(
            self,
            Role::HairFront
                | Role::HairBack
                | Role::HairBangs
                | Role::HairSideBangs
                | Role::HairShine
                | Role::HairPonytail
                | Role::HairAhoge
                | Role::HairTop
                | Role::HairSides
                | Role::HairAsym
        )
    }

    /// Un accesorio se mueve con la capa de pelo (o de cuerpo) a la que va unido.
    pub fn is_accessory(self) -> bool {
        matches!(self, Role::AccHead | Role::AccFace | Role::AccEar | Role::AccNeck | Role::AccBody)
    }

    /// ¿Hay una de cada lado?
    pub fn is_sided(self) -> bool {
        self.is_eye() || matches!(
                self,
                Role::Brow
                    | Role::Ear
                    | Role::Arm
                    | Role::Hand
                    | Role::HairSideBangs
                    | Role::HairPonytail
                    | Role::HairSides
                    | Role::AccEar
            )
    }

    pub fn is_eye(self) -> bool {
        Role::EYE.contains(&self)
    }

    /// Cara, mueva o no la mandíbula: sirve para medir su centro y su ancho.
    pub fn is_face(self) -> bool {
        matches!(self, Role::Face | Role::FaceStill)
    }

    /// Las partes de una misma familia se agrupan.
    pub fn family(self) -> Option<u8> {
        match self {
            Role::MouthClosed | Role::MouthOpen => Some(1),
            r if r.is_eye() => Some(0),
            _ => None,
        }
    }
}

/// Estado de la cara en un instante.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Face {
    pub mouth_open: bool,
    /// Forma de boca elegida (índice en `SHAPES`).
    pub shape: Option<u8>,
    /// Cierre de cada ojo: 0 abierto, 1 cerrado.
    pub left: f32,
    pub right: f32,
}

impl Face {
    /// Forma que toca mostrar; `None` es la boca en reposo.
    pub fn viseme(&self) -> Option<u8> {
        self.shape.or(self.mouth_open.then_some(SHAPE_A))
    }

    /// Cuánto debe bajar la mandíbula, de 0 a 1.
    pub fn openness(&self) -> f32 {
        self.viseme().and_then(|v| SHAPES.get(v as usize)).map_or(0.0, |s| s.1)
    }

    pub fn closure(&self, side: Side) -> f32 {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
            Side::Both => self.left.min(self.right),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Physics {
    pub stiffness: f32,
    pub damping: f32,
    pub gravity: f32,
    pub speed: f32,
    /// Fuerza del viento, de 0 a 100 (ráfagas horizontales).
    pub wind: f32,
    /// Cuánto cuesta moverlo (0 = nada, 1 = muy pesado).
    pub inertia: f32,
    /// Puntos de los que cuelga: (anclaje fijo, extremo libre), en coordenadas de la imagen.
    pub points: Vec<(V2, V2)>,
    /// Zonas inmunes a las físicas: (centro, radio) en coordenadas de la imagen.
    pub frozen: Vec<(V2, f32)>,
    /// Zonas inmunes dibujadas a mano (polígonos en coordenadas de la imagen).
    pub frozen_poly: Vec<Vec<V2>>,
}

impl Default for Physics {
    fn default() -> Self {
        Physics { stiffness: 0.0, damping: 0.1, gravity: 2500.0, speed: 1.0, wind: 0.0, inertia: 0.0, points: Vec::new(), frozen: Vec::new(), frozen_poly: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub id: u32,
    pub name: String,
    pub is_group: bool,
    /// Carpeta que la contiene.
    pub group: Option<u32>,
    /// Capa a la que está vinculada (articulación).
    pub parent: Option<u32>,
    pub visible: bool,
    pub opacity: f32,
    /// Índices en la lista de imágenes: [frente, 3/4]
    pub images: [Option<usize>; 2],
    pub pos: V2,
    pub pivot: V2,
    pub rot: f32,
    pub scale: f32,
    /// Ancho y alto respecto del tamaño, para escalar un solo eje.
    pub stretch: V2,
    /// Cadena de puntos en coordenadas de la imagen: reposo y pose.
    pub rest: Vec<V2>,
    pub pose: Vec<V2>,
    pub physics: Option<Physics>,
    /// Contorno de la zona recortada con la pluma; vacío = imagen completa.
    pub clip: Vec<V2>,
    /// Capa de la que se sacó esta zona.
    pub zone_of: Option<u32>,
    /// Si es verdadero, la zona desaparece de la capa original.
    pub cut: bool,
    pub role: Role,
    pub side: Side,
    pub flip_x: bool,
    pub flip_y: bool,
    /// Desplazamientos de la rejilla de deformación (vacío = sin deformar).
    pub warp: Vec<V2>,
    /// Intensidad de la respiración o de la mandíbula; 0 = normal.
    pub range: f32,
    /// Baja junto con la mandíbula (dientes inferiores, lengua).
    pub jaw_follow: bool,
    /// Zona segura de la pupila: (centro respecto de su reposo, semiejes, giro).
    pub safe: Option<(V2, V2, f32)>,
    /// Contorno de la mandíbula dibujado sobre la cara; vacío = automático.
    pub jaw_area: Vec<V2>,
    pub mask: Option<Mask>,
    pub mask_invert: bool,
    pub shapes: Vec<MouthShape>,
    /// La cadena cae con gravedad (muñeco de trapo) en lugar de quedarse rígida.
    pub chain_phys: bool,
    /// La cadena se usa como huesos faciales: cada punto es fijo o se mueve con el rastreo.
    pub chain_face: bool,
    /// Por punto de la cadena: qué medida del rastreo lo mueve (0 = fijo, 1.. = canal) y hasta dónde llega.
    pub chain_drive: Vec<(u8, V2)>,
    /// Hasta dónde llega la influencia de la cadena, en píxeles de la imagen; 0 = toda la capa.
    pub chain_reach: f32,
    /// Aparece en la lista de máscaras para aplicarla a otras capas.
    pub is_mask: bool,
    /// Píxeles de la imagen que se han borrado (fondo quitado), sin tocar el archivo.
    pub erased: Option<crate::magic::Erased>,
    /// Divisiones de la malla (columnas, filas); 0 = automática.
    pub grid: [u8; 2],
    /// Tinte que multiplica los colores (blanco = sin cambio).
    pub tint: [u8; 3],
    /// Cuánto se tiñe de `color` conservando luces y sombras (0 = nada).
    pub colorize: f32,
    pub color: [u8; 3],
}

impl Physics {
    /// Deforma `shaped` con las cuerdas, salvo dentro de las zonas inmunes.
    pub fn hang(&self, shaped: V2, rest: &[[V2; 3]], live: &[[V2; 3]]) -> V2 {
        let moved = crate::sim::hang(shaped, rest, live);
        if self.frozen.is_empty() && self.frozen_poly.is_empty() {
            return moved;
        }
        let k = crate::sim::immunity(shaped, &self.frozen).min(crate::sim::immunity_poly(shaped, &self.frozen_poly));
        shaped + (moved - shaped) * k
    }

    /// Una cuerda en reposo por cada punto, separadas de la cadena de deformación.
    pub fn ropes(&self) -> Vec<[V2; 3]> {
        self.points.iter().map(|&(a, t)| [a, (a + t) * 0.5, t]).collect()
    }

    /// Añade un punto del que colgar; la punta va hacia abajo si hay sitio.
    pub fn add_point(&mut self, anchor: V2, min: V2, max: V2) {
        let y = if max.y - anchor.y > (max.y - min.y) * 0.1 { max.y } else { min.y };
        self.points.push((anchor, v2(anchor.x, y)));
    }

    /// `n` puntos de anclaje repartidos por el borde superior de la capa (cada uno
    /// con su cuerda hacia abajo), o por el inferior si `from_bottom`: la pieza
    /// cuelga (o crece) de varios sitios a la vez.
    pub fn spread(&mut self, n: usize, min: V2, max: V2, from_bottom: bool) {
        let n = n.clamp(1, 12);
        self.points.clear();
        // Desde la base, la cuerda sube: el anclaje abajo y la punta libre arriba.
        let (root, tip) = if from_bottom {
            (max.y - (max.y - min.y) * 0.03, min.y)
        } else {
            (min.y + (max.y - min.y) * 0.03, max.y)
        };
        for i in 0..n {
            let t = if n == 1 { 0.5 } else { 0.08 + 0.84 * i as f32 / (n - 1) as f32 };
            let x = min.x + (max.x - min.x) * t;
            self.points.push((v2(x, root), v2(x, tip)));
        }
    }

    pub fn hanging(anchor: V2, min: V2, max: V2) -> Physics {
        let mut p = Physics::default();
        p.add_point(anchor, min, max);
        p
    }
}

impl MouthShape {
    /// Sin dibujo ni deformación: igual que la capa en reposo.
    pub fn is_empty(&self) -> bool {
        self.image.is_none() && self.warp.iter().all(|d| *d == V2::default())
    }
}

impl Layer {
    pub fn shape(&self, kind: u8) -> Option<&MouthShape> {
        self.shapes.iter().find(|s| s.kind == kind)
    }

    pub fn shape_mut(&mut self, kind: u8) -> &mut MouthShape {
        let i = match self.shapes.iter().position(|s| s.kind == kind) {
            Some(i) => i,
            None => {
                self.shapes.push(MouthShape { kind, ..MouthShape::default() });
                self.shapes.len() - 1
            }
        };
        &mut self.shapes[i]
    }

    pub fn flip(&self) -> V2 {
        v2(if self.flip_x { -self.stretch.x } else { self.stretch.x }, if self.flip_y { -self.stretch.y } else { self.stretch.y })
    }

    pub fn local(&self) -> Xf {
        self.local_with(&Pose::default())
    }

    /// Transformación respecto de su soporte, con los cambios de una expresión.
    pub fn local_with(&self, pose: &Pose) -> Xf {
        let (rot, scale, flip) = (self.rot + pose.rot, self.scale * pose.scale, mirror(self.flip(), pose.stretch));
        let t = self.pos + pose.pos + self.pivot - mirror(self.pivot, flip).rot(rot) * scale;
        Xf { t, rot, scale, flip }
    }

    /// Mueve el punto de anclaje sin mover la imagen.
    pub fn set_pivot(&mut self, q: V2) {
        let d = mirror(q - self.pivot, self.flip()).rot(self.rot) * self.scale;
        self.pos = self.pos + self.pivot - q + d;
        self.pivot = q;
    }

    /// Refleja sin desplazar el punto de anclaje ni cambiar el giro.
    pub fn set_flip(&mut self, x: bool, y: bool) {
        (self.flip_x, self.flip_y) = (x, y);
    }
}

/// Cambios que una expresión aplica a una capa.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub pos: V2,
    pub rot: f32,
    /// Multiplicador.
    pub scale: f32,
    /// Multiplicador de ancho y alto.
    pub stretch: V2,
    pub visible: Option<bool>,
    /// Se suma a la deformación de la capa.
    pub warp: Vec<V2>,
}

impl Default for Pose {
    fn default() -> Self {
        Pose { pos: V2::default(), rot: 0.0, scale: 1.0, stretch: v2(1.0, 1.0), visible: None, warp: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Expression {
    pub name: String,
    /// Código de tecla (0 = sin asignar) y modificadores; ver `keys`.
    pub key: u8,
    pub mods: u8,
    pub poses: Vec<(u32, Pose)>,
    /// Variación que usa para cada capa o grupo preparado: (raíz, índice en `Model::variations`).
    pub variants: Vec<(u32, usize)>,
}

impl Expression {
    pub fn pose(&self, id: u32) -> Option<&Pose> {
        self.poses.iter().find(|p| p.0 == id).map(|p| &p.1)
    }

    pub fn pose_mut(&mut self, id: u32) -> &mut Pose {
        let i = match self.poses.iter().position(|p| p.0 == id) {
            Some(i) => i,
            None => {
                self.poses.push((id, Pose::default()));
                self.poses.len() - 1
            }
        };
        &mut self.poses[i].1
    }
}

/// Expresiones activas: (índice, peso de 0 a 1).
pub type Blend = [(usize, f32)];

/// Las variaciones se mezclan con las expresiones usando índices a partir de aquí.
pub const VAR0: usize = usize::MAX / 2;

/// Para qué se usa una variación.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VarUse {
    #[default]
    None,
    /// Una expresión facial (se crea una expresión con su nombre).
    Face,
    /// Un paso de una parte del cuerpo que cambia por fases (ojo abierto, entrecerrado, cerrado).
    Phase,
}

impl VarUse {
    pub fn code(self) -> u8 {
        match self {
            VarUse::None => 0,
            VarUse::Face => 1,
            VarUse::Phase => 2,
        }
    }

    pub fn from_code(n: u8) -> VarUse {
        match n {
            1 => VarUse::Face,
            2 => VarUse::Phase,
            _ => VarUse::None,
        }
    }
}

/// Tipo de expresión de una variación: se activa sola con el rastreo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VarKind {
    #[default]
    None,
    MouthOpen,
    MouthClosed,
    VowelA,
    VowelE,
    VowelI,
    VowelO,
    VowelU,
    Smile,
    Sad,
    BrowsUp,
    BrowsDown,
}

impl VarKind {
    pub const ALL: [VarKind; 12] = [
        VarKind::None,
        VarKind::MouthOpen,
        VarKind::MouthClosed,
        VarKind::VowelA,
        VarKind::VowelE,
        VarKind::VowelI,
        VarKind::VowelO,
        VarKind::VowelU,
        VarKind::Smile,
        VarKind::Sad,
        VarKind::BrowsUp,
        VarKind::BrowsDown,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VarKind::None => "Ninguno (solo con tecla)",
            VarKind::MouthOpen => "Boca abierta",
            VarKind::MouthClosed => "Boca cerrada",
            VarKind::VowelA => "Boca «A»",
            VarKind::VowelE => "Boca «E»",
            VarKind::VowelI => "Boca «I»",
            VarKind::VowelO => "Boca «O»",
            VarKind::VowelU => "Boca «U»",
            VarKind::Smile => "Sonrisa",
            VarKind::Sad => "Tristeza",
            VarKind::BrowsUp => "Cejas arriba",
            VarKind::BrowsDown => "Cejas abajo",
        }
    }

    pub fn code(self) -> u8 {
        Self::ALL.iter().position(|&k| k == self).unwrap_or(0) as u8
    }

    pub fn from_code(n: u8) -> VarKind {
        Self::ALL.get(n as usize).copied().unwrap_or_default()
    }

    /// ¿Tiene sentido para una parte con estos roles? Sin roles conocidos, todos.
    pub fn fits(self, roles: &[Role]) -> bool {
        if self == VarKind::None {
            return true;
        }
        let mouth = roles.iter().any(|r| matches!(r, Role::MouthClosed | Role::MouthOpen | Role::TeethTop | Role::TeethBottom | Role::Tongue));
        let brow = roles.contains(&Role::Brow);
        let eye = roles.iter().any(|r| r.is_eye());
        if !(mouth || brow || eye) {
            return true;
        }
        match self {
            VarKind::MouthOpen | VarKind::MouthClosed | VarKind::VowelA | VarKind::VowelE | VarKind::VowelI | VarKind::VowelO | VarKind::VowelU => mouth,
            VarKind::BrowsUp | VarKind::BrowsDown => brow,
            VarKind::Smile | VarKind::Sad => true,
            VarKind::None => true,
        }
    }

    /// Cuánto se activa (0 a 1) con lo que hace la cara ahora.
    pub fn weight(self, c: &crate::tracking::Controls) -> f32 {
        let ramp = |x: f32, lo: f32, hi: f32| if x.is_finite() { ((x - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.0 };
        let vowel = |i: u8| if c.shape == Some(i) { 1.0 } else { 0.0 };
        match self {
            VarKind::None => 0.0,
            VarKind::MouthOpen => ramp(c.mouth, 0.25, 0.6),
            VarKind::MouthClosed => 1.0 - ramp(c.mouth, 0.1, 0.25),
            VarKind::VowelA => vowel(0),
            VarKind::VowelE => vowel(1),
            VarKind::VowelI => vowel(2),
            VarKind::VowelO => vowel(3),
            VarKind::VowelU => vowel(4),
            VarKind::Smile => ramp(c.smile, 0.15, 0.6),
            VarKind::Sad => ramp(-c.smile, 0.15, 0.6),
            VarKind::BrowsUp => ramp((c.brows[0] + c.brows[1]) * 0.5, 0.2, 0.7),
            VarKind::BrowsDown => ramp(-(c.brows[0] + c.brows[1]) * 0.5, 0.2, 0.7),
        }
    }
}

/// Una versión con nombre de una capa o grupo: posiciones, escala, visibilidad...
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Variation {
    /// Capa o grupo preparado al que pertenece.
    pub root: u32,
    /// Para qué sirve; sin elegir no se puede mostrar como capa nueva.
    pub function: VarUse,
    /// Con qué gesto se activa sola (solo para expresiones faciales).
    pub kind: VarKind,
    /// Su nombre y sus cambios (la tecla no se usa).
    pub expr: Expression,
}

/// Grupos plegados en la lista de capas. No cuenta como cambio del modelo.
#[derive(Clone, Debug, Default)]
pub struct Folded(pub Vec<u32>);

impl PartialEq for Folded {
    fn eq(&self, _: &Folded) -> bool {
        true
    }
}

/// La lista va de adelante (índice 0) hacia atrás.
/// Une las fases de un elemento (la base y sus variaciones «por fases») a una medida
/// del rastreo: las fases se reparten a partes iguales de 0 a 1 y se mezclan las vecinas.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Param {
    pub root: u32,
    pub channel: crate::tracking::Channel,
    pub invert: bool,
}

/// Pesos de las fases (0 = base) para un valor de 0 a 1: (fase, peso) de las dos vecinas.
pub fn phase_weights(count: usize, value: f32) -> Vec<(usize, f32)> {
    if count < 2 {
        return Vec::new();
    }
    let x = value.clamp(0.0, 1.0) * (count - 1) as f32;
    let a = (x.floor() as usize).min(count - 2);
    let t = x - a as f32;
    vec![(a, 1.0 - t), (a + 1, t)]
}

/// Ajustes finos del rastreo que antes estaban fijos en el programa.
#[derive(Clone, Debug, PartialEq)]
pub struct Tuning {
    /// Cuánto siguen a la cabeza el cuello, el torso y los accesorios.
    pub neck: f32,
    pub torso: f32,
    pub acc_neck: f32,
    pub acc_body: f32,
    /// Fuerza del cabeceo sobre las partes de la cara.
    pub nod: f32,
    /// Fuerza con la que la sonrisa curva la boca.
    pub smile: f32,
    /// Multiplicador de profundidad: nariz, ojos, cejas, boca, pelo, orejas y accesorios.
    pub part: [f32; 6],
}

impl Default for Tuning {
    fn default() -> Tuning {
        Tuning { neck: 1.0, torso: 0.25, acc_neck: 0.5, acc_body: 0.12, nod: 0.6, smile: 0.8, part: [1.0; 6] }
    }
}

/// Contorno (o sombra) alrededor de todo el modelo.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub on: bool,
    /// Grosor, en unidades del modelo.
    pub width: f32,
    pub color: [u8; 3],
    /// Opacidad, de 0 a 1.
    pub alpha: f32,
    /// Desplazamiento (sombra), en unidades del modelo.
    pub dx: f32,
    pub dy: f32,
}

impl Default for Outline {
    fn default() -> Outline {
        Outline { on: true, width: 10.0, color: [255, 255, 255], alpha: 1.0, dx: 0.0, dy: 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Model {
    /// Contornos de todo el modelo; el primero queda más cerca de él.
    pub outlines: Vec<Outline>,
    pub layers: Vec<Layer>,
    pub expressions: Vec<Expression>,
    /// Ajustes de la vista 3/4 hechos por el usuario.
    pub turn: Expression,
    pub bones: Vec<Bone>,
    /// Capas o grupos preparados para variaciones.
    pub prepared: Vec<u32>,
    /// Capas que ningún hueso mueve.
    pub no_bones: Vec<u32>,
    /// Cuánto se aplana el efecto de profundidad al girar y cabecear (0 = normal, 1 = nada).
    pub flat: f32,
    pub tune: Tuning,
    /// Cuánto se quedan quietos los costados de cada parte al cabecear (0 = se mueve entera, 1 = los bordes no se mueven).
    pub anchor: f32,
    /// Pupilas que se ocultan bajo los párpados: (pupila, párpado de arriba, párpado de abajo).
    pub lids: Vec<(u32, Option<u32>, Option<u32>)>,
    pub variations: Vec<Variation>,
    /// Elementos cuyas fases se mezclan según una medida del rastreo.
    pub params: Vec<Param>,
    /// Variación mostrada de cada raíz: (raíz, índice).
    pub var_active: Vec<(u32, usize)>,
    pub live: Transient,
    pub folded: Folded,
    pub next_id: u32,
}

impl Model {
    pub fn index(&self, id: u32) -> Option<usize> {
        self.layers.iter().position(|l| l.id == id)
    }
    pub fn get(&self, id: u32) -> Option<&Layer> {
        self.layers.iter().find(|l| l.id == id)
    }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|l| l.id == id)
    }

    pub fn add(&mut self, name: &str, is_group: bool) -> u32 {
        self.next_id += 1;
        let id = self.next_id;
        self.layers.insert(0, Layer {
            id,
            name: name.to_string(),
            is_group,
            group: None,
            parent: None,
            visible: true,
            opacity: 1.0,
            images: [None, None],
            pos: v2(0.0, 0.0),
            pivot: v2(0.0, 0.0),
            rot: 0.0,
            scale: 1.0,
            stretch: v2(1.0, 1.0),
            rest: Vec::new(),
            pose: Vec::new(),
            physics: None,
            clip: Vec::new(),
            zone_of: None,
            cut: false,
            role: Role::None,
            side: Side::Both,
            flip_x: false,
            flip_y: false,
            warp: Vec::new(),
            range: 0.0,
            jaw_follow: false,
            safe: None,
            jaw_area: Vec::new(),
            mask: None,
            mask_invert: false,
            shapes: Vec::new(),
            chain_phys: false,
            chain_face: false,
            chain_drive: Vec::new(),
            chain_reach: 0.0,
            is_mask: false,
            erased: None,
            grid: [0, 0],
            tint: [255, 255, 255],
            colorize: 0.0,
            color: [255, 120, 120],
        });
        id
    }

    // ---------- variaciones ----------

    pub fn prepare_variations(&mut self, root: u32) {
        if self.get(root).is_some() && !self.prepared.contains(&root) {
            self.prepared.push(root);
        }
    }

    /// Quita la preparación y todas las variaciones de esa raíz.
    pub fn unprepare_variations(&mut self, root: u32) {
        while let Some(k) = self.variations.iter().position(|v| v.root == root) {
            self.remove_variation(k);
        }
        self.prepared.retain(|&r| r != root);
        self.var_active.retain(|a| a.0 != root);
        self.params.retain(|p| p.root != root);
    }

    /// Índices de las variaciones de una raíz.
    pub fn variations_of(&self, root: u32) -> Vec<usize> {
        (0..self.variations.len()).filter(|&k| self.variations[k].root == root).collect()
    }

    pub fn active_variation(&self, root: u32) -> Option<usize> {
        self.var_active.iter().find(|a| a.0 == root).map(|a| a.1)
    }

    pub fn set_active_variation(&mut self, root: u32, k: Option<usize>) {
        self.var_active.retain(|a| a.0 != root);
        if let Some(k) = k.filter(|&k| self.variations.get(k).is_some_and(|v| v.root == root)) {
            self.var_active.push((root, k));
        }
    }

    /// Crea una variación nueva, copia de `from` si se indica; devuelve su índice.
    pub fn add_variation(&mut self, root: u32, name: &str, from: Option<usize>) -> usize {
        let mut expr = from.and_then(|k| self.variations.get(k)).map(|v| v.expr.clone()).unwrap_or_default();
        expr.name = name.to_string();
        (expr.key, expr.mods) = (0, 0);
        self.variations.push(Variation { root, function: VarUse::None, kind: VarKind::None, expr });
        self.variations.len() - 1
    }

    /// Elige para qué sirve la variación.
    pub fn set_variation_use(&mut self, k: usize, function: VarUse) {
        if let Some(v) = self.variations.get_mut(k) {
            v.function = function;
            if function != VarUse::Face {
                v.kind = VarKind::None;
            }
        }
    }

    /// Crea (o reutiliza) una expresión con el nombre de la variación que la elige.
    pub fn expression_for_variation(&mut self, k: usize) -> Option<usize> {
        let name = self.variations.get(k)?.expr.name.clone();
        let at = match self.expressions.iter().position(|e| e.name == name) {
            Some(i) => i,
            None => {
                self.expressions.push(Expression { name, ..Expression::default() });
                self.expressions.len() - 1
            }
        };
        self.assign_variation_to_expression(k, at).then_some(at)
    }

    /// Guarda la variación en una expresión ya creada, en lugar de la que esa
    /// expresión usaba para el mismo elemento.
    pub fn assign_variation_to_expression(&mut self, k: usize, e: usize) -> bool {
        let Some(root) = self.variations.get(k).map(|v| v.root) else { return false };
        let Some(ex) = self.expressions.get_mut(e) else { return false };
        ex.variants.retain(|v| v.0 != root);
        ex.variants.push((root, k));
        true
    }

    /// Expresiones que usan la variación.
    pub fn expressions_using(&self, k: usize) -> Vec<usize> {
        (0..self.expressions.len()).filter(|&e| self.expressions[e].variants.iter().any(|v| v.1 == k)).collect()
    }

    /// Posición de la variación entre las fases de su elemento (la base es la fase 1).
    pub fn phase_of(&self, k: usize) -> Option<(usize, usize)> {
        let v = self.variations.get(k).filter(|v| v.function == VarUse::Phase)?;
        let phases: Vec<usize> =
            (0..self.variations.len()).filter(|&i| self.variations[i].root == v.root && self.variations[i].function == VarUse::Phase).collect();
        Some((phases.iter().position(|&i| i == k)? + 2, phases.len() + 1))
    }

    pub fn remove_variation(&mut self, k: usize) {
        if k >= self.variations.len() {
            return;
        }
        self.variations.remove(k);
        let shift = |i: usize| if i > k { Some(i - 1) } else if i == k { None } else { Some(i) };
        self.var_active = self.var_active.iter().filter_map(|&(r, i)| Some((r, shift(i)?))).collect();
        for e in &mut self.expressions {
            e.variants = e.variants.iter().filter_map(|&(r, i)| Some((r, shift(i)?))).collect();
        }
    }

    /// Variaciones que se aplican ahora: la activa de cada raíz, salvo donde una
    /// expresión activa elige otra (en proporción a su peso).
    pub fn variation_blend(&self, expressions: &Blend) -> Vec<(usize, f32)> {
        self.variation_blend_live(expressions, None)
    }

    /// Variaciones por fases de un elemento, en orden (la base no cuenta).
    pub fn phases_of(&self, root: u32) -> Vec<usize> {
        (0..self.variations.len()).filter(|&i| self.variations[i].root == root && self.variations[i].function == VarUse::Phase).collect()
    }

    /// Como `variation_blend`; con el rastreo en marcha, los elementos con parámetro
    /// mezclan sus fases según la medida a la que están atados.
    pub fn variation_blend_live(&self, expressions: &Blend, live: Option<&crate::tracking::Controls>) -> Vec<(usize, f32)> {
        let mut out = Vec::new();
        for &root in &self.prepared {
            // Una expresión activa que elige otra variación manda sobre el rastreo.
            let overridden = expressions.iter().any(|&(e, w)| {
                w > 0.0 && self.expressions.get(e).is_some_and(|x| x.variants.iter().any(|v| v.0 == root))
            });
            if let (Some(c), false) = (live, overridden) {
                let kinds: Vec<(usize, f32)> = (0..self.variations.len())
                    .filter(|&k| self.variations[k].root == root && self.variations[k].kind != VarKind::None)
                    .map(|k| (VAR0 + k, self.variations[k].kind.weight(c)))
                    .filter(|x| x.1 > 0.0)
                    .collect();
                if !kinds.is_empty() && !self.params.iter().any(|p| p.root == root) {
                    let keep = kinds.iter().fold(1.0_f32, |a, x| a * (1.0 - x.1.min(1.0)));
                    if let Some(a) = self.active_variation(root).filter(|_| keep > 0.0) {
                        out.push((VAR0 + a, keep));
                    }
                    out.extend(kinds);
                    continue;
                }
            }
            if let (Some(c), Some(p)) = (live, self.params.iter().find(|p| p.root == root)) {
                let phases = self.phases_of(root);
                let raw = p.channel.read(c);
                let value = if p.invert { 1.0 - raw } else { raw };
                if !overridden {
                    for (phase, w) in phase_weights(phases.len() + 1, value) {
                        if phase > 0 && w > 0.0 {
                            out.push((VAR0 + phases[phase - 1], w));
                        }
                    }
                    continue;
                }
            }
            let mut keep = 1.0_f32;
            let mut chosen = Vec::new();
            for &(e, w) in expressions {
                if e >= self.expressions.len() || w <= 0.0 {
                    continue;
                }
                let pick = self.expressions[e].variants.iter().find(|v| v.0 == root).map(|v| v.1);
                if let Some(k) = pick.filter(|&k| self.variations.get(k).is_some_and(|v| v.root == root)) {
                    chosen.push((VAR0 + k, w));
                    keep *= 1.0 - w.min(1.0);
                }
            }
            if let Some(a) = self.active_variation(root).filter(|_| keep > 0.0) {
                out.push((VAR0 + a, keep));
            }
            out.extend(chosen);
        }
        out
    }

    fn driver(l: &Layer) -> Option<u32> {
        l.parent.or(l.group)
    }

    /// Cambios combinados de las expresiones activas sobre una capa.
    pub fn pose_of(&self, id: u32, blend: &Blend) -> Pose {
        let mut out = Pose::default();
        for &(e, w) in blend {
            let source = if e == LIVE {
                Some(&self.live.0)
            } else if e >= VAR0 {
                self.variations.get(e - VAR0).map(|v| &v.expr)
            } else {
                self.expressions.get(e)
            };
            let Some(p) = source.and_then(|x| x.pose(id)) else { continue };
            out.pos = out.pos + p.pos * w;
            out.rot += p.rot * w;
            out.scale *= 1.0 + (p.scale - 1.0) * w;
            out.stretch.x *= 1.0 + (p.stretch.x - 1.0) * w;
            out.stretch.y *= 1.0 + (p.stretch.y - 1.0) * w;
            if !p.warp.is_empty() {
                out.warp.resize(p.warp.len().max(out.warp.len()), V2::default());
                for (o, d) in out.warp.iter_mut().zip(&p.warp) {
                    *o = *o + *d * w;
                }
            }
            if w > 0.5 && p.visible.is_some() {
                out.visible = p.visible;
            }
        }
        out
    }

    /// Deformación total de una capa: la propia más la de las expresiones.
    pub fn warp_of(&self, id: u32, blend: &Blend) -> Vec<V2> {
        let mut out = self.pose_of(id, blend).warp;
        if let Some(base) = self.get(id).map(|l| &l.warp) {
            out.resize(base.len().max(out.len()), V2::default());
            for (o, b) in out.iter_mut().zip(base) {
                *o = *o + *b;
            }
        }
        out
    }

    /// Como `warp_of`, sumando la forma de boca activa.
    pub fn warp_with(&self, id: u32, blend: &Blend, shape: Option<u8>) -> Vec<V2> {
        let mut out = self.warp_of(id, blend);
        if let Some(s) = shape.and_then(|k| self.get(id)?.shape(k)) {
            out.resize(s.warp.len().max(out.len()), V2::default());
            for (o, d) in out.iter_mut().zip(&s.warp) {
                *o = *o + *d;
            }
        }
        out
    }

    /// ¿Se mueve con la mandíbula, por sí misma o por lo que la sostiene?
    pub fn follows_jaw(&self, id: u32) -> bool {
        self.layers.iter().any(|l| l.jaw_follow && self.depends_on(id, l.id))
    }

    /// Capas de imagen que forman la máscara `target` (una capa o un grupo).
    pub fn mask_layers(&self, target: u32) -> Vec<u32> {
        self.layers
            .iter()
            .filter(|l| !l.is_group && (l.id == target || self.depends_on_group(l.id, target)))
            .map(|l| l.id)
            .collect()
    }

    /// Descarta las formas de boca vacías, salvo la que se está editando.
    pub fn prune_shapes(&mut self, editing: Option<(u32, u8)>) {
        for l in &mut self.layers {
            let id = l.id;
            l.shapes.retain(|s| !s.is_empty() || editing == Some((id, s.kind)));
        }
    }

    pub fn world(&self, id: u32) -> Xf {
        self.posed_world(id, &[])
    }

    pub fn posed_world(&self, id: u32, blend: &Blend) -> Xf {
        let mut xf = Xf::ID;
        let mut cur = self.get(id);
        let mut guard = 0;
        while let Some(l) = cur {
            xf = l.local_with(&self.pose_of(l.id, blend)).then_inner(&xf);
            cur = Self::driver(l).and_then(|p| self.get(p));
            guard += 1;
            if guard > self.layers.len() {
                break;
            }
        }
        xf
    }

    /// ¿`id` depende (por vínculo o grupo) de `anc`, o es `anc`?
    pub fn depends_on(&self, id: u32, anc: u32) -> bool {
        let mut seen = Vec::new();
        let mut stack = vec![id];
        while let Some(x) = stack.pop() {
            if x == anc {
                return true;
            }
            if seen.contains(&x) {
                continue;
            }
            seen.push(x);
            if let Some(l) = self.get(x) {
                stack.extend(l.parent);
                stack.extend(l.group);
            }
        }
        false
    }

    /// Cambia vínculo y grupo conservando la posición en pantalla.
    pub fn attach(&mut self, id: u32, parent: Option<u32>, group: Option<u32>) -> bool {
        for target in [parent, group].into_iter().flatten() {
            if self.depends_on(target, id) {
                return false;
            }
        }
        let world = self.world(id);
        let Some(l) = self.get_mut(id) else { return false };
        l.parent = parent;
        l.group = group;
        self.place(id, world);
        true
    }

    /// Ajusta posición, giro, escala y reflejo para que la capa quede en `world`.
    fn place(&mut self, id: u32, world: Xf) {
        let support = self.get(id).and_then(Self::driver);
        let base = support.map(|p| self.world(p)).unwrap_or(Xf::ID);
        let Some(l) = self.get_mut(id) else { return };
        l.rot = (world.rot - base.rot) * base.handedness();
        l.scale = world.scale / base.scale;
        let flip = v2(world.flip.x / base.flip.x, world.flip.y / base.flip.y);
        l.set_flip(flip.x < 0.0, flip.y < 0.0);
        l.stretch = v2(flip.x.abs(), flip.y.abs());
        let t = base.inverse(world.t);
        l.pos = t - l.pivot + mirror(l.pivot, flip).rot(l.rot) * l.scale;
    }

    pub fn is_visible(&self, id: u32) -> bool {
        self.visible_in(id, &[])
    }

    pub fn visible_in(&self, id: u32, blend: &Blend) -> bool {
        let mut cur = self.get(id);
        let mut guard = 0;
        while let Some(l) = cur {
            if !self.pose_of(l.id, blend).visible.unwrap_or(l.visible) {
                return false;
            }
            cur = l.group.and_then(|g| self.get(g));
            guard += 1;
            if guard > self.layers.len() {
                break;
            }
        }
        true
    }

    /// Orden de la lista como árbol de grupos: (id, nivel).
    pub fn tree(&self) -> Vec<(u32, usize)> {
        fn walk(m: &Model, group: Option<u32>, depth: usize, out: &mut Vec<(u32, usize)>) {
            for l in m.layers.iter().filter(|l| l.group == group) {
                out.push((l.id, depth));
                if l.is_group {
                    walk(m, Some(l.id), depth + 1, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(self, None, 0, &mut out);
        out
    }

    /// `tree` sin lo que está dentro de un grupo plegado.
    pub fn rows(&self) -> Vec<(u32, usize)> {
        let mut closed: Option<usize> = None;
        let mut out = self.tree();
        out.retain(|&(id, depth)| {
            if closed.is_some_and(|d| depth > d) {
                return false;
            }
            closed = self.folded.0.contains(&id).then_some(depth);
            true
        });
        out
    }

    pub fn toggle_folded(&mut self, id: u32) {
        match self.folded.0.iter().position(|&x| x == id) {
            Some(i) => {
                self.folded.0.remove(i);
            }
            None => self.folded.0.push(id),
        }
    }

    pub fn fold_all(&mut self, fold: bool) {
        self.folded.0 = self.layers.iter().filter(|l| fold && l.is_group).map(|l| l.id).collect();
    }

    /// Oculta las capas dadas; si ya estaban todas ocultas, las muestra.
    pub fn toggle_hidden(&mut self, ids: &[u32]) -> bool {
        let show = ids.iter().all(|&id| self.get(id).is_none_or(|l| !l.visible));
        for &id in ids {
            if let Some(l) = self.get_mut(id) {
                l.visible = show;
            }
        }
        show
    }

    /// La capa o el grupo del que `id` toma su parte del cuerpo.
    pub fn unit(&self, id: u32) -> u32 {
        let mut cur = self.get(id);
        let mut guard = 0;
        while let Some(l) = cur {
            if l.role != Role::None {
                return l.id;
            }
            cur = l.group.and_then(|g| self.get(g));
            guard += 1;
            if guard > self.layers.len() {
                break;
            }
        }
        id
    }

    /// Marca varias capas como una sola parte. Los ojos y la boca se juntan en
    /// un grupo que lleva la marca; el resto se marca una a una.
    pub fn assign_roles(&mut self, ids: &[u32], role: Role, side: Side) -> Option<u32> {
        if ids.len() < 2 || role.family().is_none() {
            for &id in ids {
                self.assign_role(id, role, side);
            }
            return None;
        }
        // Si ya son todo el contenido de un grupo, se marca ese grupo.
        let first = self.get(ids[0]).and_then(|l| l.group);
        let whole = first.filter(|&g| {
            let inside: Vec<u32> = self.layers.iter().filter(|l| l.group == Some(g)).map(|l| l.id).collect();
            inside.len() == ids.len() && inside.iter().all(|i| ids.contains(i))
        });
        let group = match whole {
            Some(g) => g,
            None => self.group(ids)?,
        };
        for &id in ids {
            if let Some(l) = self.get_mut(id) {
                l.role = Role::None;
            }
        }
        if let Some(l) = self.get_mut(group) {
            l.name = match role {
                r if r == Role::MouthClosed || r == Role::MouthOpen => r.name().to_string(),
                r => trf!("{} · {}", side.eye_name(), r.name().to_lowercase()),
            };
        }
        self.assign_role(group, role, side);
        Some(group)
    }

    /// Contornos que hay que quitar de una capa porque son zonas aparte.
    /// El segundo valor indica si el hueco se rellena (partes de sprite).
    pub fn holes(&self, id: u32) -> Vec<(&[V2], bool)> {
        self.layers
            .iter()
            // El pecho no se recorta: deforma la capa original.
            .filter(|l| l.cut && l.zone_of == Some(id) && l.clip.len() > 2 && l.role != Role::Chest)
            .map(|l| (l.clip.as_slice(), l.role != Role::None))
            .collect()
    }

    /// Crea una capa con la zona `clip` de `orig`, unida a ella y en el mismo sitio.
    pub fn add_zone(&mut self, orig: u32, clip: Vec<V2>, anchor: V2) -> Option<u32> {
        let i = self.index(orig)?;
        let mut zone = self.layers[i].clone();
        let n = self.layers.iter().filter(|l| l.zone_of == Some(orig)).count() + 1;
        self.next_id += 1;
        zone.id = self.next_id;
        zone.name = format!("{} zona {n}", zone.name);
        zone.parent = Some(orig);
        zone.pos = v2(0.0, 0.0);
        zone.rot = 0.0;
        zone.scale = 1.0;
        // El volteo y el estirado ya los hereda de la original.
        zone.stretch = v2(1.0, 1.0);
        (zone.flip_x, zone.flip_y) = (false, false);
        zone.pivot = anchor;
        zone.rest.clear();
        zone.pose.clear();
        zone.chain_drive.clear();
        zone.chain_face = false;
        zone.physics = None;
        zone.visible = true;
        zone.clip = clip;
        zone.zone_of = Some(orig);
        zone.cut = true;
        zone.role = Role::None;
        zone.jaw_follow = false;
        zone.safe = None;
        zone.jaw_area.clear();
        zone.mask = None;
        zone.mask_invert = false;
        zone.shapes.clear();
        let id = zone.id;
        self.layers.insert(i, zone);
        Some(id)
    }

    /// Reparte el dibujo de una capa en varias: la original se queda con el
    /// primer contorno y cada uno de los demás pasa a una capa nueva, suelta.
    /// Devuelve las capas, numeradas de izquierda a derecha.
    pub fn split_layer(&mut self, orig: u32, pieces: Vec<Vec<V2>>) -> Vec<u32> {
        let Some(source) = self.get(orig) else { return Vec::new() };
        let (parent, group, role, name) = (source.parent, source.group, source.role, source.name.clone());
        let mut ids = vec![orig];
        let center = |poly: &[V2]| {
            let lo = poly.iter().fold(v2(f32::MAX, f32::MAX), |m, p| v2(m.x.min(p.x), m.y.min(p.y)));
            let hi = poly.iter().fold(v2(f32::MIN, f32::MIN), |m, p| v2(m.x.max(p.x), m.y.max(p.y)));
            (lo + hi) * 0.5
        };
        for (i, poly) in pieces.iter().enumerate().skip(1) {
            // Una pieza rodeada por otra se recorta de esa, no de la primera.
            let around = (1..i).rev().find(|&j| crate::zone::inside(&pieces[j], center(poly))).unwrap_or(0);
            let Some(id) = self.add_zone(ids[around], poly.clone(), center(poly)) else { continue };
            self.attach(id, parent, group);
            if let Some(l) = self.get_mut(id) {
                l.role = role;
                l.warp.clear();
            }
            ids.push(id);
        }
        if let (Some(first), Some(l)) = (pieces.first(), self.get_mut(orig)) {
            l.clip = first.clone();
            l.set_pivot(center(first));
            l.warp.clear();
        }
        let mut order: Vec<(f32, u32)> = ids.iter().zip(&pieces).map(|(&id, p)| (center(p).x, id)).collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (n, &(_, id)) in order.iter().enumerate() {
            if let Some(l) = self.get_mut(id) {
                l.name = format!("{name} {}", n + 1);
            }
        }
        order.into_iter().map(|o| o.1).collect()
    }

    /// Mete las capas elegidas en un grupo nuevo, sin moverlas en pantalla.
    pub fn group(&mut self, ids: &[u32]) -> Option<u32> {
        // Si ya se eligió su carpeta, la capa viaja dentro de ella.
        let inside = |m: &Model, id: u32| {
            let mut g = m.get(id).and_then(|l| l.group);
            while let Some(x) = g {
                if ids.contains(&x) {
                    return true;
                }
                g = m.get(x).and_then(|l| l.group);
            }
            false
        };
        let tops: Vec<u32> = self.layers.iter().map(|l| l.id).filter(|&id| ids.contains(&id) && !inside(self, id)).collect();
        let first = *tops.first()?;
        let mut common = self.get(first)?.group;
        if tops.iter().any(|&t| self.get(t).and_then(|l| l.group) != common) {
            common = None;
        }
        let at = self.index(first)?;
        let gid = self.add("Grupo", true);
        let g = self.layers.remove(0);
        self.layers.insert(at, g);
        self.attach(gid, None, common);
        for id in tops {
            let parent = self.get(id).and_then(|l| l.parent);
            self.attach(id, parent, Some(gid));
        }
        Some(gid)
    }

    /// Mueve `id` justo antes o después de `target`, dentro del mismo grupo que este.
    pub fn move_next_to(&mut self, id: u32, target: u32, after: bool) -> bool {
        if id == target {
            return false;
        }
        let Some(group) = self.get(target).map(|l| l.group) else { return false };
        let Some(parent) = self.get(id).map(|l| l.parent) else { return false };
        if !self.attach(id, parent, group) {
            return false;
        }
        let Some(i) = self.index(id) else { return false };
        let layer = self.layers.remove(i);
        let Some(j) = self.index(target) else { return false };
        self.layers.insert(j + after as usize, layer);
        true
    }

    /// Papel y lado, propios o heredados de un grupo.
    pub fn effective(&self, id: u32) -> (Role, Side) {
        let mut cur = self.get(id);
        let mut guard = 0;
        while let Some(l) = cur {
            if l.role != Role::None {
                return (l.role, l.side);
            }
            cur = l.group.and_then(|g| self.get(g));
            guard += 1;
            if guard > self.layers.len() {
                break;
            }
        }
        (Role::None, Side::Both)
    }

    /// Cuadros de un ojo que existen, de abierto a cerrado.
    fn eye_frames(&self, side: Side) -> Vec<Role> {
        [Role::EyeOpen, Role::EyeHalf1, Role::EyeHalf2, Role::EyeClosed]
            .into_iter()
            .filter(|&r| self.layers.iter().any(|l| l.role == r && l.side == side))
            .collect()
    }

    /// Cuadro que corresponde a un grado de cierre.
    pub fn eye_frame(&self, side: Side, closure: f32) -> Option<Role> {
        let frames = self.eye_frames(side);
        let last = frames.len().checked_sub(1)?;
        let c = closure.clamp(0.0, 1.0);
        // Abierto hasta 0.2 y cerrado desde 0.8; los pasos intermedios se reparten lo que queda.
        let at = match last {
            0 => 0,
            1 => (c >= 0.5) as usize,
            _ if c < 0.2 => 0,
            _ if c >= 0.8 => last,
            _ => 1 + (((c - 0.2) / 0.6) * (last - 1) as f32).floor().min((last - 2) as f32) as usize,
        };
        frames.get(at).copied()
    }

    /// Cierre con el que se ve un cuadro concreto (para previsualizarlo).
    pub fn closure_of(&self, side: Side, role: Role) -> f32 {
        let frames = self.eye_frames(side);
        match frames.iter().position(|&r| r == role) {
            Some(i) if frames.len() > 1 => i as f32 / (frames.len() - 1) as f32,
            _ => 0.0,
        }
    }

    /// Visible y, además, el cuadro que toca según la cara.
    pub fn is_shown(&self, id: u32, face: Face) -> bool {
        self.shown_in(id, face, &[])
    }

    pub fn shown_in(&self, id: u32, face: Face, blend: &Blend) -> bool {
        if !self.visible_in(id, blend) {
            return false;
        }
        // Una zona de pecho no se dibuja: solo deforma la original.
        if self.is_chest_zone(id) {
            return false;
        }
        let exists = |r: Role| self.layers.iter().any(|l| l.role == r);
        let (role, side) = self.effective(id);
        if let Some(v) = face.viseme() {
            // La capa que tiene esa forma reemplaza a los demás cuadros de boca.
            let unit = self.unit(id);
            if self.layers.iter().any(|l| l.shape(v).is_some() && self.unit(l.id) == unit) {
                return true;
            }
            let mouth = matches!(role, Role::MouthClosed | Role::MouthOpen);
            if mouth && self.layers.iter().any(|l| l.shape(v).is_some() && self.visible_in(l.id, blend)) {
                return false;
            }
        }
        match role {
            Role::Pupil => self.eye_frame(side, face.closure(side)) != Some(Role::EyeClosed),
            Role::EyeOpen | Role::EyeHalf1 | Role::EyeHalf2 | Role::EyeClosed => {
                self.eye_frame(side, face.closure(side)) == Some(role)
            }
            // Un fotograma solo se oculta si existe el que lo sustituye.
            Role::MouthClosed => !(face.mouth_open && exists(Role::MouthOpen)),
            Role::MouthOpen => face.mouth_open || !exists(Role::MouthClosed),
            // Dientes y lengua solo se ven con la boca abierta, si hay un dibujo de boca abierta.
            Role::TeethTop | Role::TeethBottom | Role::Tongue => face.mouth_open || !exists(Role::MouthOpen),
            _ => true,
        }
    }

    /// Capas de imagen que hacen de `role` en el lado de la pupila, buscando
    /// desde su grupo hacia fuera (un estado puede ser a su vez un grupo).
    pub fn eyes_of(&self, pupil: u32, role: Role) -> Vec<u32> {
        let side = self.effective(pupil).1;
        let mut group = self.get(pupil).and_then(|l| l.group);
        let mut guard = 0;
        while let Some(g) = group {
            let found: Vec<u32> = self
                .layers
                .iter()
                .filter(|l| !l.is_group && l.id != pupil && self.depends_on_group(l.id, g))
                .filter(|l| self.effective(l.id) == (role, side))
                .map(|l| l.id)
                .collect();
            guard += 1;
            if !found.is_empty() || guard > self.layers.len() {
                return found;
            }
            group = self.get(g).and_then(|l| l.group);
        }
        Vec::new()
    }

    /// Capas que recortan a la pupila: los ojos abiertos de su grupo.
    pub fn mask_of(&self, pupil: u32) -> Vec<u32> {
        self.eyes_of(pupil, Role::EyeOpen)
    }

    /// Zona de pecho que deforma a otra capa (que sigue existiendo): no se dibuja.
    /// Una capa de pecho suelta, aunque tenga contorno, se dibuja y respira entera.
    pub fn is_chest_zone(&self, id: u32) -> bool {
        self.get(id).is_some_and(|l| {
            l.role == Role::Chest && l.clip.len() > 2 && l.zone_of.is_some_and(|o| o != id && self.get(o).is_some())
        })
    }

    /// Zonas de pecho que deforman la capa `id`.
    pub fn chests(&self, id: u32) -> Vec<&Layer> {
        self.layers
            .iter()
            .filter(|l| l.role == Role::Chest && l.zone_of == Some(id) && l.clip.len() > 2 && self.is_visible(l.id))
            .collect()
    }

    fn depends_on_group(&self, id: u32, group: u32) -> bool {
        let mut g = self.get(id).and_then(|l| l.group);
        let mut guard = 0;
        while let Some(x) = g {
            if x == group {
                return true;
            }
            g = self.get(x).and_then(|l| l.group);
            guard += 1;
            if guard > self.layers.len() {
                break;
            }
        }
        false
    }

    /// Marca una capa como parte del cuerpo y la junta con sus parejas.
    /// Capa a la que sigue un accesorio: aquella a la que está unido o, si no,
    /// una capa de pelo de su mismo grupo.
    pub fn host_of(&self, id: u32) -> Option<u32> {
        let l = self.get(id)?;
        if let Some(p) = l.parent {
            return Some(p);
        }
        if !l.role.is_accessory() {
            return None;
        }
        self.layers
            .iter()
            .find(|h| h.id != id && !h.is_group && h.group == l.group && l.group.is_some() && h.role.is_hair())
            .map(|h| h.id)
    }

    pub fn assign_role(&mut self, id: u32, role: Role, side: Side) {
        let side = if role.is_sided() { side } else { Side::Both };
        let Some(l) = self.get_mut(id) else { return };
        l.role = role;
        l.side = side;
        if matches!(role, Role::TeethBottom | Role::Tongue) {
            l.jaw_follow = true;
        }
        // Un accesorio suelto se une a la capa de pelo de su grupo para seguirla.
        if role.is_accessory() && l.parent.is_none() {
            let group = l.group;
            if let Some(host) = self.host_of(id) {
                self.attach(id, Some(host), group);
            }
        }
        let Some(family) = role.family() else { return };
        let Some(l) = self.get(id) else { return };
        let group = l.group;
        let kin = |o: &Layer| o.id != id && o.role.family() == Some(family) && o.side == side;
        let joined = group.is_some_and(|g| self.layers.iter().any(|o| o.group == Some(g) && kin(o)));
        if !joined && (group.is_none() || role == Role::Pupil) {
            // La pareja más cercana cuyo grupo todavía no tenga este papel.
            let here = self.world(id).apply(self.get(id).map(|l| l.pivot).unwrap_or_default());
            let partner = self
                .layers
                .iter()
                .filter(|o| kin(o) && o.role != role)
                .filter(|o| role != Role::Pupil || o.role == Role::EyeOpen)
                .filter(|o| match o.group {
                    Some(g) => !self.layers.iter().any(|x| x.id != id && x.group == Some(g) && x.role == role),
                    None => true,
                })
                .map(|o| (o.id, o.group, (self.world(o.id).apply(o.pivot) - here).len()))
                .min_by(|a, b| a.2.total_cmp(&b.2));
            match partner {
                Some((_, Some(g), _)) => {
                    let parent = self.get(id).and_then(|l| l.parent);
                    self.attach(id, parent, Some(g));
                }
                Some((other, None, _)) => {
                    if let Some(g) = self.group(&[id, other]) {
                        if let Some(l) = self.get_mut(g) {
                            l.name = if family == 1 { "Boca" } else { side.eye_name() }.to_string();
                        }
                    }
                }
                None => {}
            }
        }
        self.pupils_to_front();
    }

    /// Cada pupila se dibuja delante de los cuadros de su ojo.
    fn pupils_to_front(&mut self) {
        let pupils: Vec<u32> = self.layers.iter().filter(|l| l.role == Role::Pupil).map(|l| l.id).collect();
        for p in pupils {
            let front = Role::EYE[..4]
                .iter()
                .flat_map(|&r| self.eyes_of(p, r))
                .filter_map(|e| Some((self.index(e)?, e)))
                .min();
            if let (Some((i, eye)), Some(j)) = (front, self.index(p)) {
                if j > i && self.get(eye).map(|l| l.group) == self.get(p).map(|l| l.group) {
                    self.move_next_to(p, eye, false);
                }
            }
        }
    }

    /// Intercambia con el hermano anterior (-1, hacia el frente) o siguiente (+1).
    pub fn shift(&mut self, id: u32, dir: i32) {
        let Some(i) = self.index(id) else { return };
        let group = self.layers[i].group;
        let other = if dir < 0 {
            self.layers[..i].iter().rposition(|l| l.group == group)
        } else {
            self.layers[i + 1..].iter().position(|l| l.group == group).map(|p| p + i + 1)
        };
        if let Some(j) = other {
            self.layers.swap(i, j);
        }
    }

    /// Copia capas (los grupos, con todo su contenido) delante de las originales.
    /// Con `mirrored` la copia se refleja respecto del centro y cambia de lado.
    pub fn duplicate(&mut self, ids: &[u32], mirrored: bool) -> Vec<u32> {
        let chosen = |m: &Model, id: u32| ids.iter().any(|&a| a == id || m.depends_on_group(id, a));
        let originals: Vec<Layer> = self.layers.iter().filter(|l| chosen(self, l.id)).cloned().collect();
        let Some(at) = originals.first().and_then(|l| self.index(l.id)) else { return Vec::new() };
        let new_ids: Vec<(u32, u32)> =
            originals.iter().enumerate().map(|(n, l)| (l.id, self.next_id + 1 + n as u32)).collect();
        self.next_id += originals.len() as u32;
        let renamed = |id: Option<u32>| id.map(|i| new_ids.iter().find(|p| p.0 == i).map_or(i, |p| p.1));
        let mut roots = Vec::new();
        for (n, old) in originals.iter().enumerate() {
            let mut copy = old.clone();
            copy.id = new_ids[n].1;
            copy.parent = renamed(old.parent);
            copy.group = renamed(old.group);
            copy.zone_of = renamed(old.zone_of);
            if let Some(Mask::Layer(m)) = copy.mask {
                copy.mask = renamed(Some(m)).map(Mask::Layer);
            }
            // Solo la zona original sigue recortando la capa de partida.
            if copy.zone_of == old.zone_of {
                copy.cut = false;
            }
            let root = copy.group == old.group;
            if root {
                copy.name += " copia";
                roots.push(copy.id);
            }
            if mirrored {
                copy.side = match copy.side {
                    Side::Left => Side::Right,
                    Side::Right => Side::Left,
                    Side::Both => Side::Both,
                };
                if copy.is_group && root {
                    if copy.name.starts_with("Ojo izquierdo") {
                        copy.name = "Ojo derecho".into();
                    } else if copy.name.starts_with("Ojo derecho") {
                        copy.name = "Ojo izquierdo".into();
                    }
                }
            }
            self.layers.insert(at + n, copy);
        }
        for e in self.expressions.iter_mut().chain([&mut self.turn]) {
            let copies: Vec<(u32, Pose)> = new_ids.iter().filter_map(|&(a, b)| Some((b, e.pose(a)?.clone()))).collect();
            e.poses.extend(copies);
        }
        for &(old, new) in &new_ids {
            if !roots.contains(&new) {
                continue;
            }
            let mut world = self.world(old);
            if mirrored {
                // Reflejo respecto del eje vertical central del modelo.
                world.t.x = -world.t.x;
                world.rot = -world.rot;
                world.flip.x = -world.flip.x;
            } else {
                world.t = world.t + v2(20.0, 20.0);
            }
            self.place(new, world);
        }
        roots
    }

    /// Copia la capa o el grupo de una variación con sus cambios ya aplicados,
    /// como capas nuevas. La capa (o el grupo) se llama como la variación y las
    /// capas de un grupo añaden `_nombre`. Devuelve la raíz nueva.
    pub fn variation_as_layers(&mut self, k: usize) -> Option<u32> {
        let var = self.variations.get(k)?.clone();
        let name = var.expr.name.trim().to_string();
        let name = if name.is_empty() { trf!("Variación {}", k + 1) } else { name };
        self.get(var.root)?;
        let old: Vec<u32> = self.layers.iter().filter(|l| self.depends_on(l.id, var.root)).map(|l| l.id).collect();
        let at = self.world(var.root);
        let root = *self.duplicate(&[var.root], false).first()?;
        // Duplicar desplaza la copia: aquí debe quedar justo donde está el original.
        self.place(root, at);
        let new: Vec<u32> = self.layers.iter().filter(|l| self.depends_on(l.id, root)).map(|l| l.id).collect();
        for (&o, &n) in old.iter().zip(&new) {
            let pose = var.expr.pose(o).cloned();
            let orig_name = self.get(o).map(|l| l.name.clone()).unwrap_or_default();
            let Some(l) = self.get_mut(n) else { continue };
            if let Some(p) = pose {
                l.pos = l.pos + p.pos;
                l.rot += p.rot;
                l.scale *= p.scale;
                l.stretch = v2(l.stretch.x * p.stretch.x, l.stretch.y * p.stretch.y);
                if let Some(v) = p.visible {
                    l.visible = v;
                }
                if !p.warp.is_empty() {
                    l.warp.resize(p.warp.len().max(l.warp.len()), V2::default());
                    for (w, d) in l.warp.iter_mut().zip(&p.warp) {
                        *w = *w + *d;
                    }
                }
            }
            l.name = if n == root { name.clone() } else { format!("{orig_name}_{name}") };
        }
        Some(root)
    }

    /// Una máscara dibujada con la pluma sobre una capa: queda como capa
    /// oculta, marcada como máscara, junto a la original.
    pub fn add_mask_zone(&mut self, orig: u32, poly: Vec<V2>) -> Option<u32> {
        let center = {
            let mut lo = *poly.first()?;
            let mut hi = lo;
            for p in &poly {
                lo = v2(lo.x.min(p.x), lo.y.min(p.y));
                hi = v2(hi.x.max(p.x), hi.y.max(p.y));
            }
            (lo + hi) * 0.5
        };
        let id = self.add_zone(orig, poly, center)?;
        let n = self.layers.iter().filter(|l| l.is_mask).count() + 1;
        let beside = self.get(orig).map(|l| (l.parent, l.group));
        if let Some((parent, group)) = beside {
            self.attach(id, parent, group);
        }
        let l = self.get_mut(id)?;
        l.is_mask = true;
        l.visible = false;
        l.cut = false;
        l.name = trf!("Máscara {}", n);
        Some(id)
    }

    /// Cambia todos los índices de imagen; `None` la quita.
    pub fn remap_images(&mut self, f: impl Fn(usize) -> Option<usize>) {
        for l in &mut self.layers {
            for slot in &mut l.images {
                *slot = slot.and_then(&f);
            }
            for shape in &mut l.shapes {
                shape.image = shape.image.and_then(&f);
            }
            if let Some(Mask::File(i)) = l.mask {
                l.mask = f(i).map(Mask::File);
            }
        }
    }

    /// Quita una imagen: las capas que se quedan sin ninguna desaparecen.
    pub fn remove_image(&mut self, image: usize) {
        let empty: Vec<u32> = self
            .layers
            .iter()
            .filter(|l| l.images.contains(&Some(image)) && l.images.iter().all(|&s| s.is_none() || s == Some(image)))
            .map(|l| l.id)
            .collect();
        self.remap_images(|i| (i != image).then_some(i));
        for id in empty {
            self.remove(id);
        }
    }

    /// Cuántas capas usan la imagen, como dibujo, forma de boca o máscara.
    pub fn uses_image(&self, image: usize) -> usize {
        self.layers
            .iter()
            .filter(|l| {
                l.images.contains(&Some(image))
                    || l.shapes.iter().any(|s| s.image == Some(image))
                    || l.mask == Some(Mask::File(image))
            })
            .count()
    }

    /// Elimina la capa; lo que dependía de ella sube un nivel sin moverse.
    pub fn remove(&mut self, id: u32) {
        let Some(l) = self.get(id) else { return };
        let (parent, group) = (l.parent, l.group);
        let dependents: Vec<(u32, Option<u32>, Option<u32>)> = self
            .layers
            .iter()
            .filter(|c| c.parent == Some(id) || c.group == Some(id))
            .map(|c| {
                let p = if c.parent == Some(id) { parent } else { c.parent };
                let g = if c.group == Some(id) { group } else { c.group };
                (c.id, p, g)
            })
            .collect();
        for (c, p, g) in dependents {
            self.attach(c, p, g);
        }
        self.layers.retain(|l| l.id != id);
        for l in &mut self.layers {
            if l.mask == Some(Mask::Layer(id)) {
                l.mask = None;
            }
        }
        for e in self.expressions.iter_mut().chain([&mut self.turn]) {
            e.poses.retain(|p| p.0 != id);
        }
        for b in &mut self.bones {
            b.layers.retain(|&x| x != id);
        }
    }
}

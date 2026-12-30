use livevt2d::trf;
use livevt2d::i18n::tr;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use livevt2d::math::{v2, V2, Xf};
use crate::gizmo::Gizmo;
use crate::pixel::PixelArt;
use crate::toolopts::Picked;
use crate::tracker::Tracker;
use crate::{audio, extras, input};
use livevt2d::tracking::Controls;
use livevt2d::model::{Face, Mask, Model, Physics, Role, Side, SourceRef};
use livevt2d::zone::{self, Node};
use livevt2d::{keys, project, psd, sim};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Tool {
    Select,
    Anchor,
    Chain,
    Physics,
    Pen,
    Deform,
    Magic,
}

/// Qué se ve detrás del modelo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Backdrop {
    Gray,
    Green,
    Blue,
    /// Ventana transparente: se captura con canal alfa.
    Alpha,
    Image,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Tab {
    Layers,
    Props,
    Variations,
    Expressions,
    Bones,
    Parallax,
    Tracking,
}

#[derive(Clone, Copy)]
pub(crate) enum Drag {
    None,
    Move { grab: V2 },
    /// Tirador (0..8) que se está arrastrando.
    Scale(usize),
    Rotate { center: V2, angle: f32, start: f32 },
    /// Giro de un grupo o de varias capas alrededor de un punto común.
    RotateMany { center: V2, angle: f32 },
    Point(usize),
    PhysAnchor(usize),
    PhysTip(usize),
    /// Zona inmune nueva (se ajusta el radio) o que se mueve (con el desvío del clic).
    FreezeSize(usize),
    FreezeMove(usize, V2),
    /// Trazo a mano de una zona inmune nueva.
    Freehand,
    /// Destino del punto `i` de la cadena facial.
    ChainTarget(usize),
    /// Vértice `i` de la zona inmune dibujada `n`.
    PolyVertex(usize, usize),
    /// Zona inmune dibujada `n` que se mueve entera; último punto del arrastre.
    PolyMove(usize, V2),
    Handle(usize),
    Warp(usize),
    /// Recuadro de selección de puntos; la esquina donde empezó.
    Box(V2),
    Safe(usize),
    Stroke,
    BoneEnd(usize, bool),
    /// Punto `i` del contorno del hueso `n`.
    BonePoint(usize, usize),
}

/// Imagen derivada de una capa recortada o con huecos.
pub(crate) struct Part {
    rect: [usize; 4],
    /// Zona con dibujo visible, en píxeles de la imagen original.
    content: Option<[usize; 4]>,
    pub(crate) rgba: Vec<u8>,
    pub(crate) texture: Option<egui::TextureHandle>,
    /// Misma forma en un solo color (blanco), para los contornos.
    silhouette: Option<egui::TextureHandle>,
}

pub(crate) struct Source {
    pub(crate) reference: SourceRef,
    pub(crate) name: String,
    w: f32,
    h: f32,
    /// Vacíos si el archivo no se pudo leer.
    pub(crate) rgba: Vec<u8>,
    pub(crate) px: [usize; 2],
    /// Zona no transparente.
    opaque: [usize; 4],
    /// Quitada de la lista (se conserva por si se deshace).
    pub(crate) removed: bool,
    /// Sin ninguna transparencia (como máscara se usa su brillo).
    pub(crate) solid: bool,
    /// Color predominante (el blanco, si es un ojo abierto).
    white: Option<[u8; 3]>,
    pub(crate) texture: Option<egui::TextureHandle>,
    /// Misma forma en un solo color, para los contornos.
    silhouette: Option<egui::TextureHandle>,
}

/// Capa de imagen lista para añadir, con su posición dentro del PSD.
struct Loaded {
    source: Source,
    offset: V2,
}

pub struct App {
    pub(crate) model: Model,
    pub(crate) sources: Vec<Source>,
    /// La última es la principal.
    pub(crate) selection: Vec<u32>,
    moving: Vec<(u32, V2)>,
    /// Tecla M pulsada: se mueve lo elegido sin tocarlo.
    move_held: bool,
    /// Lo mismo, fijado desde la barra.
    pub(crate) move_anywhere: bool,
    /// Punto del modelo que queda en el centro de la mesa.
    pub(crate) view_center: V2,
    alt_scroll: f32,
    /// Dónde se hizo clic derecho (para «pegar aquí» y «mover aquí»).
    pub(crate) menu_at: V2,
    hover_model: Option<V2>,
    /// Capas copiadas o cortadas.
    clip: Vec<u32>,
    clip_cut: bool,
    renaming: Option<(u32, String, bool)>,
    dragging_rows: bool,
    pen: Vec<Node>,
    pen_layer: Option<u32>,
    /// Contorno cerrado que espera su punto de anclaje.
    pen_poly: Option<Vec<V2>>,
    /// La pluma dibuja una máscara nueva en vez de una zona.
    pen_mask: bool,
    pub(crate) smart: crate::smart::Smart,
    pub(crate) parts: HashMap<u64, Part>,
    layer_part: HashMap<u32, u64>,
    pub(crate) tool: Tool,
    pub(crate) tab: Tab,
    pub(crate) view: usize,
    /// -1 mira a 1/4, 0 de frente, 1 a 3/4.
    pub(crate) turn: f32,
    pub(crate) mirrored: bool,
    pub(crate) axis: f32,
    pub(crate) positions_only: bool,
    pub(crate) bone_values: Vec<f32>,
    pub(crate) help_open: bool,
    /// Puntos de la cara en reposo (coordenadas de la cara) y desplazamientos vivos de cada contorno.
    pub(crate) marks_rest: Option<Vec<V2>>,
    pub(crate) contour_live: Vec<Vec<V2>>,
    pub(crate) selected_bone: Option<usize>,
    /// Capa cuya mandíbula se está marcando con la pluma.
    pub(crate) jaw_pen: Option<u32>,
    /// La pupila recorre su zona para ver hasta dónde llega.
    pub(crate) preview_look: bool,
    pub(crate) preset_amount: f32,
    pub(crate) picked: Picked,
    pub(crate) gizmo: Gizmo,
    pub(crate) pixel: PixelArt,
    pub(crate) tracker: Tracker,
    pub(crate) show_tracking: bool,
    /// Abre desplegada la calibración avanzada la próxima vez que se dibuje.
    pub(crate) open_calibration: bool,
    pub(crate) show_console: bool,
    pub(crate) updater: crate::updater::Updater,
    pub(crate) update_started: bool,
    pub(crate) update_notified: bool,
    pub(crate) update_done_notified: bool,
    /// Lo que dice el rastreo ahora; solo durante la prueba.
    pub(crate) live_face: Option<Controls>,
    pub(crate) turned: bool,
    pub(crate) zoom: f32,
    pub(crate) pan: Vec2,
    pub(crate) drag: Drag,
    /// Si la simulación vio la escena reflejada (para no dar un tirón al reflejar).
    pub(crate) sim_mirrored: bool,
    pub(crate) sim_turned: bool,
    pub(crate) mp_check_started: bool,
    pub(crate) mp_notified: bool,
    pub(crate) ropes: HashMap<u32, Vec<sim::Rope>>,
    /// Cadenas con física: movimiento y pose actual (coordenadas de la imagen).
    pub(crate) chain_ropes: HashMap<u32, sim::Rope>,
    pub(crate) chain_live: HashMap<u32, Vec<V2>>,
    pub(crate) files_open: bool,
    /// Ventana flotante de archivos y sus miniaturas.
    pub(crate) show_files: bool,
    pub(crate) file_thumbs: HashMap<usize, egui::TextureHandle>,
    tool_icons: Vec<Option<egui::TextureHandle>>,
    /// Zona inmune elegida con la herramienta Físicas: (capa, número).
    pub(crate) frozen_sel: Option<(u32, usize)>,
    /// Zona dibujada elegida: (capa, número).
    pub(crate) poly_sel: Option<(u32, usize)>,
    /// Punto de la cadena elegido (capa, número) y valores de prueba de los 4 canales del rastreo.
    pub(crate) chain_sel: Option<(u32, usize)>,
    pub(crate) chain_test: [f32; 4],
    /// Trazo en curso de una zona inmune dibujada a mano (coordenadas de la capa).
    pub(crate) freehand: Vec<V2>,
    /// Comportamientos temporales de la herramienta Físicas (menú de herramienta).
    pub(crate) phys_freehand: bool,
    pub(crate) phys_click_adds: bool,
    /// La lista de capas ocupa todo el panel de la derecha.
    pub(crate) layers_max: bool,
    /// Dónde están las capas respecto a las pestañas.
    pub(crate) layers_place: LayersPlace,
    /// Ancho mínimo de la mesa de trabajo (el panel lateral no puede quitarle más).
    pub(crate) canvas_min: f32,
    pub(crate) auto_split: Option<crate::split::AutoSplit>,
    pub(crate) lineart: Option<crate::lineart_ui::LineartEditor>,
    /// Abrir la ventana de Archivos al iniciar el programa.
    pub(crate) files_start: bool,
    /// Ancho del panel lateral (se ajusta arrastrando su borde; no depende del contenido).
    pub(crate) panel_w: f32,
    /// Ancho de la lista de capas en la fase 3 y fracción de alto en la fase 1.
    pub(crate) layers_side_w: f32,
    pub(crate) layers_top_frac: f32,
    /// Ancho del panel antes de pasar a la fase 3 (para volver a él).
    panel_w_before: Option<f32>,
    ui_saved: String,
    ui_saved_at: std::time::Instant,
    close_confirmed: bool,
    pub(crate) restart_asked: Option<String>,
    /// Elemento y variación elegidos en la pestaña Variaciones.
    pub(crate) var_root: Option<u32>,
    pub(crate) var_edit: Option<usize>,
    /// Visor de rendimiento de la parte inferior.
    pub(crate) show_perf: bool,
    /// Cuadro que marca lo que muestra el visor al abrirse (centrado en el origen).
    show_frame: bool,
    pub(crate) show_outlines: bool,
    frame_size: [f32; 2],
    perf: livevt2d::perf::Sampler,
    frame_ms: f32,
    /// Imágenes teñidas con «Colorear»: (archivo, color, cantidad, píxel) -> textura.
    recolored: HashMap<(usize, u32, u8, bool), egui::TextureHandle>,
    /// Cuerdas simuladas de cada capa con físicas.
    pub(crate) live: HashMap<u32, Vec<[V2; 3]>>,
    /// Modo de prueba de animación.
    pub(crate) testing: bool,
    mic: Option<audio::Mic>,
    threshold: f32,
    level: f32,
    mouth_until: f64,
    pub(crate) editing: Option<usize>,
    pub(crate) active: Option<usize>,
    pub(crate) weights: Vec<f32>,
    pub(crate) blend: Vec<(usize, f32)>,
    pub(crate) capturing: Option<usize>,
    pub(crate) key_held: Vec<bool>,
    /// Respiraciones por minuto y fase actual (0..1).
    breath_rate: f32,
    breath: f32,
    pub(crate) face: Face,
    /// Forma de boca que se está editando: (capa, forma).
    pub(crate) editing_shape: Option<(u32, u8)>,
    /// Forma fijada a mano durante la prueba.
    pub(crate) forced_shape: Option<u8>,
    pub(crate) jaw_open: f32,
    pub(crate) jaw: Option<extras::Jaw>,
    pub(crate) drawing_mask: Option<u32>,
    pub(crate) stroke: Vec<V2>,
    /// Las dos pupilas miran en la misma dirección (sin ponerse bizcas).
    parallel: bool,
    /// Desplazamiento de cada pupila, en píxeles de su imagen.
    look: HashMap<u32, V2>,
    pub(crate) canvas_rect: Rect,
    /// Aviso temporal y hora en que desaparece.
    toast: Option<(String, f64)>,
    clock: f32,
    time: f32,
    sway: bool,
    show_guides: bool,
    green: bool,
    /// Fondo de la mesa (el visor lo cambia; en el editor solo vale gris o verde).
    pub(crate) backdrop: Backdrop,
    pub(crate) backdrop_image: Option<(egui::TextureHandle, [usize; 2])>,
    pub(crate) viewer: crate::viewer::State,
    /// Pantalla de inicio con los modelos recientes (solo el editor).
    pub(crate) home: bool,
    undo: Vec<Model>,
    redo: Vec<Model>,
    committed: Model,
    pub(crate) saved: Model,
    pub(crate) path: Option<PathBuf>,
    pub(crate) status: String,
}

/// Secciones de partes del cuerpo: (título, partes con lado, partes únicas).
const PARTS: [(&str, &[Role], &[Role]); 8] = [
    ("Ojos", &[], &Role::EYE),
    ("Cejas", &[Role::Brow], &[]),
    ("Boca", &[], &[Role::MouthClosed, Role::MouthOpen, Role::TeethTop, Role::TeethBottom, Role::Tongue]),
    ("Cara", &[Role::Ear], &[Role::Face, Role::FaceStill, Role::Nose]),
    (
        "Pelo",
        &[Role::HairSideBangs, Role::HairPonytail],
        &[Role::HairFront, Role::HairBack, Role::HairBangs, Role::HairShine, Role::HairAhoge, Role::HairAsym],
    ),
    ("Pelo corto (secciones)", &[Role::HairSides], &[Role::HairTop, Role::HairBack]),
    ("Cuerpo", &[Role::Arm, Role::Hand], &[Role::Neck, Role::Torso, Role::Chest]),
    ("Accesorios", &[Role::AccEar], &[Role::AccHead, Role::AccFace, Role::AccNeck, Role::AccBody]),
];

const FOLD_WIDTH: f32 = 14.0;

fn fold_button(ui: &mut egui::Ui, folded: bool) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(Vec2::new(FOLD_WIDTH, 18.0), Sense::click());
    let c = r.center();
    let points = if folded { [(-3.0, -5.0), (4.0, 0.0), (-3.0, 5.0)] } else { [(-5.0, -3.0), (5.0, -3.0), (0.0, 4.0)] };
    let points = points.iter().map(|&(x, y)| c + Vec2::new(x, y)).collect();
    ui.painter().add(Shape::convex_polygon(points, Color32::LIGHT_GRAY, Stroke::NONE));
    response
}

/// Dónde se muestran las capas dentro del panel de la derecha.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayersPlace {
    /// Encima de las pestañas.
    Top,
    /// Plegadas en una tira a la izquierda.
    Collapsed,
    /// En una columna a la izquierda, junto a las pestañas.
    Side,
}

/// Botón cuadrado con una flecha doble (`dx`, `dy` es la dirección).
fn arrow_button(ui: &mut egui::Ui, dx: f32, dy: f32) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(r, 4.0, if response.hovered() { Color32::from_gray(85) } else { Color32::from_gray(58) });
    let (dir, side) = (Vec2::new(dx, dy), Vec2::new(-dy, dx));
    for step in [-3.5f32, 3.5] {
        let tip = r.center() + dir * (step + 1.5);
        let a = tip - dir * 4.0 + side * 4.5;
        let b = tip - dir * 4.0 - side * 4.5;
        painter.line_segment([a, tip], Stroke::new(1.8, Color32::WHITE));
        painter.line_segment([tip, b], Stroke::new(1.8, Color32::WHITE));
    }
    response
}

/// Carpeta pequeña que marca un grupo.
pub(crate) fn folder_icon(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(17.0, 18.0), Sense::hover());
    let c = r.center();
    let tab = [(-7.0, -5.0), (-2.0, -5.0), (0.0, -3.0), (-7.0, -3.0)];
    let body = [(-7.0, -3.0), (7.0, -3.0), (7.0, 5.0), (-7.0, 5.0)];
    let at = |pts: &[(f32, f32)]| pts.iter().map(|&(x, y)| c + Vec2::new(x, y)).collect::<Vec<_>>();
    ui.painter().add(Shape::convex_polygon(at(&tab), Color32::from_rgb(214, 168, 70), Stroke::NONE));
    ui.painter().add(Shape::convex_polygon(at(&body), Color32::from_rgb(238, 196, 96), Stroke::new(1.0, Color32::from_rgb(150, 110, 40))));
}

/// Ojo abierto si se ve; una raya si está oculta.
fn eye_button(ui: &mut egui::Ui, id: u32, visible: bool, c: Pos2) -> egui::Response {
    let r = Rect::from_center_size(c, Vec2::new(18.0, 18.0));
    let response = ui.interact(r, egui::Id::new(("ojo", id)), Sense::click());
    let painter = ui.painter();
    if visible {
        let shape = [(-8.0, 0.0), (-4.0, -4.0), (0.0, -5.0), (4.0, -4.0), (8.0, 0.0), (4.0, 4.0), (0.0, 5.0), (-4.0, 4.0)];
        for (n, &(x, y)) in shape.iter().enumerate() {
            let (nx, ny) = shape[(n + 1) % shape.len()];
            painter.line_segment([c + Vec2::new(x, y), c + Vec2::new(nx, ny)], Stroke::new(1.5, Color32::WHITE));
        }
        painter.circle_filled(c, 2.5, Color32::WHITE);
    } else {
        painter.line_segment([c + Vec2::new(-7.0, 0.0), c + Vec2::new(7.0, 0.0)], Stroke::new(1.5, Color32::from_gray(110)));
    }
    response
}

/// Capa o grupo de la lista de uniones: (id, nombre, es grupo, grupo que lo contiene).
pub(crate) type Entry = (u32, String, bool, Option<u32>);

/// Texto de un grupo con todos los que lo contienen: «Cabeza › Cara › Ojos».
pub(crate) fn path_label(nodes: &[Entry], id: Option<u32>) -> String {
    let mut names = Vec::new();
    let mut cur = id;
    while let Some(i) = cur {
        let Some(n) = nodes.iter().find(|n| n.0 == i) else { break };
        names.push(n.1.clone());
        cur = n.3;
        if names.len() > nodes.len() {
            break;
        }
    }
    if names.is_empty() {
        return "Ninguna".into();
    }
    names.reverse();
    names.join(" › ")
}

/// Elige una capa o un grupo en un menú anidado: cada grupo con contenido es un
/// submenú. Con `layers` en falso solo se ofrecen los grupos.
pub(crate) fn pick_node(ui: &mut egui::Ui, nodes: &[Entry], inside: Option<u32>, value: &mut Option<u32>, layers: bool) {
    for n in nodes.iter().filter(|n| n.3 == inside) {
        if !n.2 {
            if layers && ui.selectable_label(*value == Some(n.0), n.1.as_str()).clicked() {
                *value = Some(n.0);
                ui.close_menu();
            }
            continue;
        }
        let has_content = nodes.iter().any(|c| c.3 == Some(n.0) && (layers || c.2));
        if has_content {
            ui.menu_button(n.1.as_str(), |ui| {
                if ui.selectable_label(*value == Some(n.0), trf!("{} (este grupo)", n.1)).clicked() {
                    *value = Some(n.0);
                    ui.close_menu();
                }
                ui.separator();
                pick_node(ui, nodes, Some(n.0), value, layers);
            });
        } else if ui.selectable_label(*value == Some(n.0), n.1.as_str()).clicked() {
            *value = Some(n.0);
            ui.close_menu();
        }
    }
}

/// Secciones plegables con las partes del cuerpo; devuelve la que se elija.
pub(crate) fn parts_picker(ui: &mut egui::Ui, current: (Role, Side)) -> Option<(Role, Side)> {
    let (role, side) = current;
    let mut picked = None;
    for (title, sided, single) in PARTS {
        // Se abre sola la sección de la parte que ya tiene la capa.
        let here = single.contains(&role) || sided.contains(&role);
        egui::CollapsingHeader::new(tr(title)).id_salt(("parte", title)).default_open(here && role != Role::None).show(ui, |ui| {
            if title == "Ojos" {
                for eye in Side::ALL {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr(eye.eye_name()));
                        for r in Role::EYE {
                            if ui.selectable_label(role == r && side == eye, tr(r.name())).clicked() {
                                picked = Some((r, eye));
                            }
                        }
                    });
                }
                return;
            }
            for &r in sided {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr(r.name()));
                    for (which, label) in [(Side::Left, "Izq."), (Side::Right, "Der."), (Side::Both, "Ambos")] {
                        if ui.selectable_label(role == r && side == which, label).clicked() {
                            picked = Some((r, which));
                        }
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                for &r in single {
                    if ui.selectable_label(role == r, tr(r.name())).clicked() {
                        picked = Some((r, Side::Both));
                    }
                }
            });
        });
    }
    if ui.selectable_label(role == Role::None, tr("Ninguna")).clicked() {
        picked = Some((Role::None, Side::Both));
    }
    picked
}

const TOOLS: [(Tool, Color32, &str); 7] = [
    (Tool::Select, Color32::from_rgb(50, 90, 230), "Seleccionar (V): mover, escalar y rotar"),
    (Tool::Anchor, Color32::from_rgb(220, 50, 50), "Punto de anclaje (A): clic donde gira la capa"),
    (Tool::Chain, Color32::from_rgb(40, 170, 70), "Cadena (C): clic añade un eslabón, arrastrar deforma, clic derecho borra"),
    (Tool::Physics, Color32::from_rgb(220, 180, 20), "Físicas (F): mueve los puntos; doble clic añade uno; Mayús+arrastrar crea una zona inmune"),
    (Tool::Pen, Color32::from_rgb(150, 70, 200), "Pluma (P): recorta zonas; clic pone nodos, arrastrar curva, clic en el primero cierra"),
    (Tool::Deform, Color32::from_rgb(235, 130, 35), "Deformar (D): arrastra los puntos de la rejilla para curvar la imagen"),
    (Tool::Magic, Color32::from_rgb(30, 160, 190), "Varita inteligente (W): selecciona por color y contraste, quita fondos y saca capas"),
];

fn file_name(path: &str) -> String {
    Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

fn is_psd(path: &str) -> bool {
    path.to_lowercase().ends_with(".psd")
}

fn is_svg(path: &str) -> bool {
    path.to_lowercase().ends_with(".svg")
}

/// Lado mayor al que se dibuja un SVG.
const SVG_MAX_SIDE: usize = 2048;

fn read_svg_doc(path: &str) -> Result<livevt2d::svg::Document, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    livevt2d::svg::parse(&text).ok_or_else(|| "No es un SVG válido.".to_string())
}

/// Dibuja un SVG como imagen: todo junto (`layer` = None) o una de sus capas.
fn render_svg(doc: &livevt2d::svg::Document, path: &str, layer: Option<usize>) -> Source {
    let (w, h) = livevt2d::svg::output_size(doc, SVG_MAX_SIDE);
    let only = layer.map(|n| if n < doc.layer_names.len() { n } else { usize::MAX });
    let rgba = livevt2d::svg::render(doc, w, h, only);
    let name = match layer {
        Some(n) if n < doc.layer_names.len() => doc.layer_names[n].clone(),
        _ => file_name(path),
    };
    source(path, layer, name, w, h, rgba)
}

fn read_svg(path: &str, layer: Option<usize>, doc: Option<&livevt2d::svg::Document>) -> Result<Source, String> {
    match doc {
        Some(d) => Ok(render_svg(d, path, layer)),
        None => Ok(render_svg(&read_svg_doc(path)?, path, layer)),
    }
}

fn read_psd(path: &str) -> Result<psd::Psd, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    psd::parse(&data)
}

fn source(path: &str, psd_layer: Option<usize>, name: String, w: usize, h: usize, rgba: Vec<u8>) -> Source {
    Source {
        reference: SourceRef { path: path.to_string(), psd_layer },
        name,
        w: w as f32,
        h: h as f32,
        px: [w, h],
        opaque: zone::opaque_bounds(&rgba, w, h),
        removed: false,
        solid: rgba.chunks_exact(4).all(|p| p[3] == 255),
        rgba,
        white: None,
        texture: None,
        silhouette: None,
    }
}

pub(crate) fn read_image(path: &str) -> Result<Source, String> {
    if is_svg(path) {
        return read_svg(path, None, None);
    }
    let img = image::open(path).map_err(|e| e.to_string())?.to_rgba8();
    let (w, h) = img.dimensions();
    Ok(source(path, None, file_name(path), w as usize, h as usize, img.into_raw()))
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let ui0 = load_ui_state();
        // Más aire entre controles y botones menos apretados.
        cc.egui_ctx.style_mut(|style| {
            style.spacing.item_spacing = Vec2::new(9.0, 7.0);
            style.spacing.button_padding = Vec2::new(9.0, 4.0);
            style.spacing.indent = 18.0;
        });
        cc.egui_ctx.set_zoom_factor(load_scale());
        let language = load_language();
        livevt2d::i18n::set_language(language);
        install_fonts(&cc.egui_ctx, language);
        App {
            model: Model::default(),
            sources: Vec::new(),
            selection: Vec::new(),
            moving: Vec::new(),
            move_held: false,
            move_anywhere: false,
            view_center: v2(0.0, 0.0),
            alt_scroll: 0.0,
            menu_at: v2(0.0, 0.0),
            hover_model: None,
            clip: Vec::new(),
            clip_cut: false,
            renaming: None,
            dragging_rows: false,
            pen: Vec::new(),
            pen_layer: None,
            pen_poly: None,
            pen_mask: false,
            smart: Default::default(),
            parts: HashMap::new(),
            layer_part: HashMap::new(),
            tool: Tool::Select,
            tab: tab_from_index(ui0.tab),
            view: 0,
            turn: 0.0,
            mirrored: false,
            axis: 0.0,
            positions_only: false,
            bone_values: Vec::new(),
            help_open: false,
            marks_rest: None,
            contour_live: Vec::new(),
            selected_bone: None,
            jaw_pen: None,
            preview_look: false,
            preset_amount: 1.0,
            picked: Picked::default(),
            gizmo: Gizmo::default(),
            pixel: PixelArt::load(),
            tracker: Tracker::load(),
            show_tracking: ui0.tracking,
            open_calibration: false,
            show_console: ui0.console,
            updater: crate::updater::Updater::new(),
            update_started: false,
            update_notified: false,
            update_done_notified: false,
            live_face: None,
            turned: false,
            zoom: 0.5,
            pan: Vec2::ZERO,
            drag: Drag::None,
            sim_mirrored: false,
            sim_turned: false,
            mp_check_started: false,
            mp_notified: false,
            ropes: HashMap::new(),
            chain_ropes: HashMap::new(),
            chain_live: HashMap::new(),
            files_open: true,
            show_files: ui0.files_start,
            files_start: ui0.files_start,
            file_thumbs: HashMap::new(),
            tool_icons: Vec::new(),
            frozen_sel: None,
            poly_sel: None,
            chain_sel: None,
            chain_test: [0.0; 4],
            freehand: Vec::new(),
            phys_freehand: false,
            phys_click_adds: false,
            layers_max: false,
            layers_place: [LayersPlace::Top, LayersPlace::Collapsed, LayersPlace::Side][ui0.place as usize],
            canvas_min: load_canvas_min(),
            auto_split: None,
            lineart: None,
            panel_w: ui0.panel_w,
            layers_side_w: ui0.side_w,
            layers_top_frac: ui0.top_frac,
            panel_w_before: None,
            ui_saved: String::new(),
            ui_saved_at: std::time::Instant::now(),
            close_confirmed: false,
            restart_asked: None,
            var_root: None,
            var_edit: None,
            show_perf: ui0.perf,
            show_frame: true,
            show_outlines: false,
            frame_size: load_canvas(),
            perf: Default::default(),
            frame_ms: 0.0,
            recolored: HashMap::new(),
            live: HashMap::new(),
            toast: None,
            testing: false,
            mic: None,
            threshold: 0.03,
            level: 0.0,
            mouth_until: 0.0,
            editing: None,
            active: None,
            weights: Vec::new(),
            blend: Vec::new(),
            capturing: None,
            key_held: Vec::new(),
            breath_rate: 15.0,
            breath: 0.0,
            face: Face::default(),
            editing_shape: None,
            forced_shape: None,
            jaw_open: 0.0,
            jaw: None,
            drawing_mask: None,
            stroke: Vec::new(),
            parallel: true,
            look: HashMap::new(),
            canvas_rect: Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(800.0, 600.0)),
            clock: 0.0,
            time: 0.0,
            sway: false,
            show_guides: true,
            green: false,
            backdrop: Backdrop::Gray,
            backdrop_image: None,
            viewer: Default::default(),
            home: true,
            undo: Vec::new(),
            redo: Vec::new(),
            committed: Model::default(),
            saved: Model::default(),
            path: None,
            status: String::new(),
        }
    }

    // ---------- archivos ----------

    pub(crate) fn add_source(&mut self, s: Source) -> usize {
        if let Some(i) = self.sources.iter().position(|x| x.reference == s.reference) {
            self.sources[i] = s;
            self.parts.clear();
            i
        } else {
            self.sources.push(s);
            self.sources.len() - 1
        }
    }

    pub(crate) fn layer_from_source(&mut self, i: usize, offset: Option<V2>) -> u32 {
        let (name, w, h) = {
            let s = &self.sources[i];
            (s.name.clone(), s.w, s.h)
        };
        let id = self.model.add(&name, false);
        if let Some(l) = self.model.get_mut(id) {
            l.images[0] = Some(i);
            l.pivot = v2(w / 2.0, h / 2.0);
            l.pos = offset.unwrap_or(v2(-w / 2.0, -h / 2.0));
        }
        id
    }

    fn import(&mut self, paths: &[PathBuf]) {
        let mut errors = Vec::new();
        let mut count = 0;
        for p in paths {
            let path = p.to_string_lossy().into_owned();
            let result = if is_psd(&path) {
                self.import_psd(&path)
            } else if is_svg(&path) {
                self.import_svg(&path)
            } else {
                self.import_image(&path)
            };
            match result {
                Ok(n) => count += n,
                Err(e) => errors.push(format!("{}: {e}", file_name(&path))),
            }
        }
        self.status = if errors.is_empty() {
            trf!("Capas importadas: {}", count)
        } else {
            errors.join(" · ")
        };
    }

    fn import_image(&mut self, path: &str) -> Result<usize, String> {
        let s = read_image(path)?;
        let i = self.add_source(s);
        let id = self.layer_from_source(i, None);
        self.select(Some(id));
        Ok(1)
    }

    /// Un SVG con varias capas (grupos) entra como una capa por grupo; si no, como una sola imagen.
    fn import_svg(&mut self, path: &str) -> Result<usize, String> {
        let doc = read_svg_doc(path)?;
        let n = livevt2d::svg::layer_count(&doc);
        if n <= 1 {
            let i = self.add_source(render_svg(&doc, path, None));
            let id = self.layer_from_source(i, None);
            self.select(Some(id));
            return Ok(1);
        }
        let mut last = None;
        let mut count = 0;
        for k in 0..n {
            let s = render_svg(&doc, path, Some(k));
            if s.rgba.chunks_exact(4).all(|p| p[3] == 0) {
                continue;
            }
            let i = self.add_source(s);
            last = Some(self.layer_from_source(i, None));
            count += 1;
        }
        if count == 0 {
            return Err("El SVG no tiene formas que dibujar.".into());
        }
        self.select(last);
        Ok(count)
    }

    fn import_psd(&mut self, path: &str) -> Result<usize, String> {
        let doc = read_psd(path)?;
        let center = v2(doc.w as f32 / 2.0, doc.h as f32 / 2.0);
        let mut ids: Vec<u32> = Vec::new();
        let mut items = Vec::new();
        for (n, l) in doc.layers.into_iter().enumerate() {
            let offset = v2(l.left as f32, l.top as f32) - center;
            let loaded = if l.is_group {
                None
            } else {
                Some(Loaded { source: source(path, Some(n), l.name.clone(), l.w, l.h, l.rgba), offset })
            };
            items.push((l.name, l.visible, l.opacity, l.group, loaded));
        }
        let total = items.len();
        // Se insertan de atrás hacia adelante porque `add` coloca al frente.
        ids.resize(total, 0);
        let mut groups = Vec::with_capacity(total);
        for (n, (name, visible, opacity, group, loaded)) in items.into_iter().enumerate().rev() {
            let id = match loaded {
                Some(item) => {
                    let i = self.add_source(item.source);
                    self.layer_from_source(i, Some(item.offset))
                }
                None => self.model.add(&name, true),
            };
            if let Some(l) = self.model.get_mut(id) {
                l.visible = visible;
                l.opacity = opacity;
            }
            ids[n] = id;
            groups.push((n, group));
        }
        for (n, group) in groups {
            if let Some(g) = group {
                let gid = ids[g];
                if let Some(l) = self.model.get_mut(ids[n]) {
                    l.group = Some(gid);
                }
            }
        }
        Ok(total)
    }

    fn import_dialog(&mut self) {
        if let Some(paths) = rfd::FileDialog::new().add_filter("Imágenes", &["png", "jpg", "jpeg", "psd", "svg"]).pick_files() {
            self.import(&paths);
        }
    }

    fn save(&mut self, ask: bool) {
        let path = match (&self.path, ask) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new().add_filter("Proyecto LiveVT2d", &["livevt"]).set_file_name("modelo.livevt").save_file(),
        };
        let Some(path) = path else { return };
        self.write_project(&path, true);
    }

    /// Escribe el proyecto en `path`. Con `adopt`, ese pasa a ser el archivo de trabajo;
    /// si no, es una copia aparte (p. ej. temporal) y el modelo sigue como estaba.
    pub(crate) fn write_project(&mut self, path: &Path, adopt: bool) {
        // Las imágenes quitadas y sin uso no se guardan.
        let keep: Vec<bool> = (0..self.sources.len()).map(|i| !self.sources[i].removed || self.model.uses_image(i) > 0).collect();
        let mut model = self.model.clone();
        model.remap_images(|i| Some(keep.iter().take(i).filter(|&&k| k).count()));
        let refs: Vec<SourceRef> = self.sources.iter().zip(&keep).filter(|(_, &k)| k).map(|(s, _)| s.reference.clone()).collect();
        match std::fs::write(path, project::save(&model, &refs)) {
            Ok(()) => {
                self.status = trf!("Guardado en {}", path.display());
                self.write_thumbnail(path);
                if adopt {
                    self.note_recent(path);
                    self.path = Some(path.to_path_buf());
                    self.saved = self.model.clone();
                }
            }
            Err(e) => self.status = trf!("No se pudo guardar: {}", e),
        }
    }

    /// El ojo de una fila: si esa capa está entre las seleccionadas actúa sobre toda la
    /// selección. Si las capas tienen estados distintos, primero las iguala al estado
    /// más común (en empate, visibles); con todas iguales, las invierte.
    fn toggle_visibility(&mut self, clicked: u32) {
        let ids: Vec<u32> = if self.selection.contains(&clicked) { self.selection.clone() } else { vec![clicked] };
        let states: Vec<bool> = ids.iter().filter_map(|&i| self.model.get(i).map(|l| l.visible)).collect();
        let shown = states.iter().filter(|v| **v).count();
        let hidden = states.len() - shown;
        let target = if shown > 0 && hidden > 0 { shown >= hidden } else { !states.first().copied().unwrap_or(true) };
        for id in ids {
            if let Some(l) = self.model.get_mut(id) {
                l.visible = target;
            }
        }
    }

    /// Antes de cerrar, avisa si hay cambios sin guardar.
    fn close_guard(&mut self, ctx: &egui::Context) {
        if self.close_confirmed || !ctx.input(|i| i.viewport().close_requested()) || self.model == self.saved {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        let answer = rfd::MessageDialog::new()
            .set_title(tr("Cambios sin guardar"))
            .set_description("Hay cambios sin guardar. ¿Quieres guardarlos antes de cerrar?\n\nSí = guardar y cerrar · No = cerrar sin guardar · Cancelar = seguir editando")
            .set_buttons(rfd::MessageButtons::YesNoCancel)
            .show();
        match answer {
            rfd::MessageDialogResult::Yes => {
                self.save(false);
                // Si se canceló el cuadro de guardar, se sigue editando.
                if self.model == self.saved {
                    self.close_confirmed = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            rfd::MessageDialogResult::No => {
                self.close_confirmed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            _ => {}
        }
    }

    /// Tras actualizar: pregunta si reiniciar y, si hace falta, guarda antes.
    pub(crate) fn ask_restart(&mut self, ctx: &egui::Context, tag: &str) {
        let yes = rfd::MessageDialog::new()
            .set_title(tr("Actualización instalada"))
            .set_description(trf!("LiveVT2d se actualizó a {}. ¿Quieres reiniciarlo ahora?", tag))
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            == rfd::MessageDialogResult::Yes;
        if !yes {
            return;
        }
        if self.model != self.saved {
            let save = rfd::MessageDialog::new()
                .set_title(tr("Cambios sin guardar"))
                .set_description("Hay cambios sin guardar. ¿Guardarlos antes de reiniciar?")
                .set_buttons(rfd::MessageButtons::YesNoCancel)
                .show();
            match save {
                rfd::MessageDialogResult::Yes => {
                    self.save(false);
                    if self.model != self.saved {
                        return;
                    }
                }
                rfd::MessageDialogResult::No => {}
                _ => return,
            }
        }
        if crate::updater::relaunch() {
            self.close_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            self.status = "No se pudo reiniciar solo: ciérralo y ábrelo de nuevo.".into();
        }
    }

    fn discard_ok(&self) -> bool {
        if self.model == self.saved {
            return true;
        }
        rfd::MessageDialog::new()
            .set_title(tr("Cambios sin guardar"))
            .set_description("Se perderán los cambios sin guardar. ¿Continuar?")
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            == rfd::MessageDialogResult::Yes
    }

    pub(crate) fn reset(&mut self, model: Model, sources: Vec<Source>) {
        self.saved = model.clone();
        self.committed = model.clone();
        self.model = model;
        self.sources = sources;
        self.selection.clear();
        self.parts.clear();
        self.layer_part.clear();
        self.renaming = None;
        self.editing = None;
        self.active = None;
        self.weights.clear();
        self.capturing = None;
        self.editing_shape = None;
        self.drawing_mask = None;
        self.jaw_pen = None;
        self.bone_values.clear();
        self.selected_bone = None;
        self.cancel_pen();
        self.undo.clear();
        self.redo.clear();
        self.ropes.clear();
        self.live.clear();
        self.path = None;
    }

    /// Los pasos de cada cuadro que no dibujan paneles (los usa el visor).
    pub(crate) fn viewer_step(&mut self, ctx: &egui::Context) {
        let dt = ctx.input(|i| i.stable_dt);
        self.simulate(dt);
        self.poll_tracking(ctx);
        self.update_expressions(ctx);
        self.update_turn(ctx);
        self.animate(ctx);
        self.prepare(ctx);
        if self.sway || !self.live.is_empty() || self.testing {
            ctx.request_repaint();
        }
    }

    /// Carga la imagen de fondo del visor.
    pub(crate) fn load_backdrop(&mut self, ctx: &egui::Context, path: &Path) -> Result<(), String> {
        let src = read_image(&path.to_string_lossy())?;
        let max = ctx.input(|i| i.max_texture_side).min(4096);
        let handle = texture(ctx, "fondo", &src.rgba, src.px, max, false).ok_or("No se pudo preparar la imagen.")?;
        self.backdrop_image = Some((handle, src.px));
        Ok(())
    }

    /// Rectángulo (origen, tamaño) del dibujo visible de una capa recortada o con fondo quitado.
    pub(crate) fn content_rect(&self, id: u32) -> Option<(V2, V2)> {
        let part = self.layer_part.get(&id).and_then(|k| self.parts.get(k))?;
        let [x0, y0, x1, y1] = part.content?;
        Some((v2(x0 as f32, y0 as f32), v2((x1 - x0) as f32, (y1 - y0) as f32)))
    }

    /// Miniatura cuadrada (RGBA, `size`×`size`) del modelo tal como se ve ahora, dibujada por CPU.
    pub(crate) fn make_thumbnail(&self, size: usize) -> Option<Vec<u8>> {
        struct Draw<'a> {
            verts: Vec<V2>,
            dim: sim::Dim,
            tex: &'a [u8],
            tw: usize,
            th: usize,
            origin: V2,
            span: V2,
            tint: [u8; 4],
        }
        let mut draws = Vec::new();
        for &(id, _) in self.model.tree().iter().rev() {
            if !self.model.shown_in(id, self.face, &self.blend) {
                continue;
            }
            let (Some(i), Some(verts), Some((min, extent))) = (self.image_of(id), self.vertices(id), self.image_rect(id)) else { continue };
            let [x0, y0, x1, y1] = self.texture_rect(id, i);
            let (tex, tw, th) = match self.layer_part.get(&id).and_then(|k| self.parts.get(k)) {
                Some(part) => (part.rgba.as_slice(), x1 - x0, y1 - y0),
                None => (self.sources[i].rgba.as_slice(), self.sources[i].px[0], self.sources[i].px[1]),
            };
            let Some(l) = self.model.get(id) else { continue };
            let [r, g, b] = l.tint;
            draws.push(Draw {
                verts,
                dim: self.grid_of(id),
                tex,
                tw,
                th,
                origin: min - v2(x0 as f32, y0 as f32),
                span: extent,
                tint: [r, g, b, (l.opacity.clamp(0.0, 1.0) * 255.0) as u8],
            });
        }
        if draws.is_empty() {
            return None;
        }
        let (mut lo, mut hi) = (v2(f32::MAX, f32::MAX), v2(f32::MIN, f32::MIN));
        for p in draws.iter().flat_map(|d| d.verts.iter()) {
            (lo, hi) = (v2(lo.x.min(p.x), lo.y.min(p.y)), v2(hi.x.max(p.x), hi.y.max(p.y)));
        }
        if !(lo.x.is_finite() && hi.x.is_finite() && hi.x > lo.x && hi.y > lo.y) {
            return None;
        }
        let (scale, offset) = livevt2d::thumb::fit(lo, hi, size as f32, 6.0);
        let mut canvas = livevt2d::thumb::Canvas::new(size, size);
        for d in &draws {
            let mesh_w = (d.verts.iter().map(|p| p.x).fold(f32::MIN, f32::max) - d.verts.iter().map(|p| p.x).fold(f32::MAX, f32::min)) * scale;
            let k = ((d.tw as f32 / mesh_w.max(1.0)).floor() as usize).clamp(1, 16);
            let (small, sw, sh) = livevt2d::thumb::shrink(d.tex, d.tw, d.th, k);
            let tex = livevt2d::thumb::Texture { w: sw, h: sh, rgba: &small };
            let side = d.dim.0 + 1;
            let uv: Vec<V2> = (0..d.verts.len())
                .map(|n| {
                    let f = v2((n % side) as f32 / d.dim.0 as f32, (n / side) as f32 / d.dim.1 as f32);
                    v2((d.origin.x + f.x * d.span.x) / k as f32, (d.origin.y + f.y * d.span.y) / k as f32)
                })
                .collect();
            let dst: Vec<V2> = d.verts.iter().map(|&p| v2(p.x * scale + offset.x, p.y * scale + offset.y)).collect();
            for t in sim::triangles_dim(d.dim) {
                canvas.triangle([dst[t[0]], dst[t[1]], dst[t[2]]], [uv[t[0]], uv[t[1]], uv[t[2]]], &tex, d.tint);
            }
        }
        Some(canvas.rgba)
    }

    pub(crate) fn open(&mut self) {
        if !self.discard_ok() {
            return;
        }
        let Some(path) = rfd::FileDialog::new().add_filter("Proyecto LiveVT2d", &["livevt", "titere"]).pick_file() else { return };
        self.open_path(path);
    }

    /// Abre un proyecto sin preguntar nada; `false` si no se pudo (el motivo queda en `status`).
    pub(crate) fn open_path(&mut self, path: PathBuf) -> bool {
        let loaded = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| project::load(&t));
        let (model, refs) = match loaded {
            Ok(v) => v,
            Err(e) => {
                self.status = trf!("No se pudo abrir: {}", e);
                return false;
            }
        };
        let mut missing = 0;
        let mut cache: HashMap<String, psd::Psd> = HashMap::new();
        let mut svg_cache: HashMap<String, livevt2d::svg::Document> = HashMap::new();
        let mut sources = Vec::new();
        for r in refs {
            let found = match r.psd_layer {
                Some(n) if is_svg(&r.path) => {
                    if !svg_cache.contains_key(&r.path) {
                        if let Ok(doc) = read_svg_doc(&r.path) {
                            svg_cache.insert(r.path.clone(), doc);
                        }
                    }
                    svg_cache.get(&r.path).map(|d| render_svg(d, &r.path, Some(n)))
                }
                None => read_image(&r.path).ok().or_else(|| {
                    // Rutas relativas: se buscan junto al archivo del proyecto.
                    let near = path.parent()?.join(&r.path);
                    read_image(&near.to_string_lossy()).ok()
                }),
                Some(n) => {
                    if !cache.contains_key(&r.path) {
                        if let Ok(doc) = read_psd(&r.path) {
                            cache.insert(r.path.clone(), doc);
                        }
                    }
                    cache
                        .get(&r.path)
                        .and_then(|d| d.layers.get(n))
                        .map(|l| source(&r.path, Some(n), l.name.clone(), l.w, l.h, l.rgba.clone()))
                }
            };
            sources.push(found.unwrap_or_else(|| {
                missing += 1;
                source(&r.path, r.psd_layer, file_name(&r.path), 0, 0, Vec::new())
            }));
        }
        self.reset(model, sources);
        self.path = Some(path.clone());
        self.note_recent(&path);
        self.viewer.thumb_wait = Some(3);
        self.status = if missing == 0 { "Proyecto abierto.".into() } else { trf!("Faltan {} imágenes (¿se movieron?).", missing) };
        true
    }

    // ---------- edición ----------

    fn do_undo(&mut self) {
        if let Some(mut m) = self.undo.pop() {
            m.folded = self.model.folded.clone();
            self.redo.push(std::mem::replace(&mut self.model, m));
            self.committed = self.model.clone();
        }
    }

    fn do_redo(&mut self) {
        if let Some(mut m) = self.redo.pop() {
            m.folded = self.model.folded.clone();
            self.undo.push(std::mem::replace(&mut self.model, m));
            self.committed = self.model.clone();
        }
    }

    /// Un paso de deshacer por gesto: se registra al soltar el ratón.
    fn track_history(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.pointer.any_down()) && self.model != self.committed {
            self.undo.push(std::mem::replace(&mut self.committed, self.model.clone()));
            if self.undo.len() > 100 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    pub(crate) fn selected(&self) -> Option<u32> {
        self.selection.iter().rev().copied().find(|&id| self.model.get(id).is_some())
    }

    pub(crate) fn select(&mut self, id: Option<u32>) {
        self.selection = id.into_iter().collect();
    }

    /// Ctrl añade o quita; Mayús selecciona el rango de la lista.
    fn click_select(&mut self, id: u32, ctrl: bool, shift: bool) {
        if ctrl {
            match self.selection.iter().position(|&x| x == id) {
                Some(i) => {
                    self.selection.remove(i);
                }
                None => self.selection.push(id),
            }
            return;
        }
        if let (true, Some(last)) = (shift, self.selected()) {
            let order: Vec<u32> = self.model.rows().iter().map(|r| r.0).collect();
            let (a, b) = (order.iter().position(|&x| x == last), order.iter().position(|&x| x == id));
            if let (Some(a), Some(b)) = (a, b) {
                self.selection = order[a.min(b)..=a.max(b)].to_vec();
                self.selection.retain(|&x| x != last);
                self.selection.push(last);
                return;
            }
        }
        self.select(Some(id));
    }

    /// Elegidas que no cuelgan de otra elegida (para moverlas una sola vez).
    pub(crate) fn selection_roots(&self) -> Vec<u32> {
        let order = self.model.tree();
        order
            .iter()
            .map(|r| r.0)
            .filter(|id| self.selection.contains(id))
            .filter(|&id| !self.selection.iter().any(|&o| o != id && self.model.depends_on(id, o)))
            .collect()
    }

    fn group_selection(&mut self) {
        match self.model.group(&self.selection) {
            Some(g) => {
                self.select(Some(g));
                self.status = "Grupo creado.".into();
            }
            None => self.status = "Selecciona capas para agrupar (Ctrl+clic para varias).".into(),
        }
    }

    fn ungroup_selection(&mut self) {
        let mut freed = Vec::new();
        for id in self.selection.clone() {
            let Some(l) = self.model.get(id) else { continue };
            if l.is_group {
                freed.extend(self.model.layers.iter().filter(|c| c.group == Some(id)).map(|c| c.id));
                self.model.remove(id);
            } else if let Some(g) = l.group {
                let parent = l.parent;
                let outer = self.model.get(g).and_then(|g| g.group);
                self.model.attach(id, parent, outer);
                freed.push(id);
            }
        }
        if !freed.is_empty() {
            self.selection = freed;
        }
    }

    fn unlink_selection(&mut self) {
        for id in self.selection.clone() {
            let group = self.model.get(id).and_then(|l| l.group);
            self.model.attach(id, None, group);
        }
    }

    fn start_rename(&mut self) {
        if let Some(l) = self.selected().and_then(|id| self.model.get(id)) {
            self.renaming = Some((l.id, l.name.clone(), true));
        }
    }

    fn duplicate(&mut self, mirrored: bool) {
        let copies = self.model.duplicate(&self.selection_roots(), mirrored);
        if !copies.is_empty() {
            self.selection = copies;
            self.status = if mirrored { "Copia reflejada al otro lado.".into() } else { "Capa duplicada.".into() };
        }
    }

    /// Reflejar un grupo lo hace sobre el centro de lo que contiene.
    fn center_group_pivot(&mut self, id: u32) {
        let centers: Vec<V2> = self
            .model
            .layers
            .iter()
            .filter(|l| !l.is_group && self.model.depends_on(l.id, id))
            .filter_map(|l| {
                let (min, size) = self.image_rect(l.id)?;
                Some(self.model.world(l.id).apply(min + size * 0.5))
            })
            .collect();
        if centers.is_empty() {
            return;
        }
        let center = centers.iter().fold(v2(0.0, 0.0), |a, &c| a + c) * (1.0 / centers.len() as f32);
        let local = self.model.world(id).inverse(center);
        if let Some(l) = self.model.get_mut(id) {
            l.set_pivot(local);
        }
    }

    fn remove_file(&mut self, i: usize) {
        let used = self.model.uses_image(i);
        if used > 0 {
            let answer = rfd::MessageDialog::new()
                .set_title(tr("Quitar archivo"))
                .set_description(trf!("Lo usan {} capas. Las que no tengan otra imagen se eliminarán. ¿Continuar?", used))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show();
            if answer != rfd::MessageDialogResult::Yes {
                return;
            }
        }
        self.model.remove_image(i);
        self.sources[i].removed = true;
        self.status = "Archivo quitado de la lista (el original en disco no se toca).".into();
    }

    fn delete(&mut self) {
        for id in std::mem::take(&mut self.selection) {
            self.model.remove(id);
        }
    }

    fn shift_selection(&mut self, dir: i32) {
        let mut ids = self.selection_roots();
        if dir > 0 {
            ids.reverse();
        }
        for id in ids {
            self.model.shift(id, dir);
        }
    }

    // ---------- pluma ----------

    pub(crate) fn cancel_pen(&mut self) {
        self.pen.clear();
        self.pen_poly = None;
        self.pen_layer = None;
    }

    pub(crate) fn close_pen(&mut self) {
        let curved = self.pen.iter().any(|n| n.h != v2(0.0, 0.0));
        if self.pen.len() >= 3 || (self.pen.len() == 2 && curved) {
            let poly = zone::flatten(&self.pen, true);
            // Marcando la mandíbula no hace falta punto de anclaje.
            if let Some(id) = self.jaw_pen {
                if let Some(l) = self.model.get_mut(id) {
                    l.jaw_area = poly;
                }
                self.cancel_pen();
                self.jaw_pen = None;
                self.tool = Tool::Select;
                self.status = "Mandíbula marcada: baja lo de dentro, menos el borde superior.".into();
                return;
            }
            if self.pen_mask {
                if let Some(orig) = self.pen_layer {
                    if self.model.add_mask_zone(orig, poly).is_some() {
                        self.status = "Máscara creada: ya está en la lista de máscaras. Puedes dibujar otra (Esc = salir).".into();
                    }
                }
                self.pen.clear();
                return;
            }
            self.pen_poly = Some(poly);
        }
    }

    fn finish_zone(&mut self, anchor: Option<V2>) {
        let (Some(orig), Some(poly)) = (self.pen_layer, self.pen_poly.take()) else { return };
        let center = {
            let mut lo = poly[0];
            let mut hi = poly[0];
            for p in &poly {
                lo = v2(lo.x.min(p.x), lo.y.min(p.y));
                hi = v2(hi.x.max(p.x), hi.y.max(p.y));
            }
            (lo + hi) * 0.5
        };
        if let Some(id) = self.model.add_zone(orig, poly, anchor.unwrap_or(center)) {
            if self.picked.loose {
                // Queda al lado de la original en vez de unida a ella.
                let beside = self.model.get(orig).map(|l| (l.parent, l.group));
                if let Some((parent, group)) = beside {
                    self.model.attach(id, parent, group);
                }
            }
            self.status = "Zona creada como capa nueva. Puedes dibujar otra o elegirla en Capas.".into();
        }
        self.pen.clear();
        self.pen_layer = None;
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.capture_key(ctx) || ctx.wants_keyboard_input() {
            return;
        }
        let (cmd, shift, keys) = ctx.input(|i| {
            use egui::Key;
            let keys = [Key::Z, Key::Y, Key::S, Key::O, Key::I, Key::D, Key::Delete, Key::V, Key::A, Key::C, Key::F,
                Key::G, Key::P, Key::F2, Key::Enter, Key::Escape, Key::Backspace, Key::F5, Key::D, Key::H, Key::M,
                Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown, Key::X]
                .map(|k| i.key_pressed(k));
            (i.modifiers.command, i.modifiers.shift, keys)
        });
        let [z, y, s, o, i, d, del, v, a, c, f, g, pen, f2, enter, escape, backspace, f5, dkey, h, m, left, right, up, down, x] = keys;
        if f5 {
            self.set_testing(!self.testing);
        }
        if self.testing {
            // En la prueba no se edita.
            if escape { self.set_testing(false); }
            return;
        }
        if cmd {
            if z && !shift { self.do_undo(); }
            if y || (z && shift) { self.do_redo(); }
            if s { self.save(shift); }
            if o { self.open(); }
            if i { self.import_dialog(); }
            if d { self.duplicate(shift); }
            if c { self.copy_selection(false); }
            if x { self.copy_selection(true); }
            if v { self.paste_at(self.hover_model); }
            if g && !shift { self.group_selection(); }
            if g && shift { self.ungroup_selection(); }
        } else {
            if del { self.delete(); }
            if v { self.tool = Tool::Select; }
            if a { self.tool = Tool::Anchor; }
            if c { self.tool = Tool::Chain; }
            if f { self.tool = Tool::Physics; }
            if pen { self.tool = Tool::Pen; }
            if ctx.input(|i| i.key_pressed(egui::Key::W)) { self.tool = Tool::Magic; }
            if f2 { self.start_rename(); }
            if enter {
                if self.pen_poly.is_some() { self.finish_zone(None); } else { self.close_pen(); }
            }
            if escape {
                self.cancel_pen();
                self.editing = None;
                self.editing_shape = None;
                self.drawing_mask = None;
                self.picked.clear();
            }
            if dkey { self.tool = Tool::Deform; }
            if h { self.toggle_hidden(); }
            if m && shift { self.center_selection(); }
            let step = |on: bool| if on { if shift { 10.0 } else { 1.0 } } else { 0.0 };
            let nudge = v2(step(right) - step(left), step(down) - step(up));
            if nudge != v2(0.0, 0.0) { self.nudge_selection(nudge); }
            if backspace && self.pen_poly.take().is_none() { self.pen.pop(); }
        }
    }

    // ---------- menú ----------

    fn menu(&mut self, ui: &mut egui::Ui) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button(tr("Archivo"), |ui| {
                if ui.button(crate::dec::dec("Nuevo")).clicked() {
                    ui.close_menu();
                    if self.discard_ok() {
                        self.reset(Model::default(), Vec::new());
                    }
                }
                if ui.button(crate::dec::dec("Pantalla de modelos")).clicked() {
                    ui.close_menu();
                    if self.discard_ok() {
                        self.home = true;
                    }
                }
                if ui.button(crate::dec::dec("Abrir…  (Ctrl+O)")).clicked() { ui.close_menu(); self.open(); }
                if ui.button(crate::dec::dec("Guardar  (Ctrl+S)")).clicked() { ui.close_menu(); self.save(false); }
                if ui.button(crate::dec::dec("Guardar como…")).clicked() { ui.close_menu(); self.save(true); }
                ui.separator();
                if ui.button(crate::dec::dec("Importar…  (Ctrl+I)")).clicked() { ui.close_menu(); self.import_dialog(); }
                if ui.button(crate::dec::dec("Exportar capas como PNG…")).on_hover_text(tr("Las capas elegidas, o todas si no hay ninguna.")).clicked() { ui.close_menu(); self.export_png(); }
                ui.separator();
                if ui.button(crate::dec::dec("Salir")).clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button(tr("Editar"), |ui| {
                if ui.button(crate::dec::dec("Deshacer  (Ctrl+Z)")).clicked() { ui.close_menu(); self.do_undo(); }
                if ui.button(crate::dec::dec("Rehacer  (Ctrl+Y)")).clicked() { ui.close_menu(); self.do_redo(); }
                ui.separator();
                if ui.button(crate::dec::dec("Duplicar  (Ctrl+D)")).clicked() { ui.close_menu(); self.duplicate(false); }
                if ui.button(crate::dec::dec("Duplicar en espejo  (Ctrl+Mayús+D)")).clicked() { ui.close_menu(); self.duplicate(true); }
                if ui.button(crate::dec::dec("Eliminar  (Supr)")).clicked() { ui.close_menu(); self.delete(); }
            });
            ui.menu_button(tr("Ver"), |ui| {
                if ui.button(crate::dec::dec("Centrar vista")).clicked() {
                    ui.close_menu();
                    self.pan = Vec2::ZERO;
                    self.zoom = 0.5;
                }
                ui.checkbox(&mut self.show_guides, tr("Mostrar puntos y guías"));
                ui.checkbox(&mut self.green, tr("Fondo verde (croma)"));
                ui.checkbox(&mut self.show_frame, tr("Mostrar el lienzo (lo que ve el visor)"));
                if self.show_frame {
                    ui.horizontal(|ui| {
                        ui.label(tr("Tamaño del lienzo"));
                        ui.add(egui::DragValue::new(&mut self.frame_size[0]).range(100.0..=8000.0).suffix(" px"));
                        ui.label("×");
                        ui.add(egui::DragValue::new(&mut self.frame_size[1]).range(100.0..=8000.0).suffix(" px"));
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (name, size) in CANVAS_PRESETS {
                            if ui.selectable_label(self.frame_size == size, name).clicked() {
                                self.frame_size = size;
                            }
                        }
                    });
                    if self.frame_size != load_canvas() {
                        save_canvas(self.frame_size);
                    }
                }
                ui.checkbox(&mut self.sway, tr("Probar movimiento"));
                ui.checkbox(&mut self.show_files, tr("Archivos"));
                ui.checkbox(&mut self.show_outlines, tr("Contornos"));
                ui.checkbox(&mut self.show_console, tr("Consola"));
                ui.checkbox(&mut self.show_perf, tr("Rendimiento del programa"));
                ui.checkbox(&mut self.positions_only, tr("Giro a 1/4: reflejar solo posiciones"));
                ui.separator();
                self.pixel_menu(ui);
            });
            ui.menu_button(tr("Capas"), |ui| self.layer_menu(ui));
            ui.menu_button(tr("Animación"), |ui| {
                let mut testing = self.testing;
                if ui.checkbox(&mut testing, tr("Modo de prueba  (F5)")).changed() {
                    ui.close_menu();
                    self.set_testing(testing);
                }
                ui.separator();
                if ui.button(crate::dec::dec("Rastreo facial…")).clicked() {
                    ui.close_menu();
                    self.show_tracking = true;
                }
                if crate::updater::visor_path().is_some() && ui.button(crate::dec::dec("Abrir en visor")).clicked() {
                    ui.close_menu();
                    self.open_in_viewer();
                }
                ui.menu_button(tr("Usar selección como"), |ui| self.role_menu(ui));
                if ui.button(crate::dec::dec("Alinear con su pareja")).clicked() {
                    ui.close_menu();
                    self.align_with_partner();
                }
            });
            ui.menu_button(tr("Opciones"), |ui| {
                ui.label(tr("Tamaño de la interfaz"));
                let current = ui.ctx().zoom_factor();
                for (scale, name) in [(1.0, "100 %"), (1.1, "110 %"), (1.25, "125 %")] {
                    if ui.selectable_label((current - scale).abs() < 0.01, name).clicked() {
                        ui.close_menu();
                        ui.ctx().set_zoom_factor(scale);
                        save_scale(scale);
                    }
                }
                ui.separator();
                ui.checkbox(&mut self.files_start, tr("Abrir la ventana de Archivos al iniciar"));
                ui.label(tr("Ancho mínimo de la mesa de trabajo"));
                if ui.add(egui::Slider::new(&mut self.canvas_min, 200.0..=1200.0).suffix(" px")).changed() {
                    save_canvas_min(self.canvas_min);
                }
                ui.separator();
                ui.label(tr("Idioma"));
                let now = livevt2d::i18n::language();
                for l in livevt2d::i18n::Language::ALL {
                    if ui.selectable_label(l == now, trf!("{}  ·  {}", l.name(), l.english_name())).clicked() {
                        ui.close_menu();
                        livevt2d::i18n::set_language(l);
                        install_fonts(ui.ctx(), l);
                        save_language(l);
                    }
                }
            });
            self.tool_menu(ui);
            self.help_menu(ui);
        });
    }

    fn layer_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button(crate::dec::dec("Nueva capa vacía")).clicked() {
            ui.close_menu();
            let id = self.model.add("Capa", false);
            self.select(Some(id));
        }
        if ui.button(crate::dec::dec("Nuevo grupo")).clicked() {
            ui.close_menu();
            let id = self.model.add("Grupo", true);
            self.select(Some(id));
        }
        ui.separator();
        if ui.button(crate::dec::dec("Mostrar todas las capas")).clicked() {
            ui.close_menu();
            for l in &mut self.model.layers {
                l.visible = true;
            }
        }
        if ui.button(crate::dec::dec("Plegar todos los grupos")).clicked() { ui.close_menu(); self.model.fold_all(true); }
        if ui.button(crate::dec::dec("Desplegar todos los grupos")).clicked() { ui.close_menu(); self.model.fold_all(false); }
        ui.separator();
        self.selection_menu(ui);
    }

    /// Opciones sobre las capas elegidas (menú Capas y clic derecho).
    fn selection_menu(&mut self, ui: &mut egui::Ui) {
        self.selection_menu_with(ui, true);
    }

    /// `extras`: copiar, pegar y girar (el menú de la herramienta Seleccionar ya los trae).
    fn selection_menu_with(&mut self, ui: &mut egui::Ui, extras: bool) {
        if extras {
            let any = !self.selection.is_empty();
            if any && ui.button(crate::dec::dec("Copiar  (Ctrl+C)")).clicked() { ui.close_menu(); self.copy_selection(false); }
            if any && ui.button(crate::dec::dec("Cortar  (Ctrl+X)")).clicked() { ui.close_menu(); self.copy_selection(true); }
            if !self.live_clip().is_empty() && ui.button(crate::dec::dec("Pegar  (Ctrl+V)")).clicked() { ui.close_menu(); self.paste_at(None); }
            ui.separator();
        }
        if self.selection.is_empty() {
            ui.label(tr("No hay capas elegidas."));
            return;
        }
        if extras {
            self.rotate_menu(ui);
        }
        ui.menu_button(tr("Parte del cuerpo"), |ui| self.role_menu(ui));
        {
            let ids = self.selection.clone();
            let all = ids.iter().all(|&i| self.model.get(i).is_some_and(|l| l.is_mask));
            if ui.button(if all { "Dejar de usar como máscara" } else { "Usar como máscara" }).clicked() {
                ui.close_menu();
                for &i in &ids {
                    if let Some(l) = self.model.get_mut(i) {
                        l.is_mask = !all;
                    }
                }
                self.status = if all { "Ya no se usa como máscara.".into() } else { "Añadida a la lista de máscaras.".into() };
            }
            if ui.button(crate::dec::dec("Dibujar máscara con la pluma")).clicked() {
                ui.close_menu();
                self.cancel_pen();
                self.pen_mask = true;
                self.tool = Tool::Pen;
                self.status = "Dibuja el contorno de la máscara sobre una capa con imagen; cierra el trazo en el primer punto.".into();
            }
        }
        if ui.button(crate::dec::dec("Preparar para variaciones")).clicked() { ui.close_menu(); self.prepare_selection_for_variations(); }
        self.split_menu(ui);
        if ui.button(crate::dec::dec("Ocultar / mostrar  (H)")).clicked() { ui.close_menu(); self.toggle_hidden(); }
        if ui.button(crate::dec::dec("Renombrar  (F2)")).clicked() { ui.close_menu(); self.start_rename(); }
        if ui.button(crate::dec::dec("Agrupar  (Ctrl+G)")).clicked() { ui.close_menu(); self.group_selection(); }
        if ui.button(crate::dec::dec("Desagrupar  (Ctrl+Mayús+G)")).clicked() { ui.close_menu(); self.ungroup_selection(); }
        if ui.button(crate::dec::dec("Quitar unión")).clicked() { ui.close_menu(); self.unlink_selection(); }
        ui.separator();
        if ui.button(crate::dec::dec("Traer adelante")).clicked() { ui.close_menu(); self.shift_selection(-1); }
        if ui.button(crate::dec::dec("Enviar atrás")).clicked() { ui.close_menu(); self.shift_selection(1); }
        if ui.button(crate::dec::dec("Duplicar  (Ctrl+D)")).clicked() { ui.close_menu(); self.duplicate(false); }
        if ui.button(crate::dec::dec("Duplicar en espejo")).clicked() { ui.close_menu(); self.duplicate(true); }
        if ui.button(crate::dec::dec("Exportar como PNG…")).clicked() { ui.close_menu(); self.export_png(); }
        if ui.button(crate::dec::dec("Exportar trazado a SVG…")).clicked() { ui.close_menu(); self.export_layer_svg(); }
        if ui.button(crate::dec::dec("Eliminar  (Supr)")).clicked() { ui.close_menu(); self.delete(); }
    }

    // ---------- sprites y animación ----------

    fn role_menu(&mut self, ui: &mut egui::Ui) {
        if self.selection.is_empty() {
            ui.label(tr("Elige primero una capa."));
            return;
        }
        for side in Side::ALL {
            ui.menu_button(tr(side.eye_name()), |ui| {
                for role in Role::EYE {
                    if ui.button(tr(role.name())).clicked() {
                        ui.close_menu();
                        self.set_roles(role, side);
                    }
                }
            });
        }
        for (title, sided, single) in PARTS.into_iter().skip(1) {
            ui.menu_button(title, |ui| {
                for &role in sided {
                    for (which, label) in [(Side::Left, "izq."), (Side::Right, "der."), (Side::Both, "ambos")] {
                        if ui.button(format!("{} {label}", tr(role.name()))).clicked() {
                            ui.close_menu();
                            self.set_roles(role, which);
                        }
                    }
                }
                for &role in single {
                    if ui.button(tr(role.name())).clicked() {
                        ui.close_menu();
                        self.set_roles(role, Side::Both);
                    }
                }
            });
        }
        if ui.button(crate::dec::dec("Ninguna")).clicked() {
            ui.close_menu();
            self.set_roles(Role::None, Side::Both);
        }
    }

    pub(crate) fn set_roles(&mut self, role: Role, side: Side) {
        match self.selection.clone().as_slice() {
            &[id] => self.set_role(id, role, side),
            ids => {
                self.status = match self.model.assign_roles(ids, role, side) {
                    Some(group) => {
                        self.select(Some(group));
                        "Se agruparon las capas y el grupo quedó marcado como una sola parte.".into()
                    }
                    None => trf!("{} capas marcadas: {}.", ids.len(), role.name().to_lowercase()),
                };
            }
        }
    }

    fn set_role(&mut self, id: u32, role: Role, side: Side) {
        self.model.assign_role(id, role, side);
        self.status = match role {
            Role::None => return,
            Role::Pupil if self.model.mask_of(id).is_empty() => {
                format!("Pupila: falta marcar \"{} > Abierto\"; se agruparán solos.", side.eye_name())
            }
            Role::Pupil => "La pupila se recorta con la forma opaca del ojo abierto.".into(),
            Role::EyeHalf1 | Role::EyeHalf2 => {
                "Cuadro intermedio: la pupila se ve donde quede el blanco del ojo, así que pinta el párpado de otro color.".into()
            }
            Role::Chest => "Pecho marcado: respirará en el modo de prueba.".into(),
            Role::Face => "Cara marcada: la mandíbula bajará al abrir la boca.".into(),
            Role::FaceStill => "Cara marcada: la mandíbula no se moverá.".into(),
            _ if role.is_eye() => trf!("Marcada como {} · {}.", side.eye_name(), role.name().to_lowercase()),
            Role::TeethBottom | Role::Tongue => trf!("Marcada como {}: sigue la mandíbula.", role.name().to_lowercase()),
            _ => trf!("Marcada como {}.", role.name().to_lowercase()),
        };
    }

    /// Centra la capa sobre otra de su familia (útil con hojas de sprites).
    fn align_with_partner(&mut self) {
        let Some(id) = self.selected() else { return };
        let (role, side) = self.model.effective(id);
        let group = self.model.get(id).and_then(|l| l.group);
        let base = match role {
            Role::MouthOpen => Role::MouthClosed,
            Role::MouthClosed => Role::MouthOpen,
            Role::EyeOpen => Role::EyeClosed,
            _ => Role::EyeOpen,
        };
        let partner = self
            .model
            .layers
            .iter()
            .filter(|l| l.id != id && role.family().is_some() && l.role == base && l.side == side)
            .max_by_key(|l| l.group == group)
            .map(|l| l.id);
        let center = |a: &App, id: u32| a.bounds_of(&[id]).map(|(lo, hi)| a.root_xf().inverse((lo + hi) * 0.5));
        let (Some(from), Some(to)) = (center(self, id), partner.and_then(|p| center(self, p))) else {
            self.status = "Marca antes las dos partes (por ejemplo boca cerrada y abierta).".into();
            return;
        };
        let driver = self.model.get(id).and_then(|l| l.parent.or(l.group));
        let frame = driver.map(|d| self.model.world(d)).unwrap_or(Xf::ID);
        if let Some(l) = self.model.get_mut(id) {
            l.pos = l.pos + (frame.inverse(to) - frame.inverse(from));
        }
    }

    pub(crate) fn set_testing(&mut self, on: bool) {
        self.testing = on;
        self.editing = None;
        self.active = None;
        self.capturing = None;
        self.editing_shape = None;
        self.forced_shape = None;
        self.drawing_mask = None;
        self.jaw_pen = None;
        self.preview_look = false;
        self.turned = false;
        self.live_face = None;
        if on {
            self.prepare_tracking_test();
        }
        self.turn = 0.0;
        self.mirrored = false;
        self.jaw_open = 0.0;
        self.mic = None;
        self.drag = Drag::None;
        self.cancel_pen();
        self.look.clear();
        self.mouth_until = 0.0;
        self.face = Face::default();
        if on {
            match audio::Mic::open() {
                Ok(mic) => self.mic = Some(mic),
                Err(e) => self.status = trf!("Sin micrófono ({}). Pestañeo y mirada siguen funcionando.", e),
            }
        }
    }

    /// Actualiza boca, ojos, respiración y mirada.
    fn animate(&mut self, ctx: &egui::Context) {
        let (now, dt, shift, q, e, pointer, window) = ctx.input(|i| {
            (
                i.time,
                i.stable_dt.min(0.1),
                i.modifiers.shift,
                i.key_down(egui::Key::Q),
                i.key_down(egui::Key::E),
                i.pointer.hover_pos(),
                i.viewport().inner_rect,
            )
        });
        self.breath = if self.testing || self.sway {
            0.5 - 0.5 * (now as f32 * self.breath_rate / 60.0 * std::f32::consts::TAU).cos()
        } else {
            0.0
        };
        if !self.testing {
            // Al editar se ve el cuadro que esté elegido; si no, reposo.
            let mut face = Face::default();
            for &id in &self.selection {
                let (role, side) = self.model.effective(id);
                if role == Role::MouthOpen {
                    face.mouth_open = true;
                }
                if role.is_eye() && role != Role::Pupil {
                    let closure = self.model.closure_of(side, role);
                    if side != Side::Right {
                        face.left = closure;
                    }
                    if side != Side::Left {
                        face.right = closure;
                    }
                }
            }
            if let Some((_, kind)) = self.shape_edit() {
                face.shape = Some(kind);
                face.mouth_open = Face { shape: Some(kind), ..Face::default() }.openness() > 0.3;
            }
            self.face = face;
            self.update_jaw(dt);
            self.preview_pupils(ctx, now);
            return;
        }
        let level = self.mic.as_ref().map_or(0.0, |m| m.take_level());
        self.level = level.max(self.level * 0.85);
        if level > self.threshold && self.live_face.is_none() {
            // Se mantiene un instante para que no parpadee entre sílabas.
            self.mouth_until = now + 0.12;
        }
        // La vocal del rastreo solo cuenta si alguna capa la tiene dibujada.
        let vowel = self
            .live_face
            .and_then(|c| c.shape)
            .filter(|&k| self.model.layers.iter().any(|l| l.shape(k).is_some()));
        self.face.shape = self.forced_shape.or(vowel);
        self.face.mouth_open = match (self.forced_shape, self.live_face) {
            (Some(k), _) => Face { shape: Some(k), ..Face::default() }.openness() > 0.3,
            (None, Some(c)) => c.mouth > 0.15,
            (None, None) => now < self.mouth_until,
        };
        self.update_jaw(dt);

        let held = |vk: u8, fallback: bool| input::key_down(vk).unwrap_or(fallback);
        // Mayús no pestañea si forma parte de la combinación de una expresión.
        let combo = self
            .model
            .expressions
            .iter()
            .any(|x| x.mods & keys::SHIFT != 0 && x.key != 0 && held(x.key, false));
        let both = held(input::VK_SHIFT, shift) && !combo;
        let mut pressed = [both || held(b'Q', q), both || held(b'E', e)];
        // Reflejada la escena, el ojo de la izquierda es el otro.
        if self.mirrored {
            pressed.reverse();
        }
        // El ojo sigue a la tecla; la transición solo deja ver los intermedios.
        let step = dt / 0.05;
        let mut tracked = self.live_face.map(|c| c.eyes);
        if let (true, Some(eyes)) = (self.mirrored, &mut tracked) {
            eyes.reverse();
        }
        for (side, eye) in [&mut self.face.left, &mut self.face.right].into_iter().enumerate() {
            *eye = match tracked {
                Some(t) if !pressed[side] => t[side],
                _ if pressed[side] => (*eye + step).min(1.0),
                _ => (*eye - step).max(0.0),
            };
        }

        let ppp = ctx.pixels_per_point();
        let cursor = match (input::cursor(), window) {
            (Some((x, y)), Some(w)) => Some(Pos2::new(x / ppp - w.min.x, y / ppp - w.min.y)),
            _ => pointer,
        };
        let gaze = self.live_face.map(|c| c.gaze);
        if cursor.is_none() && gaze.is_none() {
            return;
        }
        let cursor = cursor.unwrap_or_default();
        let origin = self.canvas_rect.center() + self.pan;
        // (pupila, su centro en reposo sobre la mesa)
        let pupils: Vec<(u32, V2)> = self
            .model
            .layers
            .iter()
            .filter(|l| !l.is_group && self.model.effective(l.id).0 == Role::Pupil)
            .filter_map(|l| {
                let (min, size) = self.image_rect(l.id)?;
                Some((l.id, self.world(l.id).apply(min + size * 0.5)))
            })
            .collect();
        let common = pupils.iter().fold(v2(0.0, 0.0), |a, p| a + p.1) * (1.0 / pupils.len().max(1) as f32);
        for &(id, center) in &pupils {
            let Some(safe) = self.pupil_safe(id) else { continue };
            let world = self.world(id);
            let from = if self.parallel { common } else { center };
            let seen = if self.mirrored { 2.0 * self.axis - from.x } else { from.x };
            let at = origin + Vec2::new(seen, from.y) * self.zoom;
            let flip = if self.mirrored { -1.0 } else { 1.0 };
            let (to, strength) = match gaze {
                Some(g) => (v2(g.x * flip, g.y), g.len().min(1.0)),
                None => {
                    let to = v2((cursor.x - at.x) * flip, cursor.y - at.y);
                    (to, (to.len() / 200.0).min(1.0))
                }
            };
            // Dirección vista desde la imagen (tiene en cuenta giro y reflejo).
            let dir = world.inverse(center + to) - world.inverse(center);
            let look = zone::safe_look(dir, strength, safe);
            // Se redondea para no rehacer el recorte por cambios invisibles.
            self.look.insert(id, v2(look.x.round(), look.y.round()));
        }
    }

    /// En el editor, hace girar las pupilas por el borde de su zona.
    fn preview_pupils(&mut self, ctx: &egui::Context, now: f64) {
        self.look.clear();
        if !self.preview_look {
            return;
        }
        let angle = (now % std::f64::consts::TAU) as f32 * 1.5;
        let ids: Vec<u32> = self.model.layers.iter().map(|l| l.id).collect();
        for id in ids {
            if self.model.effective(id).0 != Role::Pupil {
                continue;
            }
            let Some(safe) = self.pupil_safe(id) else { continue };
            let look = zone::safe_look(v2(angle.cos(), angle.sin()), 1.0, safe);
            self.look.insert(id, v2(look.x.round(), look.y.round()));
        }
        ctx.request_repaint();
    }

    pub(crate) fn test_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Micrófono"));
            if self.mic.is_some() {
                // Escala no lineal para que la voz normal se vea en la barra.
                ui.add(egui::ProgressBar::new(self.level.sqrt().min(1.0)).desired_width(180.0));
                ui.add(egui::Slider::new(&mut self.threshold, 0.002..=0.3).logarithmic(true).text("Umbral de la boca"));
                ui.label(if self.face.mouth_open { "ABIERTA" } else { "cerrada" });
            } else {
                ui.label(tr("no disponible"));
            }
            self.tracking_status(ui);
            self.shape_buttons(ui);
            ui.checkbox(&mut self.parallel, tr("Mirada en paralelo"));
            ui.checkbox(&mut self.positions_only, tr("A: reflejar solo posiciones"));
            ui.add(egui::Slider::new(&mut self.breath_rate, 6.0..=30.0).text("Respiraciones/min"));
            if ui.button(crate::dec::dec("Salir de la prueba")).clicked() {
                self.set_testing(false);
            }
        });
    }

    // ---------- panel derecho ----------

    fn layers_tab(&mut self, ui: &mut egui::Ui) {
        let rows = self.model.rows();
        let list_height = (ui.available_height() - 6.0).max(40.0);
        egui::ScrollArea::vertical().id_salt("capas").max_height(list_height).auto_shrink([false, false]).show(ui, |ui| {
            let eye_right = ui.max_rect().right().min(ui.clip_rect().right());
            let mut previous: Option<u32> = None;
            let mut rects: Vec<(u32, Rect)> = Vec::new();
            let (ctrl, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
            for (n, (id, depth)) in rows.iter().copied().enumerate() {
                let Some(l) = self.model.get(id) else { continue };
                let (name, mut visible, is_group, parent) = (l.name.clone(), l.visible, l.is_group, l.parent);
                let parent_name = parent.and_then(|p| self.model.get(p)).map(|p| p.name.clone());
                let row = ui.horizontal(|ui| {
                    ui.add_space(depth as f32 * 18.0);
                    let folded = self.model.folded.0.contains(&id);
                    if is_group {
                        let tip = if folded { "Desplegar" } else { "Plegar" };
                        if fold_button(ui, folded).on_hover_text(tip).clicked() {
                            self.model.toggle_folded(id);
                        }
                    } else {
                        ui.add_space(FOLD_WIDTH + ui.spacing().item_spacing.x);
                    }
                    // El ojo va pegado al borde derecho de la fila.
                    let eye_at = Pos2::new(eye_right - 12.0, ui.min_rect().center().y);
                    if eye_button(ui, id, visible, eye_at).on_hover_text(tr("Ocultar o mostrar (H)")).clicked() {
                        self.toggle_visibility(id);
                        visible = self.model.get(id).map_or(visible, |l| l.visible);
                    }
                    if self.renaming.as_ref().is_some_and(|r| r.0 == id) {
                        self.rename_field(ui);
                        return;
                    }
                    if is_group {
                        folder_icon(ui);
                    }
                    let mut label = name.clone();
                    // Vínculo con una capa que no está justo encima: se nombra.
                    if let Some(p) = &parent_name {
                        if parent != previous {
                            label += &trf!("  (unida a {})", p);
                        }
                    }
                    // Un grupo plegado avisa de que lo elegido está dentro.
                    if folded && self.selection.iter().any(|&s| s != id && self.model.depends_on(s, id)) {
                        label += "  •";
                    }
                    let mut label = egui::RichText::new(label);
                    if !self.model.is_visible(id) {
                        label = label.weak();
                    }
                    let item = ui.selectable_label(self.selection.contains(&id), label).interact(Sense::click_and_drag());
                    if item.double_clicked() {
                        self.select(Some(id));
                        self.start_rename();
                    } else if item.clicked() {
                        self.click_select(id, ctrl, shift);
                    }
                    if (item.secondary_clicked() || item.drag_started()) && !self.selection.contains(&id) {
                        self.select(Some(id));
                    }
                    if item.drag_started() {
                        self.dragging_rows = true;
                    }
                    item.context_menu(|ui| self.selection_menu(ui));
                });
                if depth > 0 {
                    // Una línea por cada nivel: sigue mientras el grupo de ese nivel tenga más capas debajo.
                    let r = row.response.rect;
                    let gap = ui.spacing().item_spacing.y;
                    let stroke = Stroke::new(1.0, Color32::from_gray(125));
                    let later = |k: usize| {
                        for r in &rows[n + 1..] {
                            if r.1 < k {
                                return false;
                            }
                            if r.1 == k {
                                return true;
                            }
                        }
                        false
                    };
                    for k in 1..=depth {
                        let x = r.left() + (k as f32 - 1.0) * 18.0 + FOLD_WIDTH * 0.5;
                        let own = k == depth;
                        let bottom = if later(k) { r.bottom() + gap } else if own { r.center().y } else { continue };
                        ui.painter().line_segment([Pos2::new(x, r.top() - gap), Pos2::new(x, bottom)], stroke);
                        if own {
                            ui.painter().line_segment([Pos2::new(x, r.center().y), Pos2::new(x + 10.0, r.center().y)], stroke);
                        }
                    }
                }
                if parent.is_some() && parent == previous {
                    let r = row.response.rect;
                    let c = Pos2::new(r.left() + depth as f32 * 18.0 + FOLD_WIDTH + 17.0, r.top() - 1.0);
                    ui.painter().add(Shape::convex_polygon(
                        vec![c + Vec2::new(-5.0, -3.0), c + Vec2::new(5.0, -3.0), c + Vec2::new(0.0, 4.0)],
                        Color32::LIGHT_GRAY,
                        Stroke::NONE,
                    ));
                }
                rects.push((id, row.response.rect));
                previous = Some(id);
            }
            if self.dragging_rows {
                self.row_drop(ui, &rects);
            }
        });
    }

    /// Botones sobre la lista: así sus menús se abren hacia abajo con espacio de sobra.
    fn layer_buttons(&mut self, ui: &mut egui::Ui) {
        {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.menu_button(tr("  +  "), |ui| {
                self.layer_menu(ui);
                if ui.button(crate::dec::dec("Importar archivo…")).clicked() {
                    ui.close_menu();
                    self.import_dialog();
                }
            });
            let gear = ui
                .menu_button(tr("      "), |ui| {
                    ui.set_min_width(210.0);
                    self.gear_options(ui);
                })
                .response
                .on_hover_text(tr("Opciones rápidas de cada pestaña"));
            let c = gear.rect.center();
            let corners = [(6.0, 0.0), (3.0, 5.2), (-3.0, 5.2), (-6.0, 0.0), (-3.0, -5.2), (3.0, -5.2)];
            ui.painter().add(Shape::convex_polygon(
                corners.iter().map(|&(x, y)| c + Vec2::new(x, y)).collect(),
                Color32::WHITE,
                Stroke::NONE,
            ));
            ui.painter().circle_filled(c, 2.0, Color32::BLACK);
        }
    }

    /// Algunas opciones útiles de cada pestaña, a mano desde la tuerca.
    fn gear_options(&mut self, ui: &mut egui::Ui) {
        ui.strong(tr("Capas"));
        if ui.button(crate::dec::dec("Plegar todos los grupos")).clicked() {
            self.model.fold_all(true);
        }
        if ui.button(crate::dec::dec("Desplegar todos los grupos")).clicked() {
            self.model.fold_all(false);
        }
        if ui.button(crate::dec::dec("Mostrar / ocultar selección")).clicked() {
            self.toggle_hidden();
        }
        ui.separator();
        ui.strong(tr("Propiedades"));
        if ui.button(crate::dec::dec("Ir a las propiedades de la capa")).clicked() {
            self.tab = Tab::Props;
        }
        ui.menu_button(tr("Rotar selección"), |ui| self.rotate_menu(ui));
        ui.separator();
        ui.strong(tr("Expresiones"));
        if ui.button(crate::dec::dec("Abrir la pestaña de expresiones")).clicked() {
            self.tab = Tab::Expressions;
        }
        ui.separator();
        ui.strong(tr("Huesos"));
        if ui.button(crate::dec::dec("Abrir la pestaña de huesos")).clicked() {
            self.tab = Tab::Bones;
        }
        ui.separator();
        ui.checkbox(&mut self.testing, tr("Modo prueba de animación"));
    }

    fn rename_field(&mut self, ui: &mut egui::Ui) {
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let Some((id, text, focus)) = &mut self.renaming else { return };
        let field = ui.text_edit_singleline(text);
        if *focus {
            field.request_focus();
            *focus = false;
        } else if field.lost_focus() {
            let (id, name) = (*id, text.trim().to_string());
            if !escape && !name.is_empty() {
                if let Some(l) = self.model.get_mut(id) {
                    l.name = name;
                }
            }
            self.renaming = None;
        }
    }

    /// Arrastre de filas: borde = reordenar, centro = unir (o meter en grupo).
    fn row_drop(&mut self, ui: &egui::Ui, rows: &[(u32, Rect)]) {
        let (pointer, released, down) =
            ui.input(|i| (i.pointer.interact_pos(), i.pointer.any_released(), i.pointer.primary_down()));
        let area = ui.clip_rect();
        let Some(p) = pointer.filter(|&p| area.contains(p)) else {
            if released || !down {
                self.dragging_rows = false;
            }
            return;
        };
        let target = rows.iter().find(|(_, r)| p.y >= r.top() && p.y <= r.bottom() + 2.0);
        let target = target.map(|&(id, r)| {
            let t = (p.y - r.top()) / (r.bottom() - r.top()).max(1.0);
            let zone = if t < 0.25 { -1 } else if t > 0.75 { 1 } else { 0 };
            (id, r, zone)
        });
        if let Some((id, r, zone)) = target {
            if !self.selection.contains(&id) {
                let line = Stroke::new(2.0, Color32::from_rgb(120, 190, 255));
                if zone == 0 {
                    ui.painter().rect_stroke(r, 3.0, line);
                } else {
                    let y = if zone < 0 { r.top() } else { r.bottom() };
                    ui.painter().line_segment([Pos2::new(area.left(), y), Pos2::new(area.right(), y)], line);
                }
            }
        }
        if !released {
            if !down {
                self.dragging_rows = false;
            }
            return;
        }
        self.dragging_rows = false;
        let mut ids = self.selection_roots();
        match target {
            // Espacio vacío: se separa de todo.
            None => {
                for id in ids {
                    self.model.attach(id, None, None);
                }
            }
            Some((to, _, zone)) => {
                if self.selection.contains(&to) {
                    return;
                }
                let into_group = self.model.get(to).is_some_and(|l| l.is_group);
                if zone == 1 {
                    ids.reverse();
                }
                for id in ids {
                    let Some(l) = self.model.get(id) else { continue };
                    let (parent, group) = (l.parent, l.group);
                    let done = match zone {
                        0 if into_group => self.model.attach(id, parent, Some(to)),
                        0 => self.model.attach(id, Some(to), group),
                        _ => self.model.move_next_to(id, to, zone == 1),
                    };
                    self.status = if !done {
                        "No se puede: las capas dependerían unas de otras.".into()
                    } else if zone == 0 && !into_group {
                        "Capas unidas.".into()
                    } else {
                        "Capas movidas.".into()
                    };
                }
            }
        }
    }

    fn props_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(tr("Vista del modelo:"));
            ui.selectable_value(&mut self.view, 0, tr("Frente"));
            ui.selectable_value(&mut self.view, 1, tr("3/4"));
        });
        ui.separator();
        if self.selection.len() > 1 {
            ui.label(trf!("{} capas seleccionadas", self.selection.len()));
            // Marcar todas de una vez.
            let marks: Vec<(Role, Side)> = self.selection.iter().filter_map(|&id| self.model.get(id)).map(|l| (l.role, l.side)).collect();
            let current = marks.first().copied().filter(|&m| marks.iter().all(|&o| o == m));
            let current = current.unwrap_or((Role::None, Side::Both));
            ui.separator();
            ui.label(tr("Parte del cuerpo de todas:"));
            if let Some((role, side)) = parts_picker(ui, current) {
                self.set_roles(role, side);
            }
            return;
        }
        let Some(id) = self.selected() else {
            ui.label(tr("Selecciona una capa."));
            return;
        };
        let Some(current) = self.model.get(id) else { return };
        let mut l = current.clone();
        let names: Vec<String> = self.sources.iter().map(|s| s.name.clone()).collect();
        let others: Vec<(u32, String, bool)> = self
            .model
            .layers
            .iter()
            .filter(|o| !self.model.depends_on(o.id, id))
            .map(|o| (o.id, o.name.clone(), o.is_group))
            .collect();
        let label_of = |id: Option<u32>| {
            id.and_then(|i| others.iter().find(|o| o.0 == i)).map(|o| o.1.clone()).unwrap_or_else(|| "Ninguna".into())
        };
        let (mut parent, mut group) = (l.parent, l.group);
        let bounds = self.image_rect(id);

        // Primero el grupo, que es lo más habitual; los grupos anidados salen como submenús.
        let nodes: Vec<Entry> = self
            .model
            .layers
            .iter()
            .filter(|o| !self.model.depends_on(o.id, id))
            .map(|o| (o.id, o.name.clone(), o.is_group, o.group))
            .collect();
        // Una rejilla de dos columnas: las etiquetas a la izquierda y todos los menús alineados.
        // Margen holgado: si el contenido fuese más ancho que el panel, este crecería en cada cuadro.
        let field = (ui.available_width() - 170.0).clamp(120.0, 420.0);
        egui::Grid::new("datos_de_la_capa").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label(tr("Nombre"));
            ui.add(egui::TextEdit::singleline(&mut l.name).desired_width(field));
            ui.end_row();
            ui.label(tr("Grupo"));
            egui::ComboBox::from_id_salt("grupo_de_la_capa").selected_text(path_label(&nodes, group)).width(field).show_ui(ui, |ui| {
                if ui.selectable_label(group.is_none(), "Ninguna").clicked() {
                    group = None;
                    ui.close_menu();
                }
                ui.separator();
                pick_node(ui, &nodes, None, &mut group, false);
            });
            ui.end_row();
            ui.label(tr("Unida a"));
            egui::ComboBox::from_id_salt("unida_a").selected_text(label_of(parent)).width(field).show_ui(ui, |ui| {
                if ui.selectable_label(parent.is_none(), "Ninguna").clicked() {
                    parent = None;
                    ui.close_menu();
                }
                ui.separator();
                pick_node(ui, &nodes, None, &mut parent, true);
            });
            ui.end_row();
            if !l.is_group {
                for (v, title) in ["Imagen de frente", "Imagen 3/4"].iter().enumerate() {
                    ui.label(*title);
                    let text = l.images[v].and_then(|i| names.get(i).cloned()).unwrap_or_else(|| "Ninguna".into());
                    egui::ComboBox::from_id_salt(("imagen_de_la_capa", v)).selected_text(text).width(field).show_ui(ui, |ui| {
                        ui.selectable_value(&mut l.images[v], None, tr("Ninguna"));
                        for (i, n) in names.iter().enumerate() {
                            ui.selectable_value(&mut l.images[v], Some(i), n.as_str());
                        }
                    });
                    ui.end_row();
                }
            }
        });
        ui.separator();
        let (mut role, mut side) = (l.role, l.side);
        ui.label(tr("Parte del cuerpo:"));
        if let Some(picked) = parts_picker(ui, (role, side)) {
            (role, side) = picked;
        }
        if role == Role::Chest {
            let mut amount = if l.range > 0.0 { l.range } else { 1.0 };
            if ui.add(egui::Slider::new(&mut amount, 0.2..=3.0).text("Intensidad de la respiración")).changed() {
                l.range = amount;
            }
        }
        if role.family().is_some() && ui.button(crate::dec::dec("Alinear con su pareja")).clicked() {
            self.align_with_partner();
            return;
        }
        self.extra_props(ui, id, &mut l, role);
        ui.separator();
        if self.editing_expression().is_some() {
            ui.label(tr("Aquí cambias la capa base, no la expresión."));
        }
        ui.horizontal(|ui| {
            if ui.button(crate::dec::dec("Duplicar")).clicked() {
                self.duplicate(false);
            }
            if ui.button(crate::dec::dec("Duplicar en espejo")).clicked() {
                self.duplicate(true);
            }
        });
        let (mut flip_x, mut flip_y) = (l.flip_x, l.flip_y);
        ui.horizontal(|ui| {
            ui.label(tr("Reflejar:"));
            ui.checkbox(&mut flip_x, tr("Horizontal"));
            ui.checkbox(&mut flip_y, tr("Vertical"));
        });
        if (flip_x, flip_y) != (l.flip_x, l.flip_y) {
            if l.is_group {
                self.center_group_pivot(id);
                if let Some(g) = self.model.get(id) {
                    (l.pos, l.pivot) = (g.pos, g.pivot);
                }
            }
            l.set_flip(flip_x, flip_y);
        }
        if !l.warp.is_empty() && ui.button(crate::dec::dec("Quitar deformación")).clicked() {
            l.warp.clear();
        }
        ui.add(egui::Slider::new(&mut l.opacity, 0.0..=1.0).text("Opacidad"));
        if !l.is_group {
            ui.collapsing(tr("Color y malla"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Tinte (multiplica)"));
                    ui.color_edit_button_srgb(&mut l.tint);
                    if l.tint != [255, 255, 255] && ui.small_button(tr("Quitar")).clicked() {
                        l.tint = [255, 255, 255];
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Colorear"));
                    ui.color_edit_button_srgb(&mut l.color);
                });
                ui.add(egui::Slider::new(&mut l.colorize, 0.0..=1.0).text("Cantidad"))
                    .on_hover_text(tr("Cambia el color conservando luces y sombras (para pelo, ropa, ojos...)"));
                ui.separator();
                let auto = sim::grid_for([0, 0], bounds.map_or(v2(480.0, 480.0), |r| r.1));
                let mut manual = l.grid != [0, 0];
                if ui.checkbox(&mut manual, tr("Malla manual")).on_hover_text(tr("Más divisiones deforman mejor pero cuestan más")).changed() {
                    l.grid = if manual { [auto.0 as u8, auto.1 as u8] } else { [0, 0] };
                }
                if manual {
                    ui.add(egui::Slider::new(&mut l.grid[0], 2..=80).text("Columnas"));
                    ui.add(egui::Slider::new(&mut l.grid[1], 2..=80).text("Filas"));
                } else {
                    ui.label(trf!("Automática: {} × {} divisiones", auto.0, auto.1));
                }
            });
        }
        ui.add(egui::DragValue::new(&mut l.pos.x).prefix("X "));
        ui.add(egui::DragValue::new(&mut l.pos.y).prefix("Y "));
        ui.add(egui::Slider::new(&mut l.scale, 0.05..=5.0).logarithmic(true).text("Escala"));
        ui.add(egui::Slider::new(&mut l.stretch.x, 0.05..=5.0).logarithmic(true).text("Ancho"));
        ui.add(egui::Slider::new(&mut l.stretch.y, 0.05..=5.0).logarithmic(true).text("Alto"));
        let mut degrees = l.rot.to_degrees();
        if ui.add(egui::Slider::new(&mut degrees, -180.0..=180.0).text("Rotación")).changed() {
            l.rot = degrees.to_radians();
        }
        if !l.clip.is_empty() {
            ui.checkbox(&mut l.cut, tr("Recortar del original"));
        }
        if !l.is_group {
            ui.separator();
            let mut on = l.physics.is_some();
            if ui.checkbox(&mut on, tr("Físicas")).changed() {
                l.physics = match bounds {
                    Some((min, size)) if on => Some(Physics::hanging(l.pivot, min, min + size)),
                    _ => None,
                };
            }
            if let Some(p) = &mut l.physics {
                // Sin gravedad, la pieza conserva su forma y solo reacciona.
                let mut falls = p.gravity > 0.0;
                ui.horizontal(|ui| {
                    if ui.selectable_label(falls, tr("Gravedad (cae y cuelga)")).clicked() && !falls {
                        (p.stiffness, p.damping, p.gravity) = (0.0, 0.1, 2500.0);
                        falls = true;
                    }
                    if ui.selectable_label(!falls, tr("Movimiento y viento")).clicked() && falls {
                        (p.stiffness, p.damping, p.gravity) = (0.18, 0.4, 0.0);
                        falls = false;
                    }
                });
                if falls {
                    ui.add(egui::Slider::new(&mut p.gravity, 100.0..=6000.0).text("Peso"));
                    ui.add(egui::Slider::new(&mut p.stiffness, 0.0..=1.0).text("Rigidez (0 = cuelga libre)"));
                } else {
                    ui.add(egui::Slider::new(&mut p.stiffness, 0.05..=1.0).text("Firmeza"));
                }
                ui.add(egui::Slider::new(&mut p.wind, 0.0..=100.0).text("Viento"));
                ui.add(egui::Slider::new(&mut p.damping, 0.0..=1.0).text("Amortiguación"));
                ui.add(egui::Slider::new(&mut p.inertia, 0.0..=1.0).text("Inercia"));
                ui.add(egui::Slider::new(&mut p.speed, 0.2..=3.0).text("Velocidad"));
                ui.label(trf!("Puntos de los que cuelga: {}", p.points.len()));
                ui.label(tr("Se añaden y mueven con la herramienta Físicas, o se reparten solos por el borde de arriba:"));
                if let Some((min, size)) = bounds {
                    ui.horizontal(|ui| {
                        for n in [1, 2, 3, 5, 7] {
                            if ui.button(n.to_string()).on_hover_text(tr("Repartir ese número de anclajes por el borde superior")).clicked() {
                                p.spread(n, min, min + size, false);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Desde la base (crece hacia arriba):"));
                        for n in [1, 2, 3] {
                            if ui.button(n.to_string()).on_hover_text(tr("Anclajes abajo y la punta libre arriba: ahoge, antenas, plumas")).clicked() {
                                p.spread(n, min, min + size, true);
                            }
                        }
                    });
                }
            }
            if !l.rest.is_empty() {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(tr("Cadena:"));
                    if ui.button(crate::dec::dec("Restablecer pose")).clicked() {
                        l.pose = l.rest.clone();
                    }
                    if ui.button(crate::dec::dec("Quitar")).clicked() {
                        l.rest.clear();
                        l.pose.clear();
                        l.chain_drive.clear();
                        l.chain_phys = false;
                        l.chain_reach = 0.0;
                    }
                });
                ui.checkbox(&mut l.chain_phys, tr("Los eslabones caen con física (el primero queda fijo)"))
                    .on_hover_text(tr("Cada eslabón cuelga del anterior como un muñeco de trapo. Usa el peso y la inercia de las físicas de la capa, o valores normales si no las tiene."));
                let mut limited = l.chain_reach > 0.0;
                if ui.checkbox(&mut limited, tr("Solo mueve lo que está cerca de la cadena")).changed() {
                    l.chain_reach = if limited { 80.0 } else { 0.0 };
                }
                if limited {
                    ui.add(egui::Slider::new(&mut l.chain_reach, 5.0..=600.0).text("Alcance (px)"));
                    ui.label(tr("Lo que queda lejos de los eslabones se mantiene fijo."));
                }
            }
        }

        let relink = (parent, group) != (l.parent, l.group);
        let new_role = ((role, side) != (l.role, l.side)).then_some((role, side));
        if let Some(slot) = self.model.get_mut(id) {
            *slot = l;
        }
        if relink {
            self.model.attach(id, parent, group);
        }
        if let Some((role, side)) = new_role {
            self.set_role(id, role, side);
        }
    }

    /// Miniatura (de unos 96 píxeles) de un archivo importado.
    fn file_thumb(&mut self, ctx: &egui::Context, i: usize) -> Option<egui::TextureHandle> {
        if let Some(t) = self.file_thumbs.get(&i) {
            return Some(t.clone());
        }
        let s = self.sources.get(i)?;
        if s.rgba.is_empty() {
            return None;
        }
        let [w, h] = s.px;
        let k = (96.0 / w.max(h).max(1) as f32).min(1.0);
        let full = image::RgbaImage::from_raw(w as u32, h as u32, s.rgba.clone())?;
        let small = image::imageops::resize(&full, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1), image::imageops::FilterType::Triangle);
        let size = [small.width() as usize, small.height() as usize];
        let t = ctx.load_texture(format!("miniatura{i}"), egui::ColorImage::from_rgba_unmultiplied(size, &small.into_raw()), egui::TextureOptions::LINEAR);
        self.file_thumbs.insert(i, t.clone());
        Some(t)
    }

    /// Ventana flotante con los archivos importados como miniaturas con su nombre.
    fn files_window(&mut self, ctx: &egui::Context) {
        if !self.show_files {
            return;
        }
        let mut open = true;
        let (mut add, mut remove) = (None, None);
        let (mut lineart, mut trace) = (None, None);
        egui::Window::new(tr("Archivos")).open(&mut open).default_size([440.0, 320.0]).show(ctx, |ui| {
            let listed: Vec<usize> = (0..self.sources.len()).filter(|&i| !self.sources[i].removed || self.model.uses_image(i) > 0).collect();
            if listed.is_empty() {
                ui.label(tr("Arrastra aquí tus PNG, JPG, PSD o SVG."));
                return;
            }
            ui.weak(tr("Doble clic: añadir como capa. Clic derecho: más opciones."));
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt("archivos").auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for i in listed {
                        let thumb = self.file_thumb(ctx, i);
                        let s = &self.sources[i];
                        let missing = s.rgba.is_empty();
                        let mut name = s.name.clone();
                        if name.chars().count() > 14 {
                            name = format!("{}…", name.chars().take(13).collect::<String>());
                        }
                        let tip = format!("{}\n{}", s.name, s.reference.path);
                        let (rect, response) = ui.allocate_exact_size(Vec2::new(104.0, 128.0), Sense::click());
                        let painter = ui.painter();
                        let hovered = response.hovered();
                        painter.rect_filled(rect, 6.0, if hovered { Color32::from_gray(52) } else { Color32::from_gray(38) });
                        let picture = Rect::from_min_size(rect.min + Vec2::new(4.0, 4.0), Vec2::splat(96.0));
                        match &thumb {
                            Some(t) => {
                                let size = t.size_vec2();
                                let fit = 96.0 / size.x.max(size.y).max(1.0);
                                let shown = Rect::from_center_size(picture.center(), size * fit);
                                painter.image(t.id(), shown, Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)), Color32::WHITE);
                            }
                            None => {
                                painter.text(picture.center(), egui::Align2::CENTER_CENTER, tr("(no encontrado)"), egui::FontId::proportional(11.0), Color32::LIGHT_RED);
                            }
                        }
                        let label = if missing { format!("{name} ⚠") } else { name };
                        painter.text(Pos2::new(rect.center().x, rect.bottom() - 12.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(12.0), Color32::WHITE);
                        let response = response.on_hover_text(tip);
                        if response.double_clicked() {
                            add = Some(i);
                        }
                        response.context_menu(|ui| {
                            if ui.button(crate::dec::dec("Añadir como capa")).clicked() {
                                ui.close_menu();
                                add = Some(i);
                            }
                            if !missing && ui.button(crate::dec::dec("Crear lineart limpio…")).clicked() {
                                ui.close_menu();
                                lineart = Some(i);
                            }
                            if !missing && ui.button(crate::dec::dec("Exportar trazado a SVG…")).clicked() {
                                ui.close_menu();
                                trace = Some(i);
                            }
                            if ui.button(crate::dec::dec("Quitar de la lista")).clicked() {
                                ui.close_menu();
                                remove = Some(i);
                            }
                        });
                    }
                });
            });
        });
        self.show_files = open;
        if let Some(i) = add {
            self.sources[i].removed = false;
            let id = self.layer_from_source(i, None);
            self.select(Some(id));
        }
        if let Some(i) = lineart {
            self.open_lineart(i);
        }
        if let Some(i) = trace {
            self.export_source_svg(i);
        }
        if let Some(i) = remove {
            self.file_thumbs.remove(&i);
            self.remove_file(i);
        }
    }

    /// Imagen (recortada a lo visible) tal como se ve la capa ahora: (ancho, alto, RGBA).
    fn layer_png(&self, id: u32) -> Option<(usize, usize, Vec<u8>)> {
        let part = self.layer_part.get(&id).and_then(|k| self.parts.get(k))?;
        let [rx0, ry0, rx1, _] = part.rect;
        let rw = rx1 - rx0;
        let [cx0, cy0, cx1, cy1] = part.content.unwrap_or(part.rect);
        let (w, h) = (cx1.checked_sub(cx0)?, cy1.checked_sub(cy0)?);
        if w == 0 || h == 0 {
            return None;
        }
        let mut out = Vec::with_capacity(w * h * 4);
        for y in cy0..cy1 {
            let start = ((y - ry0) * rw + (cx0 - rx0)) * 4;
            out.extend_from_slice(part.rgba.get(start..start + w * 4)?);
        }
        Some((w, h, out))
    }

    /// Exporta como PNG las capas elegidas (con lo que tengan debajo si son grupos) o todas.
    /// Guarda un SVG con el contorno de la imagen (por transparencia, o por contraste si es opaca).
    fn save_trace_svg(&mut self, name: &str, w: usize, h: usize, rgba: &[u8]) {
        let transparent = rgba.chunks_exact(4).any(|p| p[3] < 250);
        let mask: Vec<bool> = if transparent {
            rgba.chunks_exact(4).map(|p| p[3] > 127).collect()
        } else {
            let gray = livevt2d::lineart::gray(rgba, &livevt2d::lineart::Adjust::default());
            livevt2d::lineart::auto_mask(&gray, w, h, &livevt2d::lineart::Detect::default())
        };
        let svg = livevt2d::lineart::to_svg(&mask, w, h, [0, 0, 0], 0.6);
        let Some(path) = rfd::FileDialog::new().add_filter("SVG", &["svg"]).set_file_name(format!("{name}.svg")).save_file() else { return };
        self.status = match std::fs::write(&path, svg) {
            Ok(_) => "Trazado exportado a SVG.".into(),
            Err(e) => trf!("No se pudo guardar: {}", e),
        };
    }

    fn export_source_svg(&mut self, i: usize) {
        let Some(s) = self.sources.get(i) else { return };
        let (name, [w, h], rgba) = (s.name.clone(), s.px, s.rgba.clone());
        if rgba.len() != w * h * 4 {
            return;
        }
        self.save_trace_svg(&name, w, h, &rgba);
    }

    fn export_layer_svg(&mut self) {
        let Some(id) = self.selected() else {
            self.status = "Elige una capa con imagen.".into();
            return;
        };
        let Some((w, h, px)) = self.layer_png(id) else {
            self.status = "Elige una capa con imagen.".into();
            return;
        };
        let name = self.model.get(id).map(|l| l.name.clone()).unwrap_or_else(|| "capa".into());
        self.save_trace_svg(&name, w, h, &px);
    }

    pub(crate) fn export_png(&mut self) {
        let chosen = self.selection.clone();
        let total = self.model.layers.len();
        let ids: Vec<u32> = self
            .model
            .layers
            .iter()
            .filter(|l| !l.is_group)
            .filter(|l| {
                if chosen.is_empty() {
                    return true;
                }
                let (mut cur, mut guard) = (Some(l.id), 0);
                while let Some(c) = cur {
                    if chosen.contains(&c) {
                        return true;
                    }
                    cur = self.model.get(c).and_then(|x| x.parent.or(x.group));
                    guard += 1;
                    if guard > total {
                        break;
                    }
                }
                false
            })
            .map(|l| l.id)
            .collect();
        let items: Vec<(String, usize, usize, Vec<u8>)> = ids
            .iter()
            .filter_map(|&id| {
                let (w, h, px) = self.layer_png(id)?;
                Some((self.model.get(id)?.name.clone(), w, h, px))
            })
            .collect();
        if items.is_empty() {
            self.status = tr("No hay capas con imagen para exportar.");
            return;
        }
        let clean = |name: &str| -> String {
            let s: String = name.chars().map(|c| if c.is_alphanumeric() || " ._-".contains(c) { c } else { '_' }).collect();
            if s.trim().is_empty() { "capa".to_string() } else { s.trim().to_string() }
        };
        let write = |path: &std::path::Path, w: usize, h: usize, px: &[u8]| -> bool {
            image::RgbaImage::from_raw(w as u32, h as u32, px.to_vec()).is_some_and(|img| img.save(path).is_ok())
        };
        let mut done = 0;
        if items.len() == 1 {
            let (name, w, h, px) = &items[0];
            let Some(path) = rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name(format!("{}.png", clean(name))).save_file() else { return };
            if write(&path, *w, *h, px) {
                done = 1;
            }
        } else {
            let Some(folder) = rfd::FileDialog::new().set_title(tr("Carpeta para las imágenes")).pick_folder() else { return };
            let mut used: HashMap<String, usize> = HashMap::new();
            for (name, w, h, px) in &items {
                let base = clean(name);
                let n = used.entry(base.clone()).or_insert(0);
                *n += 1;
                let file = if *n == 1 { format!("{base}.png") } else { format!("{base}_{n}.png") };
                if write(&folder.join(file), *w, *h, px) {
                    done += 1;
                }
            }
        }
        self.status = if done == items.len() {
            trf!("Se exportaron {} imágenes PNG.", done)
        } else {
            trf!("Se exportaron {} de {} imágenes (algunas no se pudieron guardar).", done, items.len())
        };
    }

    // ---------- mesa de trabajo ----------

    pub(crate) fn root_xf(&self) -> Xf {
        let dx = if self.sway { (self.time * 3.0).sin() * 80.0 } else { 0.0 };
        Xf { t: v2(dx, 0.0), ..Xf::ID }
    }

    pub(crate) fn world(&self, id: u32) -> Xf {
        self.root_xf().then_inner(&self.model.posed_world(id, &self.blend))
    }

    fn loaded(&self, i: usize) -> bool {
        i < self.sources.len() && !self.sources[i].rgba.is_empty()
    }

    /// El dibujo propio de la capa.
    pub(crate) fn base_image(&self, id: u32) -> Option<usize> {
        let l = self.model.get(id)?;
        l.images[self.turned_images() as usize].or(l.images[0]).filter(|&i| self.loaded(i))
    }

    /// El dibujo que se ve: el de la forma de boca activa, si tiene uno.
    fn image_of(&self, id: u32) -> Option<usize> {
        let shape = self.face.viseme().and_then(|v| self.model.get(id)?.shape(v)?.image);
        shape.filter(|&i| self.loaded(i)).or_else(|| self.base_image(id))
    }

    fn swapped(&self, id: u32) -> bool {
        self.image_of(id) != self.base_image(id)
    }

    fn content(&self, image: usize, clip: &[V2]) -> (V2, V2) {
        let s = &self.sources[image];
        let [x0, y0, x1, y1] = if clip.is_empty() { s.opaque } else { zone::bounds(clip, s.px[0], s.px[1]) };
        (v2(x0 as f32, y0 as f32), v2((x1 - x0) as f32, (y1 - y0) as f32))
    }

    /// Rectángulo (origen, tamaño) del dibujo de la capa en coordenadas de su imagen.
    pub(crate) fn image_rect(&self, id: u32) -> Option<(V2, V2)> {
        let i = self.image_of(id)?;
        let clip: &[V2] = if self.swapped(id) { &[] } else { &self.model.get(id)?.clip };
        Some(self.content(i, clip))
    }

    /// Como `image_rect`, pero siempre del dibujo propio de la capa.
    pub(crate) fn base_rect(&self, id: u32) -> Option<(V2, V2)> {
        Some(self.content(self.base_image(id)?, &self.model.get(id)?.clip))
    }

    /// Para que un dibujo alternativo quede donde estaba el original. Si ambos
    /// lienzos miden igual ya coinciden; si no, se centran.
    pub(crate) fn shape_offset(&self, id: u32) -> V2 {
        let (Some(i), Some(base), Some(l)) = (self.image_of(id), self.base_image(id), self.model.get(id)) else {
            return v2(0.0, 0.0);
        };
        if i == base || self.sources[i].px == self.sources[base].px {
            return v2(0.0, 0.0);
        }
        let ((a, sa), (b, sb)) = (self.content(base, &l.clip), self.content(i, &[]));
        a + sa * 0.5 - (b + sb * 0.5)
    }

    /// Píxeles que contiene la textura de la capa: [x0, y0, x1, y1].
    fn texture_rect(&self, id: u32, image: usize) -> [usize; 4] {
        match self.layer_part.get(&id).and_then(|k| self.parts.get(k)) {
            Some(part) => part.rect,
            None => [0, 0, self.sources[image].px[0], self.sources[image].px[1]],
        }
    }

    /// Vértices de la malla en el modelo: cadena, luego físicas, luego posición.
    /// Divisiones de la malla de la capa.
    pub(crate) fn grid_of(&self, id: u32) -> sim::Dim {
        let manual = self.model.get(id).map_or([0, 0], |l| l.grid);
        let size = self.image_rect(id).map_or(v2(480.0, 480.0), |r| r.1);
        sim::grid_for(manual, size)
    }

    pub(crate) fn vertices(&self, id: u32) -> Option<Vec<V2>> {
        let (min, size) = self.image_rect(id)?;
        let l = self.model.get(id)?;
        let world = self.world(id);
        let current = self.selected() == Some(id);
        // La pluma trabaja sobre la imagen sin deformar.
        let flat = current && matches!(self.tool, Tool::Pen | Tool::Magic);
        let editing_chain = current && self.tool == Tool::Chain && !self.testing;
        let pose = match self.chain_live.get(&id) {
            Some(live) if !flat && !editing_chain && live.len() == l.rest.len() => live,
            _ if flat => &l.rest,
            _ => &l.pose,
        };
        // Cadena como huesos faciales: los puntos móviles van hacia su destino según el rastreo.
        let driven;
        let pose = if l.chain_face && !flat && l.chain_drive.iter().any(|d| d.0 > 0) && (!editing_chain || self.chain_test.iter().any(|&v| v > 0.0)) {
            driven = pose
                .iter()
                .enumerate()
                .map(|(i, &q)| match l.chain_drive.get(i) {
                    Some(&(c, target)) if c > 0 => q + (target - q) * self.chain_value(c as usize - 1),
                    _ => q,
                })
                .collect::<Vec<V2>>();
            &driven
        } else {
            pose
        };
        let mut warp = self.model.warp_with(id, &self.blend, self.face.viseme());
        self.add_smile(id, size, &mut warp);
        let mut verts = sim::mesh_reach(min, size, &warp, &l.rest, pose, l.chain_reach, sim::grid_for(l.grid, size));
        // Con estas herramientas se edita la imagen quieta.
        let editing = current && matches!(self.tool, Tool::Physics | Tool::Deform);
        if let (Some(ph), Some(live), false) = (&l.physics, self.live.get(&id), flat || editing) {
            let rest = ph.ropes();
            for v in &mut verts {
                *v = ph.hang(*v, &rest, live);
            }
        }
        if !editing {
            self.breathe(id, &mut verts, min, size);
        }
        let look = self.look.get(&id).copied().unwrap_or_default();
        let offset = self.shape_offset(id) + look;
        let mut out: Vec<V2> = verts.iter().map(|&p| world.apply(p + offset)).collect();
        if !editing {
            self.apply_jaw(id, &verts, &mut out);
            self.apply_nod(id, &mut out);
            self.apply_bones(id, &mut out);
            self.apply_arms(id, &mut out);
            if let Some(d) = self.host_sway(id) {
                for v in out.iter_mut() {
                    *v = *v + d;
                }
            }
        }
        self.mirror_view(&mut out);
        self.pixel.align(&mut out);
        Some(out)
    }

    /// Ensancha las zonas de pecho de la capa según la respiración.
    fn breathe(&self, id: u32, verts: &mut [V2], min: V2, size: V2) {
        if self.breath <= 0.0 {
            return;
        }
        let mut apply = |center: V2, radius: V2, mult: f32| {
            let amount = 0.06 * self.breath * if mult > 0.0 { mult } else { 1.0 };
            for v in verts.iter_mut() {
                *v = sim::bulge(*v, center, radius, amount);
            }
        };
        for chest in self.model.chests(id) {
            let mut lo = chest.clip[0];
            let mut hi = chest.clip[0];
            for p in &chest.clip {
                lo = v2(lo.x.min(p.x), lo.y.min(p.y));
                hi = v2(hi.x.max(p.x), hi.y.max(p.y));
            }
            apply((lo + hi) * 0.5, (hi - lo) * 0.5, chest.range);
        }
        // Una imagen de pecho suelta respira entera.
        if let Some(l) = self.model.get(id) {
            if self.model.effective(id).0 == Role::Chest && !self.model.is_chest_zone(id) {
                apply(min + size * 0.5, size * 0.5, l.range);
            }
        }
    }

    fn simulate(&mut self, dt: f32) {
        self.clock = (self.clock + dt).min(0.1);
        // Olvida el movimiento de las capas que ya no existen.
        let model = &self.model;
        self.ropes.retain(|id, _| model.get(*id).is_some());
        self.live.retain(|id, _| model.get(*id).is_some());
        self.chain_ropes.retain(|id, _| model.get(*id).is_some_and(|l| l.chain_phys));
        self.chain_live.retain(|id, _| model.get(*id).is_some_and(|l| l.chain_phys));
        // Al reflejar la escena cambian los anclajes de golpe: las cuerdas se trasladan con ellos.
        let flipped = self.sim_mirrored != self.mirrored;
        self.sim_mirrored = self.mirrored;
        // Al pasar de frente a 3/4 o 1/4 (o al volver) las físicas se reinician en su sitio:
        // sin movimiento acumulado, para que nada salga lanzado por el cambio de pose.
        if self.sim_turned != self.turned || flipped {
            self.sim_turned = self.turned;
            self.ropes.clear();
            self.chain_ropes.clear();
            self.clock = 0.0;
        }
        while self.clock >= sim::DT {
            self.clock -= sim::DT;
            self.time += sim::DT;
            for n in 0..self.model.layers.len() {
                let id = self.model.layers[n].id;
                let world = self.boned_world(id);
                let l = &self.model.layers[n];
                if l.chain_phys && l.pose.len() >= 2 && !(self.selected() == Some(id) && self.tool == Tool::Chain && !self.testing) {
                    let ph = l.physics.clone().unwrap_or_default();
                    let pose = l.pose.clone();
                    let rope = self.chain_ropes.entry(id).or_default();
                    if flipped {
                        rope.rebase(world, &pose);
                    }
                    let live = rope.step(world, &pose, &ph);
                    self.chain_live.insert(id, live);
                } else {
                    self.chain_ropes.remove(&id);
                    self.chain_live.remove(&id);
                }
                let l = &self.model.layers[n];
                match &l.physics {
                    Some(ph) => {
                        let rest = ph.ropes();
                        let ropes = self.ropes.entry(id).or_default();
                        ropes.resize_with(rest.len(), Default::default);
                        let live = ropes
                            .iter_mut()
                            .zip(&rest)
                            .filter_map(|(rope, points)| {
                                if flipped {
                                    rope.rebase(world, points);
                                }
                                <[V2; 3]>::try_from(rope.step(world, points, ph)).ok()
                            })
                            .collect();
                        self.live.insert(id, live);
                    }
                    _ => {
                        self.ropes.remove(&id);
                        self.live.remove(&id);
                    }
                }
            }
        }
    }

    pub(crate) fn pick(&self, p: V2) -> Option<u32> {
        for (id, _) in self.model.tree() {
            if !self.model.shown_in(id, self.face, &self.blend) {
                continue;
            }
            let (Some(i), Some(verts)) = (self.image_of(id), self.vertices(id)) else { continue };
            let Some((min, size)) = self.image_rect(id) else { continue };
            if let Some(uv) = sim::hit_uv_dim(p, &verts, self.grid_of(id)) {
                let (rgba, w, h) = match self.layer_part.get(&id).and_then(|k| self.parts.get(k)) {
                    Some(part) => (&part.rgba, part.rect[2] - part.rect[0], part.rect[3] - part.rect[1]),
                    None => (&self.sources[i].rgba, self.sources[i].px[0], self.sources[i].px[1]),
                };
                let [x0, y0, ..] = self.texture_rect(id, i);
                let x = ((min.x + uv.x * size.x - x0 as f32).max(0.0) as usize).min(w - 1);
                let y = ((min.y + uv.y * size.y - y0 as f32).max(0.0) as usize).min(h - 1);
                if rgba[(y * w + x) * 4 + 3] > 20 {
                    return Some(id);
                }
            }
        }
        None
    }

    /// Genera los recortes que hagan falta y sube las texturas nuevas.
    /// Crea las imágenes teñidas que hagan falta y borra las que ya no se usan.
    fn prepare_recolor(&mut self, ctx: &egui::Context) {
        let max = ctx.input(|i| i.max_texture_side).min(4096);
        let mut wanted = Vec::new();
        for l in &self.model.layers {
            let Some(i) = l.images[0] else { continue };
            if l.colorize > 0.0 && i < self.sources.len() {
                wanted.push((i, rgb_key(l.color), (l.colorize * 100.0).round() as u8, self.pixel.on, l.color));
            }
        }
        self.recolored.retain(|k, _| wanted.iter().any(|w| (w.0, w.1, w.2, w.3) == *k));
        for (i, key, amount, nearest, color) in wanted {
            if self.recolored.contains_key(&(i, key, amount, nearest)) || self.sources[i].rgba.is_empty() {
                continue;
            }
            let rgba = recolor(&self.sources[i].rgba, color, amount as f32 / 100.0);
            if let Some(t) = texture(ctx, "tinte", &rgba, self.sources[i].px, max, nearest) {
                self.recolored.insert((i, key, amount, nearest), t);
            }
        }
    }

    fn prepare(&mut self, ctx: &egui::Context) {
        if self.tool != Tool::Pen || self.pen_layer.is_some_and(|l| self.selected() != Some(l)) {
            self.cancel_pen();
        }
        let max = ctx.input(|i| i.max_texture_side).min(4096);
        self.layer_part.clear();
        for n in 0..self.model.layers.len() {
            let id = self.model.layers[n].id;
            let Some(i) = self.image_of(id) else { continue };
            let swapped = self.swapped(id);
            let clip = if swapped { Vec::new() } else { self.model.layers[n].clip.clone() };
            let holes: Vec<(Vec<V2>, bool)> = if swapped {
                Vec::new()
            } else {
                self.model.holes(id).into_iter().map(|(p, fill)| (p.to_vec(), fill)).collect()
            };
            let (role, side) = self.model.effective(id);
            let masks = if role == Role::Pupil { self.model.mask_of(id) } else { Vec::new() };
            // Con el ojo a medias, además solo se ve donde queda blanco.
            let halves = match self.model.eye_frame(side, self.face.closure(side)) {
                Some(frame @ (Role::EyeHalf1 | Role::EyeHalf2)) if role == Role::Pupil => self.model.eyes_of(id, frame),
                _ => Vec::new(),
            };
            // La máscara elegida; mientras se dibuja se ve la capa entera.
            let mask = self.model.layers[n].mask.clone().filter(|_| self.drawing_mask != Some(id));
            let mut invert = self.model.layers[n].mask_invert;
            let (mut mask_layers, mut mask_file, mut mask_polys) = (Vec::new(), None, Vec::new());
            match mask {
                Some(Mask::Layer(target)) => mask_layers = self.model.mask_layers(target),
                Some(Mask::File(k)) if self.loaded(k) => mask_file = Some(k),
                Some(Mask::Draw(polys)) => mask_polys = polys,
                _ => {}
            }
            mask_layers.retain(|&m| m != id);
            // Pupila bajo los párpados: solo se ve la franja entre ellos (al píxel, para no rehacerla sin parar).
            if role == Role::Pupil && mask_polys.is_empty() {
                if let Some(band) = self.lid_band(id) {
                    let own = self.model.posed_world(id, &self.blend);
                    mask_polys.push(band.iter().map(|&p| own.inverse(p)).map(|q| v2(q.x.round(), q.y.round())).collect());
                    invert = false;
                }
            }
            let erased = self.model.layers[n].erased.clone();
            if clip.is_empty() && holes.is_empty() && masks.is_empty()
                && mask_layers.is_empty() && mask_file.is_none() && mask_polys.is_empty() && erased.is_none()
            {
                continue;
            }
            let Some((content_min, content_size)) = self.image_rect(id) else { continue };
            // Cada ojo que recorta: su imagen, su contorno y la posición relativa.
            let world = self.model.posed_world(id, &self.blend);
            let look = self.look.get(&id).copied().unwrap_or_default() + self.shape_offset(id);
            let eyes: Vec<(usize, Vec<V2>, Xf)> = masks
                .iter()
                .filter_map(|&e| Some((self.image_of(e)?, self.model.get(e)?.clip.clone(), self.model.posed_world(e, &self.blend))))
                .collect();
            let lids: Vec<(usize, Vec<V2>, Xf)> = halves
                .iter()
                .filter_map(|&e| Some((self.image_of(e)?, self.model.get(e)?.clip.clone(), self.model.posed_world(e, &self.blend))))
                .collect();

            let covers: Vec<(usize, Vec<V2>, Xf)> = mask_layers
                .iter()
                .filter_map(|&m| Some((self.image_of(m)?, self.model.get(m)?.clip.clone(), self.model.posed_world(m, &self.blend))))
                .collect();

            let mut hasher = DefaultHasher::new();
            i.hash(&mut hasher);
            hash_points(&clip, &mut hasher);
            for (poly, fill) in &holes {
                fill.hash(&mut hasher);
                hash_points(poly, &mut hasher);
            }
            lids.len().hash(&mut hasher);
            invert.hash(&mut hasher);
            mask_file.hash(&mut hasher);
            if let Some(e) = &erased {
                (e.w, e.h, &e.runs).hash(&mut hasher);
            }
            mask_polys.len().hash(&mut hasher);
            for poly in &mask_polys {
                hash_points(poly, &mut hasher);
            }
            covers.len().hash(&mut hasher);
            for (eye, poly, xf) in eyes.iter().chain(&lids).chain(&covers) {
                eye.hash(&mut hasher);
                hash_points(poly, &mut hasher);
                // Posición de la pupila vista desde el ojo.
                let origin = xf.inverse(world.apply(look));
                hash_points(&[origin, v2(world.rot - xf.rot, world.scale / xf.scale), world.flip, xf.flip], &mut hasher);
            }
            hash_points(&[content_min, content_size], &mut hasher);
            let key = hasher.finish();
            if !self.parts.contains_key(&key) {
                let s = &mut self.sources[i];
                let [w, h] = s.px;
                let rect = if !clip.is_empty() {
                    zone::bounds(&clip, w, h)
                } else if !eyes.is_empty() || !covers.is_empty() || mask_file.is_some() || !mask_polys.is_empty() {
                    s.opaque
                } else {
                    [0, 0, w, h]
                };
                if rect[2] <= rect[0] || rect[3] <= rect[1] {
                    continue;
                }
                let borrowed: Vec<(&[V2], bool)> = holes.iter().map(|(p, f)| (p.as_slice(), *f)).collect();
                let mut rgba = zone::cut(&s.rgba, w, rect, &clip, &borrowed);
                if let Some(e) = erased.as_ref().filter(|e| e.w == w && e.h == h) {
                    let gone = e.to_mask();
                    let width = rect[2] - rect[0];
                    for (k, px) in rgba.chunks_exact_mut(4).enumerate() {
                        if gone.get((rect[1] + k / width) * w + rect[0] + k % width).copied().unwrap_or(false) {
                            px[3] = 0;
                        }
                    }
                }
                let white = eyes.first().filter(|_| !lids.is_empty()).map(|e| {
                    let eye = &mut self.sources[e.0];
                    *eye.white.get_or_insert_with(|| zone::common_color(&eye.rgba))
                });
                if !eyes.is_empty() {
                    let sources = &self.sources;
                    zone::mask(&mut rgba, rect, |p| {
                        let at = world.apply(p + look);
                        let open = eyes
                            .iter()
                            .map(|(eye, poly, xf)| alpha_at(&sources[*eye], poly, xf.inverse(at)))
                            .max()
                            .unwrap_or(255);
                        let Some(white) = white else { return open };
                        let seen = lids
                            .iter()
                            .map(|(lid, poly, xf)| {
                                let q = xf.inverse(at);
                                let source = &sources[*lid];
                                let alpha = alpha_at(source, poly, q);
                                let i = (q.y as usize * source.px[0] + q.x as usize) * 4;
                                if alpha > 0 && zone::similar(&source.rgba[i..i + 4], white) { alpha } else { 0 }
                            })
                            .max()
                            .unwrap_or(0);
                        open.min(seen)
                    });
                }
                if !covers.is_empty() || mask_file.is_some() || !mask_polys.is_empty() {
                    let sources = &self.sources;
                    zone::mask(&mut rgba, rect, |p| {
                        let alpha = if !covers.is_empty() {
                            let at = world.apply(p + look);
                            covers.iter().map(|(m, poly, xf)| alpha_at(&sources[*m], poly, xf.inverse(at))).max().unwrap_or(0)
                        } else if let Some(k) = mask_file {
                            let file = &sources[k];
                            // Mismo lienzo: coincide tal cual; si no, se estira sobre el dibujo.
                            let q = if file.px == [w, h] {
                                p
                            } else {
                                let f = p - content_min;
                                v2(f.x / content_size.x.max(1.0) * file.w, f.y / content_size.y.max(1.0) * file.h)
                            };
                            file_alpha(file, q)
                        } else if mask_polys.iter().any(|poly| zone::inside(poly, p)) {
                            255
                        } else {
                            0
                        };
                        if invert { 255 - alpha } else { alpha }
                    });
                }
                let content = livevt2d::magic::opaque_bounds(&rgba, rect[2] - rect[0], rect[3] - rect[1]).map(|b| [rect[0] + b[0], rect[1] + b[1], rect[0] + b[2], rect[1] + b[3]]);
                self.parts.insert(key, Part { rect, content, rgba, texture: None, silhouette: None });
            }
            self.layer_part.insert(id, key);
        }
        let used = &self.layer_part;
        self.parts.retain(|k, _| used.values().any(|u| u == k));
        for s in &mut self.sources {
            if s.texture.is_none() && !s.rgba.is_empty() {
                s.texture = texture(ctx, &s.name, &s.rgba, s.px, max, self.pixel.on);
            }
        }
        for part in self.parts.values_mut() {
            if part.texture.is_none() {
                let size = [part.rect[2] - part.rect[0], part.rect[3] - part.rect[1]];
                part.texture = texture(ctx, "recorte", &part.rgba, size, max, self.pixel.on);
            }
        }
        // Las siluetas solo se preparan si hay contornos.
        let outlined = self.model.outlines.iter().any(|o| o.on);
        for s in &mut self.sources {
            if !outlined {
                s.silhouette = None;
            } else if s.silhouette.is_none() && !s.rgba.is_empty() {
                s.silhouette = texture(ctx, "silueta", &silhouette_of(&s.rgba), s.px, max, self.pixel.on);
            }
        }
        for part in self.parts.values_mut() {
            if !outlined {
                part.silhouette = None;
            } else if part.silhouette.is_none() {
                let size = [part.rect[2] - part.rect[0], part.rect[3] - part.rect[1]];
                part.silhouette = texture(ctx, "silueta", &silhouette_of(&part.rgba), size, max, self.pixel.on);
            }
        }
    }

    pub(crate) fn canvas(&mut self, ui: &mut egui::Ui) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        let background = match self.backdrop {
            Backdrop::Green => Some(Color32::from_rgb(0, 255, 0)),
            Backdrop::Blue => Some(Color32::from_rgb(0, 0, 255)),
            Backdrop::Alpha => None,
            Backdrop::Gray | Backdrop::Image if self.green => Some(Color32::from_rgb(0, 255, 0)),
            Backdrop::Gray | Backdrop::Image => Some(Color32::from_gray(70)),
        };
        if let Some(color) = background {
            painter.rect_filled(rect, 4.0, color);
        }
        if let (Backdrop::Image, Some((texture, size))) = (self.backdrop, &self.backdrop_image) {
            // La imagen llena la mesa sin deformarse (recorta lo que sobre).
            let (iw, ih) = (size[0] as f32, size[1] as f32);
            let scale = (rect.width() / iw).max(rect.height() / ih);
            let (sw, sh) = (rect.width() / (iw * scale), rect.height() / (ih * scale));
            let uv = Rect::from_min_max(Pos2::new((1.0 - sw) * 0.5, (1.0 - sh) * 0.5), Pos2::new((1.0 + sw) * 0.5, (1.0 + sh) * 0.5));
            painter.image(texture.id(), rect, uv, Color32::WHITE);
        }

        self.canvas_rect = rect;
        self.navigate(ui, &response);
        let ppp = ui.ctx().pixels_per_point();
        let (zoom, origin) = self.pixel_view(rect, ppp);
        let to_screen = |p: V2| origin + Vec2::new(p.x, p.y) * zoom;
        let to_model = |p: Pos2| v2((p.x - origin.x) / zoom, (p.y - origin.y) / zoom);

        if !self.testing {
            self.interact(ui, &response, &to_screen, &to_model);
        }
        self.hover_model = response.hover_pos().map(to_model);
        if !self.testing && !matches!(self.tool, Tool::Physics | Tool::Chain) {
            // Igual que el menú de la herramienta en la barra superior.
            response.context_menu(|ui| {
                let at = self.menu_at;
                self.tool_items(ui, at);
                ui.separator();
                let full = self.tool != Tool::Select;
                self.selection_menu_with(ui, full);
            });
        }

        // El lienzo del visor va debajo de las capas y de las herramientas.
        if self.show_frame && !self.testing {
            let half = Vec2::new(self.frame_size[0], self.frame_size[1]) * 0.5;
            let frame = Rect::from_min_max(to_screen(v2(-half.x, -half.y)), to_screen(v2(half.x, half.y)));
            let line = egui::Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 255, 255, 170));
            let corners = [frame.min, Pos2::new(frame.max.x, frame.min.y), frame.max, Pos2::new(frame.min.x, frame.max.y)];
            for n in 0..4 {
                // Línea discontinua para distinguirla de los bordes de las capas.
                let (a, b) = (corners[n], corners[(n + 1) % 4]);
                let length = (b - a).length();
                let steps = (length / 12.0).max(1.0) as usize;
                for k in (0..steps).step_by(2) {
                    let (t0, t1) = (k as f32 / steps as f32, ((k + 1) as f32 / steps as f32).min(1.0));
                    painter.line_segment([a + (b - a) * t0, a + (b - a) * t1], line);
                }
            }
            painter.text(
                frame.min + Vec2::new(6.0, 4.0),
                egui::Align2::LEFT_TOP,
                trf!("Lienzo del visor · {} × {}", self.frame_size[0] as i32, self.frame_size[1] as i32),
                egui::FontId::proportional(12.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 128),
            );
        }
        self.prepare_recolor(ui.ctx());
        let mut triangle_sets: HashMap<sim::Dim, Vec<[usize; 3]>> = HashMap::new();
        let order = self.model.tree();
        let outlined = self.model.outlines.iter().any(|o| o.on);
        let mut layer_shapes: Vec<Shape> = Vec::new();
        let mut silhouettes: Vec<(egui::TextureId, Vec<egui::epaint::Vertex>, Vec<u32>)> = Vec::new();
        for &(id, _) in order.iter().rev() {
            if !self.model.shown_in(id, self.face, &self.blend) {
                continue;
            }
            let (Some(i), Some(verts)) = (self.image_of(id), self.vertices(id)) else { continue };
            let Some((min, size)) = self.image_rect(id) else { continue };
            let [x0, y0, x1, y1] = self.texture_rect(id, i);
            let layer = self.model.get(id);
            let recolor = layer.filter(|l| l.colorize > 0.0).and_then(|l| {
                self.recolored.get(&(i, rgb_key(l.color), (l.colorize * 100.0).round() as u8, self.pixel.on))
            });
            let handle: Option<&egui::TextureHandle> = match self.layer_part.get(&id).and_then(|k| self.parts.get(k)) {
                Some(part) => part.texture.as_ref(),
                None => match recolor {
                    Some(t) => Some(t),
                    None => self.sources[i].texture.as_ref(),
                },
            };
            let Some(texture) = handle else { continue };
            let silhouette: Option<egui::TextureId> = if outlined {
                match self.layer_part.get(&id).and_then(|k| self.parts.get(k)) {
                    Some(part) => part.silhouette.as_ref(),
                    None => self.sources[i].silhouette.as_ref(),
                }
                .map(|t| t.id())
            } else {
                None
            };
            let mut opacity = self.model.get(id).map(|l| l.opacity).unwrap_or(1.0);
            if self.clip_cut && self.clip.iter().any(|&c| self.model.depends_on(id, c)) {
                opacity *= 0.5;
            }
            let [tr, tg, tb] = self.model.get(id).map_or([255; 3], |l| l.tint);
            let tint = Color32::from_rgba_unmultiplied(tr, tg, tb, (opacity * 255.0) as u8);
            let mut mesh = egui::Mesh::with_texture(texture.id());
            let dim = self.grid_of(id);
            let triangles = triangle_sets.entry(dim).or_insert_with(|| sim::triangles_dim(dim));
            for (n, p) in verts.iter().enumerate() {
                let side = dim.0 + 1;
                let f = v2((n % side) as f32 / dim.0 as f32, (n / side) as f32 / dim.1 as f32);
                let uv = Pos2::new(
                    (min.x + f.x * size.x - x0 as f32) / (x1 - x0) as f32,
                    (min.y + f.y * size.y - y0 as f32) / (y1 - y0) as f32,
                );
                mesh.vertices.push(egui::epaint::Vertex { pos: to_screen(*p), uv, color: tint });
            }
            for t in triangles.iter() {
                mesh.indices.extend(t.iter().map(|&v| v as u32));
            }
            if let Some(sil) = silhouette {
                if opacity > 0.01 {
                    silhouettes.push((sil, mesh.vertices.clone(), mesh.indices.clone()));
                }
            }
            layer_shapes.push(Shape::mesh(mesh));
        }
        // Contornos: la silueta de todo el modelo repetida en círculo, debajo de las capas.
        // El último de la lista se dibuja primero, así el primero queda pegado al modelo.
        for o in self.model.outlines.iter().rev().filter(|o| o.on) {
            let radius = o.width.max(0.0) * zoom;
            let shift = Vec2::new(o.dx, o.dy) * zoom;
            let alpha = (o.alpha.clamp(0.0, 1.0) * 255.0) as u8;
            let color = Color32::from_rgba_unmultiplied(o.color[0], o.color[1], o.color[2], alpha);
            let mut offsets = vec![shift];
            if radius > 0.5 {
                let rings: &[f32] = if radius > 8.0 { &[1.0, 0.5] } else { &[1.0] };
                for &k in rings {
                    let r = radius * k;
                    let count = ((std::f32::consts::TAU * r / 2.5).ceil() as usize).clamp(8, 40);
                    for n in 0..count {
                        let a = n as f32 / count as f32 * std::f32::consts::TAU;
                        offsets.push(shift + Vec2::new(a.cos(), a.sin()) * r);
                    }
                }
            }
            for off in offsets {
                for (tex, verts, indices) in &silhouettes {
                    let mut mesh = egui::Mesh::with_texture(*tex);
                    mesh.vertices = verts.iter().map(|v| egui::epaint::Vertex { pos: v.pos + off, uv: v.uv, color }).collect();
                    mesh.indices = indices.clone();
                    painter.add(Shape::mesh(mesh));
                }
            }
        }
        for shape in layer_shapes {
            painter.add(shape);
        }

        self.pixel_grid(&painter, rect, ppp, &to_screen, &to_model);

        if !self.testing {
            if self.show_guides {
                self.guides(&painter, &to_screen);
            }
            self.toolbar(ui, rect);
        }
        self.notices(ui, rect);
    }

    /// Qué hacer ahora con la herramienta activa. `true` = paso que no hay que perderse.
    fn hint(&self) -> Option<(&'static str, bool)> {
        if self.testing {
            return Some(("Prueba: habla · Q y E guiñan · Mayús cierra ambos · A y D giran la cara · Esc sale", false));
        }
        if self.model.layers.is_empty() {
            return Some(("Arrastra imágenes PNG, JPG o PSD a la ventana para empezar.", false));
        }
        let layer = self.selected().is_some();
        if self.jaw_pen.is_some() {
            return Some(("Rodea la mandíbula (el borde de arriba a la altura de la boca) y cierra en el primer nodo", true));
        }
        if self.editing_expression().is_none() && !self.testing && self.view == 1 && self.tab != Tab::Bones {
            return Some(("Vista 3/4 (tecla D): mover, escalar, rotar y deformar solo cambia esta vista", false));
        }
        if self.drawing_mask.is_some() {
            return Some(("Dibuja el contorno manteniendo el botón; puedes hacer varios · Esc termina", true));
        }
        if self.shape_edit().is_some() {
            return Some(("Editando una forma de boca: deforma la rejilla o cambia el dibujo en Propiedades · Esc termina", true));
        }
        if self.editing_variation().is_some() {
            return Some(("Editando una variación: mueve, rota, escala o deforma capas; el ojo de la lista oculta capas en ella", true));
        }
        if self.editing_expression().is_some() {
            return Some(("Editando una expresión: mueve, rota, escala o deforma capas · Esc termina", true));
        }
        if (self.move_held || (self.move_anywhere && self.tool == Tool::Select)) && self.selected().is_some() {
            return Some(("Arrastra desde cualquier parte para mover lo elegido.", false));
        }
        Some(match self.tool {
            Tool::Select => return None,
            _ if !layer => ("Haz clic en una capa para elegirla.", false),
            Tool::Anchor => ("Haz clic donde debe girar la capa.", false),
            Tool::Deform => ("Arrastra los puntos para curvar. Ctrl+clic elige varios; Alt+arrastrar, con un recuadro.", false),
            Tool::Chain => ("Clic añade un eslabón · arrastra para deformar · clic derecho borra", false),
            Tool::Physics => ("Arrastra el rombo (anclaje) o la flecha (dirección) · doble clic añade un punto · clic derecho quita · clic en una zona azul la elige · Mayús+arrastrar crea una zona inmune", false),
            Tool::Pen if self.pen_poly.is_some() => ("Falta un paso: haz clic donde va el punto de anclaje (Enter = centro, Esc = cancelar)", true),
            Tool::Pen if self.pen.len() >= 3 => ("Cierra la zona con un clic en el primer nodo (o Enter) · Retroceso borra el último", false),
            Tool::Magic => ("Clic selecciona por color y contraste · Mayús suma · Alt resta · el menú de la herramienta quita el fondo", false),
            Tool::Pen => ("Paso 1: clic pone nodos (arrastra para curvar) · Paso 2: cerrar · Paso 3: clic para el anclaje", false),
        })
    }

    /// Avisos flotantes en la parte superior de la mesa.
    fn notices(&mut self, ui: &egui::Ui, canvas: Rect) {
        let now = ui.input(|i| i.time);
        if !self.status.is_empty() {
            let text = std::mem::take(&mut self.status);
            let seconds = 3.0 + text.len() as f64 * 0.05;
            self.toast = Some((text, now + seconds));
        }
        if self.toast.as_ref().is_some_and(|t| t.1 <= now) {
            self.toast = None;
        }
        let mut y = canvas.top() + 10.0;
        let painter = ui.painter();
        let mut draw = |text: &str, fill: Color32, ink: Color32| {
            let width = (canvas.right() - canvas.left() - 140.0).max(200.0);
            let galley = painter.layout(text.to_string(), egui::FontId::proportional(15.0), ink, width);
            let size = galley.size() + Vec2::new(28.0, 16.0);
            let r = Rect::from_min_size(Pos2::new(canvas.center().x - size.x / 2.0, y), size);
            painter.rect_filled(r, 8.0, fill);
            painter.rect_stroke(r, 8.0, Stroke::new(1.0, Color32::from_gray(140)));
            painter.galley(r.min + Vec2::new(14.0, 8.0), galley, ink);
            y = r.bottom() + 8.0;
        };
        if let Some((text, important)) = self.hint() {
            let (fill, ink) = if important {
                (Color32::from_rgb(255, 205, 60), Color32::BLACK)
            } else {
                (Color32::from_gray(30), Color32::WHITE)
            };
            draw(text, fill, ink);
        }
        if let Some((text, until)) = &self.toast {
            draw(text, Color32::from_rgb(35, 70, 110), Color32::WHITE);
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((until - now).max(0.0)));
        }
    }

    /// Rueda = vertical, Mayús+rueda = horizontal, Ctrl+rueda = zoom,
    /// botón central o Espacio = desplazamiento libre.
    fn navigate(&mut self, ui: &egui::Ui, response: &egui::Response) {
        let typing = ui.ctx().wants_keyboard_input();
        let (alt, notch) = ui.input(|i| (i.modifiers.alt, i.raw_scroll_delta.y));
        let (scroll, zoom, shift, hover, middle, space, moved) = ui.input(|i| {
            (
                i.smooth_scroll_delta,
                i.zoom_delta(),
                i.modifiers.shift,
                i.pointer.hover_pos(),
                i.pointer.button_down(egui::PointerButton::Middle),
                i.key_down(egui::Key::Space),
                i.pointer.delta(),
            )
        });
        // El botón central mueve la mesa aunque haya un arrastre con el izquierdo en curso.
        if middle && (response.hovered() || response.dragged()) {
            self.pan += moved;
        }
        if !response.hovered() && !response.dragged() {
            return;
        }
        if space && !typing && !middle {
            self.pan += moved;
        }
        if alt && !typing {
            // Alt + rueda: la capa de arriba o la de abajo en la lista.
            self.alt_scroll += notch;
            while self.alt_scroll.abs() >= 40.0 {
                let up = self.alt_scroll > 0.0;
                self.alt_scroll -= 40.0 * self.alt_scroll.signum();
                self.step_selection(if up { -1 } else { 1 });
            }
            return;
        }
        self.alt_scroll = 0.0;
        if zoom != 1.0 {
            if let Some(m) = hover {
                let old = self.zoom;
                self.zoom = self.pixel.zoomed(old, zoom, ui.ctx().pixels_per_point());
                let from_center = m - response.rect.center() - self.pan;
                self.pan -= from_center * (self.zoom / old - 1.0);
            }
        } else if shift && scroll.x == 0.0 {
            self.pan += Vec2::new(scroll.y, 0.0);
        } else {
            self.pan += scroll;
        }
    }

    /// Elige la capa que está `by` filas más allá en la lista (negativo = más arriba).
    fn step_selection(&mut self, by: i32) {
        let rows = self.model.rows();
        if rows.is_empty() {
            return;
        }
        let current = self.selection.last().and_then(|id| rows.iter().position(|r| r.0 == *id));
        let next = match current {
            Some(n) => (n as i32 + by).clamp(0, rows.len() as i32 - 1) as usize,
            None => if by < 0 { rows.len() - 1 } else { 0 },
        };
        let id = rows[next].0;
        self.select(Some(id));
        if let Some(l) = self.model.get(id) {
            self.status = trf!("Capa: {}", l.name);
        }
    }

    /// Esquinas del dibujo de una capa sobre la mesa.
    fn handles(&self, id: u32) -> Option<[V2; 4]> {
        let (min, size) = self.image_rect(id)?;
        let world = self.world(id);
        let min = min + self.shape_offset(id);
        Some([v2(0.0, 0.0), v2(size.x, 0.0), size, v2(0.0, size.y)].map(|p| world.apply(min + p)))
    }

    fn guides(&self, painter: &egui::Painter, to_screen: &dyn Fn(V2) -> Pos2) {
        let blue = Stroke::new(1.0, Color32::from_rgb(120, 190, 255));
        for &other in &self.selection {
            if let (true, Some(c)) = (Some(other) != self.selected(), self.handles(other)) {
                for n in 0..4 {
                    painter.line_segment([to_screen(c[n]), to_screen(c[(n + 1) % 4])], blue);
                }
            }
        }
        if self.tab == Tab::Bones {
            self.draw_bones(painter, to_screen);
            return;
        }
        let Some(id) = self.selected() else { return };
        let Some(l) = self.model.get(id) else { return };
        let world = self.world(id);
        let at = |p: V2| to_screen(world.apply(p));
        if self.tool == Tool::Select {
            self.draw_gizmo(painter, id, to_screen);
        }

        self.draw_mask_guides(painter, id, &at);
        self.draw_mask_outline(painter, id, to_screen);
        if self.drawing_mask == Some(id) {
            return;
        }
        if self.tool == Tool::Select {
            self.draw_safe_zone(painter, id, &at);
        }
        // Contorno de la mandíbula marcado con la pluma.
        for n in 0..l.jaw_area.len() {
            let pair = [at(l.jaw_area[n]), at(l.jaw_area[(n + 1) % l.jaw_area.len()])];
            painter.line_segment(pair, Stroke::new(1.5, Color32::from_rgb(255, 120, 90)));
        }

        if self.tool == Tool::Deform {
            let orange = TOOLS[5].1;
            let points: Vec<Pos2> = self.warp_handles(id).into_iter().map(at).collect();
            for (n, &point) in points.iter().enumerate() {
                if n % zone::WARP_COLS + 1 < zone::WARP_COLS {
                    painter.line_segment([point, points[n + 1]], Stroke::new(1.0, orange));
                }
                if n + zone::WARP_COLS < points.len() {
                    painter.line_segment([point, points[n + zone::WARP_COLS]], Stroke::new(1.0, orange));
                }
            }
            let chosen = self.picked.of(id);
            if self.picked.symmetric {
                // Eje de simetría.
                let middle = (zone::WARP_COLS - 1) / 2;
                for row in 1..zone::WARP_ROWS {
                    let pair = [points[(row - 1) * zone::WARP_COLS + middle], points[row * zone::WARP_COLS + middle]];
                    painter.line_segment(pair, Stroke::new(3.0, Color32::WHITE));
                }
            }
            let twin = |n: usize| n - n % zone::WARP_COLS + zone::WARP_COLS - 1 - n % zone::WARP_COLS;
            for (n, point) in points.into_iter().enumerate() {
                let mirrored = self.picked.symmetric && chosen.contains(&twin(n));
                let (radius, fill) = if chosen.contains(&n) || mirrored { (6.5, Color32::WHITE) } else { (5.0, orange) };
                painter.circle(point, radius, fill, Stroke::new(1.0, Color32::BLACK));
            }
            if let Drag::Box(start) = self.drag {
                let area = Rect::from_two_pos(to_screen(start), to_screen(self.picked.corner));
                painter.rect_stroke(area, 0.0, Stroke::new(1.0, Color32::WHITE));
            }
            return;
        }

        if l.role == Role::Chest {
            for n in 0..l.clip.len() {
                let edge = [at(l.clip[n]), at(l.clip[(n + 1) % l.clip.len()])];
                painter.line_segment(edge, Stroke::new(1.5, TOOLS[4].1));
            }
        }

        // Cadena de deformación: círculos verdes.
        let green = TOOLS[2].1;
        let chain: Vec<Pos2> = l.pose.iter().map(|&p| at(p)).collect();
        for w in chain.windows(2) {
            painter.line_segment([w[0], w[1]], Stroke::new(2.0, green));
        }
        for p in &chain {
            painter.circle(*p, 5.0, green, Stroke::new(1.0, Color32::BLACK));
        }
        if l.chain_face {
            // Puntos móviles: línea al destino (rombo) y color según el canal.
            let orange = Color32::from_rgb(235, 130, 35);
            for (i, &(c, target)) in l.chain_drive.iter().enumerate() {
                if c == 0 || i >= l.pose.len() {
                    continue;
                }
                painter.line_segment([at(l.pose[i]), at(target)], Stroke::new(1.5, orange));
                diamond(painter, at(target), orange);
                painter.circle(at(l.pose[i]), 7.5, Color32::TRANSPARENT, Stroke::new(2.0, orange));
            }
            if let Some((sid, i)) = self.chain_sel {
                if sid == id && i < l.pose.len() {
                    painter.circle(at(l.pose[i]), 9.5, Color32::TRANSPARENT, Stroke::new(2.0, Color32::WHITE));
                }
            }
        }

        // Físicas: rombo amarillo (anclaje fijo) y punta libre.
        if let Some(ph) = &l.physics {
            if self.tool == Tool::Physics {
                // Zonas inmunes: círculo (nada se mueve) y un aro más suave alrededor.
                // La elegida muestra sus tiradores: centro y radio, como la zona segura de las pupilas.
                let ice = Color32::from_rgb(60, 210, 220);
                for (n, &(c, r)) in ph.frozen.iter().enumerate() {
                    let chosen = self.frozen_sel == Some((id, n));
                    let (centre, radius) = (at(c), (at(c + v2(r, 0.0)) - at(c)).length());
                    painter.circle(centre, radius * 1.35, Color32::TRANSPARENT, Stroke::new(1.0, Color32::from_rgba_unmultiplied(60, 210, 220, if chosen { 140 } else { 70 })));
                    painter.circle(centre, radius, Color32::from_rgba_unmultiplied(60, 210, 220, if chosen { 70 } else { 35 }), Stroke::new(if chosen { 2.0 } else { 1.2 }, ice));
                    if chosen {
                        for h in [centre, at(c + v2(r, 0.0))] {
                            let square = Rect::from_center_size(h, Vec2::splat(9.0));
                            painter.rect_filled(square, 1.0, Color32::WHITE);
                            painter.rect_stroke(square, 1.0, Stroke::new(1.5, Color32::BLACK));
                        }
                    }
                }
            }
            if self.tool == Tool::Physics {
                let ice = Color32::from_rgb(60, 210, 220);
                for (n, poly) in ph.frozen_poly.iter().enumerate() {
                    let chosen = self.poly_sel == Some((id, n));
                    let pts: Vec<Pos2> = poly.iter().map(|&q| at(q)).collect();
                    painter.add(Shape::convex_polygon(pts.clone(), Color32::from_rgba_unmultiplied(60, 210, 220, if chosen { 60 } else { 30 }), Stroke::new(if chosen { 2.0 } else { 1.2 }, ice)));
                    if chosen {
                        for &q in &pts {
                            let square = Rect::from_center_size(q, Vec2::splat(8.0));
                            painter.rect_filled(square, 1.0, Color32::WHITE);
                            painter.rect_stroke(square, 1.0, Stroke::new(1.5, Color32::BLACK));
                        }
                    }
                }
                if self.freehand.len() > 1 {
                    let pts: Vec<Pos2> = self.freehand.iter().map(|&q| at(q)).collect();
                    for pair in pts.windows(2) {
                        painter.line_segment([pair[0], pair[1]], Stroke::new(2.0, ice));
                    }
                }
            }
            let yellow = TOOLS[3].1;
            let ropes = match self.live.get(&id) {
                Some(live) if self.tool != Tool::Physics && live.len() == ph.points.len() => live.clone(),
                _ => ph.ropes(),
            };
            let line = Stroke::new(2.0, yellow);
            for points in ropes {
                painter.line_segment([at(points[0]), at(points[1])], line);
                painter.line_segment([at(points[1]), at(points[2])], line);
                diamond(painter, at(points[0]), yellow);
                // La punta es una flecha: indica hacia dónde cuelga (el rombo es el anclaje).
                let tip = at(points[2]);
                let dir = (tip - at(points[1])).normalized();
                let dir = if dir.x.is_finite() && dir.y.is_finite() { dir } else { Vec2::new(0.0, 1.0) };
                let side = Vec2::new(-dir.y, dir.x);
                painter.add(Shape::convex_polygon(vec![tip + dir * 4.0, tip - dir * 12.0 + side * 8.0, tip - dir * 12.0 - side * 8.0], Color32::BLACK, line));
            }
        }

        if self.tool == Tool::Magic {
            self.smart_overlay(painter, id, &at);
        }

        // Zonas sacadas de esta capa.
        let purple = TOOLS[4].1;
        if self.tool == Tool::Pen {
            for z in self.model.layers.iter().filter(|z| z.zone_of == Some(id)) {
                let zone_world = self.world(z.id);
                let outline: Vec<Pos2> = z.clip.iter().map(|&p| to_screen(zone_world.apply(p))).collect();
                for n in 0..outline.len() {
                    painter.line_segment([outline[n], outline[(n + 1) % outline.len()]], Stroke::new(1.0, purple));
                }
                reticle(painter, to_screen(zone_world.apply(z.pivot)), purple);
            }
        }

        if self.pen_layer == Some(id) {
            let closed = self.pen_poly.is_some();
            let path = self.pen_poly.clone().unwrap_or_else(|| zone::flatten(&self.pen, false));
            let line = Stroke::new(2.0, Color32::WHITE);
            for w in path.windows(2) {
                painter.line_segment([at(w[0]), at(w[1])], line);
            }
            if let (true, Some(a), Some(b)) = (closed, path.first(), path.last()) {
                painter.line_segment([at(*b), at(*a)], line);
            }
            for node in &self.pen {
                if node.h != v2(0.0, 0.0) {
                    let (a, b) = (at(node.p - node.h), at(node.p + node.h));
                    painter.line_segment([a, b], Stroke::new(1.0, purple));
                    painter.circle_filled(a, 3.0, purple);
                    painter.circle_filled(b, 3.0, purple);
                }
                painter.rect_filled(Rect::from_center_size(at(node.p), Vec2::splat(8.0)), 0.0, purple);
            }
        } else {
            reticle(painter, at(l.pivot), TOOLS[1].1);
        }
    }

    fn interact(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        to_screen: &dyn Fn(V2) -> Pos2,
        to_model: &dyn Fn(Pos2) -> V2,
    ) {
        use egui::PointerButton::Primary;
        // Con Espacio se mueve la mesa: no se empieza nada, pero un arrastre en curso sigue.
        let panning = ui.input(|i| i.key_down(egui::Key::Space)) && !ui.ctx().wants_keyboard_input();
        if panning && matches!(self.drag, Drag::None) {
            return;
        }
        // `hovered` es falso sobre los botones de herramientas, que están encima.
        let pointer_on_tools = ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| toolbar_rect(response.rect).contains(p));
        let pressed = ui.input(|i| i.pointer.primary_pressed()) && response.hovered() && !pointer_on_tools && !panning;
        let down = ui.input(|i| i.pointer.primary_down());
        let pointer = ui.input(|i| i.pointer.interact_pos());

        if self.tab == Tab::Bones {
            if pressed {
                if let Some(screen) = pointer {
                    if !self.press_bone(screen, to_screen) {
                        // Fuera de los huesos, se elige la capa de debajo.
                        let hit = self.pick(to_model(screen));
                        self.select(hit);
                    }
                }
            }
            if let (true, Drag::BoneEnd(n, tip), Some(screen)) = (down, self.drag, pointer) {
                self.drag_bone(n, tip, to_model(screen));
            }
            if let (true, Drag::BonePoint(n, i), Some(screen)) = (down, self.drag, pointer) {
                if let Some(p) = self.model.bones.get_mut(n).and_then(|b| b.points.get_mut(i)) {
                    *p = to_model(screen);
                }
            }
            if !down {
                self.drag = Drag::None;
            }
            return;
        }
        if self.draw_mask_stroke(pressed, down, pointer.map(to_model), 4.0 / self.zoom) {
            return;
        }
        self.move_held = ui.input(|i| i.key_down(egui::Key::M)) && !ui.ctx().wants_keyboard_input();
        self.view_center = to_model(response.rect.center());
        let held = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
        (self.gizmo.shift, self.gizmo.ctrl) = held;
        if pressed {
            self.gizmo.pending = None;
            if let Some(screen) = pointer {
                self.gizmo.origin = to_model(screen);
                let modifiers = ui.input(|i| (i.modifiers.command, i.modifiers.shift, i.modifiers.alt));
                self.press(screen, modifiers, to_screen, to_model);
            }
        }
        if down {
            if let (Some(screen), Some(id)) = (pointer, self.selected()) {
                let p = self.constrain(to_model(screen));
                self.drag_to(id, p);
            }
        }
        if response.secondary_clicked() {
            if let Some(p) = response.interact_pointer_pos() {
                // «Aquí» en el menú es donde se hizo el clic.
                self.menu_at = to_model(p);
                // Sin nada elegido, el menú actúa sobre lo que está bajo el cursor;
                // con algo elegido se respeta, para poder usar «Mover aquí».
                if let (Tool::Select, true, Some(id)) = (self.tool, self.selection.is_empty(), self.pick(to_model(p))) {
                    if !self.selection.contains(&id) {
                        self.select(Some(id));
                    }
                }
            }
        }
        if response.double_clicked() && self.tool == Tool::Physics {
            // Doble clic: nuevo punto de físicas con el anclaje donde se hizo clic.
            if let (Some(screen), Some(id)) = (response.interact_pointer_pos(), self.selected()) {
                let local = self.world(id).inverse(to_model(screen));
                if let Some((min, size)) = self.image_rect(id) {
                    if let Some(l) = self.model.get_mut(id) {
                        let ph = l.physics.get_or_insert_with(Physics::default);
                        ph.add_point(local, min, min + size);
                    }
                    self.ropes.remove(&id);
                }
            }
        }
        if response.secondary_clicked() && self.tool == Tool::Physics {
            if let (Some(screen), Some(id)) = (response.interact_pointer_pos(), self.selected()) {
                if ui.input(|i| i.modifiers.shift) || self.near_hang(id, screen, to_screen).is_none() {
                    // Clic derecho sobre una zona inmune (no sobre un punto): la quita.
                    let local = self.world(id).inverse(to_model(screen));
                    if let Some(ph) = self.model.get_mut(id).and_then(|l| l.physics.as_mut()) {
                        if let Some(n) = ph.frozen.iter().position(|&(c, r)| (c - local).len() <= r) {
                            ph.frozen.remove(n);
                            self.frozen_sel = None;
                        } else if let Some(n) = ph.frozen_poly.iter().position(|poly| zone::inside(poly, local)) {
                            ph.frozen_poly.remove(n);
                            self.poly_sel = None;
                        }
                    }
                    self.ropes.remove(&id);
                    return;
                }
                if let Some((n, _)) = self.near_hang(id, screen, to_screen) {
                    if let Some(l) = self.model.get_mut(id) {
                        if let Some(ph) = &mut l.physics {
                            ph.points.remove(n);
                            if ph.points.is_empty() {
                                l.physics = None;
                            }
                        }
                    }
                    self.ropes.remove(&id);
                }
            }
        }
        if response.secondary_clicked() && self.tool == Tool::Chain {
            if let (Some(screen), Some(id)) = (response.interact_pointer_pos(), self.selected()) {
                if let Some(n) = self.near_point(id, screen, to_screen) {
                    if let Some(l) = self.model.get_mut(id) {
                        l.rest.remove(n);
                        l.pose.remove(n);
                        if n < l.chain_drive.len() {
                            l.chain_drive.remove(n);
                        }
                    }
                }
            }
        }
        // Soltar el botón central no termina el arrastre del izquierdo.
        let released = ui.input(|i| i.pointer.primary_released());
        if released {
            // Un clic sin arrastre sobre lo ya elegido alterna escalar y girar.
            if let (Some((id, from)), Some(at)) = (self.gizmo.pending.take(), pointer) {
                if from.distance(at) < 4.0 {
                    self.gizmo.toggle(id);
                }
            }
        }
        if (released || (!down && !response.dragged_by(Primary))) && matches!(self.drag, Drag::Freehand) {
            self.finish_freehand();
        }
        if released || (!down && !response.dragged_by(Primary)) {
            self.drag = Drag::None;
        }
    }

    /// Valor (0..1) de un canal del rastreo: mayor entre la cámara y el deslizador de prueba.
    pub(crate) fn chain_value(&self, k: usize) -> f32 {
        let live = self
            .live_face
            .map(|c| match k {
                0 => c.mouth,
                1 => c.smile,
                2 => c.eyes[0],
                _ => c.eyes[1],
            })
            .unwrap_or(0.0);
        live.max(self.chain_test[k % 4]).clamp(0.0, 1.0)
    }

    /// Cierra el trazo a mano y lo guarda como zona inmune de la capa elegida.
    fn finish_freehand(&mut self) {
        let stroke = std::mem::take(&mut self.freehand);
        let Some(id) = self.selected() else { return };
        // Se simplifica: un punto de cada varios para no guardar cientos.
        let mut poly: Vec<V2> = Vec::new();
        for q in stroke {
            if poly.last().map_or(true, |&l| (l - q).len() >= 6.0) {
                poly.push(q);
            }
        }
        if poly.len() < 3 {
            self.status = "El trazo es muy corto: dibuja un contorno cerrado alrededor de la zona.".into();
            return;
        }
        if let Some(l) = self.model.get_mut(id) {
            let ph = l.physics.get_or_insert_with(Physics::default);
            ph.frozen_poly.push(poly);
            self.poly_sel = Some((id, ph.frozen_poly.len() - 1));
        }
        self.frozen_sel = None;
        self.ropes.remove(&id);
    }

    /// Puntos de la rejilla de deformación, en coordenadas de la imagen.
    pub(crate) fn warp_handles(&self, id: u32) -> Vec<V2> {
        let Some((min, size)) = self.image_rect(id) else { return Vec::new() };
        let offsets = self.model.warp_with(id, &self.blend, self.face.viseme());
        let min = min + self.shape_offset(id);
        (0..zone::WARP_COLS * zone::WARP_ROWS)
            .map(|n| {
                let f = zone::warp_point(n);
                min + v2(size.x * f.x, size.y * f.y) + offsets.get(n).copied().unwrap_or_default()
            })
            .collect()
    }

    /// Punto de físicas bajo el cursor: (índice, es la punta).
    fn near_hang(&self, id: u32, screen: Pos2, to_screen: &dyn Fn(V2) -> Pos2) -> Option<(usize, bool)> {
        let world = self.world(id);
        let ph = self.model.get(id)?.physics.as_ref()?;
        let close = |p: V2| to_screen(world.apply(p)).distance(screen) < 10.0;
        ph.points
            .iter()
            .position(|p| close(p.1))
            .map(|n| (n, true))
            .or_else(|| ph.points.iter().position(|p| close(p.0)).map(|n| (n, false)))
    }

    fn near_point(&self, id: u32, screen: Pos2, to_screen: &dyn Fn(V2) -> Pos2) -> Option<usize> {
        let world = self.world(id);
        self.model.get(id)?.pose.iter().position(|&p| to_screen(world.apply(p)).distance(screen) < 9.0)
    }

    fn press(&mut self, screen: Pos2, ctx_modifiers: (bool, bool, bool), to_screen: &dyn Fn(V2) -> Pos2, to_model: &dyn Fn(Pos2) -> V2) {
        let p = to_model(screen);
        let (ctrl, shift, alt) = ctx_modifiers;
        // Con M (o la opción de la barra) se arrastra lo elegido desde cualquier sitio.
        if (self.move_held || (self.move_anywhere && self.tool == Tool::Select && !ctrl)) && self.selected().is_some() {
            self.start_move(p);
            return;
        }
        match self.tool {
            Tool::Select => {
                if let (1, Some(id)) = (self.selection.len(), self.selected()) {
                    if let Some(handles) = self.safe_handles(id) {
                        let world = self.world(id);
                        if let Some(n) = handles.iter().position(|&h| to_screen(world.apply(h)).distance(screen) < 7.0) {
                            self.drag = Drag::Safe(n);
                            return;
                        }
                    }
                }
                if self.press_gizmo(screen, p, to_screen) {
                    return;
                }
                let hit = self.pick(p);
                if ctrl {
                    if let Some(id) = hit {
                        self.click_select(id, true, false);
                    }
                    return;
                }
                // Mayús añade sin quitar, y deja arrastrar en una de 16 direcciones.
                if let (true, Some(id)) = (shift, hit) {
                    if !self.selection.contains(&id) {
                        self.click_select(id, true, false);
                    }
                }
                match hit {
                    Some(id) if !shift && self.selection == [id] => self.gizmo.pending = Some((id, screen)),
                    Some(id) if self.selection.contains(&id) => {}
                    _ => self.gizmo.reset(),
                }
                match hit {
                    None => self.selection.clear(),
                    Some(id) => {
                        // Dentro de un grupo ya elegido se arrastra el grupo.
                        let keep = self.selection.iter().any(|&s| {
                            s == id || (self.model.get(s).is_some_and(|g| g.is_group) && self.model.depends_on(id, s))
                        });
                        if !keep {
                            self.select(Some(id));
                        }
                        self.start_move(p);
                    }
                }
            }
            tool => {
                if self.editing_target().is_some() && tool != Tool::Deform {
                    self.status = "En una expresión o en la vista 3/4 usa Seleccionar o Deformar.".into();
                    return;
                }
                if tool == Tool::Deform {
                    self.press_deform(screen, p, ctrl, alt, to_screen);
                    return;
                }
                if self.selected().is_none() {
                    let hit = self.pick(p);
                    self.select(hit);
                }
                let Some(id) = self.selected() else {
                    self.status = "Primero selecciona una capa.".into();
                    return;
                };
                self.select(Some(id));
                let local = self.world(id).inverse(p);
                let bounds = self.image_rect(id);
                let world = self.world(id);
                match tool {
                    Tool::Chain => {
                        let target_hit = self.model.get(id).filter(|l| l.chain_face).and_then(|l| {
                            let world = self.world(id);
                            l.chain_drive.iter().position(|&(c, t)| c > 0 && to_screen(world.apply(t)).distance(screen) < 9.0)
                        });
                        if let Some(n) = target_hit {
                            self.chain_sel = Some((id, n));
                            self.drag = Drag::ChainTarget(n);
                        } else if let Some(n) = self.near_point(id, screen, to_screen) {
                            self.chain_sel = Some((id, n));
                            self.drag = Drag::Point(n);
                        } else if let Some(l) = self.model.get_mut(id) {
                            l.rest.push(local);
                            l.pose.push(local);
                        }
                    }
                    Tool::Anchor => {
                        if let Some(l) = self.model.get_mut(id) {
                            l.set_pivot(local);
                        }
                    }
                    Tool::Physics => {
                        // Modo «dibujar a mano»: el arrastre traza una zona inmune nueva.
                        if self.phys_freehand {
                            self.freehand = vec![local];
                            self.drag = Drag::Freehand;
                            return;
                        }
                        // Tiradores de la zona dibujada que está elegida.
                        if let Some((sid, n)) = self.poly_sel {
                            let poly = self.model.get(id).and_then(|l| l.physics.as_ref()).and_then(|ph| ph.frozen_poly.get(n)).cloned();
                            if let (true, Some(poly)) = (sid == id, poly) {
                                if let Some(i) = poly.iter().position(|&q| to_screen(world.apply(q)).distance(screen) < 8.0) {
                                    self.drag = Drag::PolyVertex(n, i);
                                    return;
                                }
                            }
                        }
                        // Un clic dentro de una zona dibujada la elige (y se puede arrastrar entera).
                        let polys: Vec<Vec<V2>> = self.model.get(id).and_then(|l| l.physics.as_ref()).map(|ph| ph.frozen_poly.clone()).unwrap_or_default();
                        if self.near_hang(id, screen, to_screen).is_none() {
                            if let Some(n) = polys.iter().position(|poly| zone::inside(poly, local)) {
                                self.poly_sel = Some((id, n));
                                self.frozen_sel = None;
                                self.drag = Drag::PolyMove(n, local);
                                return;
                            }
                        }
                        let zones: Vec<(V2, f32)> = self.model.get(id).and_then(|l| l.physics.as_ref()).map(|ph| ph.frozen.clone()).unwrap_or_default();
                        let hit = |p: V2| to_screen(world.apply(p)).distance(screen) < 8.0;
                        // 1. Tiradores de la zona inmune elegida: centro y radio.
                        if let Some((sid, n)) = self.frozen_sel {
                            if let (true, Some(&(c, r))) = (sid == id, zones.get(n)) {
                                if hit(c + v2(r, 0.0)) {
                                    self.drag = Drag::FreezeSize(n);
                                    return;
                                }
                                if hit(c) {
                                    self.drag = Drag::FreezeMove(n, v2(0.0, 0.0));
                                    return;
                                }
                            }
                        }
                        // 2. Mayús + arrastrar: zona inmune nueva.
                        if shift {
                            let Some(l) = self.model.get_mut(id) else { return };
                            let ph = l.physics.get_or_insert_with(Physics::default);
                            ph.frozen.push((local, 6.0));
                            let n = ph.frozen.len() - 1;
                            self.frozen_sel = Some((id, n));
                            self.drag = Drag::FreezeSize(n);
                            return;
                        }
                        // 3. Puntos de cuelgue: anclaje (rombo) y dirección (flecha).
                        match self.near_hang(id, screen, to_screen) {
                            Some((n, true)) => self.drag = Drag::PhysTip(n),
                            Some((n, false)) => self.drag = Drag::PhysAnchor(n),
                            None => {
                                // 4. Dentro de una zona inmune: se elige (y se puede arrastrar).
                                match zones.iter().position(|&(c, r)| (c - local).len() <= r) {
                                    Some(n) => {
                                        self.frozen_sel = Some((id, n));
                                        self.poly_sel = None;
                                        self.drag = Drag::FreezeMove(n, zones[n].0 - local);
                                    }
                                    None if self.phys_click_adds => {
                                        // Comportamiento temporal: un clic añade un punto.
                                        if let (Some((min, size)), Some(l)) = (bounds, self.model.get_mut(id)) {
                                            let ph = l.physics.get_or_insert_with(Physics::default);
                                            ph.add_point(local, min, min + size);
                                            self.drag = Drag::PhysAnchor(ph.points.len() - 1);
                                        }
                                        self.frozen_sel = None;
                                        self.poly_sel = None;
                                    }
                                    None => {
                                        self.frozen_sel = None;
                                        self.poly_sel = None;
                                    }
                                }
                            }
                        }
                        self.ropes.remove(&id);
                    }
                    Tool::Pen => {
                        if bounds.is_none() {
                            self.status = "La pluma necesita una capa con imagen.".into();
                            return;
                        }
                        if self.pen_layer != Some(id) {
                            self.cancel_pen();
                            self.pen_layer = Some(id);
                        }
                        if self.pen_poly.is_some() {
                            self.finish_zone(Some(local));
                        } else if self.pen.first().is_some_and(|n| to_screen(world.apply(n.p)).distance(screen) < 10.0) {
                            self.close_pen();
                        } else {
                            self.drag = Drag::Handle(self.pen.len());
                            self.pen.push(Node { p: local, h: v2(0.0, 0.0) });
                        }
                    }
                    Tool::Magic => self.smart_click(id, local, shift, alt),
                    Tool::Select | Tool::Deform => {}
                }
            }
        }
    }

    /// Recuerda dónde estaba lo elegido y empieza a arrastrarlo desde `grab`.
    fn start_move(&mut self, grab: V2) {
        let editing = self.editing_target();
        self.moving = self
            .selection_roots()
            .into_iter()
            .filter_map(|id| {
                let l = self.model.get(id)?;
                Some(match editing {
                    Some(e) => (id, self.target_pose(e, id).pos),
                    None => (id, l.pos),
                })
            })
            .collect();
        self.drag = Drag::Move { grab };
    }

    /// Lleva lo que se está moviendo tanto como hay de `grab` a `p`.
    fn apply_move(&mut self, grab: V2, p: V2) {
        let editing = self.editing_target();
        for (other, start) in self.moving.clone() {
            let driver = self.model.get(other).and_then(|l| l.parent.or(l.group));
            let base = driver.map(|x| self.world(x)).unwrap_or_else(|| self.root_xf());
            let moved = start + self.pixel.snap(base.inverse(p) - base.inverse(grab));
            match editing {
                Some(e) => self.target_pose_mut(e, other).pos = moved,
                None => {
                    if let Some(l) = self.model.get_mut(other) {
                        l.pos = moved;
                    }
                }
            }
        }
    }

    fn nudge_selection(&mut self, by: V2) {
        if self.selected().is_none() {
            return;
        }
        self.start_move(v2(0.0, 0.0));
        self.apply_move(v2(0.0, 0.0), by);
        self.drag = Drag::None;
    }

    /// Rectángulo en la mesa que ocupan esas capas y lo que cuelga de ellas.
    pub(crate) fn bounds_of(&self, ids: &[u32]) -> Option<(V2, V2)> {
        let points = self
            .model
            .layers
            .iter()
            .filter(|l| !l.is_group && ids.iter().any(|&i| self.model.depends_on(l.id, i)))
            .filter_map(|l| self.handles(l.id))
            .flatten();
        points.fold(None, |b: Option<(V2, V2)>, p| {
            let (lo, hi) = b.unwrap_or((p, p));
            Some((v2(lo.x.min(p.x), lo.y.min(p.y)), v2(hi.x.max(p.x), hi.y.max(p.y))))
        })
    }

    /// Lleva lo elegido al centro de la parte visible de la mesa.
    pub(crate) fn center_selection(&mut self) {
        let Some((lo, hi)) = self.bounds_of(&self.selection_roots()) else {
            self.status = "Elige primero una capa con imagen.".into();
            return;
        };
        let middle = (lo + hi) * 0.5;
        self.start_move(middle);
        self.apply_move(middle, self.view_center);
        self.drag = Drag::None;
    }

    /// Capas del portapapeles que siguen existiendo.
    pub(crate) fn live_clip(&self) -> Vec<u32> {
        self.clip.iter().copied().filter(|&id| self.model.get(id).is_some()).collect()
    }

    pub(crate) fn copy_selection(&mut self, cut: bool) {
        let roots = self.selection_roots();
        if roots.is_empty() {
            return;
        }
        self.status = match (cut, roots.len()) {
            (true, _) => "Cortado: aparece a media transparencia hasta que lo pegues.".into(),
            (false, 1) => "Copiada 1 capa.".into(),
            (false, n) => trf!("Copiadas {} capas.", n),
        };
        self.clip = roots;
        self.clip_cut = cut;
    }

    /// Pega en un punto de la mesa, o (sin punto) dentro del grupo de lo elegido.
    pub(crate) fn paste_at(&mut self, at: Option<V2>) {
        let ids = self.live_clip();
        if ids.is_empty() {
            self.status = "No hay nada copiado.".into();
            return;
        }
        // Dónde va, mirado antes de cambiar la selección.
        let target = self.selected().map(|id| match self.model.get(id) {
            Some(l) if l.is_group => Some(id),
            Some(l) => l.group,
            None => None,
        });
        let moved = if self.clip_cut {
            self.selection = ids.clone();
            self.clip.clear();
            self.clip_cut = false;
            ids
        } else {
            let copies = self.model.duplicate(&ids, false);
            self.selection = copies.clone();
            copies
        };
        match (at, target) {
            (Some(p), _) => self.move_selection_to(p),
            (None, Some(group)) => {
                for id in moved {
                    if group != Some(id) {
                        self.model.attach(id, None, group);
                    }
                }
            }
            (None, None) => {}
        }
        self.status = "Pegado.".into();
    }

    /// Lleva lo elegido para que su centro quede en `to`.
    pub(crate) fn move_selection_to(&mut self, to: V2) {
        let Some((lo, hi)) = self.bounds_of(&self.selection_roots()) else {
            self.status = "Elige primero una capa con imagen.".into();
            return;
        };
        let middle = (lo + hi) * 0.5;
        self.start_move(middle);
        self.apply_move(middle, to);
        self.drag = Drag::None;
    }

    /// Gira lo elegido en pasos de 90°, cada capa sobre su propio anclaje.
    pub(crate) fn rotate_selection(&mut self, quarters: i32) {
        let editing = self.editing_target();
        for id in self.selection_roots() {
            let driver = self.model.get(id).and_then(|l| l.parent.or(l.group));
            let turn = driver.map_or(1.0, |x| self.world(x).handedness());
            let by = quarters as f32 * std::f32::consts::FRAC_PI_2 * turn;
            match editing {
                Some(e) => self.target_pose_mut(e, id).rot += by,
                None => {
                    if let Some(l) = self.model.get_mut(id) {
                        l.rot += by;
                    }
                }
            }
        }
    }

    pub(crate) fn rotate_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(tr("Girar"), |ui| {
            for (label, quarters) in [("90° a la derecha", 1), ("180°", 2), ("270° (90° a la izquierda)", 3)] {
                if ui.button(label).clicked() {
                    ui.close_menu();
                    self.rotate_selection(quarters);
                }
            }
        });
    }

    pub(crate) fn toggle_hidden(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let shown = self.model.toggle_hidden(&self.selection);
        self.status = if shown { "Capas visibles.".into() } else { "Capas ocultas (H para mostrarlas).".into() };
    }

    fn drag_to(&mut self, id: u32, p: V2) {
        let world = self.world(id);
        let editing = self.editing_target();
        match self.drag {
            Drag::Move { grab } => self.apply_move(grab, p),
            Drag::Handle(n) => {
                let tolerance = 4.0 / (self.zoom * world.scale);
                if let Some(node) = self.pen.get_mut(n) {
                    let h = world.inverse(p) - node.p;
                    node.h = if h.len() > tolerance { h } else { v2(0.0, 0.0) };
                }
            }
            Drag::Scale(n) => self.drag_scale(id, n, p),
            Drag::RotateMany { center, angle } => self.drag_rotate_many(center, angle, p),
            Drag::Rotate { center, angle, start } => {
                // Si el soporte está reflejado, el giro va al revés.
                let driver = self.model.get(id).and_then(|l| l.parent.or(l.group));
                let turn = driver.map_or(1.0, |x| self.world(x).handedness());
                let mut by = ((p - center).angle() - angle) * turn;
                if self.gizmo.shift {
                    let step = std::f32::consts::TAU / 16.0;
                    by = (by / step).round() * step;
                }
                let rot = start + by;
                match editing {
                    Some(e) => self.target_pose_mut(e, id).rot = rot,
                    None => {
                        if let Some(l) = self.model.get_mut(id) {
                            l.rot = rot;
                        }
                    }
                }
            }
            Drag::Warp(n) => {
                let Some((min, size)) = self.image_rect(id) else { return };
                let f = zone::warp_point(n);
                let chosen = self.picked.of(id).to_vec();
                let (symmetric, self_pixel) = (self.picked.symmetric, self.pixel);
                let total = world.inverse(p) + self.picked.grab - self.shape_offset(id) - min - v2(size.x * f.x, size.y * f.y);
                let count = zone::WARP_COLS * zone::WARP_ROWS;
                let base = self.model.get(id).and_then(|l| l.warp.get(n).copied()).unwrap_or_default();
                // Al editar una forma de boca o una expresión se guarda en ella.
                let target = match (self.shape_edit(), editing) {
                    (Some((_, kind)), _) => self.model.get_mut(id).map(|l| (&mut l.shape_mut(kind).warp, total - base)),
                    (None, Some(e)) => Some((&mut self.target_pose_mut(e, id).warp, total - base)),
                    (None, None) => self.model.get_mut(id).map(|l| (&mut l.warp, total)),
                };
                if let Some((offsets, value)) = target {
                    offsets.resize(count, v2(0.0, 0.0));
                    // Los demás puntos elegidos se mueven lo mismo que el agarrado.
                    let step = self_pixel.snap(value - offsets[n]);
                    let mut moved: Vec<usize> = chosen.into_iter().filter(|&m| m != n && m < count).collect();
                    moved.push(n);
                    let steps = if symmetric {
                        zone::symmetric_steps(&moved, n, step)
                    } else {
                        moved.into_iter().map(|m| (m, step)).collect()
                    };
                    for (m, step) in steps {
                        offsets[m] = offsets[m] + step;
                    }
                }
            }
            Drag::Safe(n) => self.drag_safe(id, n, p),
            Drag::Box(start) => self.drag_box(id, start, p),
            drag => {
                let Some(l) = self.model.get_mut(id) else { return };
                match drag {
                    Drag::Point(n) => {
                        if let Some(q) = l.pose.get_mut(n) {
                            *q = world.inverse(p);
                        }
                    }
                    Drag::PhysAnchor(n) => {
                        if let Some(point) = l.physics.as_mut().and_then(|ph| ph.points.get_mut(n)) {
                            point.0 = world.inverse(p);
                        }
                    }
                    Drag::PhysTip(n) => {
                        if let Some(point) = l.physics.as_mut().and_then(|ph| ph.points.get_mut(n)) {
                            point.1 = world.inverse(p);
                        }
                    }
                    Drag::ChainTarget(n) => {
                        let at = world.inverse(p);
                        if let Some(d) = l.chain_drive.get_mut(n) {
                            d.1 = at;
                        }
                    }
                    Drag::PolyVertex(n, i) => {
                        let at = world.inverse(p);
                        if let Some(q) = l.physics.as_mut().and_then(|ph| ph.frozen_poly.get_mut(n)).and_then(|poly| poly.get_mut(i)) {
                            *q = at;
                        }
                    }
                    Drag::PolyMove(n, last) => {
                        let at = world.inverse(p);
                        let delta = at - last;
                        if let Some(poly) = l.physics.as_mut().and_then(|ph| ph.frozen_poly.get_mut(n)) {
                            for q in poly.iter_mut() {
                                *q = *q + delta;
                            }
                        }
                        self.drag = Drag::PolyMove(n, at);
                    }
                    Drag::Freehand => {
                        let at = world.inverse(p);
                        let step = 4.0 / self.zoom.max(0.05);
                        if self.freehand.last().map_or(true, |&q| (q - at).len() >= step) {
                            self.freehand.push(at);
                        }
                    }
                    Drag::FreezeSize(n) => {
                        let at = world.inverse(p);
                        if let Some(z) = l.physics.as_mut().and_then(|ph| ph.frozen.get_mut(n)) {
                            z.1 = (at - z.0).len().max(4.0);
                        }
                    }
                    Drag::FreezeMove(n, off) => {
                        let at = world.inverse(p);
                        if let Some(z) = l.physics.as_mut().and_then(|ph| ph.frozen.get_mut(n)) {
                            z.0 = at + off;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Barra de herramientas tipo dock: crece la que está bajo el ratón (y un poco sus
    /// vecinas), la elegida se queda más grande y se muestra el nombre.
    fn toolbar(&mut self, ui: &mut egui::Ui, canvas: Rect) {
        if self.tool_icons.is_empty() {
            self.tool_icons = TOOLS.iter().map(|(tool, _, _)| load_tool_icon(ui.ctx(), *tool)).collect();
        }
        let mouse = ui.input(|i| i.pointer.hover_pos());
        let zone = toolbar_rect(canvas).expand2(Vec2::new(24.0, 0.0));
        let near = mouse.filter(|p| zone.contains(*p));
        let mut top = canvas.min.y + DOCK_TOP;
        let mut label = None;
        for (n, (tool, color, tip)) in TOOLS.into_iter().enumerate() {
            let slot_y = canvas.min.y + DOCK_TOP + n as f32 * (DOCK_BASE + DOCK_GAP) + DOCK_BASE * 0.5;
            let mut target = if self.tool == tool { DOCK_PICKED } else { DOCK_BASE };
            if let Some(p) = near {
                let d = (p.y - slot_y) / 46.0;
                target = target.max(DOCK_BASE + (DOCK_PEAK - DOCK_BASE) * (-d * d * 1.6).exp());
            }
            let size = ui.ctx().animate_value_with_time(ui.id().with(("dock", n)), target, 0.09);
            let r = Rect::from_min_size(Pos2::new(canvas.min.x + 12.0, top), Vec2::splat(size));
            top += size + DOCK_GAP;
            let response = ui.interact(r, ui.id().with(("tool", n)), Sense::click()).on_hover_text(tip);
            if response.clicked() {
                self.tool = tool;
            }
            let painter = ui.painter();
            painter.rect_filled(r, 5.0 + size * 0.06, color);
            if self.tool == tool {
                painter.rect_stroke(r, 5.0 + size * 0.06, Stroke::new(3.0, Color32::WHITE));
            }
            if let Some(tex) = self.tool_icons.get(n).and_then(|t| t.as_ref()) {
                let glyph = Rect::from_center_size(r.center(), Vec2::splat(size * 0.86));
                painter.image(tex.id(), glyph, Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
            if response.hovered() || (near.is_none() && self.tool == tool) {
                label = Some((r, tip.split(" (").next().unwrap_or(tip)));
            }
        }
        if let Some((r, name)) = label {
            let painter = ui.painter();
            let text = tr(name);
            let width = text.chars().count() as f32 * 7.5 + 14.0;
            let back = Rect::from_min_size(Pos2::new(r.right() + 8.0, r.center().y - 11.0), Vec2::new(width, 22.0));
            painter.rect_filled(back, 6.0, Color32::from_black_alpha(205));
            painter.text(back.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(13.0), Color32::WHITE);
        }
    }
}

const DOCK_TOP: f32 = 40.0;
const DOCK_BASE: f32 = 34.0;
const DOCK_PICKED: f32 = 44.0;
const DOCK_PEAK: f32 = 58.0;
const DOCK_GAP: f32 = 6.0;

/// Zona que ocupa la barra con las herramientas ampliadas (bloquea los clics del lienzo).
fn toolbar_rect(canvas: Rect) -> Rect {
    let height = TOOLS.len() as f32 * (DOCK_PEAK + DOCK_GAP);
    Rect::from_min_size(canvas.min + Vec2::new(12.0, DOCK_TOP), Vec2::new(DOCK_PEAK, height))
}

/// Archivo donde se recuerda el tamaño de la interfaz.
fn scale_file() -> Option<PathBuf> {
    settings_file("escala.txt")
}

/// Archivo de ajustes del usuario.
/// Tamaños de lienzo (y de ventana del visor) a un clic.
pub(crate) const CANVAS_PRESETS: [(&str, [f32; 2]); 5] = [
    ("960×640", [960.0, 640.0]),
    ("1280×720", [1280.0, 720.0]),
    ("1920×1080", [1920.0, 1080.0]),
    ("2560×1440", [2560.0, 1440.0]),
    ("3840×2160", [3840.0, 2160.0]),
];

/// Tamaño del lienzo guardado (lo comparten el editor y el visor).
pub(crate) fn load_canvas() -> [f32; 2] {
    let text = settings_file("lienzo.txt").and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let mut it = text.split_whitespace().filter_map(|n| n.parse::<f32>().ok());
    match (it.next(), it.next()) {
        (Some(w), Some(h)) if (100.0..=8000.0).contains(&w) && (100.0..=8000.0).contains(&h) => [w, h],
        _ => [960.0, 640.0],
    }
}

pub(crate) fn save_canvas(size: [f32; 2]) {
    if let Some(path) = settings_file("lienzo.txt") {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, format!("{} {}", size[0], size[1]));
    }
}

fn tab_index(t: Tab) -> u8 {
    match t {
        Tab::Layers | Tab::Props => 0,
        Tab::Variations => 1,
        Tab::Expressions => 2,
        Tab::Bones => 3,
        Tab::Parallax => 4,
        Tab::Tracking => 5,
    }
}

fn tab_from_index(n: u8) -> Tab {
    match n {
        1 => Tab::Variations,
        2 => Tab::Expressions,
        3 => Tab::Bones,
        4 => Tab::Parallax,
        5 => Tab::Tracking,
        _ => Tab::Props,
    }
}

pub(crate) fn load_ui_state() -> livevt2d::uistate::UiState {
    settings_file("interfaz.txt")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| livevt2d::uistate::UiState::from_text(&t))
        .unwrap_or_default()
}

pub(crate) fn load_canvas_min() -> f32 {
    settings_file("mesa_min.txt")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| t.trim().parse::<f32>().ok())
        .map(|v| v.clamp(200.0, 1200.0))
        .unwrap_or(360.0)
}

pub(crate) fn save_canvas_min(v: f32) {
    if let Some(path) = settings_file("mesa_min.txt") {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, format!("{v}"));
    }
}

pub(crate) fn settings_file(name: &str) -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("LiveVT2d").join(name))
}

fn load_scale() -> f32 {
    scale_file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| t.trim().parse::<f32>().ok())
        .filter(|s| (1.0..=1.25).contains(s))
        .unwrap_or(1.0)
}

fn load_language() -> livevt2d::i18n::Language {
    settings_file("idioma.txt")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| livevt2d::i18n::Language::from_code(&t))
        .unwrap_or_default()
}

fn save_language(l: livevt2d::i18n::Language) {
    if let Some(path) = settings_file("idioma.txt") {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, l.code());
    }
}

/// Fuentes recortadas de Noto Sans CJK (licencia OFL, en `assets/fonts`): sin ellas
/// egui dibuja cuadrados en lugar de caracteres japoneses, chinos o coreanos.
/// Se cargan siempre para que los nombres de los idiomas se lean; la del idioma
/// elegido va primero porque los mismos ideogramas se dibujan distinto en cada uno.
fn install_fonts(ctx: &egui::Context, lang: livevt2d::i18n::Language) {
    use livevt2d::i18n::Language;
    let mut all: [(&str, &'static [u8]); 3] = [
        ("cjk-ja", include_bytes!("../assets/fonts/NotoSansCJK-JP-recortada.otf")),
        ("cjk-zh", include_bytes!("../assets/fonts/NotoSansCJK-SC-recortada.otf")),
        ("cjk-ko", include_bytes!("../assets/fonts/NotoSansCJK-KR-recortada.otf")),
    ];
    let first = match lang {
        Language::Zh => 1,
        Language::Ko => 2,
        _ => 0,
    };
    all.swap(0, first);
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in all {
        fonts.font_data.insert(name.into(), egui::FontData::from_static(bytes).into());
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            if let Some(list) = fonts.families.get_mut(&family) {
                list.push(name.into());
            }
        }
    }
    ctx.set_fonts(fonts);
}

fn save_scale(scale: f32) {
    // Si no se puede escribir, el tamaño solo dura esta sesión.
    if let Some(path) = scale_file() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, scale.to_string());
    }
}

fn rgb_key(c: [u8; 3]) -> u32 {
    (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32
}

/// Tiñe la imagen de `color` conservando luces y sombras; `amount` 0..1.
fn recolor(rgba: &[u8], color: [u8; 3], amount: f32) -> Vec<u8> {
    let mut out = rgba.to_vec();
    for px in out.chunks_exact_mut(4) {
        let lum = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32) / 255.0;
        for k in 0..3 {
            let c = color[k] as f32;
            let target = if lum < 0.5 { c * lum * 2.0 } else { c + (255.0 - c) * (lum - 0.5) * 2.0 };
            px[k] = (px[k] as f32 + (target - px[k] as f32) * amount).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

fn texture(ctx: &egui::Context, name: &str, rgba: &[u8], size: [usize; 2], max: usize, nearest: bool) -> Option<egui::TextureHandle> {
    let [w, h] = size;
    let color = if w > max || h > max {
        // Las fotos grandes se reducen solo para mostrarlas.
        let k = max as f32 / w.max(h) as f32;
        let full = image::RgbaImage::from_raw(w as u32, h as u32, rgba.to_vec())?;
        let small = image::imageops::resize(
            &full,
            ((w as f32 * k) as u32).max(1),
            ((h as f32 * k) as u32).max(1),
            image::imageops::FilterType::Triangle,
        );
        let size = [small.width() as usize, small.height() as usize];
        egui::ColorImage::from_rgba_unmultiplied(size, &small.into_raw())
    } else {
        egui::ColorImage::from_rgba_unmultiplied(size, rgba)
    };
    let filter = if nearest { egui::TextureOptions::NEAREST } else { egui::TextureOptions::LINEAR };
    Some(ctx.load_texture(name, color, filter))
}

/// Los mismos píxeles con el color blanco (solo queda la forma, por su transparencia).
fn silhouette_of(rgba: &[u8]) -> Vec<u8> {
    let mut out = rgba.to_vec();
    for p in out.chunks_exact_mut(4) {
        p[0] = 255;
        p[1] = 255;
        p[2] = 255;
    }
    out
}

fn hash_points(points: &[V2], hasher: &mut DefaultHasher) {
    points.len().hash(hasher);
    for p in points {
        (p.x.to_bits(), p.y.to_bits()).hash(hasher);
    }
}

/// Transparencia de una imagen (limitada a `clip`) en un punto suyo.
fn alpha_at(s: &Source, clip: &[V2], p: V2) -> u8 {
    let [w, h] = s.px;
    if p.x < 0.0 || p.y < 0.0 || p.x >= w as f32 || p.y >= h as f32 || (!clip.is_empty() && !zone::inside(clip, p)) {
        return 0;
    }
    s.rgba.get((p.y as usize * w + p.x as usize) * 4 + 3).copied().unwrap_or(0)
}

/// Valor de una máscara de archivo: su transparencia o, si no tiene, su brillo.
fn file_alpha(s: &Source, p: V2) -> u8 {
    let [w, h] = s.px;
    if p.x < 0.0 || p.y < 0.0 || p.x >= w as f32 || p.y >= h as f32 {
        return 0;
    }
    let i = (p.y as usize * w + p.x as usize) * 4;
    let Some(px) = s.rgba.get(i..i + 4) else { return 0 };
    if s.solid {
        ((px[0] as u32 * 3 + px[1] as u32 * 6 + px[2] as u32) / 10) as u8
    } else {
        px[3]
    }
}

fn diamond(painter: &egui::Painter, c: Pos2, fill: Color32) {
    let points = vec![c + Vec2::new(0.0, -9.0), c + Vec2::new(9.0, 0.0), c + Vec2::new(0.0, 9.0), c + Vec2::new(-9.0, 0.0)];
    painter.add(Shape::convex_polygon(points, fill, Stroke::new(1.5, Color32::BLACK)));
}

fn reticle(painter: &egui::Painter, c: Pos2, fill: Color32) {
    painter.circle(c, 8.0, fill, Stroke::new(1.0, Color32::BLACK));
    let s = Stroke::new(2.0, Color32::BLACK);
    painter.line_segment([c - Vec2::new(12.0, 0.0), c + Vec2::new(12.0, 0.0)], s);
    painter.line_segment([c - Vec2::new(0.0, 12.0), c + Vec2::new(0.0, 12.0)], s);
    painter.circle_filled(c, 3.0, Color32::WHITE);
}

/// Dibujo de cada herramienta (PNG con borde negro, hechos en Inkscape).
fn tool_icon_bytes(tool: Tool) -> &'static [u8] {
    match tool {
        Tool::Select => include_bytes!("../assets/iconos/select.png"),
        Tool::Anchor => include_bytes!("../assets/iconos/anchor.png"),
        Tool::Chain => include_bytes!("../assets/iconos/chain.png"),
        Tool::Physics => include_bytes!("../assets/iconos/physics.png"),
        Tool::Pen => include_bytes!("../assets/iconos/pen.png"),
        Tool::Deform => include_bytes!("../assets/iconos/deform.png"),
        Tool::Magic => include_bytes!("../assets/iconos/magic.png"),
    }
}

fn load_tool_icon(ctx: &egui::Context, tool: Tool) -> Option<egui::TextureHandle> {
    let rgba = image::load_from_memory(tool_icon_bytes(tool)).ok()?.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, &rgba.into_raw());
    Some(ctx.load_texture(format!("herramienta{}", tool as usize), color, egui::TextureOptions::LINEAR))
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.editor_heartbeat(ctx);
        self.close_guard(ctx);
        if let Some(n) = self.viewer.thumb_wait.filter(|_| !self.viewer.is_viewer) {
            // Miniatura de un modelo recién abierto, cuando ya se dibujó.
            if n == 0 {
                self.viewer.thumb_wait = None;
                if let Some(p) = self.path.clone() {
                    self.write_thumbnail(&p);
                }
            } else {
                self.viewer.thumb_wait = Some(n - 1);
                ctx.request_repaint();
            }
        }
        if self.home {
            self.home_screen(ctx);
            return;
        }
        self.help_window(ctx);
        if let Some(tag) = self.restart_asked.take() {
            self.ask_restart(ctx, &tag);
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !dropped.is_empty() {
            self.import(&dropped);
        }
        self.shortcuts(ctx);
        let dt = ctx.input(|i| i.stable_dt);
        self.simulate(dt);
        self.poll_tracking(ctx);
        self.update_expressions(ctx);
        self.update_turn(ctx);
        if self.tool != Tool::Pen {
            self.pen_mask = false;
        }
        if self.tool != Tool::Pen || self.jaw_pen != self.selected() {
            self.jaw_pen = None;
        }
        self.editing_shape = self.shape_edit();
        self.model.prune_shapes(self.editing_shape);
        self.animate(ctx);
        self.prepare(ctx);

        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::Frame::none().inner_margin(6.0).show(ui, |ui| self.menu(ui));
        });
        if self.testing {
            egui::TopBottomPanel::bottom("prueba").show(ctx, |ui| self.test_panel(ui));
            ctx.request_repaint();
        }
        if self.show_perf {
            let usage = self.perf.update();
            let dt = ctx.input(|i| i.unstable_dt) * 1000.0;
            self.frame_ms += (dt - self.frame_ms) * 0.1;
            let texture_mb: f32 = self.sources.iter().filter(|s| s.texture.is_some()).map(|s| (s.px[0] * s.px[1] * 4) as f32).sum::<f32>() / (1024.0 * 1024.0);
            let layers = self.model.layers.iter().filter(|l| !l.is_group).count();
            egui::TopBottomPanel::bottom("rendimiento").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(format!("LiveVT2d  ·  CPU {:.1} %  ·  Memoria {:.0} MB", usage.cpu, usage.memory_mb));
                    ui.separator();
                    ui.label(format!("Un cuadro cada {:.1} ms (~{:.0} fps)", self.frame_ms, 1000.0 / self.frame_ms.max(1.0)));
                    ui.separator();
                    ui.label(format!("{layers} capas  ·  texturas ≈ {texture_mb:.0} MB"));
                    ui.weak(tr("(el rastreador es otro proceso y no se cuenta)"));
                });
            });
            ctx.request_repaint_after(std::time::Duration::from_millis(1000));
        }
        let screen_w = ctx.screen_rect().width();
        let (lo, hi) = livevt2d::math::panel_limits(screen_w, self.canvas_min, 280.0);
        self.panel_w = self.panel_w.clamp(lo, hi);
        egui::SidePanel::right("lateral").exact_width(self.panel_w).resizable(false).show(ctx, |ui| {
            let r = ui.max_rect();
            let grip = Rect::from_min_size(r.min, Vec2::new(6.0, r.height()));
            let drag = ui.interact(grip, egui::Id::new("lateral_borde"), Sense::drag());
            if drag.hovered() || drag.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if drag.dragged() {
                self.panel_w = (self.panel_w - drag.drag_delta().x).clamp(lo, hi);
            }
            egui::Frame::none().inner_margin(10.0).show(ui, |ui| self.side_panel(ui));
        });
        egui::CentralPanel::default().show(ctx, |ui| self.canvas(ui));
        self.floating_windows(ctx);
        self.persist_ui();
    }

}

impl App {
    /// Contenido del panel de la derecha: pestañas y su contenido.
    /// Cambia la fase de las capas; al pasar a la 3 el panel se ensancha (y vuelve al salir).
    pub(crate) fn set_place(&mut self, place: LayersPlace) {
        if place == self.layers_place {
            return;
        }
        if place == LayersPlace::Side {
            self.panel_w_before = Some(self.panel_w);
            self.panel_w = self.panel_w * 2.0;
        } else if self.layers_place == LayersPlace::Side {
            if let Some(w) = self.panel_w_before.take() {
                self.panel_w = w;
            }
        }
        self.layers_place = place;
        self.layers_max = false;
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        match self.layers_place {
            LayersPlace::Top if self.layers_max => {
                self.layers_header(ui, true);
                self.layers_tab(ui);
            }
            LayersPlace::Top => {
                let total = ui.available_height();
                let width = ui.available_width();
                let height = (total * self.layers_top_frac).clamp(120.0, (total - 160.0).max(120.0));
                ui.allocate_ui(egui::vec2(width, height), |ui| {
                    ui.set_height(height);
                    ui.set_max_width(width);
                    ui.vertical(|ui| {
                        self.layers_header(ui, true);
                        self.layers_tab(ui);
                    });
                });
                // Separador "=" para repartir el alto.
                let (r, grip) = ui.allocate_exact_size(egui::vec2(width, 14.0), Sense::drag());
                if grip.hovered() || grip.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                }
                if grip.dragged() {
                    self.layers_top_frac = ((height + grip.drag_delta().y) / total.max(1.0)).clamp(0.15, 0.8);
                }
                let color = if grip.hovered() || grip.dragged() { Color32::from_gray(200) } else { Color32::from_gray(120) };
                ui.painter().line_segment([Pos2::new(r.left(), r.center().y), Pos2::new(r.right(), r.center().y)], Stroke::new(1.0, Color32::from_gray(60)));
                for dy in [-2.5f32, 2.5] {
                    let y = r.center().y + dy;
                    ui.painter().line_segment([Pos2::new(r.center().x - 18.0, y), Pos2::new(r.center().x + 18.0, y)], Stroke::new(2.2, color));
                }
                self.tabs_area(ui);
            }
            place => {
                // Disposición con rectángulos exactos: lo que se pinta y lo que se mide son lo mismo,
                // así nada se sale de su sección ni depende del tamaño de su contenido.
                // La "solapa" de las capas es como la de un divisor de carpeta: va pegada al borde
                // izquierdo de su página y sobresale por encima de la mesa de trabajo.
                let full = ui.available_rect_before_wrap();
                let (total, height) = (full.width(), full.height());
                let gap = ui.spacing().item_spacing.x;
                let grip_w = 12.0;
                let side = place == LayersPlace::Side;
                let layers_w = if side {
                    self.layers_side_w.clamp(140.0, (total - grip_w - gap - 160.0).max(140.0))
                } else {
                    0.0
                };
                let tabs_x = if side { full.left() + layers_w + grip_w + gap } else { full.left() };
                let tabs_rect = Rect::from_min_max(Pos2::new(tabs_x, full.top()), full.right_bottom());
                let layers_rect = Rect::from_min_size(full.min, egui::vec2(layers_w, height));
                ui.allocate_rect(full, Sense::hover());
                let page_fill = Color32::from_gray(31);
                let page_edge = Stroke::new(1.0, Color32::from_gray(85));
                let page_rounding = egui::Rounding::same(6.0);
                let page = if side { layers_rect } else { tabs_rect };
                ui.painter().rect(page, page_rounding, page_fill, page_edge);
                let inner = page.shrink(7.0);
                if side {
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                        ui.set_clip_rect(inner.intersect(ui.clip_rect()));
                        self.layers_header(ui, false);
                        self.layers_tab(ui);
                    });
                    // Separador "||" para repartir el ancho.
                    let grip_rect = Rect::from_min_size(Pos2::new(full.left() + layers_w, full.top()), egui::vec2(grip_w, height));
                    let grip = ui.interact(grip_rect, egui::Id::new("capas_separador"), Sense::drag());
                    if grip.hovered() || grip.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                    if grip.dragged() {
                        self.layers_side_w = (layers_w + grip.drag_delta().x).max(140.0);
                    }
                    let color = if grip.hovered() || grip.dragged() { Color32::from_gray(200) } else { Color32::from_gray(120) };
                    let r = grip_rect;
                    for dx in [-2.5f32, 2.5] {
                        let x = r.center().x + dx;
                        ui.painter().line_segment([Pos2::new(x, r.center().y - 14.0), Pos2::new(x, r.center().y + 14.0)], Stroke::new(2.2, color));
                    }
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(tabs_rect), |ui| {
                        ui.set_clip_rect(tabs_rect.intersect(ui.clip_rect()));
                        self.tabs_area(ui);
                    });
                } else {
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                        ui.set_clip_rect(inner.intersect(ui.clip_rect()));
                        self.tabs_area(ui);
                    });
                }
                self.layers_tab_flap(ui.ctx(), page, place, page_fill, page_edge);
            }
        }
    }

    /// Dibuja la solapa en primer plano, pegada al borde izquierdo de `page` (sobre la mesa de trabajo).
    fn layers_tab_flap(&mut self, ctx: &egui::Context, page: Rect, place: LayersPlace, fill: Color32, edge: Stroke) {
        // Ancho de la solapa: 22 de la flecha + margen 3+3 + borde 1+1.
        let width = 30.0;
        let pos = Pos2::new(page.left() - width, page.top() + 10.0);
        egui::Area::new(egui::Id::new("solapa_capas")).order(egui::Order::Background).fixed_pos(pos).show(ctx, |ui| {
            let tab = self.layers_button(ui, place, fill, edge);
            // Une la solapa con su página: se borra el borde que las separa.
            ui.painter().line_segment(
                [Pos2::new(tab.right(), tab.top() + 1.5), Pos2::new(tab.right(), tab.bottom() - 1.5)],
                Stroke::new(2.0, fill),
            );
        });
    }

    /// La solapa de las fases 2 y 3: dos flechas y el título girado. Devuelve su rectángulo.
    fn layers_button(&mut self, ui: &mut egui::Ui, place: LayersPlace, fill: Color32, edge: Stroke) -> Rect {
        let tab = egui::Frame::none()
            .fill(fill)
            .stroke(edge)
            .rounding(egui::Rounding { nw: 8.0, sw: 8.0, ne: 0.0, se: 0.0 })
            .inner_margin(3.0)
            .show(ui, |ui| {
                // En vertical (la fila donde va es horizontal y las pondría una al lado de otra).
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if arrow_button(ui, 0.0, 1.0).on_hover_text(tr("Restaurar las capas encima de las pestañas")).clicked() {
                        self.set_place(LayersPlace::Top);
                    }
                    let (dx, tip, next) = if place == LayersPlace::Collapsed {
                        (-1.0, "Mostrar las capas junto a las pestañas", LayersPlace::Side)
                    } else {
                        (1.0, "Plegar las capas", LayersPlace::Collapsed)
                    };
                    if arrow_button(ui, dx, 0.0).on_hover_text(tr(tip)).clicked() {
                        self.set_place(next);
                    }
                    // Título girado 90° en sentido antihorario.
                    let galley = ui.painter().layout_no_wrap(tr("Capas"), egui::FontId::proportional(13.0), Color32::LIGHT_GRAY);
                    let (gw, gh) = (galley.size().x, galley.size().y);
                    let (r, _) = ui.allocate_exact_size(egui::vec2(22.0, gw + 8.0), Sense::hover());
                    let pos = Pos2::new(r.center().x - gh / 2.0, r.bottom() - 4.0);
                    ui.painter().add(Shape::from(egui::epaint::TextShape::new(pos, galley, Color32::LIGHT_GRAY).with_angle(-std::f32::consts::FRAC_PI_2)));
                });
            });
        tab.response.rect
    }

    /// Guarda la interfaz cuando cambia (como mucho dos veces por segundo).
    pub(crate) fn persist_ui(&mut self) {
        if self.ui_saved_at.elapsed().as_millis() < 500 {
            return;
        }
        let text = livevt2d::uistate::UiState {
            place: match self.layers_place {
                LayersPlace::Top => 0,
                LayersPlace::Collapsed => 1,
                LayersPlace::Side => 2,
            },
            tab: tab_index(self.tab),
            panel_w: self.panel_w,
            side_w: self.layers_side_w,
            top_frac: self.layers_top_frac,
            files: self.show_files,
            files_start: self.files_start,
            console: self.show_console,
            perf: self.show_perf,
            tracking: self.show_tracking,
        }
        .to_text();
        self.ui_saved_at = std::time::Instant::now();
        if text != self.ui_saved {
            if let Some(path) = settings_file("interfaz.txt") {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(path, &text);
            }
            self.ui_saved = text;
        }
    }

    /// Pestañas y su contenido.
    fn tabs_area(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.tab, Tab::Props, tr("Propiedades"));
            ui.selectable_value(&mut self.tab, Tab::Variations, tr("Variaciones"));
            ui.selectable_value(&mut self.tab, Tab::Expressions, tr("Expresiones"));
            ui.selectable_value(&mut self.tab, Tab::Bones, tr("Huesos"));
            ui.selectable_value(&mut self.tab, Tab::Parallax, tr("Paralaje"));
            ui.selectable_value(&mut self.tab, Tab::Tracking, tr("Rastreo"));
        });
        ui.separator();
        self.state_menu(ui);
        match self.tab {
            Tab::Layers | Tab::Props => {
                egui::ScrollArea::vertical().id_salt("props").show(ui, |ui| self.props_tab(ui));
            }
            Tab::Bones => {
                egui::ScrollArea::vertical().id_salt("huesos").show(ui, |ui| self.bones_tab(ui));
            }
            Tab::Tracking => {
                egui::ScrollArea::vertical().id_salt("ajustes_rastreo").show(ui, |ui| self.tracking_tab(ui));
            }
            Tab::Parallax => {
                egui::ScrollArea::vertical().id_salt("paralaje").show(ui, |ui| self.parallax_tab(ui));
            }
            Tab::Variations => {
                egui::ScrollArea::vertical().id_salt("variaciones").show(ui, |ui| self.variations_tab(ui));
            }
            Tab::Expressions => {
                egui::ScrollArea::vertical().id_salt("expresiones").show(ui, |ui| self.expressions_tab(ui));
            }
        }
    }

    /// Encabezado de las capas cuando están encima: plegar a un lado y maximizar.
    fn layers_header(&mut self, ui: &mut egui::Ui, arrows: bool) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.strong(tr("Capas"));
            self.layer_buttons(ui);
            if arrows {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (dy, tip) = if self.layers_max { (1.0, "Volver a las pestañas") } else { (-1.0, "Ver las capas a todo el panel") };
                    if arrow_button(ui, 0.0, dy).on_hover_text(tr(tip)).clicked() {
                        self.layers_max = !self.layers_max;
                    }
                    if arrow_button(ui, -1.0, 0.0).on_hover_text(tr("Plegar las capas a un lado")).clicked() {
                        self.set_place(LayersPlace::Collapsed);
                        self.layers_max = false;
                    }
                    ui.add_space(4.0);
                    ui.weak("|");
                    ui.add_space(4.0);
                });
            }
        });
        ui.separator();
    }

    fn floating_windows(&mut self, ctx: &egui::Context) {
        self.files_window(ctx);
        self.auto_split_window(ctx);
        self.lineart_window(ctx);
        self.outlines_window(ctx);
        if self.show_tracking {
            let mut open = true;
            egui::Window::new(tr("Rastreo facial")).open(&mut open).show(ctx, |ui| self.tracking_window(ui));
            self.show_tracking = open;
        }
        if self.show_console {
            let mut open = true;
            egui::Window::new(tr("Consola")).open(&mut open).default_size([520.0, 300.0]).show(ctx, |ui| self.console_window(ui));
            self.show_console = open;
        }
        self.manager_windows(ctx);

        self.track_history(ctx);
        if self.sway || !self.live.is_empty() {
            ctx.request_repaint();
        }
    }
}

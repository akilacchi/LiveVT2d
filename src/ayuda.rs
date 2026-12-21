//! Ayuda contextual: un texto por pestaña y por herramienta.
//! Solo hay español e inglés; los demás idiomas muestran el inglés.

/// (clave, título es, título en, texto es, texto en)
const ENTRIES: &[(&str, &str, &str, &str, &str)] = &[
    (
        "tab:bones",
        "Huesos",
        "Bones",
        "Un hueso es un control que mueve capas: lo mueve el rastreo facial o su deslizador.\n\n\
Tipos\n\
• Cabeza: inclina la cara. Arrastra solas todas las partes marcadas como cara; el cuello, el torso y los accesorios del cuerpo la acompañan menos.\n\
• Ceja: sube y baja hacia la punta del hueso.\n\
• Mandíbula: abre la boca (la zona que baja se marca en la capa Cara).\n\
• Libre: gira las capas de su lista alrededor de su articulación.\n\
• Rastreo: se desliza de la articulación a la punta según la boca abierta o la sonrisa de la cámara. Sirve para labios y comisuras; con «Deformar solo cerca de la articulación» curva la capa en vez de moverla entera. Para separar una boca en labios usa Dividir en capas. También sigue el cierre de cada ojo (párpados).\n• Contorno: varios puntos que siguen los puntos de la cara (labios, ojos, cejas). Con la cara en reposo ante la cámara, créalo desde «+ Contorno de rastreo» y arrastra cada punto a su sitio; la capa se deforma siguiendo la cara.\n\n\
Partes de un hueso\n\
• Articulación (círculo grande): el punto alrededor del que gira.\n\
• Punta (círculo pequeño): hacia dónde apunta. Ambas se arrastran en el lienzo.\n\
• «Mueve estas capas»: añade las capas elegidas. Lo que cuelga de ellas las sigue.\n\n\
Esqueleto\n\
• «Hueso padre»: si el padre se mueve, el hijo lo acompaña (hombro, codo, mano). Cada hueso gira además con los suyos.\n\
• La lista se sangra según la jerarquía. Usa los botones ^ y v para ordenarla y el cuadro de color para reconocerlos en el lienzo.\n\n\
Evitar un hueso en una capa\n\
• En Propiedades, marca «Ignorar huesos»: ningún hueso moverá esa capa.\n\n\
Para probar, mueve los deslizadores; «Restablecer» los deja a cero.",
        "A bone is a control that moves layers: face tracking drives it, or its slider.\n\n\
Types\n\
• Head: tilts the face. It drags every part tagged as face by itself; the neck, torso and body accessories follow it less.\n\
• Brow: moves up and down toward the bone's tip.\n\
• Jaw: opens the mouth (the part that drops is marked on the Face layer).\n\
• Free: rotates the layers in its list around its joint.\n\
• Tracking: slides from the joint toward the tip with the camera's mouth opening or smile. Use it for lips and mouth corners; \"Deform only near the joint\" bends the layer instead of moving it whole. To split a mouth into lips use Split into layers. It also follows each eye's closure (eyelids).\n• Contour: several points that follow the face's points (lips, eyes, brows). With your face at rest in front of the camera, create it from \"+ Tracking contour\" and drag each point into place; the layer deforms with your face.\n\n\
Parts of a bone\n\
• Joint (big circle): the point it rotates around.\n\
• Tip (small circle): where it points. Drag both on the canvas.\n\
• \"Moves these layers\": add the selected layers. Anything attached to them follows.\n\n\
Skeleton\n\
• \"Parent bone\": when the parent moves, the child comes along (shoulder, elbow, hand). Each bone also rotates its own layers.\n\
• The list is indented by hierarchy. Use the ^ and v buttons to reorder it and the color square to tell them apart on the canvas.\n\n\
Keeping a layer out of the bones\n\
• In Properties, tick \"Ignore bones\": no bone will move that layer.\n\n\
To test, move the sliders; \"Reset\" sets them back to zero.",
    ),
    (
        "tab:layers",
        "Capas",
        "Layers",
        "Aquí están las imágenes y grupos del modelo.\n\
• Arrastra para ordenar o meter capas en un grupo.\n\
• Ojo: muestra u oculta; si hay varias capas elegidas, actúa sobre todas.\n\
• Ctrl o Mayús + clic elige varias.\n\
• Clic derecho abre más acciones.",
        "This is where the model's images and groups live.\n\
• Drag to reorder or put layers into a group.\n\
• Eye: show or hide; with several layers selected it acts on all of them.\n\
• Ctrl or Shift + click selects several.\n\
• Right-click opens more actions.",
    ),
    (
        "tab:props",
        "Propiedades",
        "Properties",
        "Ajustes de la capa elegida: posición, giro, escala, opacidad y el papel que cumple (ojo, boca, cabello…).\n\
• El papel le dice al rastreo qué mover.\n• En una pupila, «Ocultar bajo los párpados» la limita a la franja entre el párpado de arriba y el de abajo que elijas.\n\
• «Ignorar huesos» deja la capa fuera de todos los huesos.",
        "Settings of the selected layer: position, rotation, scale, opacity and the role it plays (eye, mouth, hair…).\n\
• On a pupil, \"Hide under the eyelids\" limits it to the band between the upper and lower eyelid you pick.\n• The role tells tracking what to move.\n\
• \"Ignore bones\" keeps the layer out of every bone.",
    ),
    (
        "tab:parallax",
        "Paralaje",
        "Parallax",
        "Al girar o cabecear, ojos, cejas, nariz y boca se deslizan sobre la cara para dar volumen.\n\
• Profundidad de las partes: 0 las deja rígidas, 1 las desliza por completo.\n\
• Anclar los costados: el centro de cada parte se mueve al cabecear y sus bordes se quedan en la cara, así la comisura del ojo no sube y baja.\n\
Pruébalo en el modo de prueba (F5).",
        "When turning or nodding, eyes, brows, nose and mouth slide over the face to give volume.\n\
• Depth of the parts: 0 keeps them rigid, 1 slides them fully.\n\
• Anchor the sides: the center of each part moves when nodding and its edges stay on the face, so the eye corner doesn't go up and down.\n\
Try it in test mode (F5).",
    ),
    (
        "tab:tracking",
        "Rastreo",
        "Tracking",
        "Ajustes finos de cómo el modelo sigue a tu cara; antes estaban fijos.\n\
• Ángulo máximo de la cabeza: cuánto inclina la cara cuando inclinas la cabeza al máximo.\n\
• Cuello y torso: cuánto siguen a la cabeza.\n\
• Fuerza del cabeceo: cuánto suben y bajan las partes de la cara al asentir.\n\
En «Avanzado» están los accesorios. Se guardan con el modelo.",
        "Fine settings for how the model follows your face; they used to be fixed.\n\
• Head max angle: how far the face tilts when you tilt your head to the limit.\n\
• Neck and torso: how much they follow the head.\n\
• Nod strength: how much the face parts rise and fall when you nod.\n\
Accessories are under \"Advanced\". They are saved with the model.",
    ),
    (
        "tab:variations",
        "Variaciones",
        "Variations",
        "Una variación es otra versión de una capa o grupo (otro peinado, otra ropa) que se puede cambiar con un parámetro o una tecla.\n\
Prepara primero la capa o el grupo, crea la variación y edítala; la original queda intacta.",
        "A variation is another version of a layer or group (a different hairstyle or outfit) that you can switch with a parameter or a key.\n\
Prepare the layer or group first, create the variation and edit it; the original stays untouched.",
    ),
    (
        "tab:expressions",
        "Expresiones",
        "Expressions",
        "Una expresión es una pose guardada (cejas, boca, ojos) con una tecla para activarla.\n\
Deforma o mueve las capas, guarda la expresión y asígnale una tecla.",
        "An expression is a saved pose (brows, mouth, eyes) with a key to trigger it.\n\
Deform or move the layers, save the expression and give it a key.",
    ),
    (
        "tool:select",
        "Seleccionar",
        "Select",
        "Mueve, escala y rota la capa. Arrastra los tiradores para escalar y la zona de fuera de las esquinas para rotar. Atajo: V.",
        "Moves, scales and rotates the layer. Drag the handles to scale and just outside the corners to rotate. Shortcut: V.",
    ),
    (
        "tool:anchor",
        "Punto de anclaje",
        "Anchor point",
        "Haz clic donde quieres que gire la capa (el pivote). Atajo: A.",
        "Click where the layer should rotate (its pivot). Shortcut: A.",
    ),
    (
        "tool:chain",
        "Cadena",
        "Chain",
        "Para cosas largas (coletas, cintas): clic añade un eslabón, arrastrar lo deforma, clic derecho lo borra. Atajo: C.",
        "For long things (ponytails, ribbons): click adds a link, dragging bends it, right-click deletes it. Shortcut: C.",
    ),
    (
        "tool:physics",
        "Físicas",
        "Physics",
        "Clic añade un punto del que cuelga la capa (se queda fijo); clic derecho lo quita. Ajusta Firmeza, Inercia, Amortiguación, Viento, Peso y Rigidez en las opciones de la herramienta. Atajo: F.",
        "Click adds a point the layer hangs from (it stays fixed); right-click removes it. Tune Stiffness, Inertia, Damping, Wind, Weight and Rigidity in the tool options. Shortcut: F.",
    ),
    (
        "tool:pen",
        "Pluma",
        "Pen",
        "Recorta zonas: clic pone nodos, arrastrar hace curva y clic en el primer nodo cierra la forma. Enter confirma. Atajo: P.",
        "Cuts out areas: click places nodes, dragging makes a curve and clicking the first node closes the shape. Enter confirms. Shortcut: P.",
    ),
    (
        "tool:deform",
        "Deformar",
        "Deform",
        "Arrastra los puntos de la rejilla para curvar la imagen (mejillas, pelo, ropa). Atajo: D.",
        "Drag the grid points to bend the image (cheeks, hair, clothes). Shortcut: D.",
    ),
    (
        "tool:magic",
        "Varita inteligente",
        "Smart wand",
        "Selecciona por color y contraste. Clic elige una zona; Mayús suma, Alt resta. Con «Alto contraste» el borde es una línea blanca y negra que avanza y parpadea (se ve sobre fondos blancos). Después quita el fondo (sin borrar los píxeles, se puede deshacer) o saca la selección como capa nueva. Atajo: W.",
        "Selects by color and contrast. Click picks an area; Shift adds, Alt subtracts. \"High contrast\" makes the border a moving, blinking black-and-white line (visible on white backgrounds). Then remove the background (non-destructive, reversible) or turn the selection into a new layer. Shortcut: W.",
    ),
];

/// Título y texto de una entrada. Si el idioma no es español, sale en inglés.
pub fn entry(key: &str, spanish: bool) -> Option<(&'static str, &'static str)> {
    ENTRIES.iter().find(|e| e.0 == key).map(|e| if spanish { (e.1, e.3) } else { (e.2, e.4) })
}

/// Todas las claves con ayuda.
pub fn keys() -> impl Iterator<Item = &'static str> {
    ENTRIES.iter().map(|e| e.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todas_tienen_texto_y_no_se_repiten() {
        let mut seen = std::collections::HashSet::new();
        for k in keys() {
            assert!(seen.insert(k));
            for es in [true, false] {
                let (t, b) = entry(k, es).unwrap();
                assert!(!t.is_empty() && b.len() > 20);
            }
        }
        assert_eq!(seen.len(), 14);
        assert!(entry("nada", true).is_none());
    }
}

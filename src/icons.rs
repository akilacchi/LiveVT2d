//! Icono y color de cada botón de los menús, según lo que hace (por la primera
//! palabra de su texto en español). Así se distinguen de un vistazo.

/// Colores por tipo de acción.
pub const RED: [u8; 3] = [240, 120, 120];
pub const GREEN: [u8; 3] = [120, 210, 135];
pub const AMBER: [u8; 3] = [235, 190, 90];
pub const BLUE: [u8; 3] = [115, 170, 245];
pub const CYAN: [u8; 3] = [100, 210, 220];
pub const PURPLE: [u8; 3] = [195, 145, 240];
pub const YELLOW: [u8; 3] = [230, 215, 105];
pub const ORANGE: [u8; 3] = [245, 160, 100];

/// (icono, color) para un texto de botón; `None` si no hace falta distinguirlo.
pub fn style(label: &str) -> Option<(&'static str, [u8; 3])> {
    // Sin el atajo («Copiar  (Ctrl+C)») ni puntos suspensivos.
    let head = label.split("  (").next().unwrap_or(label).trim_end_matches('…').trim();
    let lower = head.to_lowercase();
    let starts = |words: &[&str]| words.iter().any(|w| lower == *w || lower.starts_with(&format!("{w} ")));
    Some(if starts(&["eliminar", "borrar", "descartar", "olvidar", "limpiar"]) {
        ("🗑", RED)
    } else if starts(&["quitar", "soltar"]) {
        ("✖", RED)
    } else if starts(&["duplicar"]) {
        ("📑", BLUE)
    } else if starts(&["copiar"]) {
        ("📄", BLUE)
    } else if starts(&["cortar"]) {
        ("✂", ORANGE)
    } else if starts(&["pegar", "mover"]) {
        ("📋", BLUE)
    } else if starts(&["crear", "añadir", "nuevo", "nueva", "generar", "preparar"]) || head.starts_with("+ ") {
        ("➕", GREEN)
    } else if starts(&["abrir", "importar", "elegir", "buscar", "leer"]) {
        ("📂", AMBER)
    } else if starts(&["guardar", "grabar"]) {
        ("💾", AMBER)
    } else if starts(&["rotar", "girar", "reflejar", "invertir"]) {
        ("🔄", BLUE)
    } else if starts(&["restablecer", "volver", "deshacer", "rehacer", "devolver"]) {
        ("↩", BLUE)
    } else if starts(&["mostrar", "ocultar", "centrar", "llevar"]) {
        ("👁", CYAN)
    } else if starts(&["agrupar", "desagrupar", "plegar", "desplegar"]) {
        ("📁", YELLOW)
    } else if starts(&["pluma", "dibujar", "recortar", "cerrar el contorno"]) {
        ("✏", PURPLE)
    } else if starts(&["dividir", "separar", "partir"]) {
        ("✂", ORANGE)
    } else if starts(&["calibrar", "calibración", "iniciar", "rastreo", "detener"]) {
        ("🎯", CYAN)
    } else if starts(&["traer", "enviar"]) {
        ("↕", BLUE)
    } else if starts(&["expandir", "contraer", "suavizar", "rellenar", "alinear", "usar", "dejar", "instalar", "actualizar", "descargar"]) {
        ("✨", PURPLE)
    } else {
        return None;
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconoce_la_accion_por_la_primera_palabra() {
        assert_eq!(style("Eliminar  (Supr)").unwrap().0, "🗑");
        assert_eq!(style("Quitar la cadena").unwrap().1, RED);
        assert_eq!(style("Copiar  (Ctrl+C)").unwrap().0, "📄");
        assert_eq!(style("Abrir…  (Ctrl+O)").unwrap().0, "📂");
        assert_eq!(style("+ Nueva variación").unwrap().1, GREEN);
        assert_eq!(style("Duplicar en espejo").unwrap().0, "📑");
    }

    #[test]
    fn lo_demas_queda_sin_icono() {
        assert!(style("Ninguna").is_none());
        assert!(style("Cancelar").is_none());
        assert!(style("x").is_none());
        // Una palabra que solo empieza parecido no cuenta.
        assert!(style("Abrirse paso").is_none());
    }
}

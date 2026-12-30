//! Búsqueda de archivos y lectura de listas, sin depender de la interfaz.
use std::path::{Path, PathBuf};

/// Busca un archivo por nombre dentro de una carpeta y sus subcarpetas.
pub fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    find_all(dir, &[name], 12).into_iter().next().map(|f| f.1)
}

/// Busca varios nombres a la vez, hasta `depth` subcarpetas de profundidad.
/// Devuelve (posición en `names`, ruta), en orden de aparición.
pub fn find_all(dir: &Path, names: &[&str], depth: usize) -> Vec<(usize, PathBuf)> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return found };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in &entries {
        let path = entry.path();
        if path.is_file() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if let Some(n) = names.iter().position(|w| w.to_lowercase() == name) {
                found.push((n, path));
            }
        }
    }
    if depth > 0 {
        for entry in &entries {
            let path = entry.path();
            // Los enlaces simbólicos se saltan para no dar vueltas en círculo.
            let link = entry.file_type().map(|t| t.is_symlink()).unwrap_or(true);
            if path.is_dir() && !link && !entry.file_name().to_string_lossy().starts_with('.') {
                found.extend(find_all(&path, names, depth - 1));
            }
        }
    }
    found
}

/// Líneas «0: Nombre de la cámara» que escribe el rastreador al listar.
pub fn parse_cameras(text: &str) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = Vec::new();
    for line in text.lines() {
        let Some((number, name)) = line.trim().split_once(':') else { continue };
        let (Ok(number), name) = (number.trim().parse::<u32>(), name.trim()) else { continue };
        if !name.is_empty() && !out.iter().any(|c| c.0 == number) {
            out.push((number, name.to_string()));
        }
    }
    out
}

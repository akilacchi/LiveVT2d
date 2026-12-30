//! Comparación de versiones y lectura de la respuesta de GitHub.

/// «v0.12.1» → [0, 12, 1].
pub fn parse_version(text: &str) -> Vec<u32> {
    text.trim()
        .trim_start_matches(['v', 'V'])
        .split('.')
        .map(|part| part.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0))
        .collect()
}

/// ¿`tag` es una versión posterior a `current`?
pub fn newer(tag: &str, current: &str) -> bool {
    let (mut a, mut b) = (parse_version(tag), parse_version(current));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

/// Valor de texto de la primera clave `key` en un JSON sencillo.
pub fn json_string(json: &str, key: &str) -> Option<String> {
    let at = json.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = &json[at..];
    let start = rest.find('"')? + 1;
    let end = start + rest[start..].find('"')?;
    Some(rest[start..end].to_string())
}

/// Primer enlace a un .zip que aparece en la respuesta de la API de GitHub.
pub fn zip_link(json: &str) -> Option<String> {
    let key = "\"browser_download_url\"";
    let mut rest = json;
    while let Some(i) = rest.find(key) {
        rest = &rest[i + key.len()..];
        let url = json_string(&format!("\"browser_download_url\"{rest}"), "browser_download_url")?;
        if url.to_lowercase().ends_with(".zip") {
            return Some(url);
        }
    }
    None
}

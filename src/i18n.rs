//! Idiomas de la interfaz. El texto original está en español; la tabla
//! (`idiomas.tsv`: español | inglés | japonés | chino | coreano | portugués | francés)
//! traduce lo que tiene y deja en español lo demás.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    Es,
    En,
    Ja,
    Zh,
    Ko,
    Pt,
    Fr,
}

impl Language {
    pub const ALL: [Language; 7] =
        [Language::Es, Language::En, Language::Ja, Language::Zh, Language::Ko, Language::Pt, Language::Fr];

    /// Nombre en su propio idioma.
    pub fn name(self) -> &'static str {
        match self {
            Language::Es => "Español",
            Language::En => "English",
            Language::Ja => "日本語",
            Language::Zh => "中文",
            Language::Ko => "한국어",
            Language::Pt => "Português",
            Language::Fr => "Français",
        }
    }

    pub fn english_name(self) -> &'static str {
        match self {
            Language::Es => "Spanish",
            Language::En => "English",
            Language::Ja => "Japanese",
            Language::Zh => "Chinese",
            Language::Ko => "Korean",
            Language::Pt => "Portuguese",
            Language::Fr => "French",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Language::Es => "es",
            Language::En => "en",
            Language::Ja => "ja",
            Language::Zh => "zh",
            Language::Ko => "ko",
            Language::Pt => "pt",
            Language::Fr => "fr",
        }
    }

    pub fn from_code(code: &str) -> Language {
        Self::ALL.into_iter().find(|l| l.code() == code.trim()).unwrap_or_default()
    }

    /// Necesita una fuente con caracteres asiáticos.
    pub fn is_cjk(self) -> bool {
        matches!(self, Language::Ja | Language::Zh | Language::Ko)
    }

    fn column(self) -> Option<usize> {
        match self {
            Language::Es => None,
            other => Some(other as usize - 1),
        }
    }
}

type Table = HashMap<&'static str, [&'static str; 6]>;

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut map = Table::new();
        for line in include_str!("idiomas.tsv").lines() {
            let cells: Vec<&'static str> = line.split('|').collect();
            if cells.len() == 7 {
                map.insert(cells[0], [cells[1], cells[2], cells[3], cells[4], cells[5], cells[6]]);
            }
        }
        map
    })
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set_language(l: Language) {
    CURRENT.store(l as u8, Ordering::Relaxed);
}

pub fn language() -> Language {
    Language::ALL.get(CURRENT.load(Ordering::Relaxed) as usize).copied().unwrap_or_default()
}

/// Traduce `es` a `lang`; sin traducción, devuelve el original.
pub fn translate(lang: Language, es: &str) -> String {
    let Some(col) = lang.column() else { return es.to_string() };
    let find = |s: &str| table().get(s).map(|row| row[col]);
    if let Some(t) = find(es) {
        return t.to_string();
    }
    // «Abrir…  (Ctrl+O)»: se traduce el texto y se conserva el atajo.
    if let Some(at) = es.find("  (") {
        if let Some(t) = find(&es[..at]) {
            return format!("{t}{}", &es[at..]);
        }
    }
    es.to_string()
}

/// Traduce al idioma elegido.
pub fn tr(es: &str) -> String {
    translate(language(), es)
}

/// Traduce una plantilla con huecos `{}` y los rellena en orden.
pub fn tr_fmt(template: &str, args: &[String]) -> String {
    let text = tr(template);
    let mut out = String::with_capacity(text.len() + 16);
    let mut it = args.iter();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("{}") {
        out.push_str(&rest[..at]);
        out.push_str(it.next().map(String::as_str).unwrap_or(""));
        rest = &rest[at + 2..];
    }
    out.push_str(rest);
    out
}

/// Como `format!`, pero la plantilla (con `{}`) se traduce al idioma elegido.
#[macro_export]
macro_rules! trf {
    ($template:literal $(, $arg:expr)* $(,)?) => {
        $crate::i18n::tr_fmt($template, &[$(($arg).to_string()),*])
    };
}

//! Lista de modelos recientes del visor y avisos entre el editor y el visor.

/// Máximo de modelos que recuerda el visor.
pub const MAX: usize = 36;

/// Nombre estable (sin caracteres raros) para la miniatura de un modelo.
pub fn thumb_name(path: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}.png")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: String,
    /// Segundos desde 1970 de la última vez que se abrió.
    pub opened: u64,
}

pub fn parse(text: &str) -> Vec<Entry> {
    let mut list: Vec<Entry> = text
        .lines()
        .filter_map(|l| {
            let (stamp, path) = l.split_once('\t')?;
            let opened = stamp.trim().parse().ok()?;
            (!path.trim().is_empty()).then(|| Entry { path: path.to_string(), opened })
        })
        .collect();
    list.sort_by(|a, b| b.opened.cmp(&a.opened));
    list.truncate(MAX);
    list
}

pub fn text(list: &[Entry]) -> String {
    list.iter().map(|e| format!("{}\t{}\n", e.opened, e.path)).collect()
}

/// Pone `path` el primero, sin repetirlo.
pub fn touch(list: &mut Vec<Entry>, path: &str, now: u64) {
    list.retain(|e| e.path != path);
    list.insert(0, Entry { path: path.to_string(), opened: now });
    list.truncate(MAX);
}

/// Cuánto hace que se abrió: (días, hoy/ayer/…). 0 = hoy, 1 = ayer.
pub fn days_ago(now: u64, opened: u64) -> u64 {
    now.saturating_sub(opened) / 86_400
}

pub fn forget(list: &mut Vec<Entry>, path: &str) {
    list.retain(|e| e.path != path);
}

/// Aviso de que un programa tiene un modelo abierto: se renueva cada pocos
/// segundos y se considera caído si deja de renovarse.
#[derive(Clone, Debug, PartialEq)]
pub struct Lock {
    pub stamp: u64,
    pub model: String,
}

pub const LOCK_LIFE: u64 = 8;

impl Lock {
    pub fn text(&self) -> String {
        format!("{}\t{}", self.stamp, self.model)
    }

    pub fn parse(text: &str) -> Option<Lock> {
        let (stamp, model) = text.trim_end().split_once('\t')?;
        Some(Lock { stamp: stamp.trim().parse().ok()?, model: model.to_string() })
    }

    pub fn alive(&self, now: u64) -> bool {
        now.saturating_sub(self.stamp) <= LOCK_LIFE
    }

    /// ¿Habla del mismo archivo? Un aviso sin modelo (editor sin guardar) cuenta como «quizá».
    pub fn same_model(&self, path: &str) -> bool {
        self.model.is_empty() || norm(&self.model) == norm(path)
    }
}

fn norm(p: &str) -> String {
    p.replace('\\', "/").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_lista_se_ordena_y_no_repite() {
        let mut l = parse("10\ta.livevt\n30\tb.livevt\nbasura\n20\tc.livevt\n");
        assert_eq!(l.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(), ["b.livevt", "c.livevt", "a.livevt"]);
        touch(&mut l, "a.livevt", 99);
        assert_eq!(l[0].path, "a.livevt");
        assert_eq!(l.len(), 3);
        forget(&mut l, "b.livevt");
        assert_eq!(parse(&text(&l)), l);
    }

    #[test]
    fn dias_desde_la_ultima_vez() {
        assert_eq!(days_ago(100_000, 99_000), 0);
        assert_eq!(days_ago(200_000, 100_000), 1);
        assert_eq!(days_ago(1_000_000, 100_000), 10);
        assert_eq!(days_ago(5, 10), 0);
    }

    #[test]
    fn la_lista_tiene_tope() {
        let mut l = Vec::new();
        for i in 0..100 {
            touch(&mut l, &format!("m{i}"), i);
        }
        assert_eq!(l.len(), MAX);
        assert_eq!(l[0].path, "m99");
    }

    #[test]
    fn miniatura_con_nombre_estable() {
        assert_eq!(thumb_name("C:\\x\\y.livevt"), thumb_name("C:\\x\\y.livevt"));
        assert_ne!(thumb_name("a"), thumb_name("b"));
        assert!(thumb_name("a").ends_with(".png"));
    }

    #[test]
    fn el_aviso_caduca_y_compara_rutas() {
        let l = Lock { stamp: 100, model: "C:\\Modelos\\Yo.livevt".into() };
        assert_eq!(Lock::parse(&l.text()), Some(l.clone()));
        assert!(l.alive(105));
        assert!(!l.alive(100 + LOCK_LIFE + 1));
        assert!(l.same_model("c:/modelos/yo.livevt"));
        assert!(!l.same_model("otro.livevt"));
        assert!(Lock { stamp: 1, model: String::new() }.same_model("lo que sea"));
    }
}

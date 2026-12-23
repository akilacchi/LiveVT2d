//! Estado de la interfaz que se recuerda entre sesiones (texto simple `clave=valor`).

#[derive(Clone, Debug, PartialEq)]
pub struct UiState {
    /// 0 = arriba, 1 = plegadas, 2 = al lado.
    pub place: u8,
    /// Índice de la pestaña.
    pub tab: u8,
    pub panel_w: f32,
    pub side_w: f32,
    /// Fracción del alto del panel que ocupan las capas cuando van arriba.
    pub top_frac: f32,
    pub files: bool,
    /// Abrir la ventana de Archivos al iniciar.
    pub files_start: bool,
    pub console: bool,
    pub perf: bool,
    pub tracking: bool,
}

impl Default for UiState {
    fn default() -> Self {
        UiState { place: 0, tab: 0, panel_w: 350.0, side_w: 300.0, top_frac: 0.42, files: true, files_start: false, console: false, perf: false, tracking: false }
    }
}

impl UiState {
    pub fn to_text(&self) -> String {
        format!(
            "place={}\ntab={}\npanel_w={}\nside_w={}\ntop_frac={}\nfiles={}\nfiles_start={}\nconsole={}\nperf={}\ntracking={}\n",
            self.place, self.tab, self.panel_w, self.side_w, self.top_frac, self.files as u8, self.files_start as u8, self.console as u8, self.perf as u8, self.tracking as u8
        )
    }

    /// Lee lo que pueda; lo que falte o esté mal queda por defecto.
    pub fn from_text(text: &str) -> UiState {
        let mut s = UiState::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let flag = || v == "1";
            match k {
                "place" => s.place = v.parse::<u8>().ok().filter(|&n| n <= 2).unwrap_or(0),
                "tab" => s.tab = v.parse().unwrap_or(0),
                "panel_w" => s.panel_w = v.parse::<f32>().ok().filter(|n| n.is_finite()).unwrap_or(350.0).clamp(200.0, 4000.0),
                "side_w" => s.side_w = v.parse::<f32>().ok().filter(|n| n.is_finite()).unwrap_or(300.0).clamp(140.0, 4000.0),
                "top_frac" => s.top_frac = v.parse::<f32>().ok().filter(|n| n.is_finite()).unwrap_or(0.42).clamp(0.15, 0.8),
                "files" => s.files = flag(),
                "files_start" => s.files_start = flag(),
                "console" => s.console = flag(),
                "perf" => s.perf = flag(),
                "tracking" => s.tracking = flag(),
                _ => {}
            }
        }
        s
    }
}

//! Acceso directo al escritorio (Windows), creado con PowerShell sin ventana.
use livevt2d::trf;
use livevt2d::i18n::tr;
use crate::app::App;
use crate::console::run;
use eframe::egui;
use std::process::Command;

/// Orden de PowerShell que crea el acceso directo hacia `exe`.
pub(crate) fn script(exe: &str) -> String {
    let exe = exe.replace('\'', "''");
    format!(
        "$d=[Environment]::GetFolderPath('Desktop'); $s=(New-Object -ComObject WScript.Shell).CreateShortcut(\"$d\\LiveVT2d.lnk\"); \
         $s.TargetPath='{exe}'; $s.WorkingDirectory=(Split-Path '{exe}'); $s.IconLocation='{exe},0'; \
         $s.Description='LiveVT2d'; $s.Save(); Write-Output \"Acceso directo creado en $d\""
    )
}

impl App {
    pub(crate) fn shortcut_button(&mut self, ui: &mut egui::Ui) {
        if !cfg!(windows) {
            return;
        }
        if ui.button(crate::dec::dec("Crear acceso directo en el escritorio")).on_hover_text(tr("Apunta a este programa, donde esté ahora")).clicked() {
            ui.close_menu();
            let result = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| {
                let mut command = Command::new("powershell");
                command.args(["-NoProfile", "-NonInteractive", "-Command", &script(&exe.to_string_lossy())]);
                run(&self.tracker.console, &mut command)
            });
            self.status = match result {
                Ok(()) => "Acceso directo creado en el escritorio.".into(),
                Err(e) => trf!("No se pudo crear el acceso directo: {}", e),
            };
        }
    }
}

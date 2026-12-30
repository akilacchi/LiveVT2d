//! Texto de botón con icono y color (ver `livevt2d::icons`).
use eframe::egui::{Color32, RichText};
use livevt2d::i18n::tr;

pub(crate) fn dec(es: &str) -> RichText {
    let text = tr(es);
    match livevt2d::icons::style(es) {
        Some((icon, [r, g, b])) => RichText::new(format!("{icon}  {text}")).color(Color32::from_rgb(r, g, b)),
        None => RichText::new(text),
    }
}

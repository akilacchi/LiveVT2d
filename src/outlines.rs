//! Ventana de contornos (y sombras) que rodean a todo el modelo.
use crate::app::App;
use eframe::egui;
use livevt2d::i18n::tr;
use livevt2d::model::Outline;
use livevt2d::trf;

impl App {
    pub(crate) fn outlines_window(&mut self, ctx: &egui::Context) {
        if !self.show_outlines {
            return;
        }
        let mut open = true;
        egui::Window::new(tr("Contornos")).open(&mut open).default_size([330.0, 380.0]).show(ctx, |ui| {
            ui.weak(tr("Cada contorno rodea a todo el modelo. El primero queda más cerca de él; los demás, por fuera."));
            ui.add_space(4.0);
            let total = self.model.outlines.len();
            let (mut remove, mut up) = (None, None);
            for (k, o) in self.model.outlines.iter_mut().enumerate() {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut o.on, trf!("Contorno {}", k + 1));
                        ui.color_edit_button_srgb(&mut o.color);
                        if k > 0 && ui.small_button("^").clicked() {
                            up = Some(k);
                        }
                        if ui.small_button("x").clicked() {
                            remove = Some(k);
                        }
                    });
                    ui.add(egui::Slider::new(&mut o.width, 0.0..=120.0).text(tr("Grosor")));
                    ui.add(egui::Slider::new(&mut o.alpha, 0.0..=1.0).text(tr("Opacidad")));
                    ui.add(egui::Slider::new(&mut o.dx, -80.0..=80.0).text(tr("Desplazar en X (sombra)")));
                    ui.add(egui::Slider::new(&mut o.dy, -80.0..=80.0).text(tr("Desplazar en Y (sombra)")));
                });
            }
            if let Some(k) = remove {
                self.model.outlines.remove(k);
            }
            if let Some(k) = up {
                self.model.outlines.swap(k, k - 1);
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(crate::dec::dec("Añadir contorno")).clicked() {
                    self.model.outlines.push(Outline::default());
                }
                if ui.button(crate::dec::dec("Estilo pegatina (blanco y negro)")).clicked() {
                    self.model.outlines.clear();
                    self.model.outlines.push(Outline { width: 3.0, color: [0, 0, 0], ..Outline::default() });
                    self.model.outlines.push(Outline { width: 16.0, ..Outline::default() });
                }
            });
            if total > 0 {
                ui.weak(tr("Con opacidad menor que 1, donde se solapan las copias el color se ve algo más fuerte."));
            }
        });
        self.show_outlines = open;
    }
}

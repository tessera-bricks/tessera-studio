//! The banner over the top of the 3D area (a draft found, a preview, a locked file).

/// What colours the edge of a banner and its icon.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Draft,
    Preview,
    Locked,
}

/// A banner over the top of the 3D area: a title, a line under it, buttons on the right (the first
/// `primary` one filled). Returns the button clicked.
pub fn banner(ctx: &egui::Context, area: egui::Rect, tone: Tone, title: &str, text: &str, buttons: &[String], primary: Option<usize>) -> Option<usize> {
    let accent = if tone == Tone::Draft { egui::Color32::from_rgb(255, 179, 0) } else { egui::Color32::from_rgb(76, 125, 255) };
    let width = (area.width() - 32.0).max(240.0);
    let mut clicked = None;
    // Middle: over the view, under the tool windows
    egui::Area::new(egui::Id::NULL.with("recovery_banner")).order(egui::Order::Middle).fixed_pos(area.min + egui::vec2(16.0, 52.0)).show(ctx, |ui| {
        let frame = egui::Frame::new().fill(ui.visuals().window_fill).stroke(ui.visuals().window_stroke).corner_radius(10.0).inner_margin(egui::Margin::symmetric(18, 10));
        let shown = frame.show(ui, |ui| {
            ui.set_width(width - 36.0);
            let heading = |ui: &mut egui::Ui| {
                ui.label(egui::RichText::new(title).strong());
                ui.add(egui::Label::new(egui::RichText::new(text).small().weak()).wrap());
            };
            let mut button = |ui: &mut egui::Ui, i: usize| {
                let label = buttons[i].as_str();
                let b = if primary == Some(i) { egui::Button::new(egui::RichText::new(label).color(egui::Color32::BLACK)).fill(accent) } else { egui::Button::new(label) };
                if ui.add(b.min_size(egui::vec2(0.0, 28.0))).clicked() {
                    clicked = Some(i);
                }
            };
            if width < 760.0 {
                // not wide enough for both: the buttons go under the text
                ui.vertical(|ui| {
                    heading(ui);
                    ui.horizontal_wrapped(|ui| (0..buttons.len()).for_each(|i| button(ui, i)));
                });
            } else {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_max_width(width - 460.0);
                        heading(ui);
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| (0..buttons.len()).rev().for_each(|i| button(ui, i)));
                });
            }
        });
        let r = shown.response.rect;
        ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(5.0, r.height())), 2.0, accent);
    });
    clicked
}


/// A banner a mode asks the viewer's frame to draw, and the button clicked on it.
#[derive(Debug, Clone, Default)]
pub struct BannerAsk {
    pub title: String,
    pub text: String,
    pub buttons: Vec<String>,
    pub primary: Option<usize>,
    /// Set by the frame; taken by the mode.
    pub clicked: Option<usize>,
}

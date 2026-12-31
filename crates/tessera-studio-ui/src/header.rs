//! The head of the window (mock-up `tessera-refonte-studio.figcraft`, page 1, without its document tab): under
//! the menus, a row with what is done with the document (the modes, or the part editor), its name and its
//! actions.

use crate::i18n::t;
use crate::shell::{ModeId, Shell};
use crate::tokens::{bg, radius, text, ACCENT};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};

pub const MODE_ROW: f32 = 44.0;

/// The icons of the modes and the part editor, drawn as lines (the default font has no such glyphs).
#[derive(Clone, Copy)]
enum Icon {
    Part,
    Eye,
    Pencil,
    Book,
}

fn icon(p: &egui::Painter, at: Pos2, what: Icon, color: Color32) {
    let s = Stroke::new(1.4, color);
    let v = |x: f32, y: f32| at + Vec2::new(x, y);
    let line = |points: &[(f32, f32)]| {
        p.add(Shape::line(points.iter().map(|&(x, y)| v(x, y)).collect(), s));
    };
    match what {
        Icon::Part => {
            line(&[(-8.0, -2.0), (8.0, -2.0), (8.0, 7.0), (-8.0, 7.0), (-8.0, -2.0)]);
            line(&[(-6.0, -2.0), (-6.0, -5.0), (-2.0, -5.0), (-2.0, -2.0)]);
            line(&[(2.0, -2.0), (2.0, -5.0), (6.0, -5.0), (6.0, -2.0)]);
        }
        Icon::Eye => {
            line(&[(-8.0, 0.0), (-4.0, -4.0), (0.0, -5.0), (4.0, -4.0), (8.0, 0.0), (4.0, 4.0), (0.0, 5.0), (-4.0, 4.0), (-8.0, 0.0)]);
            p.circle_stroke(at, 2.2, s);
        }
        Icon::Pencil => {
            line(&[(-7.0, 7.0), (-6.0, 3.0), (3.0, -6.0), (6.0, -3.0), (-3.0, 6.0), (-7.0, 7.0)]);
            line(&[(1.0, -4.0), (4.0, -1.0)]);
        }
        Icon::Book => {
            line(&[(-8.0, -6.0), (-4.0, -7.0), (0.0, -5.0), (4.0, -7.0), (8.0, -6.0), (8.0, 6.0), (4.0, 5.0), (0.0, 7.0), (-4.0, 5.0), (-8.0, 6.0), (-8.0, -6.0)]);
            line(&[(0.0, -5.0), (0.0, 7.0)]);
        }
    }
}

fn mode_button(ui: &mut Ui, what: Icon, name: &str, hint: &str, lit: bool, enabled: bool) -> bool {
    let title = ui.painter().layout_no_wrap(name.to_owned(), FontId::proportional(13.0), if !enabled { text::DIM } else if lit { text::MAIN } else { text::SOFT });
    let under = ui.painter().layout_no_wrap(hint.to_owned(), FontId::proportional(10.0), if enabled { text::SECONDARY } else { text::DIM });
    let size = Vec2::new(title.size().x.max(under.size().x) + 56.0, 36.0);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    if lit {
        p.rect_filled(rect, radius::CARD, bg::BUTTON);
        p.rect_filled(Rect::from_min_max(Pos2::new(rect.left() + 8.0, rect.bottom() - 3.0), rect.right_bottom() - Vec2::new(8.0, 0.0)), 1.0, ACCENT);
    } else if enabled && resp.hovered() {
        p.rect_filled(rect, radius::CARD, bg::HOVER);
    }
    icon(p, Pos2::new(rect.left() + 22.0, rect.center().y), what, if lit { ACCENT } else if enabled { text::ICON_OFF } else { text::DIM });
    p.galley(Pos2::new(rect.left() + 40.0, rect.top() + 4.0), title, text::MAIN);
    p.galley(Pos2::new(rect.left() + 40.0, rect.top() + 20.0), under, text::SECONDARY);
    enabled && resp.clicked()
}

fn action(ui: &mut Ui, label: &str, strong: bool) -> bool {
    let color = if strong { text::ON_ACCENT } else { text::MAIN };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(12.5), color);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + 28.0, 28.0), Sense::click());
    let fill = if strong { ACCENT } else if resp.hovered() { bg::HOVER } else { bg::BUTTON };
    ui.painter().rect_filled(rect, radius::BUTTON, fill);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    resp.clicked()
}

/// What the Export button offers in the mode shown: (label key, command).
fn exports(shell: &Shell) -> &'static [(&'static str, &'static str)] {
    let web = cfg!(target_arch = "wasm32");
    match shell.mode {
        ModeId::Viewer if web => &[("menu.scene_save", "scene.save")],
        ModeId::Viewer => &[("menu.scene_save", "scene.save"), ("menu.save_as", "file.save_as"), ("menu.export_elements", "file.export_elements"), ("menu.element_media", "file.export_media"), ("menu.element_animation", "file.export_animation"), ("menu.element_cameras", "file.export_cameras"), ("menu.element_stage", "file.export_stage"), ("menu.element_model", "file.export_model")],
        ModeId::Edit if shell.part => &[],
        ModeId::Edit => &[("menu.save_as", "file.save_as")],
        ModeId::Notice => &[("menu.export_notice", "file.export")],
    }
}

/// The second row: the modes (the part editor has none), then on the right the document's actions.
pub(crate) fn mode_row(ui: &mut Ui, shell: &mut Shell) {
    ui.spacing_mut().item_spacing.x = 6.0;
    if shell.part {
        let (r, _) = ui.allocate_exact_size(Vec2::new(20.0, 28.0), Sense::hover());
        icon(ui.painter(), r.center(), Icon::Part, ACCENT);
        ui.label(egui::RichText::new(t("header.part_editor")).size(13.5).strong().color(text::MAIN));
        // a part opened from a model: back to it, the part's work kept for the next double click on it
        if shell.edit_targets.is_some_and(|t| t[0]) {
            ui.add_space(10.0);
            if action(ui, &t("header.back_to_model"), false) {
                shell.part_requested = Some(false);
            }
        }
    } else {
        let lit = shell.loading.unwrap_or(shell.mode);
        let from = ui.cursor().min;
        for m in ModeId::ALL {
            let (what, hint) = match m {
                ModeId::Viewer => (Icon::Eye, "header.viewer_hint"),
                ModeId::Edit => (Icon::Pencil, "header.edit_hint"),
                ModeId::Notice => (Icon::Book, "header.notice_hint"),
            };
            if mode_button(ui, what, &t(m.key()), &t(hint), m == lit, shell.available.contains(&m)) {
                shell.requested = Some(m);
            }
        }
        crate::tutorial::anchor(ui.ctx(), "topbar.modes", Rect::from_min_max(from, Pos2::new(ui.cursor().min.x, from.y + 36.0)));
    }
    if shell.loading.is_some() {
        ui.add(egui::Spinner::new().size(14.0));
        ui.label(egui::RichText::new(t("mode.loading")).weak());
    }
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let entries = exports(shell);
        if !entries.is_empty() {
            let strong = shell.mode == ModeId::Notice;
            let label = t("header.export");
            let color = if strong { text::ON_ACCENT } else { text::MAIN };
            let fill = if strong { ACCENT } else { bg::BUTTON };
            let menu = |ui: &mut egui::Ui, shell: &mut Shell| {
                ui.set_min_width(190.0);
                for (label, id) in entries {
                    if ui.add_enabled(!shell.disabled.contains(id), egui::Button::new(t(label))).clicked() {
                        shell.command = Some(id);
                        ui.close();
                    }
                }
            };
            if strong {
                // the Notice's button opens the export window: one button, no menu
                let main = egui::Button::new(egui::RichText::new(&label).size(12.5).color(color)).fill(fill).corner_radius(radius::BUTTON).min_size(Vec2::new(0.0, 28.0));
                if ui.add_enabled(!shell.disabled.contains(&"file.export"), main).clicked() {
                    shell.command = Some("file.export");
                }
            } else {
                let button = egui::Button::new(egui::RichText::new(format!("{label}   ")).size(12.5).color(color)).fill(fill).corner_radius(radius::BUTTON).min_size(Vec2::new(0.0, 28.0));
                let inner = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| menu(ui, shell));
                // the chevron, drawn (no such glyph)
                let c = Pos2::new(inner.0.rect.right() - 11.0, inner.0.rect.center().y);
                ui.painter().add(Shape::line(vec![c + Vec2::new(-4.0, -2.0), c + Vec2::new(0.0, 2.0), c + Vec2::new(4.0, -2.0)], Stroke::new(1.3, color)));
            }
        }
        let save = match shell.mode {
            ModeId::Viewer => Some("doc.save"),
            ModeId::Edit => Some("file.save"),
            ModeId::Notice => shell.notice_dirty.then_some("file.save"),
        };
        if let Some(id) = save {
            if action(ui, &t("top.save"), shell.mode == ModeId::Edit || shell.mode == ModeId::Notice) {
                shell.command = Some(id);
            }
        }
        let unsaved = if shell.part { shell.part_dirty } else { (shell.mode == ModeId::Edit && shell.model_dirty) || (shell.mode == ModeId::Notice && shell.notice_dirty) };
        if unsaved {
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(70.0, 20.0), Sense::hover());
            ui.painter().circle_filled(Pos2::new(r.left() + 4.0, r.center().y), 3.5, ACCENT);
            ui.painter().text(Pos2::new(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, t("header.unsaved"), FontId::proportional(11.5), ACCENT);
        }
        ui.add_space(6.0);
        let name = if shell.part { &shell.part_name } else { &shell.model_name };
        ui.add(egui::Label::new(egui::RichText::new(name).size(12.0).color(text::SOFT)).truncate());
    });
}

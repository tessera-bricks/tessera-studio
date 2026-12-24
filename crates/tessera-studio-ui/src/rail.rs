//! A vertical rail of square icon tabs, with the panel of the open tab next to it. Clicking the
//! open tab folds the panel away. The icons are drawn with the painter, so they need no font.

use crate::i18n::t;

/// Side of a tab button, in points.
pub const TAB_SIZE: f32 = 32.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// A play triangle: the build steps.
    Steps,
    /// A box: the model and its parts list.
    Model,
    /// Lines of a list: the parts to place.
    Parts,
    /// Mountains under a sun: the setting.
    Setting,
    /// A bulb: the lights.
    Lights,
    /// A camera: the shooting cameras.
    Camera,
    /// Three sliders: the settings of the scene.
    Params,
    /// Keyframes on a line: the timeline.
    Timeline,
    /// A diamond: the points of interest.
    Poi,
    /// A warning triangle: what is wrong with the model.
    Problem,
    /// A clock turning back: the versions of the model.
    History,
    /// A cross of arrows: the editing tools.
    Tools,
    /// A frame cut in two by a slanted line: the compositions.
    Compose,
    /// Courses of bricks: a wall of the setting.
    Wall,
    /// A ball and a cube: an object of the setting.
    Solid,
    /// A fir tree: the scattered vegetation.
    Scatter,
    /// Falling lines over waves: a waterfall.
    Water,
    /// Scissors: the cuts.
    Cut,
    /// A palette with three dabs: the colours.
    Palette,
}

/// A tab: its icon and the key of its tooltip.
#[derive(Debug, Clone, Copy)]
pub struct Tab {
    pub icon: Icon,
    pub tip: &'static str,
}

/// Which tab is open and whether the panel is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RailState {
    pub tab: usize,
    pub open: bool,
}

impl Default for RailState {
    fn default() -> Self {
        RailState { tab: 0, open: true }
    }
}

impl RailState {
    /// What a click on tab `i` does: open it, or fold the panel when it is already the open one.
    pub fn click(&mut self, i: usize) {
        if self.open && self.tab == i {
            self.open = false;
        } else {
            self.tab = i;
            self.open = true;
        }
    }

    /// The tab whose panel is on screen, if any.
    pub fn shown(&self, tabs: usize) -> Option<usize> {
        (self.open && self.tab < tabs).then_some(self.tab)
    }
}

pub(crate) fn draw_icon(painter: &egui::Painter, rect: egui::Rect, icon: Icon, color: egui::Color32) {
    let c = rect.center();
    let s = rect.width() * 0.5;
    // thinner in the small sizes of the timeline
    let stroke = egui::Stroke::new(if rect.width() < 15.0 { 1.2 } else { 1.8 }, color);
    // the corners of the frames: less in small, or a frame turns into a pill
    let round = if rect.width() < 15.0 { 1.0 } else { 3.0 };
    let p = |x: f32, y: f32| c + egui::vec2(x * s, y * s);
    match icon {
        Icon::Steps => {
            painter.add(egui::Shape::convex_polygon(vec![p(-0.3, -0.55), p(-0.3, 0.55), p(0.6, 0.0)], color, egui::Stroke::NONE));
            painter.line_segment([p(-0.62, -0.5), p(-0.62, 0.5)], stroke);
        }
        Icon::Model => {
            // A box seen from a corner: a hexagon and the three edges meeting at its middle.
            let hex: Vec<egui::Pos2> = (0..6).map(|k| {
                let a = (30.0 + 60.0 * k as f32).to_radians();
                p(a.cos() * 0.7, -a.sin() * 0.7)
            }).collect();
            painter.add(egui::Shape::closed_line(hex.clone(), stroke));
            for k in [1, 3, 5] {
                painter.line_segment([c, hex[k]], stroke);
            }
        }
        Icon::Parts => {
            for row in 0..3 {
                let y = -0.5 + row as f32 * 0.5;
                painter.circle_filled(p(-0.6, y), 0.09 * s, color);
                painter.line_segment([p(-0.35, y), p(0.65, y)], stroke);
            }
        }
        Icon::Setting => {
            let ridge = vec![p(-0.75, 0.55), p(-0.2, -0.15), p(0.1, 0.25), p(0.4, -0.35), p(0.8, 0.55)];
            painter.add(egui::Shape::line(ridge, stroke));
            painter.line_segment([p(-0.8, 0.55), p(0.85, 0.55)], stroke);
            painter.circle_stroke(p(-0.35, -0.5), 0.17 * s, stroke);
        }
        Icon::Params => {
            for (y, x) in [(-0.5, -0.3f32), (0.0, 0.35), (0.5, -0.05)] {
                painter.line_segment([p(-0.75, y), p(0.75, y)], stroke);
                painter.circle_filled(p(x, y), 0.17 * s, color);
            }
        }
        Icon::Camera => {
            let body = egui::Rect::from_center_size(p(0.0, 0.1), egui::vec2(1.5 * s, 0.95 * s));
            painter.rect_stroke(body, round, stroke, egui::StrokeKind::Middle);
            painter.circle_stroke(p(0.0, 0.1), 0.28 * s, stroke);
            if rect.width() < 15.0 {
                // small: a viewfinder that stands out, or it reads as an eye
                painter.rect_filled(egui::Rect::from_min_max(p(-0.45, -0.72), p(0.1, -0.38)), 0.0, color);
            }
            painter.line_segment([p(-0.3, -0.38), p(-0.05, -0.38)], stroke);
            painter.line_segment([p(-0.3, -0.38), p(-0.3, -0.36)], stroke);
        }
        Icon::Wall => {
            let r = egui::Rect::from_center_size(p(0.0, 0.0), egui::vec2(1.6 * s, 1.35 * s));
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Middle);
            for (a, b) in [((-0.8, 0.0), (0.8, 0.0)), ((0.0, -0.67), (0.0, 0.0)), ((-0.4, 0.0), (-0.4, 0.67)), ((0.4, 0.0), (0.4, 0.67))] {
                painter.line_segment([p(a.0, a.1), p(b.0, b.1)], stroke);
            }
        }
        Icon::Solid => {
            painter.circle_stroke(p(-0.25, 0.22), 0.52 * s, stroke);
            painter.rect_stroke(egui::Rect::from_min_size(p(0.05, -0.82), egui::vec2(0.76 * s, 0.76 * s)), 1.0, stroke, egui::StrokeKind::Middle);
        }
        Icon::Scatter => {
            painter.add(egui::Shape::closed_line(vec![p(0.0, -0.88), p(0.55, 0.02), p(-0.55, 0.02)], stroke));
            painter.add(egui::Shape::closed_line(vec![p(0.0, -0.35), p(0.78, 0.55), p(-0.78, 0.55)], stroke));
            painter.line_segment([p(0.0, 0.55), p(0.0, 0.9)], stroke);
        }
        Icon::Water => {
            for (x, to) in [(-0.45, 0.3), (0.0, 0.45), (0.45, 0.3)] {
                painter.line_segment([p(x, -0.8), p(x, to)], stroke);
            }
            painter.add(egui::Shape::line(vec![p(-0.8, 0.82), p(-0.4, 0.65), p(0.0, 0.82), p(0.4, 0.65), p(0.8, 0.82)], stroke));
        }
        Icon::Palette => {
            painter.circle_stroke(p(0.0, 0.0), 0.85 * s, stroke);
            for (x, y) in [(-0.35, -0.3), (0.15, -0.5), (0.5, 0.0)] {
                painter.circle_filled(p(x, y), 0.14 * s, color);
            }
        }
        Icon::Cut => {
            painter.line_segment([p(-0.55, -0.8), p(0.45, 0.45)], stroke);
            painter.line_segment([p(0.55, -0.8), p(-0.45, 0.45)], stroke);
            painter.circle_stroke(p(-0.6, 0.65), 0.23 * s, stroke);
            painter.circle_stroke(p(0.6, 0.65), 0.23 * s, stroke);
        }
        Icon::Compose => {
            let r = egui::Rect::from_center_size(p(0.0, 0.0), egui::vec2(1.55 * s, 1.15 * s));
            painter.rect_stroke(r, round, stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(0.22, -0.57), p(-0.22, 0.57)], stroke);
        }
        Icon::History => {
            let line = egui::Stroke::new(1.5, color);
            painter.circle_stroke(p(0.0, 0.0), 0.62 * s, line);
            painter.line_segment([p(0.0, -0.34), p(0.0, 0.0)], line);
            painter.line_segment([p(0.0, 0.0), p(0.26, 0.16)], line);
        }
        Icon::Problem => {
            let line = egui::Stroke::new(1.5, color);
            painter.add(egui::Shape::closed_line(vec![p(0.0, -0.66), p(0.72, 0.56), p(-0.72, 0.56)], line));
            painter.line_segment([p(0.0, -0.22), p(0.0, 0.16)], line);
            painter.circle_filled(p(0.0, 0.36), 1.1, color);
        }
        Icon::Poi => {
            // a diamond with a dot: a point to look at
            let r = 0.62 * s;
            let c = p(0.0, 0.0);
            painter.add(egui::Shape::convex_polygon(vec![c + egui::vec2(0.0, -r), c + egui::vec2(r, 0.0), c + egui::vec2(0.0, r), c + egui::vec2(-r, 0.0)], egui::Color32::TRANSPARENT, stroke));
            painter.circle_filled(c, 0.14 * s, color);
        }
        Icon::Timeline => {
            // Two tracks with keyframe diamonds and the playhead across them.
            for (y, xs) in [(-0.3, [-0.55f32, 0.05, 0.6]), (0.25, [-0.2, 0.4, 0.4])] {
                painter.line_segment([p(-0.8, y), p(0.8, y)], stroke);
                for x in xs {
                    let c = p(x, y);
                    let r = 0.15 * s;
                    painter.add(egui::Shape::convex_polygon(vec![c + egui::vec2(0.0, -r), c + egui::vec2(r, 0.0), c + egui::vec2(0.0, r), c + egui::vec2(-r, 0.0)], egui::Color32::TRANSPARENT, stroke));
                }
            }
            painter.line_segment([p(-0.05, -0.62), p(-0.05, 0.6)], stroke);
        }
        Icon::Tools => {
            // Four arrows out of the centre.
            for (dx, dy) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                painter.line_segment([p(0.0, 0.0), p(dx * 0.75, dy * 0.75)], stroke);
                painter.line_segment([p(dx * 0.75, dy * 0.75), p(dx * 0.5 - dy * 0.2, dy * 0.5 + dx * 0.2)], stroke);
                painter.line_segment([p(dx * 0.75, dy * 0.75), p(dx * 0.5 + dy * 0.2, dy * 0.5 - dx * 0.2)], stroke);
            }
        }
        Icon::Lights => {
            painter.circle_stroke(p(0.0, -0.18), 0.38 * s, stroke);
            painter.line_segment([p(-0.18, 0.28), p(0.18, 0.28)], stroke);
            painter.line_segment([p(-0.14, 0.45), p(0.14, 0.45)], stroke);
            for k in 0..5 {
                let a = (-160.0 + 35.0 * k as f32).to_radians();
                painter.line_segment([p(a.cos() * 0.55, -0.18 + a.sin() * 0.55), p(a.cos() * 0.8, -0.18 + a.sin() * 0.8)], stroke);
            }
        }
    }
}

/// Draws the rail down the right edge and returns the tab whose panel to show (its content is
/// drawn by the caller in a panel next to the rail). Call before the side panel.
pub fn show(ui: &mut egui::Ui, tabs: &[Tab], state: &mut RailState) -> Option<usize> {
    egui::Panel::right("rail").resizable(false).exact_size(TAB_SIZE + 12.0).show(ui, |ui| {
        ui.add_space(4.0);
        ui.vertical_centered(|ui| {
            for (i, tab) in tabs.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(TAB_SIZE, TAB_SIZE), egui::Sense::click());
                let on = state.shown(tabs.len()) == Some(i);
                let visuals = ui.visuals();
                let fill = if on {
                    visuals.selection.bg_fill
                } else if resp.hovered() {
                    visuals.widgets.hovered.bg_fill
                } else {
                    egui::Color32::TRANSPARENT
                };
                ui.painter().rect_filled(rect, 6.0, fill);
                let color = if on { visuals.selection.stroke.color } else { visuals.widgets.inactive.fg_stroke.color };
                draw_icon(ui.painter(), rect.shrink(8.0), tab.icon, color);
                if resp.on_hover_text(t(tab.tip)).clicked() {
                    state.click(i);
                }
                ui.add_space(2.0);
            }
        });
    });
    state.shown(tabs.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicking_the_open_tab_folds_the_panel_and_clicking_another_opens_it() {
        let mut s = RailState::default();
        assert_eq!(s.shown(4), Some(0));
        s.click(0);
        assert_eq!(s.shown(4), None, "the open tab again: folded");
        s.click(2);
        assert_eq!((s.tab, s.shown(4)), (2, Some(2)));
        s.click(3);
        assert_eq!(s.shown(4), Some(3));
        // A tab index past the list (fewer tabs than before) shows nothing instead of panicking.
        assert_eq!(s.shown(2), None);
    }

    #[test]
    fn the_rail_lays_out_square_tabs_and_leaves_room_for_the_rest() {
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0))), ..Default::default() };
        let tabs = [Tab { icon: Icon::Steps, tip: "tab.steps" }, Tab { icon: Icon::Lights, tip: "tab.lights" }];
        let mut state = RailState::default();
        let mut shown = None;
        let mut free = 0.0;
        for _ in 0..2 {
            let out = ctx.run_ui(input.clone(), |ui| {
                shown = show(ui, &tabs, &mut state);
                free = ui.available_rect_before_wrap().width();
            });
            out.drop_without_applying_deltas();
        }
        assert_eq!(shown, Some(0));
        assert!(free > 800.0 - 1.0 && free < 900.0 - TAB_SIZE, "the rail takes a strip, not the screen: {free}");
    }
}

//! The window of File > Export > Export…: which parts of the composition go into a `.tsra`, to be put on another model.

use crate::i18n::{t, ta, tn};
use egui::RichText;
use tessera_player::archive::Include;
use tessera_player::shots::ShotState;
use tessera_player::stage::Stage;
use tessera_player::timeline::TimelineState;

const WIDTH: f32 = 460.0;

#[derive(Debug, Clone)]
struct Session {
    include: Include,
    has_notice: bool,
    has_model: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ExportUi {
    session: Option<Session>,
    /// What the user asked to export, until the mode takes it and asks where to write it.
    pub chosen: Option<Include>,
}

/// One part with its tick; greyed and unticked when the scene has nothing of it.
fn row(ui: &mut egui::Ui, on: &mut bool, there: bool, name: String, detail: String) {
    *on &= there;
    egui::Frame::new().fill(ui.visuals().faint_bg_color).corner_radius(6).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add_enabled_ui(there, |ui| {
            ui.checkbox(on, RichText::new(name).strong());
            if !detail.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(ui.spacing().icon_width + ui.spacing().icon_spacing);
                    ui.label(RichText::new(detail).small().weak());
                });
            }
        });
    });
}

impl ExportUi {
    pub fn is_open(&self) -> bool {
        self.session.is_some()
    }

    /// Opens the window with all the scene has ticked, but the notice and the model.
    pub fn open(&mut self, has_notice: bool, has_model: bool, shots: &ShotState, timeline: &TimelineState, stage: &Stage) {
        let include = Include {
            stage: true,
            lights: !stage.state.lighting.is_empty(),
            cameras: !shots.cameras.is_empty(),
            compositions: !stage.state.compositions.is_empty(),
            animation: !timeline.tl.is_empty(),
            notice: false,
            model: false,
        };
        self.session = Some(Session { include, has_notice, has_model });
    }

    /// Draws the window; sets [`ExportUi::chosen`] when Export is pressed. Call every frame.
    pub fn window(&mut self, ctx: &egui::Context, stage: &Stage, shots: &ShotState, timeline: &TimelineState) {
        let Some(session) = self.session.as_mut() else { return };
        let mut open = true;
        let mut answer = None;
        let title = t("exporting.title");
        crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "export_elements", title: &title, width: WIDTH }, &mut open, |ui| {
            use crate::window_frame as frame;
            let max_height = ui.ctx().content_rect().height() * 0.65;
            let i = &mut session.include;
            frame::body(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(t("exporting.intro")).weak()).wrap());
                egui::ScrollArea::vertical().max_height(max_height).show(ui, |ui| {
                    row(ui, &mut i.stage, true, t("exchange.stage"), t("exporting.stage_hint"));
                    let lights = stage.state.lighting.len();
                    row(ui, &mut i.lights, lights > 0, t("exporting.lights"), tn("exporting.n_lights", lights, &[]));
                    let size = ta("exporting.size", &[&shots.output.0.to_string(), &shots.output.1.to_string()]);
                    let cameras = shots.cameras.len();
                    row(ui, &mut i.cameras, cameras > 0, t("exchange.cameras"), format!("{} · {size}", tn("exporting.n_cameras", cameras, &[])));
                    let comps = stage.state.compositions.len();
                    row(ui, &mut i.compositions, comps > 0, t("exchange.compositions"), tn("exporting.n_compositions", comps, &[]));
                    let tracks = timeline.tl.tracks.len();
                    row(ui, &mut i.animation, !timeline.tl.is_empty(), t("exchange.animation"), format!("{} · {}", tn("exporting.n_tracks", tracks, &[]), t("exporting.animation_hint")));
                    row(ui, &mut i.notice, session.has_notice, t("exporting.notice"), String::new());
                    ui.separator();
                    row(ui, &mut i.model, session.has_model, t("exporting.model"), t("exporting.model_hint"));
                });
                ui.label(RichText::new(t("exporting.cli")).small().weak());
                ui.add(egui::Label::new(RichText::new(t("exporting.cli_example")).monospace().small()).wrap().selectable(true));
            });
            let something = i.stage || i.lights || i.cameras || i.compositions || i.animation || i.notice || i.model;
            match frame::actions_plain(ui, &[&t("exchange.cancel")], &t("exporting.export"), something) {
                crate::widgets::Footer::Main => answer = Some(true),
                crate::widgets::Footer::Cancel => answer = Some(false),
                _ => {}
            }
        });
        match answer {
            Some(true) => self.chosen = self.session.take().map(|s| s.include),
            Some(false) => self.session = None,
            None if !open => self.session = None,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_ticks_only_what_the_scene_has() {
        let stage = Stage::with_preset("showroom").unwrap();
        let (shots, timeline) = (ShotState::default(), TimelineState::default());
        let mut ui = ExportUi::default();
        ui.open(false, true, &shots, &timeline, &stage);
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |u| ui.window(u.ctx(), &stage, &shots, &timeline));
            out.textures_delta.clear();
        }
        let include = ui.session.as_ref().unwrap().include;
        assert!(include.stage && include.lights);
        assert!(!include.cameras && !include.animation && !include.model && !include.notice);
        assert!(ui.is_open() && ui.chosen.is_none());
    }
}

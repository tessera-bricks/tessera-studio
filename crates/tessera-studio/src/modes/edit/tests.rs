#[test]
fn arrows_follow_a_pin_as_it_is_seen_upright_ones_too() {
    use glam::Vec3;
    // upright: up is up, whichever way the hole runs
    assert_eq!(super::arrow_sign(Vec3::Y, 0.3, true), Some(1.0));
    assert_eq!(super::arrow_sign(-Vec3::Y, 0.3, false), Some(-1.0));
    // lying: right is right on screen, up and down are not for it
    assert_eq!(super::arrow_sign(Vec3::X, 0.0, false), Some(1.0));
    assert_eq!(super::arrow_sign(-Vec3::X, 0.0, false), Some(-1.0));
    assert_eq!(super::arrow_sign(Vec3::X, 0.0, true), None);
}

#[test]
fn parts_held_near_an_edge_slide_the_view_that_way() {
    let push = |x: f32, y: f32| super::edge_push([100.0, 0.0, 800.0, 600.0], [x, y], 1.0);
    assert_eq!(push(500.0, 300.0), [0.0, 0.0]);
    // by the right edge the content goes left, by the left one right; the faster further out
    assert!(push(880.0, 300.0)[0] < 0.0 && push(120.0, 300.0)[0] > 0.0);
    assert!(push(899.0, 300.0)[0] < push(870.0, 300.0)[0]);
    assert_eq!(push(2000.0, 300.0), [-1.5 * super::EDGE_SPEED, 0.0]);
    assert!(push(500.0, 590.0)[1] < 0.0 && push(500.0, 10.0)[1] > 0.0);
}

use super::*;

/// The first pass of a fresh egui context cannot show text yet (fonts and sizes are still
/// being set up): it must ask for another frame, and the window must honour that. Without
/// it the editor opened as an empty window.
#[test]
fn the_first_pass_asks_for_another_frame_and_the_second_shows_panels() {
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))),
        ..Default::default()
    };
    let mut guides = true;
    let (mut filter, mut color, mut avoid, mut gravity) = (String::new(), 4, true, true);
    let mut snap = true;
    let mut stage = crate::stage_panel::StageUi::default();
    let mut dock = crate::dock::edit_dock();
    let mut shots = crate::shots::ShotUi::default();
    let mut timeline = crate::timeline_ui::TimelineUi::default();
    let mut view = crate::view_menu::ViewMenu::default();
    let mut state = PanelState::default();
    let (mut parts_panel, mut thumbs) = (parts::PartsPanel::default(), thumbs::Thumbs::default());
    let mut panels = Panels {
        draft: None,
        comparing: false,
        changes: &(Vec::new(), 0),
        focus: None,
        focus_world: None,
        file_diffs: vec![],
        dates: &(String::new(), String::new()),
        crumbs: None,
        parts_panel: &mut parts_panel,
        thumbs: &mut thumbs,
        shell: None,
        save: None,
        title: "t".into(),
        palette: &[],
        haystack: &[],
        colors: &[],
        filter: &mut filter,
        color: &mut color,
        avoid: &mut avoid,
        gravity: &mut gravity,
        overlap: 0,
        editor: EditorView::default(),
        state: &mut state,
        selected: 0,
        hidden: 0,
        parts: 0,
        files: Vec::new(), unplaced: Vec::new(), placeable: Vec::new(),
        active_file: 0,
        copies: 1,
        can_undo: false,
        can_redo: false,
        status: "",
        stage: &mut stage,
        gizmo_view: None,
        bounds: None,
        readout: None,
        hand: false,
        part_gizmo: None,
        threading: ThreadOverlay::default(),
        snap: &mut snap,
        guides: &mut guides,
        dock: &mut dock,
        shots: &mut shots,
        timeline: &mut timeline,
        view: &mut view,
    };
    let (first, _, _) = draw(&ctx, input.clone(), &mut panels);
    let delay = first.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.repaint_delay);
    first.drop_without_applying_deltas();
    assert_eq!(delay, Some(std::time::Duration::ZERO), "first pass must request a repaint");
    let (second, _, vp) = draw(&ctx, input, &mut panels);
    assert!(vp[2] > 100.0 && vp[3] > 100.0, "free area for the 3D view: {vp:?}");
    assert!(!second.shapes.is_empty());
    second.drop_without_applying_deltas();
}

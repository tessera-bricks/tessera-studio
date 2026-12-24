use super::*;

#[test]
fn a_setting_switched_off_hides_its_layers_and_keeps_their_keys() {
    let mut ui = TimelineUi::default();
    let mut stage = StageUi::with_scene("studio").unwrap();
    let mut shots = ShotUi::default();
    ui.tl.set_key("ground/roughness", 1.0, 0.3, Easing::Linear);
    let layers = |ui: &mut TimelineUi, stage: &mut StageUi, shots: &mut ShotUi| -> Vec<String> {
        build_rows(ui, stage, shots).into_iter().filter_map(|r| match r { Row::Layer(o) => Some(o), _ => None }).collect()
    };
    assert!(layers(&mut ui, &mut stage, &mut shots).iter().any(|o| o == "ground"));
    stage.enabled = false;
    let off = layers(&mut ui, &mut stage, &mut shots);
    assert!(off.iter().any(|o| o == "model") && !off.iter().any(|o| is_setting_layer(o)), "{off:?}");
    assert!(ui.tl.track("ground/roughness").is_some());
    ui.tl.set_key("stage/enabled", 0.0, 0.0, Easing::Step);
    assert!(layers(&mut ui, &mut stage, &mut shots).iter().any(|o| o == "ground"));
}

#[test]
fn the_time_code_counts_minutes_seconds_and_frames() {
    assert_eq!(time_code(0.0, 30.0), "00:00:00");
    assert_eq!(time_code(2.5667, 30.0), "00:02:17");
    assert_eq!(time_code(65.0, 24.0), "01:05:00");
}

#[test]
fn a_key_looks_like_its_interpolation() {
    assert!(shape_of(Easing::Linear) == Shape::Diamond && shape_of(Easing::Step) == Shape::Square && shape_of(Easing::Smooth) == Shape::Circle && shape_of(Easing::BounceOut) == Shape::Circle);
}

fn ui_with_keys() -> TimelineUi {
    let mut ui = TimelineUi::default();
    for t in [1.0, 2.0, 4.0] {
        for k in 0..3 {
            ui.s.tl.set_key(&format!("model/position/{k}"), t, t * 10.0 + k as f64, Easing::Smooth);
        }
    }
    ui.s.tl.set_key("model/scale", 3.0, 1.5, Easing::Linear);
    ui.row_paths.insert("model/position/0".into(), (0..3).map(|k| format!("model/position/{k}")).collect());
    ui.row_paths.insert("model/scale".into(), vec!["model/scale".into()]);
    ui
}

#[test]
fn option_arrows_walk_the_keys_of_the_selected_row_or_all_the_keys_from_the_playhead() {
    let mut ui = ui_with_keys();
    // nothing selected: from the playhead, over every key
    ui.s.time = 2.5;
    ui.step_to_key(true);
    assert_eq!(ui.s.time, 3.0, "the scale key at 3 s is the next one of all");
    ui.step_to_key(false);
    assert_eq!(ui.s.time, 2.0);
    ui.s.time = 0.2;
    ui.step_to_key(false);
    assert_eq!(ui.s.time, 0.2, "no key before the first: stays");
    // a selected key: counted from it, within its row, and the selection follows
    ui.selected_keys = vec![("model/position/0".into(), 1.0)];
    ui.s.time = 3.9;
    ui.step_to_key(true);
    assert_eq!((ui.s.time, ui.selected_keys.clone()), (2.0, vec![("model/position/0".to_string(), 2.0)]), "from the selected key, not from the playhead");
    ui.step_to_key(true);
    assert_eq!(ui.s.time, 4.0, "the scale key at 3 s is not in this row");
    ui.step_to_key(true);
    assert_eq!(ui.s.time, 4.0, "the last key: stays");
}

#[test]
fn copy_paste_delete_and_move_act_on_every_number_of_a_selected_key() {
    let mut ui = ui_with_keys();
    ui.selected_keys = vec![("model/position/0".into(), 1.0), ("model/position/0".into(), 2.0), ("model/scale".into(), 3.0)];
    ui.copy_selected();
    assert_eq!(ui.clipboard.len(), 3 + 3 + 1, "x y z of both keys and the scale key");
    // paste with the first copied key at 6 s: 1 -> 6, 2 -> 7, 3 -> 8
    ui.s.time = 6.0;
    ui.paste_at_playhead();
    for (t, v) in [(6.0, 10.0), (7.0, 20.0)] {
        for k in 0..3 {
            let got = ui.s.tl.track(&format!("model/position/{k}")).unwrap().keys.iter().find(|key| (key.t - t).abs() < 1e-6).map(|key| key.value);
            assert_eq!(got, Some(v + k as f64), "position/{k} at {t}");
        }
    }
    assert!(ui.s.tl.track("model/scale").unwrap().keys.iter().any(|k| (k.t - 8.0).abs() < 1e-6));
    assert_eq!(ui.selected_keys.len(), 3, "the pasted keys are the selection");
    // move them by one second, every number follows
    ui.move_selected(1.0);
    let z = &ui.s.tl.track("model/position/2").unwrap().keys;
    assert!(z.iter().any(|k| (k.t - 7.0).abs() < 1e-6 && k.value == 12.0), "the key pasted at 6 s is now at 7 s");
    assert!(z.iter().any(|k| (k.t - 8.0).abs() < 1e-6 && k.value == 22.0), "the one at 7 s is now at 8 s: they moved together, nothing overtook");
    assert!(z.iter().all(|k| (k.t - 6.0).abs() > 1e-6));
    // delete them: the original keys are untouched
    ui.delete_selected();
    let times: Vec<f64> = ui.s.tl.track("model/position/1").unwrap().keys.iter().map(|k| k.t).collect();
    assert_eq!(times, vec![1.0, 2.0, 4.0]);
    assert!(ui.selected_keys.is_empty());
}

/// One pass over the keyboard shortcuts with the pointer over the tracks and these events.
fn press(ui: &mut TimelineUi, ctx: &egui::Context, events: Vec<egui::Event>) {
    press_at(ui, ctx, pos2(100.0, 100.0), events);
}

/// Like `press`, with the pointer at `at` (the tracks are the 800 x 400 area at the origin).
fn press_at(ui: &mut TimelineUi, ctx: &egui::Context, at: egui::Pos2, events: Vec<egui::Event>) {
    let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 400.0));
    let mut events = events;
    events.insert(0, egui::Event::PointerMoved(at));
    let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |u| ui.shortcuts(u.ctx(), area));
    out.textures_delta.clear();
}

#[test]
fn copy_and_paste_work_with_the_events_the_window_layer_sends() {
    let ctx = egui::Context::default();
    let mut ui = ui_with_keys();
    // a key of one row: copy (Cmd+C arrives as Event::Copy, with no key press), move the playhead, paste (Event::Paste)
    ui.selected_keys = vec![("model/position/0".into(), 1.0)];
    press(&mut ui, &ctx, vec![egui::Event::Copy]);
    assert!(!ui.clipboard.is_empty(), "the copy took the selected key");
    ui.s.time = 5.0;
    press(&mut ui, &ctx, vec![egui::Event::Paste("tessera keyframes".into())]);
    let keys: Vec<f64> = ui.s.tl.track("model/position/0").unwrap().keys.iter().map(|k| k.t).collect();
    assert!(keys.iter().any(|t| (t - 5.0).abs() < 1e-6), "pasted at the playhead: {keys:?}");
    assert!(keys.iter().any(|t| (t - 1.0).abs() < 1e-6), "the original stays: {keys:?}");
    // cut: copied and removed
    ui.selected_keys = vec![("model/position/0".into(), 5.0)];
    press(&mut ui, &ctx, vec![egui::Event::Cut]);
    let keys: Vec<f64> = ui.s.tl.track("model/position/0").map(|t| t.keys.iter().map(|k| k.t).collect()).unwrap_or_default();
    assert!(!keys.iter().any(|t| (t - 5.0).abs() < 1e-6), "cut removed it: {keys:?}");
    assert!(!ui.clipboard.is_empty());
}

#[test]
fn paste_works_after_the_playhead_was_moved_on_the_ruler() {
    let ctx = egui::Context::default();
    let mut ui = ui_with_keys();
    ui.selected_keys = vec![("model/position/0".into(), 1.0)];
    press(&mut ui, &ctx, vec![egui::Event::Copy]);
    ui.s.time = 5.0;
    // the pointer is on the ruler, above the tracks but inside the panel: the paste still happens
    ui.panel_rect = Some(Rect::from_min_size(pos2(0.0, -40.0), vec2(800.0, 440.0)));
    press_at(&mut ui, &ctx, pos2(100.0, -20.0), vec![egui::Event::Paste("x".into())]);
    assert!(ui.s.tl.track("model/position/0").unwrap().keys.iter().any(|k| (k.t - 5.0).abs() < 1e-6));
    // far from the timeline it does not (the editor has its own paste)...
    ui.s.time = 6.0;
    press_at(&mut ui, &ctx, pos2(100.0, -400.0), vec![egui::Event::Paste("x".into())]);
    assert!(!ui.s.tl.track("model/position/0").unwrap().keys.iter().any(|k| (k.t - 6.0).abs() < 1e-6));
    // ...but in the viewer, where nothing else pastes, it does
    ui.global_undo_keys = true;
    press_at(&mut ui, &ctx, pos2(100.0, -400.0), vec![egui::Event::Paste("x".into())]);
    assert!(ui.s.tl.track("model/position/0").unwrap().keys.iter().any(|k| (k.t - 6.0).abs() < 1e-6));
}

#[test]
fn numbers_in_the_ruler_are_short() {
    assert_eq!(trim(2.0), "2");
    assert_eq!(trim(0.25), "0.25");
    assert_eq!(trim(1.5), "1.5");
}

/// An animated scene: two cameras, keys on the model and a camera, a cut, every layer open.
fn animated() -> (TimelineUi, StageUi, ShotUi) {
    let mut ui = ui_with_keys();
    let mut stage = StageUi::with_scene("studio").unwrap();
    let mut shots = ShotUi::default();
    shots.cameras = vec![tessera_stage::ShotCamera::new("cam1", "Front"), tessera_stage::ShotCamera::new("cam2", "Side")];
    let camera = shots.cameras[0].id.clone();
    ui.s.tl.set_key(&format!("cameras/{camera}/fov"), 1.0, 40.0, Easing::Linear);
    ui.s.tl.set_cut(2.0, &camera);
    ui.layers_open.extend(["model".to_string(), camera, "stage".to_string(), "ground".to_string()]);
    stage.changed = false;
    (ui, stage, shots)
}

#[test]
fn showing_the_timeline_and_its_windows_changes_neither_keys_nor_scene() {
    let (mut ui, mut stage, mut shots) = animated();
    let (keys, scene, cameras) = (ui.s.tl.clone(), stage.state.clone(), shots.cameras.clone());
    let mut screen = crate::testkit::Screen::new(1600.0, 900.0);
    let camera = cameras[0].id.clone();
    let unchanged = |ui: &TimelineUi, stage: &StageUi, shots: &ShotUi, what: &str| {
        assert_eq!(ui.s.tl, keys, "{what}");
        assert_eq!(stage.state, scene, "{what}");
        assert_eq!(shots.cameras, cameras, "{what}");
    };
    screen.show(|e| ui.bottom_panel(e, &mut stage, &mut shots, None));
    unchanged(&ui, &stage, &shots, "panel");
    ui.export.open = true;
    ui.formula_dialog = Some("model/scale".into());
    ui.motion_confirm = Some((camera, true));
    for cleanup in [super::super::Cleanup::Keys, super::super::Cleanup::Unused] {
        ui.cleanup_confirm = Some(cleanup);
        screen.show(|e| ui.bottom_panel(e, &mut stage, &mut shots, None));
        unchanged(&ui, &stage, &shots, "windows");
    }
    ui.panel_open = false;
    screen.show(|e| ui.bottom_panel(e, &mut stage, &mut shots, None));
    unchanged(&ui, &stage, &shots, "folded");
}

#[test]
fn a_motion_conversion_can_be_cancelled() {
    let (mut ui, mut stage, mut shots) = animated();
    let keys = ui.s.tl.clone();
    ui.motion_confirm = Some((shots.cameras[0].id.clone(), true));
    let mut screen = crate::testkit::Screen::new(1600.0, 900.0);
    screen.show(|e| ui.bottom_panel(e, &mut stage, &mut shots, None));
    screen.click_last(&t("timeline.motion_cancel"), |e| ui.bottom_panel(e, &mut stage, &mut shots, None));
    assert!(ui.motion_confirm.is_none());
    assert_eq!(ui.s.tl, keys);
}

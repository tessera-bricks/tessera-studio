use super::*;
use tessera_core::math::apply;
use tessera_core::{parse_ldconfig, DirSource, FileResolver};
use std::path::Path;

#[test]
fn enters_a_group_where_it_is_drawn_and_comes_back() {
    let Some(mut w) = ws() else { return skip_without_library() };
    w.ed = tessera_core::Editor::new(Document::from_text("0 FILE main.ldr\n1 4 100 0 0 1 0 0 0 1 0 0 0 1 g.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n1 1 200 0 0 1 0 0 0 1 0 0 0 1 g.ldr\n0 FILE g.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 3005.dat\n"));
    let lines: Vec<u64> = w.ed.doc.parts().map(|p| p.id).collect();
    assert!(!w.enter(lines[1]), "a part is not a group");
    assert!(w.enter(lines[2]));
    assert_eq!((w.ed.doc.active(), w.entered(), w.entered_from()), (1, vec![1], 0));
    assert_eq!(w.frame()[3], 200.0, "the copy that was entered, not the first");
    let shown = w.display().unwrap();
    assert_eq!(shown.rest.instances.iter().filter(|i| i.color == GHOST_CODE).count(), 1, "what is around is a ghost");
    assert!(w.leave_to(0));
    assert_eq!((w.ed.doc.active(), w.selection()), (0, &lines[2..3]));
    assert!(!w.leave_to(0));
}

#[test]
fn a_group_is_entered_by_its_file_through_the_groups_that_lead_to_it() {
    let Some(mut w) = ws() else { return skip_without_library() };
    // main holds a, a holds b; c is not placed anywhere
    w.ed = tessera_core::Editor::new(Document::from_text("0 FILE main.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.ldr\n0 FILE a.ldr\n1 4 50 0 0 1 0 0 0 1 0 0 0 1 b.ldr\n0 FILE b.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 3005.dat\n0 FILE c.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 3005.dat\n"));
    assert!(w.enter_file(2), "b, two groups down");
    assert_eq!((w.ed.doc.active(), w.entered()), (2, vec![1, 2]));
    assert_eq!(w.frame()[3], 50.0, "where the copy of b is");
    // from there, the file of a: the view is isolated again, whatever it was
    assert!(w.enter_file(1));
    assert_eq!((w.ed.doc.active(), w.entered()), (1, vec![1]));
    assert!(!w.enter_file(3), "nothing leads to c");
    assert!(!w.enter_file(0) && !w.enter_file(9));
}

#[test]
fn a_group_placed_turned_is_worked_on_straight() {
    let Some(mut w) = ws() else { return skip_without_library() };
    // on its side
    w.ed = tessera_core::Editor::new(Document::from_text("0 FILE main.ldr\n1 16 100 0 0 0 -1 0 1 0 0 0 0 1 g.ldr\n0 FILE g.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n"));
    let line = w.ed.doc.parts_of(0).next().unwrap().id;
    assert!(w.enter(line));
    let f = w.frame();
    assert_eq!([f[0], f[1], f[4], f[5], f[10]], [1.0, 0.0, 0.0, 1.0, 1.0]);
    let shown = w.display().unwrap();
    let m = shown.rest.instances[0].matrix;
    assert_eq!([m[0], m[1], m[4], m[5]], [1.0, 0.0, 0.0, 1.0]);
}

#[test]
fn replacing_keeps_place_and_colour() {
    let Some(mut w) = ws() else { return skip_without_library() };
    w.ed = tessera_core::Editor::new(Document::from_text("1 4 10 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n"));
    let id = w.ed.doc.parts().next().unwrap().id;
    w.select_only(Some(id));
    assert!(w.replace_selected("3002.dat"));
    let p = w.ed.doc.get(id).unwrap();
    assert_eq!((p.part.as_str(), p.color, p.matrix[3]), ("3002.dat", 4, 10.0));
    assert!(!w.replace_selected("3002.dat"), "nothing to change");
}

/// A test that needs the real library and cannot find it: fails when `TESSERA_REQUIRE_LDRAW` is set,
/// otherwise says so on stderr and lets the test return (see tessera-core's `tests/common`).
pub(super) fn skip_without_library() {
    if std::env::var_os("TESSERA_REQUIRE_LDRAW").is_some_and(|v| v != "0") {
        panic!("TESSERA_REQUIRE_LDRAW is set but the LDraw library is missing");
    }
    eprintln!("SKIPPED: the LDraw library is missing (set LDRAWDIR to run this test)");
}

pub(super) fn ws() -> Option<Workspace> {
    // The library: $LDRAWDIR, else `_LEGO/ldraw` next to the folder that holds the Tessera projects.
    let root = std::env::var_os("LDRAWDIR").map(std::path::PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../_LEGO/ldraw"));
    let colors = parse_ldconfig(&std::fs::read_to_string(root.join("LDConfig.ldr")).ok()?);
    let b = GeometryBuilder::new(FileResolver::new(LibSource::Dir(DirSource::new(root))), colors.clone());
    Some(Workspace::new(b, colors, Document::new()))
}

fn y_of(w: &Workspace, id: u64) -> f64 {
    w.ed.doc.get(id).unwrap().matrix[7]
}

#[test]
fn bricks_stack_on_the_ground_and_on_each_other() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    assert_eq!(y_of(&w, a), -24.0, "rests on the ground: bottom at y=0");
    let b = w.add("3001.dat", 1, 0.0, 0.0).unwrap();
    assert_eq!(y_of(&w, b), -48.0, "rests on the studs' base of the first");
    let p = w.add("3020.dat", 2, 0.0, 0.0).unwrap(); // a plate (8 high) on top
    assert_eq!(y_of(&w, p), -56.0);
    assert_eq!(w.primary(), Some(p));
}

#[test]
fn a_dropped_part_snaps_to_the_lattice_of_the_model() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 3.0, 0.0).unwrap();
    let first_x = w.ed.doc.get(a).unwrap().matrix[3];
    // first part of the model: its origin goes on the grid, like a standard LDraw brick
    assert_eq!(first_x.rem_euclid(20.0), 0.0);
    let b = w.add("3001.dat", 1, 37.0, 0.0).unwrap(); // near x=40: one brick over
    let bx = w.ed.doc.get(b).unwrap().matrix[3];
    assert_eq!((bx - first_x).rem_euclid(20.0), 0.0, "{bx} vs {first_x}");
}

#[test]
fn moving_off_a_stack_falls_and_moving_onto_one_climbs() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let base = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let top = w.add("3001.dat", 1, 0.0, 0.0).unwrap();
    assert_eq!(y_of(&w, top), -48.0);
    let start = w.ed.doc.get(top).unwrap().matrix;
    w.ed.checkpoint();
    w.move_to(top, &start, 200.0, 0.0); // far from the base
    assert_eq!(y_of(&w, top), -24.0, "falls to the ground");
    let lone = w.ed.doc.get(top).unwrap().matrix;
    w.move_to(top, &lone, -200.0, 0.0); // back over the base
    assert_eq!(y_of(&w, top), -48.0, "climbs onto it");
    assert_eq!(w.ed.doc.get(base).unwrap().matrix[7], -24.0);
    // one undo reverts the whole drag
    w.undo();
    assert_eq!(y_of(&w, top), -48.0);
    assert_eq!(w.ed.doc.get(top).unwrap().matrix[3], start[3]);
}

/// Regression: clicking a part that carries another one made it climb onto that other part
/// (the part above was taken for a floor), as if it were "un-colliding".
#[test]
fn a_part_does_not_climb_onto_the_part_it_carries() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let b = w.add("3001.dat", 1, 0.0, 0.0).unwrap();
    let c = w.add("3001.dat", 2, 0.0, 0.0).unwrap();
    assert_eq!((y_of(&w, a), y_of(&w, b), y_of(&w, c)), (-24.0, -48.0, -72.0));
    // a click is a "move" by zero: nothing may change, for the part in the middle or the top
    for id in [a, b, c] {
        let start = w.ed.doc.get(id).unwrap().matrix;
        w.move_to(id, &start, 0.0, 0.0);
        assert_eq!(w.ed.doc.get(id).unwrap().matrix, start, "part {id} moved on a zero drag");
    }
}

/// A pillar of five 1x1 bricks (taller than a part can climb) touching a 2x4 brick's side.
fn with_pillar(w: &mut Workspace, x: f64, z: f64) -> u64 {
    let base = w.add("3001.dat", 4, 0.0, 0.0).unwrap(); // sets the lattice
    for _ in 0..5 {
        w.add("3005.dat", 1, x, z).unwrap();
    }
    w.select_only(Some(base));
    base
}

#[test]
fn aligning_puts_the_selection_on_one_side() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let b = w.add("3001.dat", 1, 40.0, 100.0).unwrap();
    w.select_only(Some(a));
    w.toggle_selected(b);
    assert!(w.align_selected(0, tessera_core::align::Align::Min));
    assert_eq!(w.ed.doc.get(a).unwrap().matrix[3], w.ed.doc.get(b).unwrap().matrix[3], "same left edge (same size)");
    assert!(!w.align_selected(0, tessera_core::align::Align::Min), "already aligned: nothing to do");
    assert!(!w.distribute_selected(0), "two parts cannot be spread");
}

#[test]
fn touching_parts_do_not_collide() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let b = w.add("3001.dat", 1, 80.0, 0.0).unwrap(); // next to it, sharing a face
    assert_eq!(y_of(&w, b), y_of(&w, a), "side by side on the ground, not stacked");
    let m = w.ed.doc.get(b).unwrap().matrix;
    assert!(!w.collides("3001.dat", &m, Some(b)));
    // one brick overlapping the other's volume does collide
    assert!(w.collides("3001.dat", &translated(&m, -40.0, 0.0, 0.0), Some(99)));
}

#[test]
fn a_drag_stops_at_a_tall_obstacle_instead_of_going_through_it() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let (mover, _) = {
        let m = w.add("3001.dat", 4, -200.0, 0.0).unwrap();
        (m, 0)
    };
    let pillar_base = w.add("3005.dat", 1, 10.0, 10.0).unwrap();
    for _ in 0..4 {
        w.add("3005.dat", 1, 10.0, 10.0).unwrap();
    }
    let _ = pillar_base;
    let start = w.ed.doc.get(mover).unwrap().matrix;
    w.select_only(Some(mover));
    w.ed.checkpoint();
    // walk the brick toward the pillar in steps: it must never end up inside it
    let mut x = 0.0;
    let mut blocked = false;
    while x < 240.0 {
        x += 20.0;
        if !w.move_to(mover, &start, x, 0.0) {
            blocked = true;
        }
        let m = w.ed.doc.get(mover).unwrap().matrix;
        assert!(!w.collides("3001.dat", &m, Some(mover)), "inside the pillar at drag x={x}");
    }
    assert!(blocked, "the pillar never blocked the drag");
    // with blocking off the same drag may pass through
    w.avoid_overlaps = false;
    assert!(w.move_to(mover, &start, 200.0, 0.0));
}

#[test]
fn rotation_into_a_pillar_is_refused_unless_overlaps_are_allowed() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let base = with_pillar(&mut w, 10.0, 30.0);
    let before = w.ed.doc.get(base).unwrap().matrix;
    assert!(!w.rotate_selected(1), "the turned brick would run into the pillar");
    assert_eq!(w.ed.doc.get(base).unwrap().matrix, before);
    w.avoid_overlaps = false;
    assert!(w.rotate_selected(1));
    // it sits on the ground, so it overlaps only the pillar's lowest brick (the other four
    // stand above it)
    assert_eq!(w.selection_overlaps(), 1);
}

#[test]
fn two_groups_that_overlap_are_told_and_the_part_can_be_pushed_out() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let text = "0 FILE main.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.ldr\n1 4 10 0 0 1 0 0 0 1 0 0 0 1 b.ldr\n0 FILE a.ldr\n1 4 0 -24 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 FILE b.ldr\n1 4 0 -24 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
    w.ed = Editor::new(Document::from_text(text));
    let id = w.ed.doc.parts_of(1).next().unwrap().id;
    let c = w.clash_of(id).expect("the bricks of the two groups share a volume");
    assert_eq!(c.file, 2);
    assert!(w.clear_clash(id));
    assert!(w.clash_of(id).is_none());
    // the move is one undo step
    assert!(w.ed.undo());
    assert!(w.clash_of(id).is_some());
}

#[test]
fn a_new_part_is_put_on_a_free_spot() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let _ = with_pillar(&mut w, 10.0, 30.0);
    // dropping a 1x1 where the pillar is lands on top of it (falls onto the support)...
    let on_top = w.add("3005.dat", 14, 10.0, 30.0).unwrap();
    assert!(y_of(&w, on_top) < -100.0);
    // ...and nothing the editor places overlaps anything
    let ids: Vec<u64> = w.ed.doc.parts().map(|p| p.id).collect();
    for id in ids {
        w.select_only(Some(id));
        assert_eq!(w.selection_overlaps(), 0, "part {id} overlaps another");
    }
}

#[test]
fn rotating_turns_the_part_and_undo_restores_it() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let id = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let before = w.ed.doc.get(id).unwrap().matrix;
    w.rotate_selected(1);
    let after = w.ed.doc.get(id).unwrap().matrix;
    assert_ne!(before, after);
    w.undo();
    assert_eq!(w.ed.doc.get(id).unwrap().matrix, before);
    w.redo();
    assert_eq!(w.ed.doc.get(id).unwrap().matrix, after);
}

#[test]
fn a_ray_picks_the_nearest_part() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let b = w.add("3001.dat", 1, 0.0, 0.0).unwrap();
    // straight down from above: the upper brick (nearer to the sky) wins
    let hit = w.pick([0.0, -500.0, 0.0], [0.0, 1.0, 0.0]).unwrap();
    assert_eq!(hit.0, b);
    // from below: the lower one
    let hit = w.pick([0.0, 500.0, 0.0], [0.0, -1.0, 0.0]).unwrap();
    assert_eq!(hit.0, a);
    assert!(w.pick([500.0, -500.0, 0.0], [0.0, 1.0, 0.0]).is_none());
}

#[test]
fn delete_duplicate_colour_and_display_split() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    w.duplicate_selected();
    assert_eq!(w.ed.doc.len(), 2);
    let copy = w.primary().unwrap();
    assert_ne!(copy, a);
    w.set_color_selected(14);
    assert_eq!(w.ed.doc.get(copy).unwrap().color, 14);
    let d = w.display().unwrap();
    assert_eq!((d.rest.instances.len(), d.selected.instances.len()), (1, 1));
    assert!(d.selected.instances[0].color == 14 && d.primary.instances.len() == 1, "keeps its colour");
    w.remove_selected();
    assert!(w.primary().is_none() && w.ed.doc.len() == 1);
    let m = w.model(&w.ed.doc.clone()).unwrap();
    assert_eq!(m.instances.len(), 1);
}

#[test]
fn the_gizmo_slides_a_part_sideways_by_studs_and_up_by_plates() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let start = w.ed.doc.get(a).unwrap().matrix;
    // Sideways: by whole studs, from where the drag began (not cumulative).
    // (the scene's X is LDraw's X: a slide to the right on screen raises the part's x)
    assert!(w.move_along(a, &start, 0, 40.0));
    assert_eq!(w.ed.doc.get(a).unwrap().matrix[3], start[3] + 40.0);
    assert!(w.move_along(a, &start, 0, 20.0));
    assert_eq!(w.ed.doc.get(a).unwrap().matrix[3], start[3] + 20.0, "measured from the start, not added up");
    // Along Z: x and the height are those of the start.
    assert!(w.move_along(a, &start, 2, 40.0));
    let m = w.ed.doc.get(a).unwrap().matrix;
    assert_eq!((m[3], m[11], m[7]), (start[3], start[11] - 40.0, start[7]));
    // Up: LDraw's Y is down, so up is a smaller Y; whole plates (8 LDU), free of any support.
    assert!(w.move_along(a, &start, 1, 16.0));
    assert_eq!(w.ed.doc.get(a).unwrap().matrix[7], start[7] - 16.0);
    assert!(w.move_along(a, &start, 1, 3.0), "less than half a plate: it stays");
    assert_eq!(w.ed.doc.get(a).unwrap().matrix[7], start[7]);
}

#[test]
fn a_part_cannot_be_slid_up_or_sideways_into_another_one() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let _under = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let top = w.add("3001.dat", 1, 0.0, 0.0).unwrap(); // sits on the first
    let start = w.ed.doc.get(top).unwrap().matrix;
    // Down one plate would put it inside the brick below.
    assert!(!w.move_along(top, &start, 1, -8.0));
    assert_eq!(w.ed.doc.get(top).unwrap().matrix, start, "it stays where it was");
}

#[test]
fn the_gizmo_turns_a_part_about_any_world_axis_from_where_the_drag_began() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let start = w.ed.doc.get(a).unwrap().matrix;
    // Four quarters are a full turn: back to where it was.
    for axis in 0..3 {
        assert!(w.turn_about(a, &start, axis, 4), "axis {axis}");
        let m = w.ed.doc.get(a).unwrap().matrix;
        for k in 0..12 {
            assert!((m[k] - start[k]).abs() < 1e-6, "axis {axis} element {k}: {m:?} vs {start:?}");
        }
    }
    // A quarter about X lays the brick down on its side: its height (extent along Y) changes.
    assert!(w.turn_about(a, &start, 0, 1));
    let m = w.ed.doc.get(a).unwrap().matrix;
    assert!(m[5].abs() < 1e-9 && m[6].abs() > 0.5, "the Y axis of the part now points along Z: {m:?}");
    // From the same start, not cumulative: asking for one quarter again gives the same result.
    assert!(w.turn_about(a, &start, 0, 1));
    assert_eq!(w.ed.doc.get(a).unwrap().matrix, m);
}

#[test]
fn the_gizmo_sits_at_the_centre_of_the_selected_part() {
    let Some(mut w) = ws() else { return skip_without_library() };
    assert_eq!(w.selected_centre(), None);
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let c = w.selected_centre().unwrap();
    let m = w.ed.doc.get(a).unwrap().matrix;
    // A 2x4 brick resting on the ground: 24 LDU of body and 4 of studs, so its box centre is 14 above
    // the ground, in the Y-up world.
    assert!((c.y - 14.0).abs() < 0.5, "{c:?}");
    assert!((c.x as f64 - m[3]).abs() < 41.0 && (c.z as f64 - m[11]).abs() < 41.0);
}

#[test]
fn a_turned_sub_model_is_dragged_along_its_own_axes() {
    let Some(mut w) = ws() else { return skip_without_library() };
    w.ed = Editor::new(Document::from_text(
        "0 FILE main.ldr\n1 1 -100 0 0 0 0 1 0 1 0 -1 0 0 tower.ldr\n0 FILE tower.ldr\n1 4 0 -24 0 1 0 0 0 1 0 0 0 1 3001.dat\n",
    ));
    w.ed.doc.set_active(1);
    let id = w.ed.doc.parts().next().unwrap().id;
    let start = w.ed.doc.get(id).unwrap().matrix;
    w.ed.checkpoint();
    // The tower is turned a quarter but shown straight: X on screen is its own X.
    assert!(w.move_to(id, &start, 40.0, 0.0));
    let m = w.ed.doc.get(id).unwrap().matrix;
    assert_eq!((m[3] - start[3], m[11] - start[11]), (40.0, 0.0));
}

/// Two bricks side by side and one on the first.
fn three(w: &mut Workspace) -> (u64, u64, u64) {
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let b = w.add("3001.dat", 1, 0.0, 0.0).unwrap();
    let c = w.add("3001.dat", 2, 200.0, 0.0).unwrap();
    (a, b, c)
}

#[test]
fn a_selection_of_several_moves_turns_and_is_deleted_as_one() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let (a, b, c) = three(&mut w);
    w.select_only(Some(a));
    w.toggle_selected(b);
    assert_eq!((w.selection(), w.primary()), (&[a, b][..], Some(b)));
    let starts = w.selection_starts();
    let before = w.ed.doc.to_text();
    w.ed.checkpoint();
    assert!(w.move_group(&starts, -200.0, 0.0));
    // both went the same way and the stack kept its heights: it did not fall into itself
    for (id, y) in [(a, -24.0), (b, -48.0)] {
        let m = w.ed.doc.get(id).unwrap().matrix;
        assert_eq!(m[7], y);
        assert_eq!(m[3], starts.iter().find(|s| s.0 == id).unwrap().1[3] - 200.0);
    }
    w.undo();
    assert_eq!(w.ed.doc.to_text(), before, "one undo step for the block");
    assert!(w.rotate_selected(4));
    assert_eq!(y_of(&w, b), -48.0);
    w.set_color_selected(14);
    assert_eq!((w.ed.doc.get(a).unwrap().color, w.ed.doc.get(b).unwrap().color, w.ed.doc.get(c).unwrap().color), (14, 14, 2));
    assert!(w.duplicate_selected());
    assert_eq!((w.ed.doc.len(), w.selection().len()), (5, 2));
    assert_eq!(w.selection_overlaps(), 0);
    w.remove_selected();
    assert_eq!(w.ed.doc.len(), 3);
    w.undo();
    assert_eq!(w.ed.doc.len(), 5);
}

#[test]
fn a_block_is_stopped_by_a_part_outside_it() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let (a, b, _) = three(&mut w);
    for _ in 0..5 {
        w.add("3005.dat", 1, 100.0, 0.0).unwrap(); // a pillar between the stack and nothing
    }
    w.select_only(Some(a));
    w.toggle_selected(b);
    let starts = w.selection_starts();
    assert!(!w.move_group(&starts, 100.0, 0.0));
    assert_eq!(w.selection_starts(), starts);
}

#[test]
fn hidden_and_ghosted_parts_are_not_drawn_nor_picked_and_the_file_is_untouched() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let (a, b, c) = three(&mut w);
    let text = w.ed.doc.to_text();
    let down = |w: &mut Workspace, x: f64| w.pick([x, -500.0, 0.0], [0.0, 1.0, 0.0]).map(|h| h.0);
    let x = |w: &Workspace, id: u64| w.ed.doc.get(id).unwrap().matrix[3];
    let xa = x(&w, a);
    let _ = c;
    w.select_only(Some(b));
    assert!(w.hide_selected());
    assert_eq!((w.hidden_count(), w.selection().len()), (1, 0));
    assert_eq!(down(&mut w, xa), Some(a), "the click goes through the hidden part");
    assert_eq!(w.display().unwrap().rest.instances.len(), 2);
    assert!(w.show_all());
    assert_eq!(down(&mut w, xa), Some(b));
    assert_eq!(w.ed.doc.to_text(), text, "hiding never writes to the file");
}

#[test]
fn a_part_of_a_sub_model_is_picked_as_the_line_that_places_it() {
    let Some(mut w) = ws() else { return skip_without_library() };
    w.ed = Editor::new(Document::from_text(
        "0 FILE main.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 pair.ldr\n1 16 200 0 0 1 0 0 0 1 0 0 0 1 pair.ldr\n\
         0 FILE pair.ldr\n1 4 0 -24 0 1 0 0 0 1 0 0 0 1 3001.dat\n1 1 80 -24 0 1 0 0 0 1 0 0 0 1 3001.dat\n",
    ));
    let refs: Vec<u64> = w.ed.doc.parts().map(|p| p.id).collect();
    let down = |w: &mut Workspace, x: f64| w.pick([x, -500.0, 0.0], [0.0, 1.0, 0.0]).map(|h| h.0);
    // in the main file the whole sub-model is one line
    assert_eq!((down(&mut w, 0.0), down(&mut w, 80.0), down(&mut w, 200.0)), (Some(refs[0]), Some(refs[0]), Some(refs[1])));
    w.select_only(Some(refs[0]));
    assert_eq!(w.display().unwrap().selected.instances.len(), 2);
    // editing the sub-model: its own lines, in every copy of it
    assert!(w.ed.doc.set_active(1));
    w.reset_view_state();
    let own: Vec<u64> = w.ed.doc.parts().map(|p| p.id).collect();
    assert_eq!((down(&mut w, 0.0), down(&mut w, 80.0), down(&mut w, 200.0)), (Some(own[0]), Some(own[1]), Some(own[0])));
    w.select_only(Some(own[1]));
    assert_eq!(w.display().unwrap().selected.instances.len(), 2);
}

#[test]
fn cut_and_paste_puts_back_in_place_and_a_second_paste_goes_beside() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let (a, b, _) = three(&mut w);
    assert!(!w.paste(), "nothing copied yet");
    w.select_only(Some(a));
    w.toggle_selected(b);
    let before: Vec<Mat> = w.selection_starts().iter().map(|s| s.1).collect();
    assert!(w.cut_selected());
    assert_eq!(w.ed.doc.len(), 1);
    assert!(w.paste());
    assert_eq!(w.selection_starts().iter().map(|s| s.1).collect::<Vec<_>>(), before);
    assert!(w.paste());
    assert_eq!((w.ed.doc.len(), w.selection().len()), (5, 2));
    assert_eq!(w.selection_overlaps(), 0);
    let after: Vec<Mat> = w.selection_starts().iter().map(|s| s.1).collect();
    assert_eq!(after[0][3] - before[0][3], after[1][3] - before[1][3], "shifted together");
}

/// Where the studs of a part sit in the 20 LDU lattice.
fn phases(w: &mut Workspace, id: u64) -> (f64, f64) {
    let p = w.ed.doc.get(id).unwrap().clone();
    let s = w.info(&p.part).unwrap().studs[0];
    let v = apply(&p.matrix, s[0] as f64, s[1] as f64, s[2] as f64);
    (v[0].rem_euclid(STUD_PITCH).round(), v[2].rem_euclid(STUD_PITCH).round())
}

#[test]
fn a_turned_group_stays_on_the_stud_lattice() {
    let Some(mut w) = ws() else { return skip_without_library() };
    // a 1x4 brick has its studs on the lattice along one axis only: the worst case for a pivot
    let a = w.add("3010.dat", 4, 0.0, 0.0).unwrap();
    let b = w.add("3010.dat", 1, 0.0, 80.0).unwrap();
    let c = w.add("3001.dat", 2, 120.0, 0.0).unwrap();
    let lattice = phases(&mut w, a);
    for ids in [vec![a, b], vec![a, c], vec![a, b, c]] {
        w.select_only(None);
        ids.iter().for_each(|i| w.toggle_selected(*i));
        for _ in 0..4 {
            assert!(w.turn_selected(1, 1));
            for id in &ids {
                assert_eq!(phases(&mut w, *id), lattice, "off the lattice: {ids:?}");
            }
        }
    }
}

#[test]
fn parts_that_already_overlap_can_still_be_turned_and_without_gravity_keep_their_height() {
    let Some(mut w) = ws() else { return skip_without_library() };
    // two bricks in the same place, in the air
    let a = w.add_at("3001.dat", 4, identity_at(0.0, -200.0, 0.0)).unwrap();
    // (as a file may hold them: the editor would not add the second)
    w.ed.edit(|d| d.add("3001.dat", 1, identity_at(0.0, -200.0, 0.0)));
    w.select_only(Some(a));
    w.gravity = false;
    assert!(w.rotate_selected(1), "the overlap was there before");
    assert_eq!(y_of(&w, a), -200.0);
    assert!(w.nudge_selected(-8.0));
    assert_eq!(y_of(&w, a), -208.0);
    w.gravity = true;
    assert!(w.rotate_selected(1));
    assert_eq!(y_of(&w, a), -224.0, "it settles on top of the other brick");
}

/// The box of a line, as (low, high) along X and Z.
fn footprint(w: &mut Workspace, id: u64) -> ([f64; 2], [f64; 2]) {
    let p = w.ed.doc.get(id).unwrap().clone();
    let b = w.aabb(&p.part, &p.matrix).unwrap();
    ([b.min[0], b.max[0]], [b.min[2], b.max[2]])
}

#[test]
fn parts_with_side_studs_or_no_studs_cover_whole_cells_of_the_baseplate() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let plate = w.add("3811.dat", 2, 0.0, 0.0).unwrap();
    let cell = |v: f64| {
        let r = v.rem_euclid(STUD_PITCH);
        r.min(STUD_PITCH - r) < 0.01
    };
    let (px, pz) = footprint(&mut w, plate);
    assert!(cell(px[0]) && cell(pz[0]), "{px:?} {pz:?}");
    // side studs (first stud sideways) and no studs at all
    for (k, part) in ["11211.dat", "10314.dat", "11477.dat"].into_iter().enumerate() {
        let id = w.add(part, 4, 13.0 + 120.0 * k as f64, 27.0).unwrap();
        for turn in 0..4 {
            let p = w.ed.doc.get(id).unwrap().clone();
            let [fx, fz] = grid_faces(&w.info(&p.part).unwrap(), &p.matrix);
            assert!(cell(fx) && cell(fz), "{part} turn {turn}: faces at {fx} {fz}");
            // its origin is a whole number of half studs away, and the body covers whole cells
            let (x, z) = footprint(&mut w, id);
            assert!(cell(x[0]) || cell(x[1]), "{part} turn {turn}: x {x:?}");
            assert!(cell(z[0]) || cell(z[1]), "{part} turn {turn}: z {z:?}");
            assert!(w.rotate_selected(1), "{part}");
        }
    }
}

#[test]
fn the_grid_is_the_baseplates_even_after_a_part_that_is_off_it() {
    let Some(mut w) = ws() else { return skip_without_library() };
    // a 1x4 half a stud off, written before the baseplate in the file
    w.add_at("10314.dat", 4, identity_at(10.0, -32.0, 0.0));
    w.add_at("3811.dat", 2, identity_at(0.0, 0.0, 0.0));
    let phase = w.grid_phase().unwrap();
    assert_eq!(phase, [0.0, 0.0]);
    let new = w.add("3001.dat", 1, 117.0, 93.0).unwrap();
    let p = w.ed.doc.get(new).unwrap().clone();
    assert_eq!(grid_faces(&w.info(&p.part).unwrap(), &p.matrix), phase);
}

#[test]
fn a_locked_line_is_seen_but_not_picked_nor_selected() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let (a, b, _) = three(&mut w);
    let x = w.ed.doc.get(a).unwrap().matrix[3];
    w.select_only(Some(b));
    w.toggle_locked(b);
    assert!(w.selection().is_empty());
    w.select_only(Some(b));
    w.toggle_selected(b);
    assert!(w.selection().is_empty());
    assert_eq!(w.pick([x, -500.0, 0.0], [0.0, 1.0, 0.0]).map(|h| h.0), Some(a), "the click goes through");
    assert_eq!(w.display().unwrap().rest.instances.len(), 3);
    w.toggle_locked(b);
    assert_eq!(w.pick([x, -500.0, 0.0], [0.0, 1.0, 0.0]).map(|h| h.0), Some(b));
}

#[test]
fn the_eye_and_the_step_slider_hide() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let (a, _, c) = three(&mut w);
    w.toggle_hidden(a);
    assert_eq!(w.visibility(a), Visibility::Hidden);
    w.toggle_hidden(a);
    w.select_only(Some(a));
    assert!(w.end_step_after_selected());
    w.select_only(Some(c));
    w.set_view_step(Some(1));
    assert_eq!((w.visibility(a), w.visibility(c)), (Visibility::Shown, Visibility::Hidden));
    assert!(w.selection().is_empty(), "what is no longer seen is no longer selected");
}

#[test]
fn the_orientation_reads_back_what_was_set_and_turns_the_part_about_its_origin() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let start = w.ed.doc.get(a).unwrap().matrix;
    assert_eq!(orientation(&start), Some([0.0, 0.0, 0.0]));
    for angles in [[0.0, 90.0, 0.0], [0.0, 180.0, 0.0], [90.0, 0.0, 0.0], [22.5, -45.0, 15.0], [0.0, 0.0, 0.0]] {
        assert!(w.set_orientation(angles));
        let m = w.ed.doc.get(a).unwrap().matrix;
        let got = orientation(&m).unwrap();
        for k in 0..3 {
            assert!((got[k] - angles[k]).abs() < 0.01, "{got:?} for {angles:?}");
        }
        assert!((m[3] - start[3]).abs() < 1e-6 && (m[7] - start[7]).abs() < 1e-6 && (m[11] - start[11]).abs() < 1e-6);
    }
    // the Y angle turns the way the rings do
    w.turn_selected(1, 1);
    assert_eq!(orientation(&w.ed.doc.get(a).unwrap().matrix), Some([0.0, 90.0, 0.0]));
    assert_eq!(orientation(&[-1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]), None, "mirrored");
}

#[test]
fn the_grid_sets_the_step_of_a_move_and_free_angles_turn_about_the_middle() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let start = w.ed.doc.get(a).unwrap().matrix;
    w.grid = 10.0;
    assert!(w.move_to(a, &start, 12.0, 0.0));
    assert_eq!(w.ed.doc.get(a).unwrap().matrix[3], start[3] + 10.0);
    w.grid = 1.0;
    assert!(w.move_to(a, &start, 12.4, 0.0));
    assert_eq!(w.ed.doc.get(a).unwrap().matrix[3], start[3] + 12.0);
    let centre = w.selected_centre().unwrap();
    assert!(w.rotate_selected_degrees(1, 45.0));
    let turned = w.selected_centre().unwrap();
    assert!((turned - centre).length() < 0.5, "{centre:?} {turned:?}");
    assert_eq!(orientation(&w.ed.doc.get(a).unwrap().matrix), Some([0.0, 45.0, 0.0]));
}

#[test]
fn an_arrow_key_moves_by_one_step_of_the_grid_along_the_nearest_axis() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let start = w.ed.doc.get(a).unwrap().matrix;
    assert!(w.step_selected([0.9, 0.3], 1.0));
    assert_eq!(w.ed.doc.get(a).unwrap().matrix[3], start[3] + 20.0);
    // away from the viewer in the drawn world is +Z in LDraw
    assert!(w.step_selected([0.2, -1.0], 1.0));
    assert_eq!(w.ed.doc.get(a).unwrap().matrix[11], start[11] + 20.0);
    w.undo();
    w.undo();
    assert_eq!(w.ed.doc.get(a).unwrap().matrix, start, "one undo step per key");
    w.select_only(None);
    assert!(!w.step_selected([1.0, 0.0], 1.0));
}

#[test]
fn an_alt_drag_takes_a_copy_that_stays_in_its_step_and_undoes_in_one_go() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let b = w.add("3001.dat", 1, 100.0, 0.0).unwrap();
    w.ed.doc.split_step_after(a);
    w.select_only(Some(a));
    w.ed.checkpoint();
    let copies = w.copy_for_drag();
    let [(copy, at)] = copies[..] else { panic!("{copies:?}") };
    assert!(copy != a && copy != b);
    assert_eq!(at, w.ed.doc.get(a).unwrap().matrix);
    assert_eq!(w.selection(), [copy]);
    assert_eq!(w.ed.doc.step_of(copy), w.ed.doc.step_of(a));
    w.undo();
    assert_eq!(w.ed.doc.len(), 2);
}

#[test]
fn pasting_goes_where_the_pointer_is_and_never_onto_a_twin() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3003.dat", 4, 0.0, 0.0).unwrap();
    w.select_only(Some(a));
    assert!(w.copy_selected());
    // on the ground, away from everything
    assert!(w.paste_at([200.0, 0.0, 100.0]));
    let b = w.selection()[0];
    let at = w.ed.doc.get(b).unwrap().matrix;
    assert_eq!((at[3], at[7], at[11]), (200.0, w.ed.doc.get(a).unwrap().matrix[7], 100.0));
    // pointing at the top of that one: on top of it
    assert!(w.paste_at([200.0, at[7], 100.0]));
    let c = w.ed.doc.get(w.selection()[0]).unwrap().matrix;
    assert_eq!((c[3], c[7], c[11]), (200.0, at[7] - 24.0, 100.0));
    // pointing again where one lies, at ground level: beside it
    assert!(w.paste_at([200.0, 0.0, 100.0]));
    let d = w.ed.doc.get(w.selection()[0]).unwrap().matrix;
    assert!((d[3], d[11]) != (200.0, 100.0), "{d:?}");
    assert!((d[3] - 200.0).abs() <= 40.0 && (d[11] - 100.0).abs() <= 40.0, "{d:?}");
    assert_eq!(w.ed.doc.len(), 4);
    w.undo();
    assert_eq!(w.ed.doc.len(), 3);
}

#[test]
fn grouping_the_selection_makes_a_sub_model_that_draws_where_the_parts_were() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let b = w.add("3003.dat", 1, 100.0, 0.0).unwrap();
    w.select_only(Some(a));
    assert_eq!(w.group_selected("groupe"), None, "one part is not a group");
    w.toggle_selected(b);
    let places = |w: &mut Workspace| {
        let doc = w.ed.doc.clone();
        let mut at: Vec<[i64; 3]> = w.model(&doc).unwrap().instances.iter().map(|i| [3, 7, 11].map(|k| i.matrix[k].round() as i64)).collect();
        at.sort_unstable();
        at
    };
    let before = places(&mut w);
    assert_eq!(w.group_selected("groupe").as_deref(), Some("groupe-1.ldr"));
    assert_eq!((w.ed.doc.len(), w.selection().len()), (1, 1));
    assert_eq!(places(&mut w), before);
    let line = w.ed.doc.get(w.selection()[0]).unwrap().clone();
    assert!(w.is_group(line.id));
    let wide = w.aabb(&line.part, &line.matrix).unwrap();
    w.undo();
    assert_eq!(w.ed.doc.len(), 2);
    // the same name again, for other parts: nothing measured before is left
    let c = w.add("3005.dat", 2, 300.0, 0.0).unwrap();
    let d = w.add("3005.dat", 2, 320.0, 0.0).unwrap();
    w.select_only(Some(c));
    w.toggle_selected(d);
    assert_eq!(w.group_selected("groupe").as_deref(), Some("groupe-1.ldr"));
    let line = w.ed.doc.get(w.selection()[0]).unwrap().clone();
    let narrow = w.aabb(&line.part, &line.matrix).unwrap();
    assert!(narrow.max[0] - narrow.min[0] < wide.max[0] - wide.min[0], "{narrow:?} {wide:?}");
}

#[test]
fn a_line_taken_into_a_group_stays_where_it_is() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let b = w.add("3003.dat", 1, 100.0, 0.0).unwrap();
    let c = w.add("3005.dat", 2, 200.0, 0.0).unwrap();
    w.select_only(Some(a));
    w.toggle_selected(b);
    w.group_selected("groupe").unwrap();
    let group = w.selection()[0];
    // the group turned and moved: the line must not move on screen
    w.rotate_selected(1);
    let places = |w: &mut Workspace| {
        let doc = w.ed.doc.clone();
        let mut at: Vec<[i64; 3]> = w.model(&doc).unwrap().instances.iter().map(|i| [3, 7, 11].map(|k| i.matrix[k].round() as i64)).collect();
        at.sort_unstable();
        at
    };
    let before = places(&mut w);
    assert!(!w.absorb(&[group], group), "not into itself");
    w.ed.checkpoint();
    assert!(w.absorb(&[c], group));
    assert_eq!((w.ed.doc.len(), w.ed.doc.parts_of(1).count()), (1, 3));
    assert_eq!(places(&mut w), before);
    w.undo();
    assert_eq!(w.ed.doc.len(), 2);
}
#[test]
fn a_brick_goes_into_a_hollow_and_the_studs_take_it() {
    // a trough of the model's own: two walls a brick high around a floor with one stud at x 0, z 10
    let trough = "0 FILE main.ldr\n1 16 0 -24 0 1 0 0 0 1 0 0 0 1 trough.dat\n0 FILE trough.dat\n\
4 16 -40 0 -80 -20 0 -80 -20 0 80 -40 0 80\n4 16 20 0 -80 40 0 -80 40 0 80 20 0 80\n\
4 16 -20 16 -80 20 16 -80 20 16 80 -20 16 80\n4 16 -40 24 -80 40 24 -80 40 24 80 -40 24 80\n\
1 16 10 16 10 1 0 0 0 1 0 0 0 1 stud.dat\n";
    let Some(mut w) = ws() else { return };
    w.ed = tessera_core::Editor::new(tessera_core::Document::from_text(trough));
    w.forget_locals();
    let info = w.info("trough.dat").unwrap();
    assert!(info.columns.len() >= 3, "{:?}", info.columns);
    assert!(w.info("3001.dat").unwrap().columns.is_empty(), "a plain brick keeps its box");
    // a 1x2 along the trough, off the studs and above the walls
    let start: Mat = [0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, -60.0, 1.0, 0.0, 0.0, 6.0];
    let id = w.add_at("3004.dat", 4, start).unwrap();
    assert!(w.drag_group(&[(id, start)], 0.0, 0.0, true));
    let m = w.ed.doc.get(id).unwrap().matrix;
    // its bottom on the floor of the trough (y -8), one of its studs places on the floor's stud
    assert!((m[7] + 32.0).abs() < 0.6 && (m[3] - 10.0).abs() < 10.1 && ((m[11] - 10.0).abs() - 10.0).abs() < 0.6, "{m:?}");
    // without the magnet (and free of the guides, as with ⌘) it stays on the grid of the drag
    w.free_drag = true;
    assert!(w.drag_group(&[(id, start)], 0.0, 0.0, false));
    assert_eq!(w.ed.doc.get(id).unwrap().matrix[11], 6.0);
}

#[test]
fn a_jumper_plate_is_taken_by_what_is_under_its_cells_not_by_its_one_stud() {
    let Some(mut w) = ws() else { return };
    w.ed = tessera_core::Editor::new(tessera_core::Document::from_text("1 7 0 0 0 1 0 0 0 1 0 0 0 1 3020.dat\n"));
    // a few LDU off: back onto the plate's studs, its faces on the plate's grid
    let start: Mat = [1.0, 0.0, 0.0, 3.0, 0.0, 1.0, 0.0, -8.0, 0.0, 0.0, 1.0, 4.0];
    let id = w.add_at("87580.dat", 1, start).unwrap();
    assert!(w.drag_group(&[(id, start)], 0.0, 0.0, true));
    let m = w.ed.doc.get(id).unwrap().matrix;
    assert_eq!((m[3], m[7], m[11]), (0.0, -8.0, 0.0), "{m:?}");
    // and a 1x1 can still sit on the jumper's centre stud, half a stud off the grid
    let on: Mat = [1.0, 0.0, 0.0, 4.0, 0.0, 1.0, 0.0, -16.0, 0.0, 0.0, 1.0, -3.0];
    let one = w.add_at("3024.dat", 4, on).unwrap();
    assert!(w.drag_group(&[(one, on)], 0.0, 0.0, true));
    let m = w.ed.doc.get(one).unwrap().matrix;
    assert_eq!((m[3], m[11]), (0.0, 0.0), "{m:?}");
}

#[test]
fn new_parts_go_into_the_step_being_built() {
    let Some(mut w) = ws() else { return };
    w.ed = tessera_core::Editor::new(tessera_core::Document::default());
    w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    w.new_step();
    assert_eq!(w.build_step(), Some(2));
    w.add("3001.dat", 1, 200.0, 0.0).unwrap();
    assert_eq!(w.ed.doc.step_sizes(), vec![1, 1]);
    // a step opened between the two
    w.choose_step(Some(1));
    w.new_step();
    let id = w.add("3003.dat", 14, -200.0, 0.0).unwrap();
    assert_eq!((w.ed.doc.step_sizes(), w.ed.doc.step_of(id)), (vec![1, 1, 1], Some(2)));
    assert!(w.remove_step());
    assert_eq!(w.ed.doc.step_sizes(), vec![2, 1]);
}

#[test]
fn a_linked_mirror_follows_its_source_and_the_other_way_round() {
    let Some(mut w) = ws() else { return };
    w.ed = tessera_core::Editor::new(tessera_core::Document::default());
    // a left and a right wedge plate: each the other's hand
    let parts = [("41769a.dat".to_string(), w.builder.part_description("41769a.dat").unwrap()), ("41770a.dat".to_string(), w.builder.part_description("41770a.dat").unwrap())];
    let a = w.add("41770.dat", 4, 100.0, 0.0).unwrap();
    let b = w.add("3001.dat", 1, 100.0, 120.0).unwrap();
    w.select_many(&[a, b]);
    w.group_selected("aile").unwrap();
    let line = w.selection()[0];
    let odd = w.copy_group(line, true, true, &parts).unwrap();
    assert!(odd.is_empty(), "{odd:?}");
    w.sync_mirrors(&parts);
    let names = w.ed.doc.file_names();
    assert_eq!(names.len(), 3, "{names:?}");
    let held = |w: &Workspace, f: usize| w.ed.doc.parts_of(f).map(|p| (p.part.clone(), p.color, p.matrix)).collect::<Vec<_>>();
    let (src, image) = (held(&w, 1), held(&w, 2));
    assert!(image.iter().any(|p| p.0 == "41769a.dat"), "the other hand: {image:?}");
    // the two lines face each other across x = 0, and each group is the other seen in a mirror
    let main: Vec<Mat> = w.ed.doc.parts_of(0).map(|p| p.matrix).collect();
    assert!((main[0][3] + main[1][3]).abs() < 0.5, "{main:?}");
    assert!((src[1].2[3] + image[1].2[3]).abs() < 0.5, "{src:?} {image:?}");
    // a change to the source reaches the mirror
    w.ed.doc.set_active(1);
    let first = w.ed.doc.parts().nth(1).unwrap().id;
    w.ed.doc.set_color(first, 14);
    assert!(w.sync_mirrors(&parts));
    assert_eq!(held(&w, 2)[1].1, 14);
    // and a change to the mirror reaches the source
    w.ed.doc.set_active(2);
    let first = w.ed.doc.parts().nth(1).unwrap().id;
    w.ed.doc.set_color(first, 2);
    assert!(w.sync_mirrors(&parts));
    assert_eq!(held(&w, 1)[1].1, 2);
    assert!(!w.sync_mirrors(&parts), "alike: nothing to do");
    // an independent copy does not follow
    w.ed.doc.set_active(0);
    let line = w.ed.doc.parts().next().unwrap().id;
    w.copy_group(line, false, false, &parts).unwrap();
    assert_eq!(w.ed.doc.file_names().len(), 4);
    assert!(w.ed.doc.mirror_source(3).is_none());
}

#[test]
fn a_mudguard_sits_on_its_plate_with_the_arch_hanging_beside() {
    let Some(mut w) = ws() else { return };
    w.ed = tessera_core::Editor::new(tessera_core::Document::default());
    // a 2 x 2 brick, high enough for the arch to hang beside it: its top is at -24
    w.add("3003.dat", 71, 0.0, 0.0).unwrap();
    let id = w.add("49097.dat", 0, 0.0, 0.0).unwrap();
    let y = w.ed.doc.get(id).unwrap().matrix[7];
    // the mudguard's own plate is 8 high
    assert!((y - -32.0).abs() < 0.5, "{y}");
    // and over the whole plate: not half a stud aside, as its arch would have it
    let m = w.ed.doc.get(id).unwrap().matrix;
    assert!(m[3].abs() < 0.5 && m[11].abs() < 0.5, "{m:?}");
}

#[test]
fn a_name_left_by_a_deleted_group_can_be_taken() {
    let Some(mut w) = ws() else { return };
    w.ed = tessera_core::Editor::new(tessera_core::Document::default());
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let b = w.add("3001.dat", 1, 0.0, 100.0).unwrap();
    w.select_many(&[a, b]);
    w.group_selected("aile").unwrap();
    let line = w.selection()[0];
    w.copy_group(line, false, false, &[]).unwrap();
    // the first group goes: its sub-model stays, with its name
    w.select_only(Some(line));
    w.remove_selected();
    assert_eq!(w.ed.doc.unused_files(), vec![1]);
    // the copy takes it
    assert_eq!(w.rename_file(2, "aile-1").as_deref(), Some("aile-1.ldr"));
    assert_eq!(w.ed.doc.file_names()[1..], ["aile-1-ancien.ldr".to_string(), "aile-1.ldr".to_string()]);
    assert!(w.ed.doc.parts().any(|p| p.part == "aile-1.ldr"));
    // a name in use is still refused
    let line = w.ed.doc.parts().next().unwrap().id;
    w.copy_group(line, false, false, &[]).unwrap();
    assert_eq!(w.rename_file(3, "aile-1"), None);
}

#[test]
fn turning_again_and_again_does_not_drift() {
    let Some(mut w) = ws() else { return };
    w.ed = tessera_core::Editor::new(tessera_core::Document::default());
    // even by odd, odd by odd, and a part whose origin is not its middle
    for part in ["3001.dat", "3002.dat", "3622.dat", "49097.dat", "41770.dat"] {
        let id = w.add(part, 4, 0.0, 0.0).unwrap();
        let start = w.ed.doc.get(id).unwrap().matrix;
        for turn in 1..=8 {
            assert!(w.rotate_selected(1), "{part} turn {turn}");
            let m = w.ed.doc.get(id).unwrap().matrix;
            assert!((m[3] - start[3]).abs() <= 40.0 && (m[11] - start[11]).abs() <= 40.0, "{part} {start:?} {m:?}");
            if turn % 4 == 0 {
                assert!((m[3] - start[3]).abs() < 1e-6 && (m[11] - start[11]).abs() < 1e-6, "{part} drifted: {start:?} {m:?}");
            }
        }
        w.remove_selected();
    }
}

#[test]
fn a_sub_model_can_be_placed_again_but_never_inside_itself() {
    let Some(mut w) = ws() else { return };
    w.ed = tessera_core::Editor::new(tessera_core::Document::default());
    let a = w.add("3001.dat", 4, 0.0, 0.0).unwrap();
    let b = w.add("3001.dat", 1, 0.0, 100.0).unwrap();
    w.select_many(&[a, b]);
    w.group_selected("aile").unwrap();
    w.remove_selected();
    assert_eq!((w.ed.doc.unused_files(), w.placeable_files()), (vec![1], vec![1]));
    let id = w.place_file(1, 200.0, 0.0).unwrap();
    assert_eq!(w.ed.doc.get(id).unwrap().part, "aile-1.ldr");
    assert!(w.ed.doc.unused_files().is_empty());
    // inside it, it cannot go
    w.ed.doc.set_active(1);
    assert!(w.placeable_files().is_empty() && w.place_file(1, 0.0, 0.0).is_none());
}

#[test]
fn a_brick_with_studs_on_its_sides_covers_whole_cells() {
    let Some(mut w) = ws() else { return };
    w.ed = tessera_core::Editor::new(tessera_core::Document::default());
    // a 2 x 3 plate, from x 10 to 70 and z -20 to 20
    w.add("3021.dat", 0, 40.0, 0.0).unwrap();
    let id = w.add("67329.dat", 72, 60.0, 0.0).unwrap();
    for quarter in 0..4 {
        let m = w.ed.doc.get(id).unwrap().matrix;
        // its body is 2 x 1: the long side is centred on a cell face, the short one on a cell
        let (long, short) = if m[0].abs() > 0.5 { (m[3] - 10.0, m[11] + 20.0) } else { (m[11] + 20.0, m[3] - 10.0) };
        let on = |v: f64, at: f64| ((v - at).rem_euclid(20.0)).min(20.0 - (v - at).rem_euclid(20.0)) < 0.5;
        assert!(on(long, 0.0) && on(short, 10.0), "turn {quarter}: {m:?}");
        assert!(w.rotate_selected(1));
    }
}

#[test]
fn a_plate_on_its_side_clips_onto_side_studs() {
    let Some(mut w) = ws() else { return };
    // the 67329 of set 31134 on its plate, and a 2 x 3 plate stood on edge a little away
    w.ed = tessera_core::Editor::new(tessera_core::Document::from_text(
        "1 0 40 -8 0 1 0 0 0 1 0 0 0 1 3021.dat\n1 72 60 -48 0 0 0 -1 0 1 0 1 0 0 67329.dat\n1 71 40 -48 -10 1 0 0 0 1 0 0 0 1 32952.dat\n1 15 20 -20 -42 1 0 0 0 0 -1 0 1 0 3021.dat\n",
    ));
    let id = w.ed.doc.parts().last().unwrap().id;
    let start = w.ed.doc.get(id).unwrap().matrix;
    assert!(w.drag_group(&[(id, start)], 0.0, 0.0, true));
    let m = w.ed.doc.get(id).unwrap().matrix;
    // its underside on the face the studs stick out of (z -20), its places on them
    assert!((m[11] - -28.0).abs() < 0.5 && (m[7] - -28.0).abs() < 0.5, "{m:?}");
    // without the magnet it just falls back where it was
    assert!(w.move_group(&[(id, start)], 0.0, 0.0));
    assert!((w.ed.doc.get(id).unwrap().matrix[11] - -42.0).abs() < 0.5);
}

#[test]
fn the_model_is_centred_on_the_origin_and_stands_on_the_floor() {
    let Some(mut w) = ws() else { return };
    w.ed = tessera_core::Editor::new(tessera_core::Document::from_text(
        "1 4 200 -50 300 1 0 0 0 1 0 0 0 1 3001.dat\n1 1 260 -50 300 1 0 0 0 1 0 0 0 1 3001.dat\n",
    ));
    let d = w.recenter_model().unwrap();
    // the origin of a brick is on its top: its underside is 24 lower; the lift is a whole number of plates
    assert_eq!(d, [-230.0, 24.0, -300.0]);
    let ids: Vec<u64> = w.ed.doc.parts().map(|p| p.id).collect();
    let m = w.ed.doc.get(ids[0]).unwrap().matrix;
    assert_eq!((m[3], m[7], m[11]), (-30.0, -26.0, 0.0));
    assert!(w.recenter_model().is_none(), "already there");
    w.ed.undo();
    assert_eq!(w.ed.doc.get(ids[0]).unwrap().matrix[3], 200.0);
}

#[test]
fn a_dragged_block_takes_the_grid_by_the_part_it_stands_on() {
    let Some(mut w) = ws() else { return };
    // both 3 LDU off the grid
    w.ed = tessera_core::Editor::new(tessera_core::Document::from_text(
        "1 4 3 -24 3 1 0 0 0 1 0 0 0 1 3001.dat\n1 1 3 -48 3 1 0 0 0 1 0 0 0 1 3001.dat\n",
    ));
    let starts: Vec<(u64, Mat)> = w.ed.doc.parts().map(|p| (p.id, p.matrix)).collect();
    assert!(w.move_group(&starts, 200.0, 0.0));
    let m = w.ed.doc.get(starts[0].0).unwrap().matrix;
    assert_eq!((m[3].rem_euclid(20.0), m[11].rem_euclid(20.0)), (0.0, 0.0));
}

#[test]
fn a_turned_model_is_straightened_after_the_chosen_part_and_dropped() {
    let Some(mut w) = ws() else { return skip_without_library() };
    // two bricks stacked, the whole turned a quarter and moved; a plate hangs below the first
    w.ed = tessera_core::Editor::new(Document::from_text(
        "1 4 100 -50 60 0 0 1 0 1 0 -1 0 0 3001.dat\n1 1 100 -74 60 0 0 1 0 1 0 -1 0 0 3001.dat\n1 2 100 -26 60 0 0 1 0 1 0 -1 0 0 3020.dat\n",
    ));
    let ids: Vec<u64> = w.ed.doc.parts().map(|p| p.id).collect();
    let at = |w: &Workspace, i: usize| w.ed.doc.get(ids[i]).unwrap().matrix;
    // after the first line: it ends upright at x = z = 0, the plate under it on the floor
    assert_eq!(w.straighten().unwrap(), ("3001.dat".to_string(), 3));
    assert_eq!(at(&w, 0), [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -32.0, 0.0, 0.0, 1.0, 0.0]);
    assert_eq!((at(&w, 1)[7], at(&w, 2)[7]), (-56.0, -8.0));
    assert!(w.straighten().is_none(), "already there");
    // after a chosen part, the whole model still moves
    w.select_only(Some(ids[1]));
    assert!(w.straighten().is_none(), "it is right above the first");
    // a selection of several moves alone, after the first selected
    for i in [1, 2] {
        let m = at(&w, i);
        w.ed.doc.set_matrix(ids[i], translated(&m, 200.0, -40.0, 0.0));
    }
    w.select_only(Some(ids[1]));
    w.toggle_selected(ids[2]);
    assert_eq!(w.straighten().unwrap().1, 2);
    assert_eq!((at(&w, 0)[3], at(&w, 0)[7], at(&w, 1)[3], at(&w, 1)[7], at(&w, 2)[7]), (0.0, -32.0, 0.0, -56.0, -8.0));
    // drop: only down, nothing turns
    w.select_only(Some(ids[0]));
    assert_eq!(w.drop_to_floor(), Some(-8.0));
    assert_eq!((at(&w, 0)[7], at(&w, 0)[3]), (-24.0, 0.0));
}

#[test]
fn a_mirrored_reference_turns_the_model_without_mirroring_it() {
    let Some(mut w) = ws() else { return skip_without_library() };
    w.ed = tessera_core::Editor::new(Document::from_text("1 4 40 -24 0 -1 0 0 0 1 0 0 0 1 3001.dat\n"));
    assert!(w.straighten().is_some());
    let m = w.ed.doc.parts().next().unwrap().matrix;
    assert_eq!([m[0], m[5], m[10], m[3]], [-1.0, 1.0, 1.0, 0.0]);
}

#[test]
fn seen_from_below_a_dragged_part_clips_under_the_one_above() {
    let Some(mut w) = ws() else { return skip_without_library() };
    // a brick held up in the air, a plate on the floor beside it
    w.ed = tessera_core::Editor::new(Document::from_text("1 4 0 -96 0 1 0 0 0 1 0 0 0 1 3001.dat\n1 1 200 -8 0 1 0 0 0 1 0 0 0 1 3020.dat\n"));
    let plate = w.ed.doc.parts().last().unwrap().id;
    let start = w.ed.doc.get(plate).unwrap().matrix;
    // from above: it stays on the floor under the brick
    assert!(w.drag_group(&[(plate, start)], -200.0, 0.0, true));
    assert_eq!(w.ed.doc.get(plate).unwrap().matrix[7], -8.0);
    // from below: its studs go into the brick (underside at -72)
    w.from_below = true;
    assert!(w.drag_group(&[(plate, start)], -196.0, 4.0, true));
    let m = w.ed.doc.get(plate).unwrap().matrix;
    assert_eq!((m[3], m[7], m[11]), (0.0, -72.0, 0.0));
    // and a new part clicked under the brick clips there too
    w.from_below = false;
    w.ed = tessera_core::Editor::new(Document::from_text("1 4 0 -96 0 1 0 0 0 1 0 0 0 1 3001.dat\n"));
    let id = w.add_under("3020.dat", 2, [3.0, -72.0, -2.0]).unwrap();
    assert_eq!(w.ed.doc.get(id).unwrap().matrix[7], -72.0);
}

#[test]
fn a_new_group_origin_moves_nothing_on_screen() {
    let Some(mut w) = ws() else { return skip_without_library() };
    // a group placed twice, once turned; its content is far from its origin
    w.ed = tessera_core::Editor::new(Document::from_text(
        "0 FILE main.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 g.ldr\n1 16 200 -8 60 0 0 1 0 1 0 -1 0 0 g.ldr\n0 FILE g.ldr\n1 4 100 -24 40 0 0 -1 0 1 0 1 0 0 3001.dat\n1 1 160 -24 40 1 0 0 0 1 0 0 0 1 3005.dat\n",
    ));
    let world = |w: &Workspace| {
        let mut all: Vec<(String, Vec<i64>)> = w.ed.doc.world_parts().iter().map(|p| (p.part.clone(), p.matrix.iter().map(|v| (v * 100.0).round() as i64).collect())).collect();
        all.sort();
        all
    };
    let before = world(&w);
    let group = w.ed.doc.parts_of(0).next().unwrap().id;
    w.select_only(Some(group));
    assert_eq!(w.set_group_origin().unwrap(), "g.ldr");
    assert_eq!(world(&w), before);
    // the bottom middle of the content is now at 0
    let inner = w.ed.doc.parts_of(1).next().unwrap().matrix;
    assert!(inner[3].abs() <= 60.0 && inner[7] == -24.0 && inner[11].abs() <= 40.0, "{inner:?}");
    // on a chosen part: it becomes the origin, upright
    assert!(w.enter(group));
    let first = w.ed.doc.parts_of(1).next().unwrap().id;
    w.select_only(Some(first));
    assert!(w.set_group_origin().is_some());
    assert_eq!(w.ed.doc.get(first).unwrap().matrix, IDENTITY);
    assert_eq!(world(&w), before);
}

#[test]
fn computing_dust_is_removed() {
    let Some(mut w) = ws() else { return skip_without_library() };
    w.ed = tessera_core::Editor::new(Document::from_text("1 4 19.99999 -24 0.000004 1 0 -0.000004 0 1 0 0.000004 0 1 3001.dat\n1 4 -20.1 0 0 1 0 0 0 0.93441 -0.3562 0 0.3562 0.93441 3001.dat\n"));
    assert_eq!(w.clean_coordinates(), 1, "a real offset and a real tilt stay");
    assert!(w.ed.doc.to_text().starts_with("1 4 20 -24 0 1 0 0 0 1 0 0 0 1 3001.dat"), "{}", w.ed.doc.to_text());
    assert_eq!(w.clean_coordinates(), 0);
}

#[test]
fn a_corner_is_brought_onto_another_along_one_axis_or_all() {
    use tessera_core::anchor::AnchorKind;
    let Some(mut w) = ws() else { return skip_without_library() };
    w.ed = tessera_core::Editor::new(Document::from_text("1 4 0 -24 0 1 0 0 0 1 0 0 0 1 3001.dat\n1 1 200 -80 60 1 0 0 0 1 0 0 0 1 3020.dat\n"));
    let ids: Vec<u64> = w.ed.doc.parts().map(|p| p.id).collect();
    // the same corner of both bricks
    let corner = |w: &mut Workspace, id| w.line_anchors(id).into_iter().filter(|a| a.kind == AnchorKind::BoxCorner).min_by(|a, b| (a.at[0] + a.at[1] + a.at[2]).total_cmp(&(b.at[0] + b.at[1] + b.at[2]))).unwrap();
    let (a, b) = (corner(&mut w, ids[0]), corner(&mut w, ids[1]));
    w.select_only(Some(ids[0]));
    assert!(w.align(a, b, [true, false, false], false));
    let m = w.ed.doc.get(ids[0]).unwrap().matrix;
    assert_eq!((m[3], m[7], m[11]), (200.0, -24.0, 0.0), "X only");
    // two axes: the third stays
    let a = corner(&mut w, ids[0]);
    assert!(w.align(a, b, [false, true, false], false));
    assert_eq!(w.ed.doc.get(ids[0]).unwrap().matrix[11], 0.0);
    assert_eq!(crate::workspace::along([1.0, 2.0, 3.0], [true, false, true]), [1.0, 0.0, 3.0]);
    let a = corner(&mut w, ids[0]);
    assert!(w.align(a, b, [false; 3], false));
    let m = w.ed.doc.get(ids[0]).unwrap().matrix;
    assert_eq!((m[3], m[7], m[11]), (200.0, -80.0, 60.0));
}

#[test]
fn positions_are_counted_from_a_turned_reference() {
    let Some(mut w) = ws() else { return skip_without_library() };
    // the reference is turned a quarter: its X points to -Z
    w.ed = tessera_core::Editor::new(Document::from_text("1 4 100 0 0 0 0 1 0 1 0 -1 0 0 3001.dat\n1 1 100 -24 -40 1 0 0 0 1 0 0 0 1 3005.dat\n"));
    let ids: Vec<u64> = w.ed.doc.parts().map(|p| p.id).collect();
    w.reference = Some(ids[0]);
    w.select_only(Some(ids[1]));
    assert_eq!(w.position_from(Base::Reference), Some([40.0, -24.0, 0.0]));
    assert!(w.shift_selected(Base::Reference, [20.0, 0.0, 0.0]));
    let m = w.ed.doc.get(ids[1]).unwrap().matrix;
    assert_eq!((m[3].round(), m[11].round()), (100.0, -60.0));
}

#[test]
fn a_live_gesture_moves_the_model_at_once_and_is_one_undo_step() {
    let Some(mut w) = ws() else { return skip_without_library() };
    w.ed = tessera_core::Editor::new(Document::from_text("1 4 0 -24 0 1 0 0 0 1 0 0 0 1 3001.dat\n"));
    let id = w.ed.doc.parts().next().unwrap().id;
    w.select_only(Some(id));
    let x = |w: &Workspace| w.ed.doc.get(id).unwrap().matrix[3];
    w.ed.checkpoint();
    w.live = true;
    for step in [5.0, 5.0, 10.0] {
        assert!(w.translate_selected([step, 0.0, 0.0], false));
    }
    assert_eq!(x(&w), 20.0, "each step shows at once");
    w.live = false;
    w.undo();
    assert_eq!(x(&w), 0.0, "one undo gives back all of it");
    assert!(!w.ed.can_undo(), "and there was only that one step");
}

/// Not a check: times what entering a group of a big model does (`cargo test -p tessera-studio --release profile_big_group -- --ignored --nocapture`).
#[test]
#[ignore]
fn profile_big_group() {
    let Some(mut w) = ws() else { return skip_without_library() };
    let model = std::env::var("PROFILE_MODEL").expect("PROFILE_MODEL=the .mpd");
    let group = std::env::var("PROFILE_GROUP").expect("PROFILE_GROUP=the name of the group");
    let t = std::time::Instant::now();
    w.ed = tessera_core::Editor::new(Document::from_text(&std::fs::read_to_string(model).unwrap()));
    eprintln!("read: {:?}", t.elapsed());
    let t = std::time::Instant::now();
    let names = w.ed.doc.file_names();
    let line = (0..names.len()).flat_map(|f| w.ed.doc.parts_of(f).map(|p| (p.id, p.part.clone())).collect::<Vec<_>>()).find(|(_, p)| p.eq_ignore_ascii_case(&group)).map(|(id, _)| id).expect("a line placing the group");
    eprintln!("find: {:?}", t.elapsed());
    let t = std::time::Instant::now();
    eprintln!("enter: {} {:?}", w.enter(line), t.elapsed());
    for i in 0..2 {
        let t = std::time::Instant::now();
        let shown = w.display().unwrap();
        eprintln!("display #{i}: {:?} ({} + {} instances)", t.elapsed(), shown.rest.instances.len(), shown.selected.instances.len());
    }
    let held: Vec<(u64, tessera_core::math::Mat)> = w.ed.doc.parts_of(w.ed.doc.active()).take(3).map(|p| (p.id, p.matrix)).collect();
    let t = std::time::Instant::now();
    let m = w.mouths_for_all(&held);
    eprintln!("mouths_for_all: {} in {:?}", m.len(), t.elapsed());
    let active = w.ed.doc.active();
    let parts: Vec<String> = w.ed.doc.parts_of(active).map(|p| p.part.clone()).collect();
    let t = std::time::Instant::now();
    let n = parts.iter().filter(|p| w.group_named(p).is_some()).count();
    eprintln!("group_named x{}: {:?} ({n} groups)", parts.len(), t.elapsed());
    let t = std::time::Instant::now();
    let n: usize = (0..w.ed.doc.file_names().len()).map(|f| w.ed.doc.parts_of(f).count()).sum();
    eprintln!("walk {n} lines: {:?}", t.elapsed());
    // what a frame asks while something is selected
    w.select_only(Some(line));
    let t = std::time::Instant::now();
    let n = w.selection_overlaps();
    eprintln!("overlaps of the group line (avoid={}): {n} in {:?}", w.avoid_overlaps, t.elapsed());
    let first = w.ed.doc.parts_of(w.ed.doc.active()).next().map(|p| p.id);
    w.select_only(first);
    let t = std::time::Instant::now();
    let n = w.selection_overlaps();
    eprintln!("overlaps of a part inside: {n} in {:?}", t.elapsed());
    let t = std::time::Instant::now();
    let held: Vec<(u64, tessera_core::math::Mat)> = w.ed.doc.parts_of(w.ed.doc.active()).take(1).map(|p| (p.id, p.matrix)).collect();
    let _ = w.mouths_for_all(&held);
    eprintln!("mouths_for_all one part: {:?}", t.elapsed());
    // a mouse down on the group itself (it is what is held): the connectors of everything in it
    assert!(w.leave_to(0));
    let held: Vec<(u64, tessera_core::math::Mat)> = w.ed.doc.get(line).map(|p| (p.id, p.matrix)).into_iter().collect();
    for i in 0..2 {
        let t = std::time::Instant::now();
        let m = w.mouths_for_all(&held);
        eprintln!("mouths_for_all of the group line #{i}: {} in {:?}", m.len(), t.elapsed());
    }
    let ids: Vec<u64> = held.iter().map(|h| h.0).collect();
    let mouths = w.mouths_for_all(&held);
    let t = std::time::Instant::now();
    let holes: Vec<&Mouth> = mouths.iter().collect();
    let all = w.occupants_of_each(&ids, &holes);
    eprintln!("occupants of {} mouths at once: {:?} ({} filled)", mouths.len(), t.elapsed(), all.iter().filter(|o| !o.is_empty()).count());
    let t = std::time::Instant::now();
    let few: Vec<Vec<u64>> = mouths.iter().take(20).map(|m| w.occupants_but(&ids, m)).collect();
    eprintln!("occupants one by one, 20 of them: {:?}", t.elapsed());
    assert_eq!(&all[..20], &few[..], "the same occupants either way");
}

#[test]
fn a_hole_lines_up_with_a_hole_beside_it() {
    let Some(mut w) = ws() else { return skip_without_library() };
    // two Technic bricks 1 x 4, the second a few units off: its holes are not quite on the first one's
    w.ed = tessera_core::Editor::new(Document::from_text("1 4 0 0 0 1 0 0 0 1 0 0 0 1 3701.dat\n1 4 6 0 0 1 0 0 0 1 0 0 0 1 3701.dat\n"));
    let second = w.ed.doc.parts().nth(1).unwrap().clone();
    let group = vec![(second.clone(), second.matrix)];
    let d = w.hole_magnet(&group).expect("the holes are close enough to take hold");
    assert!((d[0] + 6.0).abs() < 0.5 && d[1].abs() < 0.5 && d[2].abs() < 0.5, "moved by {d:?}");
    // far away: nothing takes hold
    let far = vec![(second.clone(), { let mut m = second.matrix; m[11] += 60.0; m })];
    assert!(w.hole_magnet(&far).is_none_or(|d| d[0].hypot(d[2]) <= 14.0));
}

#[test]
fn every_way_to_show_a_file_ends_in_the_same_isolated_view() {
    let Some(mut w) = ws() else { return skip_without_library() };
    w.ed = tessera_core::Editor::new(Document::from_text("0 FILE main.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 FILE a.ldr\n1 4 50 0 0 1 0 0 0 1 0 0 0 1 b.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3005.dat\n0 FILE b.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 3005.dat\n0 FILE c.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 3005.dat\n"));
    // from the main model, picking a file isolates it, with the parts around ghosted
    assert!(w.goto_file(2));
    assert_eq!((w.ed.doc.active(), w.entered()), (2, vec![1, 2]));
    let ghosts = |w: &mut Workspace| w.display().unwrap().rest.instances.iter().filter(|i| i.color == GHOST_CODE).count();
    assert!(ghosts(&mut w) > 0);
    // the same file again: nothing happens, and the selection stays
    let line = w.ed.doc.parts_of(2).next().unwrap().id;
    w.select_many(&[line]);
    assert!(!w.goto_file(2));
    assert_eq!(w.selection(), &[line]);
    // another file, from inside: still isolated, the chosen way of showing what is around kept
    w.ghost_rest = false;
    assert!(w.goto_file(1));
    assert_eq!((w.ed.doc.active(), w.entered()), (1, vec![1]));
    assert_eq!(ghosts(&mut w), 0);
    // a file nothing places is opened by itself, and the main model ends the isolation
    assert!(w.goto_file(3));
    assert_eq!((w.ed.doc.active(), w.entered()), (3, vec![]));
    assert!(w.goto_file(0));
    assert_eq!((w.ed.doc.active(), w.entered()), (0, vec![]));
    assert!(!w.goto_file(0) && !w.goto_file(9));
}

#[test]
fn a_ball_is_caught_by_a_socket_and_comes_to_its_centre() {
    use tessera_core::connect::ConnectorKind;
    let Some(mut w) = ws() else { return skip_without_library() };
    let socket = w.add("14418.dat", 4, 0.0, 0.0).unwrap();
    let ball = w.add("3731.dat", 1, 200.0, 100.0).unwrap();
    let mouths = w.mouths_for(ball);
    let m = mouths.iter().find(|m| m.part == socket && m.kind == ConnectorKind::BallSocket).copied().expect("the socket is offered to the ball");
    let held = vec![(ball, w.ed.doc.get(ball).unwrap().matrix)];
    let moved = w.ball_poses(&held, &m, 0, 90.0).expect("a pose");
    // the ball's centre is now the socket's
    w.ed.doc.set_matrix(ball, moved[0]);
    let part = w.ed.doc.get(ball).unwrap().clone();
    let centres: Vec<_> = w.placed_connectors_of(&part.part, &part.matrix).into_iter().filter(|c| c.kind == ConnectorKind::Ball).collect();
    assert!(centres.iter().any(|c| (0..3).all(|k| (c.from[k] - m.at[k]).abs() < 1e-6)), "{centres:?} vs {:?}", m.at);
    // and the socket is not offered to a part that has none of the ball's kind
    let brick = w.add("3001.dat", 4, 400.0, 0.0).unwrap();
    assert!(w.mouths_for(brick).iter().all(|m| !matches!(m.kind, ConnectorKind::Ball | ConnectorKind::BallSocket)));
}

#[test]
fn a_ball_goes_into_a_towball_socket_along_its_axis_and_keeps_its_way_when_it_can() {
    use tessera_core::connect::ConnectorKind;
    let Some(mut w) = ws() else { return skip_without_library() };
    // the steering link: a socket at each end of an arm along Z (z = 0 and 100), each one open along Y on both sides
    let arm = w.add("2739a.dat", 4, 0.0, 0.0).unwrap();
    let stud = w.add("6628.dat", 1, 300.0, 40.0).unwrap();
    let mouths = w.mouths_for(stud);
    let stem = |w: &mut Workspace, m: &tessera_core::math::Mat| {
        let part = w.ed.doc.get(stud).unwrap().part.clone();
        let c = w.placed_connectors_of(&part, m).into_iter().find(|c| c.kind == ConnectorKind::Ball).unwrap();
        (c.from, c.direction())
    };
    let at_end = |z: f64| mouths.iter().find(|m| m.part == arm && (m.at[2] - z).abs() < 1.0).copied().unwrap();
    let start = w.ed.doc.get(stud).unwrap().matrix;
    for z in [0.0, 100.0] {
        let m = at_end(z);
        assert!(m.side[1].abs() > 0.99, "the socket says it is open along Y both ways: {:?}", m.side);
        let held = vec![(stud, start)];
        let pose = w.ball_poses(&held, &m, 0, 90.0).unwrap();
        let (centre, d) = stem(&mut w, &pose[0]);
        assert!((0..3).all(|k| (centre[k] - m.at[k]).abs() < 1e-6), "centre {centre:?} vs {:?}", m.at);
        assert!(d[1].abs() > 1.0 - 1e-6, "the stem goes out along Y: {d:?}");
        // R rolls about that axis: the stem stays on it
        let rolled = w.ball_poses(&held, &m, 1, 90.0).unwrap();
        let (_, d) = stem(&mut w, &rolled[0]);
        assert!(d[1].abs() > 1.0 - 1e-6);
        assert_ne!(rolled[0], pose[0], "the roll turned it");
        // a ball whose stem already points down (or up) keeps its way, whichever it is: only its place changes
        for flip in [1.0, -1.0] {
            let mut up = start;
            // the stem (local +X) along Y * flip: x -> (0, flip, 0)
            up[0] = 0.0; up[4] = flip; up[8] = 0.0; up[1] = -flip; up[5] = 0.0; up[9] = 0.0; up[2] = 0.0; up[6] = 0.0; up[10] = 1.0;
            let pose = w.ball_poses(&[(stud, up)], &m, 0, 90.0).unwrap();
            for k in [0, 1, 2, 4, 5, 6, 8, 9, 10] {
                assert!((pose[0][k] - up[k]).abs() < 1e-6, "the orientation is kept (flip {flip}, term {k}): {:?} vs {:?}", pose[0], up);
            }
        }
    }
}

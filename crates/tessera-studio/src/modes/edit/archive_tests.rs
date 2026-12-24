use super::*;

#[test]
fn a_model_being_built_is_saved_as_tsra_and_goes_on_being_saved_there() {
    let Some(ldraw) = std::env::var_os("LDRAWDIR").map(PathBuf::from) else { return };
    let root = std::env::temp_dir().join(format!("tessera-edit-tsra-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("list-parts.csv"), "ldraw_part,ldraw_color,quantity\n3001,4,2\n3001pr9999,4,1\n").unwrap();
    std::fs::write(root.join("start.ldr"), "1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n").unwrap();
    let mut d = Data::open(Some(root.join("start.ldr").to_str().unwrap()), &ldraw).unwrap();
    d.import_stock(&root.join("list-parts.csv"));
    d.link_stock(1, Some("3001.dat".into()));
    let file = root.join("work.tsra");
    d.save_to(file.clone());
    assert!(!d.dirty() && d.title() == "work.tsra", "{} {}", d.title(), d.status);
    // a change, saved again: into the same archive
    let id = d.ws.ed.doc.parts().next().unwrap().id;
    d.ws.select_only(Some(id));
    d.ws.remove_selected();
    d.save();
    let archive = crate::archive_io::read(&file).unwrap();
    assert!(archive.stock.is_some() && archive.stock_links.is_some(), "{}", d.status);
    // the model alone says what stands for what, and a list imported again finds the link
    let text = String::from_utf8(archive.model.as_ref().unwrap().bytes.clone()).unwrap();
    let subs = tessera_core::parse_substitutes(&text);
    assert_eq!((subs.len(), subs[0].original.as_str(), subs[0].used.as_str()), (1, "3001pr9999.dat", "3001.dat"), "{text}");
    std::fs::write(root.join("alone.mpd"), &text).unwrap();
    let mut alone = Data::open(Some(root.join("alone.mpd").to_str().unwrap()), &ldraw).unwrap();
    alone.import_stock(&root.join("list-parts.csv"));
    assert_eq!(alone.parts_panel.stock.as_ref().unwrap().part(1), "3001.dat");
    // opened again, elsewhere than where it was written from
    let model = crate::archive_io::extract_model(&archive, &file).unwrap().unwrap();
    let again = Data::open(Some(model.to_str().unwrap()), &ldraw).unwrap();
    assert!(again.parts_panel.tab == parts::Tab::Stock, "a model with a list shows it");
    // a part found only beside the archive is taken when it is opened from there
    std::fs::write(root.join("0 list.mpd"), "0 FILE list - 3001pr9999.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n").unwrap();
    let mut d2 = Data::open(Some(model.to_str().unwrap()), &ldraw).unwrap();
    d2.link_stock(1, None);
    d2.parts_panel.stock.as_mut().unwrap().name = "100".into();
    std::fs::rename(root.join("0 list.mpd"), root.join("100 list.mpd")).unwrap();
    d2.bind_archive(file.clone());
    assert!(d2.ws.has_section("3001pr9999.dat") && d2.dirty(), "{}", d2.status);
    let stock = again.parts_panel.stock.as_ref().unwrap();
    assert_eq!((again.ws.ed.doc.parts().count(), stock.lines.len(), stock.part(1)), (0, 2, "3001.dat"));
    let _ = std::fs::remove_dir_all(&root);
    for p in [d.path.as_deref(), Some(model.as_path())].into_iter().flatten() {
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }
}

#[test]
fn saving_as_keeps_the_staging_of_the_archive_being_edited() {
    use tessera_player::archive::{Archive, Include, ModelFile};
    let root = std::env::temp_dir().join(format!("tessera-save-as-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let ldraw = root.join("ldraw");
    std::fs::create_dir_all(ldraw.join("parts")).unwrap();
    std::fs::write(ldraw.join("LDConfig.ldr"), "0 !COLOUR Red CODE 4 VALUE #C91A09 EDGE #333333\n").unwrap();
    let make = |name: &str, preset: &str| {
        let file = root.join(name);
        let stage = tessera_player::stage::Stage::with_preset(preset).unwrap();
        let model = ModelFile { file_name: "car.ldr".into(), bytes: b"0 car\n".to_vec() };
        crate::archive_io::write(&Archive::capture(name, None, Some(model), None, &stage, &Default::default(), &Default::default(), Include::ALL), &file).unwrap();
        file
    };
    let preset = |f: &Path| crate::archive_io::read(f).unwrap().stage.map(|s| s.preset);
    let (car, other) = (make("car.tsra", "studio"), make("other.tsra", "desert"));
    let opened = crate::archive_io::read(&car).unwrap();
    let extracted = crate::archive_io::extract_model(&opened, &car).unwrap().unwrap();
    let mut d = Data::open(Some(extracted.to_str().unwrap()), &ldraw).unwrap();
    d.bind_archive(car.clone());

    // onto the archive that is open, twice: the second time the model already is in the working folder
    for _ in 0..2 {
        d.save_to(car.clone());
        assert_eq!(preset(&car).as_deref(), Some("studio"), "{}", d.status);
    }
    // onto another archive: the staging of the one being edited goes there
    d.save_to(other.clone());
    assert_eq!(preset(&other).as_deref(), Some("studio"), "{}", d.status);
    // a save that fails leaves the file it was to replace as it was
    let target = make("target.tsra", "jungle");
    std::fs::write(&other, "not an archive").unwrap();
    d.save_to(target.clone());
    assert_eq!(preset(&target).as_deref(), Some("jungle"), "{}", d.status);
    assert_eq!(d.archive.as_deref(), Some(other.as_path()));
    // a plain model saved over an archive does not take that archive's staging
    d.archive = None;
    d.save_to(target.clone());
    assert_eq!(preset(&target), None, "{}", d.status);

    for f in [&car, &other, &target] {
        let _ = std::fs::remove_dir_all(crate::archive_io::work_model(f).unwrap().parent().unwrap());
    }
    let _ = std::fs::remove_dir_all(extracted.parent().unwrap());
    let _ = std::fs::remove_dir_all(&root);
}

/// A library of two bricks and a model that places both, on disk.
fn two_bricks(name: &str) -> (PathBuf, Data) {
    let root = std::env::temp_dir().join(format!("tessera-edit-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let ldraw = root.join("ldraw");
    std::fs::create_dir_all(ldraw.join("parts")).unwrap();
    std::fs::write(ldraw.join("LDConfig.ldr"), "0 !COLOUR Red CODE 4 VALUE #C91A09 EDGE #333333\n0 !COLOUR Blue CODE 1 VALUE #0055BF EDGE #333333\n").unwrap();
    for part in ["3001", "3003"] {
        std::fs::write(ldraw.join(format!("parts/{part}.dat")), format!("0 Brick {part}\n4 16 -20 0 -20 20 0 -20 20 0 20 -20 0 20\n4 16 -20 24 -20 -20 24 20 20 24 20 20 24 -20\n")).unwrap();
    }
    let model = root.join("car.ldr");
    std::fs::write(&model, "0 car\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n1 1 100 0 0 1 0 0 0 1 0 0 0 1 3003.dat\n").unwrap();
    let mut d = Data::open(Some(model.to_str().unwrap()), &ldraw).unwrap();
    // a test neither reads nor writes the user's layout of the panels
    d.dock = crate::dock::edit_dock();
    (root, d)
}

fn select_all(d: &mut Data) {
    let ids: Vec<u64> = d.ws.ed.doc.parts().map(|p| p.id).collect();
    d.ws.select_many(&ids);
}

fn panels_frame(d: &mut Data) -> impl FnMut(&egui::Context, egui::RawInput) -> (egui::FullOutput, Vec<Action>) + '_ {
    |ctx, input| {
        let mut p = d.panels(Overlays::default());
        let (out, actions, _) = draw(ctx, input, &mut p);
        (out, actions)
    }
}

#[test]
fn showing_the_editor_asks_for_nothing_and_the_top_bar_asks_for_what_it_says() {
    let (root, mut d) = two_bricks("panels");
    let mut screen = tessera_studio_ui::testkit::Screen::new(1500.0, 950.0);
    let text = d.ws.ed.doc.to_text();
    assert!(screen.show_whole(panels_frame(&mut d)).is_empty(), "{:?}", screen.written());
    assert_eq!(d.ws.ed.doc.to_text(), text);
    assert!(screen.sees("car.ldr"), "{:?}", screen.written());
    let asked = screen.click_whole(&t("top.save"), panels_frame(&mut d));
    assert!(matches!(asked[..], [Action::Save]));
    // nothing to undo yet: the button does not answer
    assert!(screen.click_whole(&t("top.undo"), panels_frame(&mut d)).is_empty());
    select_all(&mut d);
    d.apply(vec![Action::Delete]);
    screen.show_whole(panels_frame(&mut d));
    let asked = screen.click_whole(&t("top.undo"), panels_frame(&mut d));
    assert!(matches!(asked[..], [Action::Undo]));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_editing_commands_act_on_the_selection_and_can_be_undone() {
    let (root, mut d) = two_bricks("commands");
    let count = |d: &Data| d.ws.ed.doc.parts().count();
    select_all(&mut d);
    assert!(d.apply(vec![Action::Delete]));
    assert_eq!(count(&d), 0);
    d.apply(vec![Action::Undo]);
    assert_eq!(count(&d), 2);
    d.apply(vec![Action::Redo]);
    assert_eq!(count(&d), 0);
    d.apply(vec![Action::Undo]);

    select_all(&mut d);
    d.apply(vec![Action::Duplicate]);
    assert_eq!(count(&d), 4);
    d.apply(vec![Action::Undo]);

    select_all(&mut d);
    d.apply(vec![Action::Copy, Action::Paste]);
    assert_eq!(count(&d), 4);
    d.apply(vec![Action::Undo]);

    select_all(&mut d);
    d.apply(vec![Action::Cut]);
    assert_eq!(count(&d), 0);
    d.apply(vec![Action::Paste]);
    assert_eq!(count(&d), 2);

    select_all(&mut d);
    let before = d.ws.ed.doc.to_text();
    d.apply(vec![Action::Rotate]);
    assert_ne!(d.ws.ed.doc.to_text(), before);
    d.apply(vec![Action::Undo]);
    assert_eq!(d.ws.ed.doc.to_text(), before);

    select_all(&mut d);
    d.apply(vec![Action::SetColor(1)]);
    assert!(d.ws.ed.doc.parts().all(|p| p.color == 1), "{}", d.ws.ed.doc.to_text());

    select_all(&mut d);
    let files = d.ws.ed.doc.file_names().len();
    d.apply(vec![Action::Group]);
    assert_eq!(d.ws.ed.doc.file_names().len(), files + 1, "{}", d.ws.ed.doc.to_text());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn saving_writes_the_model_that_is_on_screen() {
    let (root, mut d) = two_bricks("save");
    select_all(&mut d);
    d.apply(vec![Action::SetColor(1), Action::Save]);
    assert_eq!(std::fs::read_to_string(root.join("car.ldr")).unwrap(), d.ws.ed.doc.to_text(), "{}", d.status);
    let _ = std::fs::remove_dir_all(&root);
}

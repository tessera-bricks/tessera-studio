//! "Visibility groups" under the contents of the part: the kinds of lines, then the groups the
//! user names, which are written in the file (see `PartDoc::set_group`).

use super::*;
use std::collections::BTreeSet;
use tessera_studio_ui::icons::{self, Glyph};

/// What a row of the section stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Key {
    All,
    /// 0 sub-files, 1 faces, 2 edges, 3 conditional lines.
    Kind(u8),
    Named(String),
}

const KINDS: [&str; 4] = ["groups.refs", "groups.faces", "groups.edges", "groups.conds"];

fn kind(p: &Prim) -> u8 {
    match p {
        Prim::Ref { .. } => 0,
        Prim::Tri { .. } | Prim::Quad { .. } => 1,
        Prim::Line { .. } => 2,
        Prim::Cond { .. } => 3,
    }
}

/// The lines a row shows and hides.
pub(super) fn members(doc: &PartDoc, key: &Key) -> BTreeSet<u64> {
    match key {
        Key::All => doc.prims().map(|(i, _)| i).collect(),
        Key::Kind(k) => doc.prims().filter(|(_, p)| kind(p) == *k).map(|(i, _)| i).collect(),
        Key::Named(name) => doc.groups().into_iter().find(|g| g.name == *name).map(|g| g.ids.into_iter().collect()).unwrap_or_default(),
    }
}

pub(super) fn section(ui: &mut egui::Ui, p: &mut Panels, actions: &mut Vec<Action>) {
    ui.label(egui::RichText::new(t("groups.title")).weak().size(11.0));
    let groups = p.doc.groups();
    // how many lines each kind has, and whether any of them shows: one pass, no list of them
    let (mut count, mut seen) = ([0usize; 4], [false; 4]);
    for (id, prim) in p.doc.prims() {
        let k = kind(prim) as usize;
        count[k] += 1;
        seen[k] |= !p.hidden.contains(&id);
    }
    // an eye is open while anything of the row shows
    let row = |ui: &mut egui::Ui, key: Key, name: String, n: usize, shown: bool, named: bool, actions: &mut Vec<Action>| {
        ui.horizontal(|ui| {
            let glyph = if shown { Glyph::Eye } else { Glyph::EyeOff };
            if icons::button(ui, glyph, shown, &t(if shown { "part.hide" } else { "part.show" })).clicked() {
                actions.push(Action::ToggleGroup(key.clone()));
            }
            let label = egui::RichText::new(format!("{name}  {n}"));
            let label = if shown { label } else { label.color(tessera_studio_ui::tokens::text::DIM) };
            if ui.selectable_label(false, label).on_hover_text(t("groups.select")).clicked() {
                actions.push(Action::SelectGroup(key.clone()));
            }
            if named && icons::button(ui, Glyph::Close, false, &t("groups.remove")).clicked() {
                if let Key::Named(n) = &key {
                    actions.push(Action::RemoveGroup(n.clone()));
                }
            }
        });
    };
    row(ui, Key::All, t("groups.all"), count.iter().sum(), seen.contains(&true), false, actions);
    for (k, label) in KINDS.iter().enumerate() {
        if count[k] > 0 {
            row(ui, Key::Kind(k as u8), t(label), count[k], seen[k], false, actions);
        }
    }
    for g in &groups {
        let shown = g.ids.iter().any(|i| !p.hidden.contains(i));
        row(ui, Key::Named(g.name.clone()), g.name.clone(), g.ids.len(), shown, true, actions);
    }
    ui.horizontal(|ui| {
        let field = ui.add(egui::TextEdit::singleline(p.group_name).hint_text(t("groups.name")).desired_width(ui.available_width() - 90.0));
        let ready = p.selected.is_some() && !p.group_name.trim().is_empty();
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if ui.add_enabled(ready, egui::Button::new(t("groups.add"))).on_hover_text(t("groups.add_tip")).clicked() || (ready && entered) {
            actions.push(Action::AddToGroup(p.group_name.clone()));
        }
    });
    if !groups.is_empty() && ui.small_button(t("groups.strip")).on_hover_text(t("groups.strip_tip")).clicked() {
        actions.push(Action::StripGroups);
    }
}

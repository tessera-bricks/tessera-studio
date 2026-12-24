//! Help > Keyboard shortcuts: a list to read, by group, opened on the mode shown, with a search. It can be copied as
//! text, and on the desktop opened in the browser to print.

use crate::i18n::{t, ta};
use crate::shell::ModeId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    /// The mode shown (with the keys common to all).
    #[default]
    Here,
    All,
    View,
    Edit,
    Part,
    Animation,
    Notice,
}

impl Scope {
    const ALL: [Scope; 7] = [Scope::Here, Scope::All, Scope::View, Scope::Edit, Scope::Part, Scope::Animation, Scope::Notice];

    fn title(self) -> String {
        t(match self {
            Scope::Here => "sc.here",
            Scope::All => "sc.all",
            Scope::View => "help.g.view",
            Scope::Edit => "help.g.edit",
            Scope::Part => "help.g.part",
            Scope::Animation => "sc.animation",
            Scope::Notice => "help.g.notice",
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct ShortcutsUi {
    pub open: bool,
    scope: Scope,
    search: String,
}

struct Group {
    title: &'static str,
    scope: Scope,
    /// (keys, what they do). Keys are separated by ` / ` when several do the same; `Cmd`, `Shift`, `Alt`, `Click`,
    /// `Wheel`, `Space`, `Del`, `PgUp` and `PgDn` are written as this system writes them.
    rows: &'static [(&'static str, &'static str)],
}

const GROUPS: &[Group] = &[
    Group { title: "help.g.common", scope: Scope::All, rows: &[("Cmd+O", "open"), ("Cmd+W", "close"), ("Cmd+S", "save"), ("Shift+Cmd+S", "save_as"), ("Cmd+,", "settings"), ("F", "frame"), ("F3", "perf"), ("?", "help")] },
    Group { title: "help.g.edit", scope: Scope::Edit, rows: &[("Cmd+Z / Shift+Cmd+Z", "undo"), ("Cmd+C / Cmd+X / Cmd+V", "clipboard"), ("Cmd+D", "duplicate"), ("Del", "delete"), ("Cmd+G", "group"), ("V / A / P / E / M", "tools"), ("G", "move"), ("R", "rotate"), ("PgUp / PgDn", "vertical"), ("X / Y / Z", "axis"), ("K", "reference")] },
    Group { title: "help.g.part", scope: Scope::Part, rows: &[("Cmd+Z / Shift+Cmd+Z", "undo"), ("Cmd+A", "select_all"), ("Cmd+C / Cmd+X / Cmd+V", "clipboard"), ("Cmd+D", "duplicate"), ("Del", "delete"), ("V", "select"), ("G / R / S", "transform"), ("L / T / Q / C", "draw"), ("E", "extrude"), ("M", "merge"), ("X / Shift+X", "mirror"), ("0 / 1 / 2 / 3 / 4", "pick"), ("\u{2190} / \u{2192} / \u{2191} / \u{2193}", "nudge")] },
    Group { title: "help.g.view", scope: Scope::View, rows: &[("0 / 1 / 3 / 7", "angles"), ("Cmd+1 / Cmd+3 / Cmd+7", "angles_opposite"), ("Alt+1 \u{2026} Alt+9", "shots"), ("L", "lock"), ("Cmd+Wheel / \u{2191} \u{2193}", "advance"), ("Shift+\u{2190}\u{2191}\u{2192}\u{2193}", "pan_keys"), ("Shift+Click", "focus"), ("Shift+Wheel", "aperture"), ("Alt+Wheel", "lens"), ("G", "gizmos")] },
    Group { title: "help.g.animate", scope: Scope::Animation, rows: &[("K", "key"), ("Space", "play"), ("Cmd+\u{2190} / Cmd+\u{2192}", "seq"), ("Alt+\u{2190} / Alt+\u{2192}", "keystep"), ("Cmd+C / Cmd+V / Del", "keys"), ("Cmd+A", "keys_all"), ("\u{2190} / \u{2192}", "steps")] },
    Group { title: "help.g.notice", scope: Scope::Notice, rows: &[("\u{2190} / \u{2192} / PgUp / PgDn", "pages"), ("Cmd+E", "export_pdf")] },
];

/// A key as this system names it.
fn written(key: &str) -> String {
    let key = key.replace("Click", &t("key.click")).replace("Wheel", &t("key.wheel")).replace("Space", &t("key.space")).replace("PgUp", &t("key.page_up")).replace("PgDn", &t("key.page_down"));
    if cfg!(target_os = "macos") {
        crate::shell::keys(&key.replace("Alt+", "\u{2325}"))
    } else {
        crate::shell::keys(&key).replace("Shift+", &format!("{}+", t("key.shift"))).replace("Del", &t("key.delete"))
    }
}

/// The groups shown, with the rows that match the search.
fn shown(scope: Scope, here: (ModeId, bool), search: &str) -> Vec<(&'static str, Vec<(Vec<String>, String)>)> {
    let wanted = |s: Scope| match scope {
        Scope::All => true,
        Scope::Here => match (here.0, here.1) {
            (ModeId::Notice, _) => matches!(s, Scope::All | Scope::Notice),
            (ModeId::Edit, true) => matches!(s, Scope::All | Scope::Part | Scope::View),
            (ModeId::Edit, false) => matches!(s, Scope::All | Scope::Edit | Scope::View),
            (ModeId::Viewer, _) => matches!(s, Scope::All | Scope::View | Scope::Animation),
        },
        other => s == other,
    };
    let search = search.trim().to_lowercase();
    GROUPS
        .iter()
        .filter(|g| wanted(g.scope))
        .filter_map(|g| {
            let rows: Vec<(Vec<String>, String)> = g.rows.iter().filter(|(_, what)| *what != "none").map(|(keys, what)| (keys.split(" / ").map(written).collect::<Vec<_>>(), t(&format!("help.sc.{what}")))).filter(|(keys, what)| search.is_empty() || what.to_lowercase().contains(&search) || keys.iter().any(|k| k.to_lowercase() == search)).collect();
            (!rows.is_empty()).then_some((g.title, rows))
        })
        .collect()
}

fn text_of(groups: &[(&str, Vec<(Vec<String>, String)>)]) -> String {
    groups.iter().map(|(title, rows)| format!("{}\n{}", t(title), rows.iter().map(|(keys, what)| format!("{}\t{what}\n", keys.join(" / "))).collect::<String>())).collect::<Vec<_>>().join("\n")
}

#[cfg(not(target_arch = "wasm32"))]
fn page_of(groups: &[(&str, Vec<(Vec<String>, String)>)]) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let body: String = groups
        .iter()
        .map(|(title, rows)| format!("<section><h2>{}</h2><table>{}</table></section>", esc(&t(title)), rows.iter().map(|(keys, what)| format!("<tr><td>{}</td><td>{}</td></tr>", keys.iter().map(|k| format!("<kbd>{}</kbd>", esc(k))).collect::<Vec<_>>().join(" / "), esc(what))).collect::<String>()))
        .collect();
    let title = esc(&t("menu.shortcuts"));
    format!("<!doctype html><meta charset=\"utf-8\"><title>{title}</title><style>body{{font:12px system-ui;margin:24px;columns:2;column-gap:32px}}h1{{font-size:18px;column-span:all}}h2{{font-size:11px;text-transform:uppercase}}section{{break-inside:avoid}}td{{padding:2px 10px 2px 0;vertical-align:top}}kbd{{border:1px solid #999;border-radius:3px;padding:0 4px}}</style><h1>Tessera — {title}</h1>{body}<script>print()</script>")
}

/// Draws the window. Call every frame.
pub fn window(ctx: &egui::Context, state: &mut ShortcutsUi, mode: ModeId, part: bool, start: bool) {
    if !state.open {
        return;
    }
    let mut open = true;
    // on the start screen no mode is in use yet: no « here » tab
    if start && state.scope == Scope::Here {
        state.scope = Scope::All;
    }
    let screen = ctx.content_rect().size();
    let width = 980f32.min(screen.x - 60.0);
    let title = t("menu.shortcuts");
    crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "shortcuts", title: &title, width }, &mut open, |ui| {
        use crate::window_frame as frame;
        // the search, above the tabs
        frame::band(ui, |ui| {
            ui.add(egui::TextEdit::singleline(&mut state.search).hint_text(t("sc.search")).desired_width(ui.available_width()));
        });
        let scopes: Vec<Scope> = Scope::ALL.into_iter().filter(|s| !(start && *s == Scope::Here)).collect();
        let labels: Vec<String> = scopes
            .iter()
            .map(|scope| {
                if *scope == Scope::Here {
                    let name = if mode == ModeId::Edit && part { t("help.g.part") } else { t(mode.key()) };
                    ta("sc.here", &[&name])
                } else {
                    scope.title()
                }
            })
            .collect();
        let mut current = scopes.iter().position(|s| *s == state.scope).unwrap_or(0);
        if frame::tabs(ui, &labels, &mut current) {
            state.scope = scopes[current];
        }
        let groups = shown(state.scope, (mode, part), &state.search);
        frame::body(ui, |ui| {
            egui::ScrollArea::vertical().max_height(screen.y - 300.0).auto_shrink([false, true]).show(ui, |ui| {
                if groups.is_empty() {
                    ui.weak(t("sc.nothing"));
                    return;
                }
                // each group goes to the shortest column
                let count = (((width / 320.0) as usize).max(1)).min(groups.len());
                let mut columns: Vec<Vec<usize>> = vec![Vec::new(); count];
                let mut heights = vec![0; count];
                for (n, (_, rows)) in groups.iter().enumerate() {
                    let c = (0..count).min_by_key(|&c| heights[c]).unwrap_or(0);
                    columns[c].push(n);
                    heights[c] += rows.len() + 2;
                }
                let st = crate::dock::CardStyle::of(ui.visuals());
                ui.columns(count, |uis| {
                    for (ui, column) in uis.iter_mut().zip(columns) {
                        for n in column {
                            let (title, rows) = &groups[n];
                            ui.label(egui::RichText::new(t(title).to_uppercase()).size(10.0).strong().color(st.grip));
                            for (keys, what) in rows {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    for key in keys {
                                        crate::shell::keycap(ui, key);
                                    }
                                    ui.label(what);
                                });
                            }
                            ui.add_space(10.0);
                        }
                    }
                });
            });
        });
        #[cfg(not(target_arch = "wasm32"))]
        let others = [t("sc.print")];
        #[cfg(target_arch = "wasm32")]
        let others: [String; 0] = [];
        let others: Vec<&str> = others.iter().map(String::as_str).collect();
        let left = |ui: &mut egui::Ui| {
            ui.weak(t("sc.system"));
        };
        match frame::actions(ui, left, &others, &t("logs.copy"), true) {
            crate::widgets::Footer::Main => ui.ctx().copy_text(text_of(&groups)),
            #[cfg(not(target_arch = "wasm32"))]
            crate::widgets::Footer::Cancel | crate::widgets::Footer::Other(_) => {
                let file = std::env::temp_dir().join("tessera-shortcuts.html");
                if std::fs::write(&file, page_of(&groups)).is_ok() {
                    crate::logs_ui::open_in_system(&file);
                }
            }
            _ => {}
        }
    });
    state.open = open;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_opens_on_the_mode_shown_and_can_be_searched() {
        let titles = |mode, part| shown(Scope::Here, (mode, part), "").into_iter().map(|g| g.0).collect::<Vec<_>>();
        assert_eq!(titles(ModeId::Notice, false), ["help.g.common", "help.g.notice"]);
        assert_eq!(titles(ModeId::Edit, true), ["help.g.common", "help.g.part", "help.g.view"]);
        assert_eq!(shown(Scope::All, (ModeId::Viewer, false), "").len(), GROUPS.len());
        assert!(shown(Scope::All, (ModeId::Viewer, false), "zzzz").is_empty());
        // every row has its line in both languages
        for g in GROUPS {
            for (_, what) in g.rows.iter().filter(|r| r.1 != "none") {
                let key = format!("help.sc.{what}");
                assert_ne!(t(&key), key);
            }
        }
    }
}

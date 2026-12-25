//! The whole studio in the browser: the same four modes as the desktop (Viewer, Edit, Animate,
//! Notice) around one model, in one page. [`run`] is what `web::start_studio` calls.
//!
//! The browser cannot read a folder, so the library is a [`MemSource`] the page fills by `fetch`:
//! before any mode builds the model, the files it needs are fetched in rounds (a part, then its
//! sub-parts, then their primitives) until nothing is missing. The editor shares that memory, so
//! a part it fetches later is there when the viewer builds the model again.

use crate::host::{self, Mode};
use crate::library::{Library, WebStart};
use crate::modes::edit::{web_data, EditMode};
use crate::modes::compare::{self, Compare, Document};
use crate::modes::part::{self, PartMode};
use crate::modes::{first_mode, is_part_file, notice::NoticeMode, view::ViewMode};
use crate::project::Project;
use crate::shell::ModeId;
use std::path::Path;
use tessera_core::{parse_ldconfig, try_load, ColorTable, MemSource};

/// How many rounds of fetching to allow (a part, its sub-parts, their primitives... is a handful).
const MAX_ROUNDS: usize = 16;

/// Fetches what `text` needs from the library, sub-parts and primitives included.
async fn fetch_all(mem: &MemSource, colors: &ColorTable, base: &str, text: &str) {
    for _ in 0..MAX_ROUNDS {
        match try_load(mem, colors, text) {
            Ok(_) => break,
            Err(names) => {
                // An `error:` entry is a real problem with the file: whoever builds it reports it.
                let names: Vec<String> = names.into_iter().filter(|n| !n.starts_with("error:")).collect();
                if names.is_empty() {
                    break;
                }
                crate::web::fetch_into(mem, base, names).await;
            }
        }
    }
}

/// The review of `proposal` against `reference`: one screen, nothing written.
pub async fn review(s: WebStart, reference: Document, proposal: Document) -> Result<(), String> {
    let colors = parse_ldconfig(&s.colors_text);
    let mem = MemSource::new();
    let parts = is_part_file(&proposal.name);
    for d in [&reference, &proposal] {
        let text = if parts { compare::wrapped_part(&d.text) } else { d.text.clone() };
        fetch_all(&mem, &colors, &s.base, &text).await;
    }
    let lib = Library::Mem { mem, colors };
    let factory: host::Factory = Box::new(move |_, _, _| -> Result<Box<dyn Mode>, String> { Ok(Box::new(Compare::new(&lib, reference.clone(), proposal.clone(), parts)?)) });
    host::run(vec![ModeId::Viewer], ModeId::Viewer, factory)
}

pub async fn run(s: WebStart, mode: Option<String>, scene: Option<String>, stage: Option<String>) -> Result<(), String> {
    let colors = parse_ldconfig(&s.colors_text);
    let mem = MemSource::new();
    let text = s.file_text.clone().unwrap_or_default();
    // `?part=` (a part, or a new one when empty) and a `.dat` file open the part editor, the only mode of a part.
    let is_part = mode.as_deref().is_some_and(|m| m.eq_ignore_ascii_case("part")) || s.file_name.as_deref().is_some_and(is_part_file);
    // A model's sub-files are fetched before the modes build it; the part editor fetches its own.
    if !text.is_empty() && !is_part {
        fetch_all(&mem, &colors, &s.base, &text).await;
    }
    let lib = Library::Mem { mem: mem.clone(), colors };
    let project = Project::shared(lib.clone());
    let first = first_mode(mode.as_deref(), !text.is_empty() || s.archive.is_some(), is_part);
    let available = if is_part { vec![ModeId::Edit] } else { ModeId::ALL.to_vec() };
    let label = s.file_name.clone();
    let name = s.file_name.clone().unwrap_or_else(|| "model.ldr".to_string());
    let factory: host::Factory = Box::new(move |id, win, proxy| -> Result<Box<dyn Mode>, String> {
        // What the editor last left, else the model the page opened.
        let current = project.borrow().text.clone().unwrap_or_else(|| text.clone());
        match id {
            ModeId::Viewer => Ok(Box::new(ViewMode::new(win, lib.load_text(if current.trim().is_empty() { "0 Untitled\n" } else { &current })?, stage.as_deref())?.with_scene_text(scene.clone()).with_archive(s.archive.clone()).with_web_doc(crate::web_doc::WebDoc::new(&name, &current, s.archive.as_ref())).with_project(project.clone()))),
            ModeId::Notice => Ok(Box::new(NoticeMode::new(win, lib.load_text(&current)?, Path::new(&name)).with_notice(s.archive.as_ref().and_then(|a| a.notice.as_deref())).with_web_doc(crate::web_doc::WebDoc::new(&name, &current, s.archive.as_ref())).with_project(project.clone()))),
            ModeId::Edit if is_part => Ok(Box::new(PartMode::new(win, part::web_data(&s, mem.clone()), proxy.clone())?)),
            ModeId::Edit => {
                let data = web_data(&s, mem.clone());
                Ok(Box::new(EditMode::new(win, data, proxy.clone())?.with_project(project.clone())))
            }
        }
    });
    // a part has the editor's part screen only, as on the desktop
    host::run_with_splash(available, first, is_part, is_part.then_some([false, true]), factory, None, label)
}

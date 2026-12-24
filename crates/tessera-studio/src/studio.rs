//! The unified studio: one window, three modes (Viewer, Edit, Notice).
//!
//!   tessera-studio studio <model | part.dat> [--mode viewer|edit|animate|notice] [--ldraw DIR] [--stage NAME] [--scene FILE] [--split] [--mcp]
//!
//! Edit opens a model with the model editor and a `.dat` file with the part editor. `--mode animate`
//! is the viewer with the timeline open. The editor tells the others (through
//! [`crate::project::Project`]) when the model changes, so they rebuild from it on activation.

use crate::host::{self, Mode};
use crate::library::{find_ldraw, load_model, opt};
use crate::modes::{notice::NoticeMode, view::ViewMode};
use crate::project::Project;
use crate::shell::ModeId;
use std::path::PathBuf;

/// File > Compare in the window: the reference the next file opened is reviewed against.
static COMPARE_NEXT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub(crate) fn compare_next(reference: String) {
    if let Ok(mut c) = COMPARE_NEXT.lock() {
        *c = Some(reference);
    }
}

pub(crate) fn forget_compare() {
    if let Ok(mut c) = COMPARE_NEXT.lock() {
        *c = None;
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    open(plan(args)?)
}

/// The same studio, started on the part editor (`tessera-studio part [file.dat]`).
pub fn run_part(args: &[String]) -> Result<(), String> {
    open(part_plan(args)?)
}

fn part_plan(args: &[String]) -> Result<host::Plan, String> {
    let file = args.first().filter(|a| !a.starts_with("--"));
    if let Some(file) = file.filter(|f| !crate::modes::is_part_file(f)) {
        return Err(format!("{file}: not a part (.dat)"));
    }
    let mut p = plan(args)?;
    if file.is_none() {
        // a new part, without the start screen; the model editor is one click away
        tessera_studio_ui::start::WANTED.store(false, std::sync::atomic::Ordering::Relaxed);
        p.part = true;
    }
    Ok(p)
}

fn open(p: host::Plan) -> Result<(), String> {
    host::run_with_splash(p.available, p.first, p.part, p.targets, p.factory, Some(opener()), Some(p.label))
}

/// Another file chosen in the window (Open, a recent file, the start screen): the same studio switches to it.
fn opener() -> host::Opener {
    Box::new(|file, mode| {
        let name = match mode {
            ModeId::Viewer => "viewer",
            ModeId::Edit => "edit",
            ModeId::Notice => "notice",
        };
        match file {
            Some(file) => plan(&[file.to_string_lossy().into_owned(), "--mode".to_string(), name.to_string()]),
            // no file: the start screen over an empty editor
            None => plan(&[]),
        }
    })
}

/// What the studio shows for the command line `args` (a file, or nothing, and the options).
fn plan(args: &[String]) -> Result<host::Plan, String> {
    // No model (`studio` alone, or only options): the application opens on an empty model editor.
    let given = args.first().filter(|a| !a.starts_with("--"));
    let mut empty = given.is_none();
    // an archive with no model (a scenery to visit, an animation of a setting): opened on an empty model, in the viewer
    #[allow(unused_mut)]
    let mut bare = false;
    // opened on nothing: the start screen first (not in the browser, nor for a capture)
    #[cfg(not(target_arch = "wasm32"))]
    tessera_studio_ui::start::WANTED.store(empty, std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = tessera_studio_ui::start::DRAFT_OF.set(unsaved_work_of);
    let given_name = given.cloned().unwrap_or_default();
    let mut file = PathBuf::from(given.map(String::as_str).unwrap_or(""));
    // A `.tsra` archive: its model is put in a folder of its own and opened, and its staging, cameras and animation go on it
    // (an archive without a model is for a model that is open: `--scene archive.tsra`)
    #[cfg(not(target_arch = "wasm32"))]
    let mut archive: Option<tessera_player::archive::Archive> = None;
    #[cfg(not(target_arch = "wasm32"))]
    let mut archive_file: Option<PathBuf> = None;
    #[cfg(not(target_arch = "wasm32"))]
    if !empty && crate::archive_io::is_archive(&file.to_string_lossy()) {
        let opened = crate::archive_io::read(&file)?;
        let model = crate::archive_io::extract_model(&opened, &file)?;
        // the recent files remember the archive itself, not the folder its model was put in
        remember_recent(&file);
        archive_file = Some(file.clone());
        match model {
            Some(model) => file = model,
            None => {
                bare = true;
                empty = true;
            }
        }
        archive = Some(opened);
    }
    let ldraw = find_ldraw(opt(args, "--ldraw"))?;
    // `--compare <reference|library>`: the file opened is a proposal, reviewed against it, read only
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(reference) = opt(args, "--compare").map(String::from).or_else(|| COMPARE_NEXT.lock().ok().and_then(|mut c| c.take())) {
        if empty {
            return Err("--compare needs a file to compare".to_string());
        }
        return review(&reference, &file, &ldraw);
    }
    let stage = opt(args, "--stage").map(String::from);
    let scene = opt(args, "--scene").map(String::from);
    let timeline = opt(args, "--mode").is_some_and(ModeId::opens_timeline);
    let split = args.iter().any(|a| a == "--split");
    // the part editor only
    let read_only = args.iter().any(|a| a == "--read-only");
    let is_part = !empty && crate::modes::is_part_file(&file.to_string_lossy());
    // an archive of a model being built (a parts list, no scene yet) opens in the editor
    #[cfg(not(target_arch = "wasm32"))]
    let building = !bare && archive.as_ref().is_some_and(|a| a.stock.is_some() && !a.has_scene_parts());
    #[cfg(target_arch = "wasm32")]
    let building = false;
    let first = match opt(args, "--mode") {
        _ if bare && !matches!(opt(args, "--mode"), Some("edit") | Some("notice")) => ModeId::Viewer,
        _ if empty => ModeId::Edit,
        None if building => ModeId::Edit,
        Some("viewer") | Some("view") | Some("animate") | None => if is_part { ModeId::Edit } else { ModeId::Viewer },
        Some("edit") => ModeId::Edit,
        Some("notice") => ModeId::Notice,
        Some(other) => return Err(format!("unknown mode {other} (viewer | edit | animate | notice)")),
    };
    // A part has no steps, no animation and no instructions: only the editor.
    // A new, empty model can be viewed too: a scene made of the staging alone (to preview settings, for instance).
    let available = if is_part {
        vec![ModeId::Edit]
    } else if empty {
        vec![ModeId::Edit, ModeId::Viewer]
    } else {
        ModeId::ALL.to_vec()
    };
    // the editor's screens: a part file has no model editor
    let targets = Some([!is_part, true]);
    // Remember the model for File > Open recent.
    #[cfg(not(target_arch = "wasm32"))]
    if !empty && archive.is_none() {
        let mut settings = crate::config::Settings::load();
        let abs = std::fs::canonicalize(&file).unwrap_or_else(|_| file.clone());
        settings.add_recent(&abs);
        if let Some(dir) = abs.parent() {
            settings.last_dir = Some(dir.to_path_buf());
        }
        let _ = settings.save();
    }
    // The Finder's preview of a model shows a picture of it: made once, in another process, the first time the model is opened
    #[cfg(not(target_arch = "wasm32"))]
    if !empty && !is_part && crate::thumbs::is_model(&file) && std::env::var_os("TESSERA_NO_THUMBNAILS").is_none() && crate::thumbs::picture_of(&file).is_some_and(|p| !p.is_file()) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("thumbnail").arg(&file).arg("--ldraw").arg(&ldraw).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
        }
    }
    let version = crate::ldraw_setup::library_version(&ldraw);
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(mut v) = tessera_studio_ui::start::LDRAW_VERSION.lock() {
        *v = version.clone();
    }
    #[cfg(not(target_arch = "wasm32"))]
    crate::update::check_in_background();
    let _ = tessera_studio_ui::start::THUMBNAIL.set(crate::thumbs::picture_or_make);
    let _ = tessera_studio_ui::start::ARCHIVE_PICTURE.set(crate::thumbs::ensure_for_archive);
    let announced = std::sync::atomic::AtomicBool::new(false);
    // the archive and the scene file (cameras, staging) are applied once, by the first mode that is built
    let scene_applied = std::sync::atomic::AtomicBool::new(false);
    let project = Project::shared(crate::library::Library::Dir(ldraw.clone()));
    let factory: host::Factory = Box::new(move |id, win, proxy| -> Result<Box<dyn Mode>, String> {
        let path = file.to_string_lossy().into_owned();
        // The LDraw version, once, in a small message
        if let Some(v) = &version {
            if !announced.swap(true, std::sync::atomic::Ordering::Relaxed) {
                win.ui.state.toast.show(crate::i18n::ta("toast.ldraw", &[v]));
            }
        }
        match id {
            ModeId::Viewer => {
                let first = !scene_applied.swap(true, std::sync::atomic::Ordering::Relaxed);
                // no file (a new model): an empty one, which the editor's changes replace when the viewer is shown
                let loaded = if empty { crate::library::load_model_text("0 Untitled\n", &ldraw)? } else { load_model(&file, &ldraw)? };
                let view = ViewMode::new(win, loaded, stage.as_deref())?.with_scene(scene.clone().filter(|_| first));
                let view = if empty { view } else { view.with_model_path(file.clone()) };
                Ok(Box::new(view.with_archive(archive.clone().filter(|_| first)).with_archive_file(archive_file.clone()).with_split(split).with_timeline(timeline).with_project(project.clone())))
            }
            ModeId::Notice => {
                // the cameras and compositions of the scene are in the archive or the scene file: the viewer would read
                // them when it first shows, which a notice opened first must not wait for
                if !scene_applied.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    if let Some(a) = &archive {
                        a.apply(&mut win.ui.state.stage, &mut win.ui.state.shots, &mut win.ui.state.timeline.s);
                    }
                    if let Some(text) = scene.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
                        let _ = win.ui.state.load_scene_json(&text);
                    }
                }
                Ok(Box::new(NoticeMode::new(win, load_model(&file, &ldraw)?, &file).with_project(project.clone())))
            }
            ModeId::Edit if win.ui.state.shell.part => {
                // the file when it is a part, else a new part
                let decided = win.ui.state.shell.part_decided.take();
                let mut data = match decided.flatten() {
                    // chosen in the picker of a model: a part of the model, a file of the user, or a library part (a copy)
                    Some(choice) => {
                        let (source, copy) = crate::part_sources::resolve(&choice, Some(file.as_path()), &ldraw);
                        let what = match choice.origin {
                            tessera_studio_ui::part_picker::Origin::Model => {
                                let model = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                                crate::i18n::ta("part.origin_model", &[&model, &choice.count.to_string()])
                            }
                            tessera_studio_ui::part_picker::Origin::File => crate::i18n::t("part.origin_file"),
                            tessera_studio_ui::part_picker::Origin::Lib => choice.name.clone(),
                        };
                        let opened = if copy { crate::modes::part::Data::open_copy(&source, &ldraw)? } else { crate::modes::part::Data::open(Some(&source.to_string_lossy()), &ldraw)? };
                        opened.with_origin(choice.origin, what)
                    }
                    None => crate::modes::part::Data::open(is_part.then_some(path.as_str()), &ldraw)?,
                };
                data.set_locked(read_only);
                Ok(Box::new(crate::modes::part::PartMode::new(win, data, proxy.clone())?))
            }
            ModeId::Edit => {
                let data = crate::modes::edit::Data::open((!empty).then_some(path.as_str()), &ldraw)?;
                let mode = crate::modes::edit::EditMode::new(win, data, proxy.clone())?.with_project(project.clone());
                #[cfg(not(target_arch = "wasm32"))]
                let mode = mode.with_archive_file(archive_file.clone());
                Ok(Box::new(mode))
            }
        }
    });
    // what the splash says of the model: its file name
    let label = if empty { String::new() } else { std::path::Path::new(&given_name).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() };
    Ok(host::Plan { available, first, part: is_part, targets, factory, label })
}

/// The window on the review of `proposal` against `reference`: one screen, nothing written.
#[cfg(not(target_arch = "wasm32"))]
fn review(reference: &str, proposal: &std::path::Path, ldraw: &std::path::Path) -> Result<host::Plan, String> {
    let (a, b, parts) = crate::modes::compare::read(reference, proposal, ldraw)?;
    let label = b.name.clone();
    let back = proposal.to_path_buf();
    let lib = crate::library::Library::Dir(ldraw.to_path_buf());
    let factory: host::Factory = Box::new(move |_, _, _| -> Result<Box<dyn Mode>, String> { Ok(Box::new(crate::modes::compare::Compare::new(&lib, a.clone(), b.clone(), parts)?.back_to(back.clone()))) });
    Ok(host::Plan { available: vec![ModeId::Viewer], first: ModeId::Viewer, part: false, targets: None, factory, label })
}

/// Puts `file` first in the recent files (and its folder as the last one used).
#[cfg(not(target_arch = "wasm32"))]
fn remember_recent(file: &std::path::Path) {
    let mut settings = crate::config::Settings::load();
    let abs = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    settings.add_recent(&abs);
    if let Some(dir) = abs.parent() {
        settings.last_dir = Some(dir.to_path_buf());
    }
    let _ = settings.save();
}

/// When the unsaved work kept for `file` (a copy of an earlier run, or one waiting for an answer) last changed.
#[cfg(not(target_arch = "wasm32"))]
fn unsaved_work_of(file: &std::path::Path) -> Option<std::time::SystemTime> {
    let folder = crate::recovery::folder()?;
    let extension = if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("dat")) { "dat" } else { "mpd" };
    let copy = crate::recovery::file(&folder, Some(file), extension);
    [copy.clone(), copy.with_extension("draft")].iter().filter_map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok()).max()
}

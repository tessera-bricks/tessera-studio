//! tessera-studio: the viewer, the editors and their shared window code. One code base for the
//! desktop (`tessera-studio` binary, winit) and the browser (this library built for wasm32, started
//! from JavaScript through [`web`]).
// Interface code passes many values around.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

// The reusable parts live in tessera-studio-ui; re-exported so `crate::ui`, `crate::i18n`... keep working.
pub use tessera_studio_ui::{applog, aim, sysdialog, compose_ui, config, dock, gizmo, i18n, light_gizmos, live, part_gizmo, perf, pick, platform, rail, shell, shots, stage_panel, timeline_ui, tree, ui, view_menu, branding, performance, number_field};

#[cfg(not(target_arch = "wasm32"))]
pub mod export;
pub mod gallery;
pub mod gpu;
pub mod host;
#[cfg(target_os = "macos")]
mod quit;
pub mod recovery;
#[cfg(not(target_arch = "wasm32"))]
mod tutorial_files;
mod pacing;
pub mod library;
#[cfg(not(target_arch = "wasm32"))]
pub mod part_sources;
#[cfg(not(target_arch = "wasm32"))]
pub mod bench;
#[cfg(not(target_arch = "wasm32"))]
pub mod term;
#[cfg(not(target_arch = "wasm32"))]
pub mod archive_io;
#[cfg(not(target_arch = "wasm32"))]
pub mod thumbs;
#[cfg(not(target_arch = "wasm32"))]
pub mod doctor;
#[cfg(not(target_arch = "wasm32"))]
pub mod ldraw_setup;
#[cfg(not(target_arch = "wasm32"))]
pub mod update;
#[cfg(not(target_arch = "wasm32"))]
pub mod links;
#[cfg(not(target_arch = "wasm32"))]
pub mod rebrickable_dl;
#[cfg(not(target_arch = "wasm32"))]
pub mod setup_app;
#[cfg(not(target_arch = "wasm32"))]
pub mod mcp;
#[cfg(not(target_arch = "wasm32"))]
pub mod mcp_access;
pub mod modes;
pub mod project;
#[cfg(not(target_arch = "wasm32"))]
pub mod quality;
#[cfg(not(target_arch = "wasm32"))]
pub mod studio;
#[cfg(not(target_arch = "wasm32"))]
pub mod notice_cli;
#[cfg(not(target_arch = "wasm32"))]
pub mod shot;
#[cfg(not(target_arch = "wasm32"))]
pub mod splash_shot;
#[cfg(not(target_arch = "wasm32"))]
pub mod annotate;
#[cfg(target_arch = "wasm32")]
pub mod web;
#[cfg(target_arch = "wasm32")]
pub mod web_clipboard;
#[cfg(target_arch = "wasm32")]
pub mod web_doc;
#[cfg(target_arch = "wasm32")]
pub mod web_studio;
pub mod workspace;

/// The folder « Save as » proposes: the document's, unless it is the copy taken out of an archive; else the last one
/// used, else the user's.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save_folder(document: Option<&std::path::Path>) -> String {
    let own = document.and_then(|p| std::path::absolute(p).ok()).and_then(|p| p.parent().map(std::path::Path::to_path_buf));
    own.filter(|d| !d.starts_with(std::env::temp_dir().join("tessera-archives")))
        .or_else(|| crate::config::Settings::load().last_dir)
        .or_else(|| std::env::var_os("HOME").map(Into::into))
        .map_or_else(String::new, |d| d.display().to_string())
}

/// The file just saved is in « Open recent », and its folder is proposed next time.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn remember(file: &std::path::Path) {
    if let Ok(abs) = std::fs::canonicalize(file) {
        let mut settings = crate::config::Settings::load();
        settings.add_recent(&abs);
        settings.last_dir = abs.parent().map(std::path::Path::to_path_buf);
        if !cfg!(test) {
            let _ = settings.save();
        }
    }
}

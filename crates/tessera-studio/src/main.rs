//! tessera-studio: desktop viewer and editors.
//!
//! Every window shows a performance bubble with F3 (or from the start with `--perf`).
//! Every command accepts `--lang fr|en` (else `TESSERA_LANG`, else the system `LANG`).
//!
//!   tessera-studio shot <model> <out.png> [--size WxH] [--yaw DEG] [--pitch DEG] [--step N] [--ldraw DIR]
//!   tessera-studio view <model> [--ldraw DIR]
//!   tessera-studio gallery <model>... [--cols N] [--shot out.png]
//!   tessera-studio part [part.dat] [--read-only]
//!   tessera-studio edit [model.ldr]
//!   tessera-studio export <model> <out.glb|out.obj>
//!   tessera-studio bom <model> [out.csv] [--ldraw DIR]
//!   tessera-studio notice <model> <out.pdf|out-dir> [--per-page N] [--size WxH] [--fade F] [--ldraw DIR]
//!   tessera-studio studio <model> [--mode viewer|edit|animate|notice] [--stage PRESET|FILE] [--scene FILE] [--split] [--ldraw DIR]      (the unified window: Viewer, Edit, Notice; `animate` is the viewer with the timeline)
//!   tessera-studio diff <reference|library> <proposal> <out.png> [--size WxH] [--view side|fade|wipe|blink]      (the review screen as a picture)
//!   tessera-studio studio <proposal> --compare <reference|library>      (review a part or a model, read only)
//!   tessera-studio notice-edit <model> [--ldraw DIR]      (notice mode: pages, steps, inspector)
//!   tessera-studio index [--ldraw DIR]            (the file list the browser editor loads)

// The browser starts from JavaScript (see `tessera_studio::web`), not from `main`.
#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
const HELP: &str = "tessera-studio: brick model viewer and editor (LDraw)

USAGE
  tessera-studio <command> [arguments] [options]
  tessera-studio                  Opens the studio on an empty model editor
  tessera-studio <command> --help The options of one command
  tessera-studio --help           This help
  tessera-studio --version        The version

WINDOWS
  studio [model|part.dat]         The unified window (viewer, editor, instructions); no file: empty editor
      --mode viewer|edit|notice   Mode at start (default viewer; a .dat only opens the part editor)
                                  (a .tsra archive opens its model with its staging, cameras, animation)
      --stage PRESET|FILE         Scenery preset or file
      --scene FILE                Scene file, or a .tsra whose stage, cameras and animation go on the model
      --split                     Start with the shooting cameras split screen
      --read-only                 Part editor: look only (also `part <file> --read-only`)
  view <model>                    Viewer only
  edit [model]                    Model editor (no file: new model)
  part [part.dat]                 Part editor (no file: new part)
  gallery <model|folder>...       Grid of models; a folder stands for its .mpd/.ldr files
      --cols N                    Columns
      --shot out.png --size WxH   Save the grid as an image instead of opening a window

WITHOUT A WINDOW
  shot <model> <out.png>          Render an image
      --size WxH --yaw DEG --pitch DEG --step N
      --scene FILE                Scene file or .tsra to apply to the model
  archive <model> <out.tsra>      A .tsra archive of the model and what goes with it
      --scene FILE                Saved scene to take the staging, cameras and animation from
      --parts a,b,c               model, stage, cameras, animation, notice (default: all there is);
                                  scenery, lights, compositions take one part of the stage
      --name TEXT                 Name of the composition
      --thumbnail FILE.png        Picture shown by the Finder's preview
  thumbnail <model|folder>...     Pictures for the Finder's preview (macOS Quick Look), kept in cache
      --force                     Make them again
  export <model> <out.glb|out.obj>  Export the 3D model
  bom <model> [out.csv]           Bill of materials
  check <model> [out.json|csv|txt]  Quality check (references, colours, header); report on stdout or file
      --format json|csv|text      Report format (default: from the file extension, else text)
      --rebrickable DIR           Rebrickable CSV folder, for official colours (default: from settings)
      --fail-on error|warning|never  Exit status 1 on a problem of that level (default error)
  diff <ref|library> <new> <png>  Picture of the review of a part or model against another
                                  (in the window: studio <new> --compare <ref|library>)
  notice <model> <out.pdf|dir>    Assembly instructions (a folder gets page-NN.png)
      --per-page N                Steps per page
      --size WxH                  Portrait page size in pixels (either orientation is accepted)
      --landscape                 Landscape pages
      --fade F                    Fade of the previous steps
      --notice FILE               Notice settings saved by the studio
  index                           Write the file list the web editor loads
  setup                           Download or choose the LDraw library

COMMON OPTIONS
  --ldraw DIR                     LDraw library (else $LDRAWDIR, preferences, Application Support, ./ldraw)
  --lang fr|en                    Interface language (else $TESSERA_LANG, else the system language)
  $TESSERA_SHOTS_DIR              Folder of captures and image sequences (default `./tessera-shots`)
  --perf                          Performance overlay (F3 toggles it)
  --mcp                           MCP server over stdio: the assistant starts the studio (desktop)
  --mcp-http                      MCP server over HTTP on 127.0.0.1, attached to this window (token)
      --mcp-port N                Its port (default 7878, or `mcp_port` in the preferences)
      --mcp-read DIR              Folder the server may read (repeatable; the model's folder always is)
      --mcp-write DIR             Folder the server may write (repeatable; default the captures folder)

Maintenance tools are in `tessera-tools`.";

/// The lines of [`HELP`] about `command` with the common options, or `None` for an unknown one.
#[cfg(not(target_arch = "wasm32"))]
fn command_help(command: &str) -> Option<String> {
    let mut lines = HELP.lines().skip_while(|l| l.strip_prefix("  ").and_then(|l| l.split(' ').next()) != Some(command));
    let first = lines.next()?;
    // the options and notes of a command are indented further than its own line
    let block: Vec<&str> = std::iter::once(first).chain(lines.take_while(|l| l.starts_with("    "))).collect();
    let common = &HELP[HELP.find("COMMON OPTIONS")?..HELP.find("Maintenance tools")?];
    Some(format!("USAGE\n{}\n\n{}", block.join("\n"), common.trim_end()))
}

/// Prints a help text, its headings in bold on a terminal (not with `NO_COLOR`).
#[cfg(not(target_arch = "wasm32"))]
fn print_help(text: &str) {
    use std::io::IsTerminal;
    let bold = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    for line in text.lines() {
        let heading = !line.is_empty() && line.chars().all(|c| c.is_ascii_uppercase() || c == ' ') && !line.starts_with(' ');
        if bold && heading {
            println!("\x1b[1m{line}\x1b[0m");
        } else {
            println!("{line}");
        }
    }
}

/// An application opened from the Finder starts in `/`, which cannot be written to: what is saved
/// under a relative path (`tessera-shots/...`) then goes to `~/Pictures/Tessera`. A run from a
/// terminal keeps its folder.
#[cfg(not(target_arch = "wasm32"))]
fn leave_the_root_folder() {
    if !std::env::current_dir().is_ok_and(|d| d.parent().is_none()) {
        return;
    }
    let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) else { return };
    let dir = std::path::Path::new(&home).join("Pictures").join("Tessera");
    if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| std::env::set_current_dir(&dir)) {
        eprintln!("warning: {}: {e}", dir.display());
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use tessera_studio::modes::{edit, part};
    use tessera_studio::{export, gallery, i18n, library, notice_cli, perf, shot, studio};
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // Help and version come first: nothing is opened, neither a window nor the GPU
    let asks_help = args.iter().any(|a| a == "-h" || a == "--help");
    match args.first().map(String::as_str) {
        Some("-V" | "--version") => return println!("tessera-studio {}", env!("CARGO_PKG_VERSION")),
        Some("help") => return print_help(&args.get(1).and_then(|c| command_help(c)).unwrap_or_else(|| HELP.to_string())),
        first if asks_help => return print_help(&first.and_then(command_help).unwrap_or_else(|| HELP.to_string())),
        _ => {}
    }
    // No command (or only options such as `--lang en`): the studio on an empty model editor
    if args.first().is_none_or(|a| a.starts_with("--")) {
        args.insert(0, "studio".to_string());
    }
    leave_the_root_folder();
    // the log files are for the windows: a command run in a terminal answers there
    if matches!(args.first().map(String::as_str), Some("studio" | "view" | "gallery" | "edit" | "part" | "notice-edit" | "setup")) {
        tessera_studio::applog::init(None, args.iter().any(|a| a == "--verbose"));
        tessera_studio::applog::info(&format!("Tessera {} on {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH));
    }
    i18n::init_from_env(library::opt(&args, "--lang"));
    perf::set_enabled(args.iter().any(|a| a == "--perf"));
    tessera_studio::mcp::configure_from(&args);
    // The windows that need the LDraw library: when none is found, the setup window comes first
    // (download or pick a folder) and starts the studio again with the same arguments.
    let interactive = matches!(args.first().map(String::as_str), Some("studio" | "view" | "gallery" | "edit" | "part" | "notice-edit"));
    if interactive && library::opt(&args, "--ldraw").is_none() && library::find_ldraw(None).is_err() {
        if let Err(e) = tessera_studio::setup_app::run(true, args.clone()) {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
        return;
    }
    let result = match args.first().map(String::as_str) {
        Some("shot") => shot::run(&args[1..]),
        Some("splash-shot") => tessera_studio::splash_shot::run(&args[1..]),
        Some("annotate") => tessera_studio::annotate::run(&args[1..]),
        Some("view") => studio::run(&[&args[1..], &["--mode".to_string(), "viewer".to_string()]].concat()),
        Some("gallery") => gallery::run(&args[1..]),
        Some("edit") => edit::run(&args[1..]),
        Some("part") => part::run(&args[1..]),
        Some("export") => export::run(&args[1..]),
        Some("archive") => tessera_studio::archive_io::run_cli(&args[1..]),
        Some("thumbnail") => tessera_studio::thumbs::run_cli(&args[1..]),
        Some("bom") => export::run_bom(&args[1..]),
        Some("check") => tessera_studio::quality::run_cli(&args[1..]),
        Some("studio") => studio::run(&args[1..]),
        Some("notice-edit") => studio::run(&[&args[1..], &["--mode".to_string(), "notice".to_string()]].concat()),
        Some("notice") => notice_cli::run(&args[1..]),
        Some("diff") => tessera_studio::modes::compare::run_cli(&args[1..]),
        Some("index") => library::run_index(&args[1..]),
        #[cfg(not(target_arch = "wasm32"))]
        Some("stage-previews") => tessera_studio::modes::view::pictures::make_stage_previews(&args[1..]),
        Some("setup") => tessera_studio::setup_app::run_command(),
        None => Ok(()),
        Some(other) => Err(format!("unknown command `{other}`; run `tessera-studio --help`")),
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_its_own_help() {
        let commands = ["studio", "view", "edit", "part", "gallery", "shot", "archive", "thumbnail", "export", "bom", "check", "diff", "notice", "index", "setup"];
        for command in commands {
            let help = command_help(command).unwrap_or_else(|| panic!("no help for {command}"));
            assert!(help.starts_with(&format!("USAGE\n  {command}")), "{help}");
        }
        assert!(command_help("shot").unwrap().contains("--yaw") && !command_help("view").unwrap().contains("--cols"));
        assert!(command_help("nothing").is_none());
        assert!(HELP.lines().all(|l| l.chars().count() <= 110));
    }
}

//! Where Tessera keeps things between runs, and the preferences file.
//!
//! * [`config_dir`]: the layouts (`layout-<mode>.txt`) and `settings.txt`.
//! * [`data_dir`]: what Tessera downloads (the LDraw library it installs itself). Never versioned.
//!
//! `$TESSERA_CONFIG_DIR` and `$TESSERA_DATA_DIR` win over the platform folders. On macOS the
//! preferences live in `~/Library/Application Support/Tessera`; what an earlier version kept in
//! `~/.config/tessera` is moved there the first time (nothing is overwritten). Windows and Linux
//! keep using an existing `~/.config/tessera`.

use std::path::{Path, PathBuf};

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn home() -> Option<PathBuf> {
    env_dir("HOME").or_else(|| env_dir("USERPROFILE"))
}

/// The folder of the layout files and `settings.txt`.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(d) = env_dir("TESSERA_CONFIG_DIR") {
        return Some(d);
    }
    let legacy = home().map(|h| h.join(".config").join("tessera"));
    if cfg!(target_os = "macos") {
        let dir = home().map(|h| h.join("Library").join("Application Support").join("Tessera"));
        if let (Some(old), Some(new)) = (&legacy, &dir) {
            static MOVED: std::sync::Once = std::sync::Once::new();
            MOVED.call_once(|| migrate_legacy(old, new));
        }
        return dir;
    }
    if legacy.as_ref().is_some_and(|d| d.is_dir()) {
        return legacy;
    }
    if cfg!(target_os = "windows") {
        return env_dir("APPDATA").map(|d| d.join("Tessera"));
    }
    env_dir("XDG_CONFIG_HOME").map(|d| d.join("tessera")).or(legacy)
}

/// Moves what an earlier version kept in `old` (layouts, settings, MCP token...) into `new`. A file that
/// already exists in `new` stays where it is, and so does its twin in `old`; the old folder goes when it is empty.
pub fn migrate_legacy(old: &Path, new: &Path) {
    let Ok(entries) = std::fs::read_dir(old) else { return };
    if std::fs::create_dir_all(new).is_err() {
        return;
    }
    for e in entries.flatten() {
        let target = new.join(e.file_name());
        if target.exists() {
            continue;
        }
        if let Err(err) = std::fs::rename(e.path(), &target) {
            crate::applog::error(&format!("cannot move {} to {}: {err}", e.path().display(), target.display()));
        }
    }
    let _ = std::fs::remove_dir(old);
}

/// The folder of what Tessera downloads (`ldraw/` lives here).
pub fn data_dir() -> Option<PathBuf> {
    if let Some(d) = env_dir("TESSERA_DATA_DIR") {
        return Some(d);
    }
    if cfg!(target_os = "windows") {
        return env_dir("LOCALAPPDATA").or_else(|| env_dir("APPDATA")).map(|d| d.join("Tessera"));
    }
    if cfg!(target_os = "macos") {
        return home().map(|h| h.join("Library").join("Application Support").join("Tessera"));
    }
    env_dir("XDG_DATA_HOME").map(|d| d.join("tessera")).or_else(|| home().map(|h| h.join(".local").join("share").join("tessera")))
}

/// The folder of captures, image sequences and the quick-saved scene: `$TESSERA_SHOTS_DIR`, else the
/// preference, else `tessera-shots` where the program runs. In the browser, the prefix of the downloads.
pub fn shots_dir() -> String {
    pick_shots_dir(shots_dir_from_env(), Settings::load().shots_dir)
}

/// [`shots_dir`] in full, as the file dialogs and the hints show it: the default is relative to where the
/// program runs.
pub fn shots_dir_path() -> PathBuf {
    std::env::current_dir().unwrap_or_default().join(shots_dir())
}

/// `$TESSERA_SHOTS_DIR`: while it is set, the preference has no effect.
pub fn shots_dir_from_env() -> Option<PathBuf> {
    env_dir("TESSERA_SHOTS_DIR")
}

fn pick_shots_dir(env: Option<PathBuf>, saved: Option<PathBuf>) -> String {
    env.or(saved).map_or_else(|| "tessera-shots".into(), |d| d.to_string_lossy().into_owned())
}

/// Whether unfinished features are shown (`TESSERA_EXPERIMENTAL=1`): the split screen for now.
/// Never in the browser.
pub fn experimental() -> bool {
    !cfg!(target_arch = "wasm32") && env_dir("TESSERA_EXPERIMENTAL").is_some_and(|v| v.as_os_str() != "0")
}

/// What the user chose; the layouts of the panels are kept apart (see [`crate::dock`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The LDraw library folder (the one holding `LDConfig.ldr`, `parts/` and `p/`).
    pub ldraw_dir: Option<PathBuf>,
    /// The language code (`fr`, `en`), if the user picked one.
    pub lang: Option<String>,
    /// The folder of the last model opened.
    pub last_dir: Option<PathBuf>,
    /// Look for a newer LDraw release at start-up.
    pub check_updates: bool,
    /// The camera rotation (turning on the spot) goes the other way.
    pub invert_look: bool,
    /// The models opened last, the most recent first (at most [`MAX_RECENT`]).
    pub recent: Vec<PathBuf>,
    /// Recent files kept at the top of the list.
    pub pinned: Vec<PathBuf>,
    /// The `ffmpeg` program chosen by the user (video export); none: found automatically.
    pub ffmpeg_path: Option<PathBuf>,
    /// Folder of the captures, chosen in the settings (see [`shots_dir`]).
    pub shots_dir: Option<PathBuf>,
    /// The folder of Rebrickable's CSV files (`elements.csv`: which colours each part exists in; `part_relationships.csv`: mould variants); none: the features that need them are off.
    pub rebrickable_dir: Option<PathBuf>,
    /// Pool the colours of mould variants (32123a / 32123b) with `part_relationships.csv`.
    pub rebrickable_moulds: bool,
    /// The colour of the clay look (0xRRGGBB); none: the default.
    pub clay_color: Option<u32>,
    /// The folders the MCP server may read from and write to (see `--mcp-read` / `--mcp-write`), and the port of its HTTP form.
    pub mcp_read: Vec<PathBuf>,
    pub mcp_write: Vec<PathBuf>,
    pub mcp_port: Option<u16>,
    /// The MCP server starts with the studio.
    pub mcp_autostart: bool,
    /// How the 3D views are drawn (see [`crate::performance`]).
    pub performance: Option<String>,
    /// The steps passed in each chapter of each tutorial: `(pack id, chapter id, steps)`.
    pub tutorial: Vec<(String, String, usize)>,
}

/// How many recent files are kept.
pub const MAX_RECENT: usize = 200;

impl Default for Settings {
    fn default() -> Self {
        Settings { ldraw_dir: None, lang: None, last_dir: None, check_updates: true, invert_look: false, recent: Vec::new(), pinned: Vec::new(), ffmpeg_path: None, rebrickable_dir: None, rebrickable_moulds: true, shots_dir: None, clay_color: None, mcp_read: Vec::new(), mcp_write: Vec::new(), mcp_port: None, mcp_autostart: false, performance: None, tutorial: Vec::new() }
    }
}

impl Settings {
    /// `key = value` lines; unknown keys and bad lines are ignored, so an older or newer file still loads.
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        let mut legacy_elements: Option<PathBuf> = None;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let (key, value) = (key.trim(), value.trim());
            if value.is_empty() {
                continue;
            }
            match key {
                "ldraw_dir" => s.ldraw_dir = Some(value.into()),
                "lang" => s.lang = Some(value.to_string()),
                "last_dir" => s.last_dir = Some(value.into()),
                "ffmpeg_path" => s.ffmpeg_path = Some(value.into()),
                "rebrickable_dir" => s.rebrickable_dir = Some(value.into()),
                "clay_color" => s.clay_color = u32::from_str_radix(value.trim_start_matches('#'), 16).ok().map(|v| v & 0xff_ffff),
                "shots_dir" => s.shots_dir = Some(value.into()),
                "rebrickable_moulds" => s.rebrickable_moulds = !matches!(value, "0" | "false" | "no"),
                // an earlier version kept the path of elements.csv itself: its folder is the Rebrickable folder
                "elements_csv" => legacy_elements = Some(PathBuf::from(value)),
                "mcp_read" => s.mcp_read.push(value.into()),
                "mcp_write" => s.mcp_write.push(value.into()),
                "mcp_port" => s.mcp_port = value.parse().ok(),
                "mcp_autostart" => s.mcp_autostart = matches!(value, "1" | "true" | "yes"),
                "recent" => s.recent.push(value.into()),
                "pinned" => s.pinned.push(value.into()),
                "performance" => s.performance = Some(value.to_string()),
                "tutorial" => {
                    let mut p = value.split('/');
                    if let (Some(pack), Some(chapter), Some(n)) = (p.next(), p.next(), p.next().and_then(|n| n.parse().ok())) {
                        s.tutorial.push((pack.to_string(), chapter.to_string(), n));
                    }
                }
                "invert_look" => s.invert_look = matches!(value, "1" | "true" | "yes"),
                "check_updates" => s.check_updates = !matches!(value, "0" | "false" | "no"),
                _ => {}
            }
        }
        if s.rebrickable_dir.is_none() {
            s.rebrickable_dir = legacy_elements.and_then(|f| f.parent().map(Path::to_path_buf));
        }
        s
    }

    pub fn to_text(&self) -> String {
        let mut out = String::from("# Tessera preferences\n");
        if let Some(d) = &self.ldraw_dir {
            out.push_str(&format!("ldraw_dir = {}\n", d.display()));
        }
        if let Some(l) = &self.lang {
            out.push_str(&format!("lang = {l}\n"));
        }
        if let Some(d) = &self.last_dir {
            out.push_str(&format!("last_dir = {}\n", d.display()));
        }
        if let Some(d) = &self.ffmpeg_path {
            out.push_str(&format!("ffmpeg_path = {}\n", d.display()));
        }
        if let Some(d) = &self.shots_dir {
            out.push_str(&format!("shots_dir = {}\n", d.display()));
        }
        if let Some(d) = &self.rebrickable_dir {
            out.push_str(&format!("rebrickable_dir = {}\n", d.display()));
        }
        if self.invert_look {
            out.push_str("invert_look = 1\n");
        }
        out.push_str(&format!("rebrickable_moulds = {}\n", u8::from(self.rebrickable_moulds)));
        if let Some(c) = self.clay_color {
            out.push_str(&format!("clay_color = {c:06x}\n"));
        }
        for d in &self.mcp_read {
            out.push_str(&format!("mcp_read = {}\n", d.display()));
        }
        for d in &self.mcp_write {
            out.push_str(&format!("mcp_write = {}\n", d.display()));
        }
        if let Some(p) = self.mcp_port {
            out.push_str(&format!("mcp_port = {p}\n"));
        }
        if self.mcp_autostart {
            out.push_str("mcp_autostart = 1\n");
        }
        if let Some(p) = &self.performance {
            out.push_str(&format!("performance = {p}\n"));
        }
        for (pack, chapter, n) in &self.tutorial {
            out.push_str(&format!("tutorial = {pack}/{chapter}/{n}\n"));
        }
        for r in &self.recent {
            out.push_str(&format!("recent = {}\n", r.display()));
        }
        for r in &self.pinned {
            out.push_str(&format!("pinned = {}\n", r.display()));
        }
        out.push_str(&format!("check_updates = {}\n", u8::from(self.check_updates)));
        out
    }

    /// Puts `file` first in the recent files (once), dropping the oldest beyond [`MAX_RECENT`].
    pub fn add_recent(&mut self, file: &std::path::Path) {
        self.recent.retain(|r| r != file);
        self.recent.insert(0, file.to_path_buf());
        // a pinned file is never the one that falls off the list
        while self.recent.len() > MAX_RECENT {
            match self.recent.iter().rposition(|r| !self.pinned.contains(r)) {
                Some(i) if i > 0 => self.recent.remove(i),
                _ => break,
            };
        }
    }

    pub fn path() -> Option<PathBuf> {
        config_dir().map(|d| d.join("settings.txt"))
    }

    /// The saved preferences, or the defaults (no file, no folder, the browser).
    pub fn load() -> Settings {
        if cfg!(target_arch = "wasm32") {
            return Settings::default();
        }
        Settings::path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Settings::parse(&t)).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Settings::path().ok_or("no folder for the preferences")?;
        write_file(&path, &self.to_text())
    }
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let written = crate::platform::write_file(path, text);
    #[cfg(target_arch = "wasm32")]
    let written = std::fs::write(path, text);
    written.map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip() {
        let s = Settings { ldraw_dir: Some("/a b/ldraw".into()), lang: Some("fr".into()), last_dir: Some("/m".into()), check_updates: false, invert_look: true, mcp_autostart: true, recent: vec!["/m/a.mpd".into(), "/m/b b.mpd".into()], pinned: vec!["/m/b b.mpd".into()], ffmpeg_path: Some("/x y/ffmpeg".into()), rebrickable_dir: Some("/e f/rb".into()), rebrickable_moulds: false, shots_dir: Some("/s h/shots".into()), clay_color: Some(0x8899aa), mcp_read: vec!["/r a".into()], mcp_write: vec!["/w".into(), "/w2".into()], mcp_port: Some(7878), performance: Some("antialias=0 scale=75 fps=30 lighten=1".into()), tutorial: vec![("bac-a-sable-technic".into(), "assembler".into(), 3)] };
        assert_eq!(Settings::parse(&s.to_text()), s);
        assert_eq!(Settings::parse(&Settings::default().to_text()), Settings::default());
    }

    #[test]
    fn the_recent_files_keep_the_latest_first_once_each_and_a_limit() {
        let mut s = Settings::default();
        for i in 0..MAX_RECENT + 3 {
            s.add_recent(std::path::Path::new(&format!("/m/{i}.mpd")));
        }
        s.add_recent(std::path::Path::new("/m/5.mpd"));
        assert_eq!(s.recent.len(), MAX_RECENT);
        assert_eq!(s.recent[0], std::path::PathBuf::from("/m/5.mpd"));
        assert_eq!(s.recent.iter().filter(|r| r.ends_with("5.mpd")).count(), 1);
    }

    #[test]
    fn a_damaged_or_newer_file_still_loads() {
        let s = Settings::parse("# c\nfuture = 1\nnonsense\nldraw_dir =\nlang = en\ncheck_updates = 0\n");
        assert_eq!(s.lang.as_deref(), Some("en"));
        assert!(s.ldraw_dir.is_none() && !s.check_updates);
    }

    #[test]
    fn the_path_of_elements_csv_of_an_earlier_version_becomes_the_rebrickable_folder() {
        let s = Settings::parse("elements_csv = /data/rb/elements.csv\n");
        assert_eq!(s.rebrickable_dir, Some(PathBuf::from("/data/rb")));
        assert!(s.rebrickable_moulds, "on unless turned off");
        assert!(!Settings::parse("rebrickable_moulds = 0\n").rebrickable_moulds);
    }

    #[test]
    fn the_old_folder_moves_into_the_new_one_without_overwriting() {
        let root = std::env::temp_dir().join(format!("tessera-migrate-{}", std::process::id()));
        let (old, new) = (root.join("old"), root.join("new"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(old.join("settings.txt"), "old").unwrap();
        std::fs::write(old.join("layout-edit.txt"), "layout").unwrap();
        std::fs::write(new.join("settings.txt"), "new").unwrap();
        migrate_legacy(&old, &new);
        assert_eq!(std::fs::read_to_string(new.join("layout-edit.txt")).unwrap(), "layout");
        assert_eq!(std::fs::read_to_string(new.join("settings.txt")).unwrap(), "new", "an existing file is kept");
        assert!(old.join("settings.txt").exists(), "and so is its twin: nothing is lost");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn env_overrides_the_platform_folders() {
        // Only reads the variables this test sets itself, in one thread-safe sequence.
        std::env::set_var("TESSERA_CONFIG_DIR", "/tmp/tessera-cfg-test");
        std::env::set_var("TESSERA_DATA_DIR", "/tmp/tessera-data-test");
        assert_eq!(config_dir(), Some(PathBuf::from("/tmp/tessera-cfg-test")));
        assert_eq!(data_dir(), Some(PathBuf::from("/tmp/tessera-data-test")));
        assert_eq!(pick_shots_dir(Some("/env".into()), Some("/saved".into())), "/env");
        assert_eq!(pick_shots_dir(None, Some("/saved".into())), "/saved");
        assert_eq!(pick_shots_dir(None, None), "tessera-shots");
        std::env::remove_var("TESSERA_CONFIG_DIR");
        std::env::remove_var("TESSERA_DATA_DIR");
    }
}

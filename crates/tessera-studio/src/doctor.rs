//! `tessera-tools doctor [--deep] [--offline] [--ldraw DIR]`: checks the things that make the studio
//! misbehave, one line each (`ok`, `warn`, `FAIL`), and exits with an error if something failed.
//! It needs no window, so it works when the studio itself does not start.
//!
//! * the LDraw library: structure, how many parts, the release against the latest published one and,
//!   with `--deep`, every file reference of the parts (LDraw publishes no checksums, so integrity
//!   here means "everything a part points to exists");
//! * the configuration: folders writable, preferences and layouts readable;
//! * the system: GPU, `curl`, free disk space, other Tessera windows (they distort FPS measures).

use crate::config::{config_dir, data_dir, Settings};
use crate::library::{find_ldraw, is_library, opt};
use crate::ldraw_setup;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Broken references tolerated as flaws of the official library itself.
const MAX_UPSTREAM_BROKEN: usize = 20;
/// How many broken references the report lists.
const MAX_LISTED: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone)]
pub struct Check {
    pub level: Level,
    pub name: &'static str,
    pub detail: String,
    /// What the line is about, one entry per line under it (broken references...).
    pub more: Vec<String>,
}

fn check(level: Level, name: &'static str, detail: impl Into<String>) -> Check {
    Check { level, name, detail: detail.into(), more: Vec::new() }
}

fn count_files(dir: &Path, ext: &str) -> usize {
    std::fs::read_dir(dir).map(|d| d.flatten().filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case(ext))).count()).unwrap_or(0)
}

/// Every file under `dir` as a lowercase path relative to `root`, with `/` separators.
fn index_files(root: &Path, dir: &Path, out: &mut HashSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        if path.is_dir() {
            index_files(root, &path, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.insert(rel.to_string_lossy().replace('\\', "/").to_lowercase());
        }
    }
}

/// The file a sub-file line (`1 col x y z a b c d e f g h i file`) names, if it is one.
fn referenced_file(line: &str) -> Option<String> {
    let mut words = line.split_whitespace();
    if words.next()? != "1" {
        return None;
    }
    let rest: Vec<&str> = words.collect();
    (rest.len() >= 14).then(|| rest[13..].join(" ").replace('\\', "/").to_lowercase())
}

/// Whether the library can resolve `name` the way LDraw searches: `parts/`, `parts/s/`, `p/`,
/// `p/48/`, `p/8/`, `models/` (the latter two folders are the high and low resolution primitives).
fn resolves(index: &HashSet<String>, name: &str) -> bool {
    ["parts/", "parts/s/", "p/", "p/48/", "p/8/", "models/"].iter().any(|prefix| index.contains(&format!("{prefix}{name}")))
}

/// Reads every part and primitive and returns how many files were read and the references that
/// resolve to nothing, as (file, referenced name).
pub fn scan_references(ldraw: &Path) -> (usize, Vec<(String, String)>) {
    let mut index = HashSet::new();
    for sub in ["parts", "p"] {
        index_files(ldraw, &ldraw.join(sub), &mut index);
    }
    let mut broken = Vec::new();
    let mut scanned = 0;
    let mut files: Vec<&String> = index.iter().filter(|f| f.ends_with(".dat")).collect();
    files.sort();
    for rel in files {
        // Textures and sub-parts are searched relative to `parts/`: the index keeps the real names.
        let Ok(text) = std::fs::read(ldraw.join(rel)) else { continue };
        scanned += 1;
        for line in String::from_utf8_lossy(&text).lines() {
            if let Some(name) = referenced_file(line) {
                if !resolves(&index, &name) {
                    broken.push((rel.clone(), name));
                }
            }
        }
    }
    (scanned, broken)
}

pub fn library_checks(ldraw: &Path, deep: bool, offline: bool) -> Vec<Check> {
    let mut out = Vec::new();
    if !is_library(ldraw) {
        let missing: Vec<&str> = ["LDConfig.ldr", "parts", "p"].into_iter().filter(|n| !ldraw.join(n).exists()).collect();
        out.push(check(Level::Fail, "library", format!("{} is not an LDraw library: {} missing", ldraw.display(), missing.join(", "))));
        return out;
    }
    let parts = count_files(&ldraw.join("parts"), "dat");
    let prims = count_files(&ldraw.join("p"), "dat");
    let level = if parts < 1000 { Level::Warn } else { Level::Ok };
    out.push(check(level, "library", format!("{} ({parts} parts, {prims} primitives{})", ldraw.display(), if parts < 1000 { ": very few parts, is this a complete library?" } else { "" })));
    let installed = ldraw_setup::installed_release(ldraw);
    let label = installed.as_deref().map(ldraw_setup::release_label);
    if offline {
        out.push(check(Level::Ok, "release", label.unwrap_or_else(|| "unknown (not installed by Tessera)".into())));
    } else {
        match ldraw_setup::fetch_releases() {
            Ok(releases) => {
                let latest = releases.last().map(|c| ldraw_setup::release_label(c)).unwrap_or_default();
                match (ldraw_setup::plan(installed.as_deref(), &releases), label) {
                    (ldraw_setup::Plan::UpToDate, l) => out.push(check(Level::Ok, "release", format!("{} (latest)", l.unwrap_or(latest)))),
                    (_, Some(l)) => out.push(check(Level::Warn, "release", format!("{l}, latest is {latest}: Help > LDraw library to update"))),
                    (_, None) => out.push(check(Level::Warn, "release", format!("unknown, latest is {latest}"))),
                }
            }
            Err(e) => out.push(check(Level::Warn, "release", format!("cannot look for the latest release: {e}"))),
        }
    }
    if deep {
        let (scanned, broken) = scan_references(ldraw);
        if broken.is_empty() {
            out.push(check(Level::Ok, "references", format!("{scanned} files read, every reference resolves")));
        } else {
            // A few are flaws of the official release itself (2026-10 has two): a warning. Many mean
            // a damaged or incomplete copy: a failure.
            let level = if broken.len() <= MAX_UPSTREAM_BROKEN { Level::Warn } else { Level::Fail };
            let advice = if level == Level::Warn {
                "a few are flaws of the official release itself: harmless unless a model uses these parts"
            } else {
                "that many means a damaged or incomplete copy: reinstall it (Help > LDraw library)"
            };
            let mut c = check(level, "references", format!("{} broken in {scanned} files; {advice}", broken.len()));
            c.more = broken.iter().take(MAX_LISTED).map(|(f, r)| format!("{f} -> {r}")).collect();
            if broken.len() > MAX_LISTED {
                c.more.push(format!("... and {} more", broken.len() - MAX_LISTED));
            }
            out.push(c);
        }
    } else {
        out.push(check(Level::Ok, "references", "not checked (use --deep: reads every part, takes a few seconds)"));
    }
    out
}

fn writable(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let probe = dir.join(".tessera-write-test");
    std::fs::write(&probe, b"x").map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

pub fn config_checks() -> Vec<Check> {
    let mut out = Vec::new();
    match config_dir() {
        Some(dir) => {
            match writable(&dir) {
                Ok(()) => out.push(check(Level::Ok, "config folder", dir.display().to_string())),
                Err(e) => out.push(check(Level::Fail, "config folder", format!("{} is not writable: {e}", dir.display()))),
            }
            let file = dir.join("settings.txt");
            match std::fs::read_to_string(&file) {
                Ok(text) => {
                    let s = Settings::parse(&text);
                    let bad = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.contains('=')).count();
                    out.push(check(if bad > 0 { Level::Warn } else { Level::Ok }, "settings.txt", if bad > 0 { format!("{bad} unreadable line(s) ignored") } else { format!("readable, library: {}", s.ldraw_dir.map(|d| d.display().to_string()).unwrap_or_else(|| "automatic".into())) }));
                }
                Err(_) => out.push(check(Level::Ok, "settings.txt", "none yet (defaults)")),
            }
            let layouts = std::fs::read_dir(&dir).map(|d| d.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("layout-")).count()).unwrap_or(0);
            out.push(check(Level::Ok, "layouts", format!("{layouts} saved")));
        }
        None => out.push(check(Level::Fail, "config folder", "no folder found (HOME / APPDATA not set): nothing can be kept between runs")),
    }
    if let Some(dir) = data_dir() {
        out.push(check(Level::Ok, "data folder", dir.display().to_string()));
    }
    out
}

/// Free space on the volume of `path`, in bytes (unix `df`; unknown elsewhere).
fn free_space(path: &Path) -> Option<u64> {
    let mut probe: PathBuf = path.to_path_buf();
    while !probe.exists() && probe.pop() {}
    let out = std::process::Command::new("df").args(["-Pk"]).arg(&probe).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let kb: u64 = text.lines().nth(1)?.split_whitespace().nth(3)?.parse().ok()?;
    Some(kb * 1024)
}

/// How many other Tessera windows are open (each one takes GPU time and skews FPS).
fn other_instances() -> Option<usize> {
    let out = std::process::Command::new("ps").args(["-A", "-o", "pid=,comm="]).output().ok()?;
    let me = std::process::id().to_string();
    Some(String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.trim().split_once(' ')).filter(|(pid, comm)| *pid != me && comm.trim().rsplit('/').next() == Some("tessera-studio")).count())
}

fn gpu_check() -> Check {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) {
        Ok(adapter) => {
            let info = adapter.get_info();
            check(Level::Ok, "gpu", format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type))
        }
        Err(e) => check(Level::Fail, "gpu", format!("no usable graphics adapter: {e}")),
    }
}

pub fn system_checks() -> Vec<Check> {
    let mut out = vec![check(Level::Ok, "tessera", format!("v{} on {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH))];
    out.push(gpu_check());
    let curl = std::process::Command::new(if cfg!(target_os = "windows") { "curl.exe" } else { "curl" }).arg("--version").output();
    out.push(match curl {
        Ok(o) if o.status.success() => check(Level::Ok, "curl", String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").to_string()),
        _ => check(Level::Warn, "curl", "not found: the library cannot be downloaded from Tessera (choose an existing folder instead)"),
    });
    if let Some(dir) = data_dir() {
        match free_space(&dir) {
            Some(b) if b < 1 << 30 => out.push(check(Level::Warn, "disk space", format!("{} MB free: the complete library needs about 800 MB", b >> 20))),
            Some(b) => out.push(check(Level::Ok, "disk space", format!("{} MB free", b >> 20))),
            None => {}
        }
    }
    match other_instances() {
        Some(0) | None => out.push(check(Level::Ok, "other windows", "none")),
        Some(n) => out.push(check(Level::Warn, "other windows", format!("{n} other Tessera process(es) running: they share the GPU and lower the FPS"))),
    }
    out
}

pub fn render(checks: &[Check], color: bool) -> String {
    use crate::term::{paint, Color};
    let mut out = String::new();
    for c in checks {
        let tag = match c.level {
            Level::Ok => paint(color, Color::Green, "  ok "),
            Level::Warn => paint(color, Color::Yellow, " warn"),
            Level::Fail => paint(color, Color::Red, " FAIL"),
        };
        let detail = match c.level {
            Level::Ok => c.detail.clone(),
            Level::Warn => paint(color, Color::Yellow, &c.detail),
            Level::Fail => paint(color, Color::Red, &c.detail),
        };
        out.push_str(&format!("[{tag}] {} {detail}\n", paint(color, Color::Cyan, &format!("{:<14}", c.name))));
        for line in &c.more {
            out.push_str(&format!("{:>22}{}\n", "", paint(color, Color::Dim, line)));
        }
    }
    let (w, f) = (checks.iter().filter(|c| c.level == Level::Warn).count(), checks.iter().filter(|c| c.level == Level::Fail).count());
    let summary = format!("{} checks, {w} warning(s), {f} failure(s)", checks.len());
    let summary_color = if f > 0 { Color::Red } else if w > 0 { Color::Yellow } else { Color::Green };
    out.push_str(&paint(color, summary_color, &summary));
    out.push('\n');
    out
}

pub fn run(args: &[String]) -> Result<(), String> {
    let (deep, offline) = (args.iter().any(|a| a == "--deep"), args.iter().any(|a| a == "--offline"));
    let mut checks = system_checks();
    checks.extend(config_checks());
    match find_ldraw(opt(args, "--ldraw")) {
        Ok(dir) => checks.extend(library_checks(&dir, deep, offline)),
        Err(e) => checks.push(check(Level::Fail, "library", e.to_string())),
    }
    print!("{}", render(&checks, crate::term::use_color()));
    if checks.iter().any(|c| c.level == Level::Fail) {
        Err("some checks failed".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tessera-doctor-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for (path, body) in files {
            let p = d.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        d
    }

    const REF: &str = "1 16 0 0 0 1 0 0 0 1 0 0 0 1 ";

    #[test]
    fn references_are_read_whatever_the_case_and_separator() {
        assert_eq!(referenced_file(&format!("{REF}S\\3001S01.DAT")).as_deref(), Some("s/3001s01.dat"));
        assert_eq!(referenced_file("0 comment"), None);
        assert_eq!(referenced_file("3 16 0 0 0 1 0 0 0 1 0"), None);
        assert_eq!(referenced_file(&format!("{REF}my part.dat")).as_deref(), Some("my part.dat"));
    }

    #[test]
    fn a_good_library_passes_and_a_broken_reference_is_found() {
        let good = lib("good", &[("LDConfig.ldr", "0"), ("parts/3001.dat", &format!("{REF}stud.dat\n{REF}s\\3001s01.dat\n")), ("parts/s/3001s01.dat", "0 sub"), ("p/stud.dat", "0 stud")]);
        let (n, broken) = scan_references(&good);
        assert_eq!((n, broken.len()), (3, 0));
        let bad = lib("bad", &[("LDConfig.ldr", "0"), ("parts/3001.dat", &format!("{REF}nothere.dat\n")), ("p/stud.dat", "0")]);
        let (_, broken) = scan_references(&bad);
        assert_eq!(broken, vec![("parts/3001.dat".to_string(), "nothere.dat".to_string())]);
        let checks = library_checks(&bad, true, true);
        // One broken reference is an upstream blemish (a warning); a copy with many is damaged.
        assert!(checks.iter().any(|c| c.name == "references" && c.level == Level::Warn));
        let many: Vec<(String, String)> = (0..30).map(|i| (format!("parts/{i}.dat"), format!("missing{i}.dat"))).collect();
        let files: Vec<(String, String)> = many.iter().map(|(f, r)| (f.clone(), format!("{REF}{r}\n"))).chain([("LDConfig.ldr".to_string(), "0".to_string()), ("p/stud.dat".to_string(), "0".to_string())]).collect();
        let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let damaged = lib("damaged", &refs);
        assert!(library_checks(&damaged, true, true).iter().any(|c| c.name == "references" && c.level == Level::Fail));
        let _ = std::fs::remove_dir_all(damaged);
        for d in [good, bad] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn something_that_is_not_a_library_fails_clearly() {
        let d = lib("nolib", &[("readme.txt", "x")]);
        let checks = library_checks(&d, false, true);
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].level, Level::Fail);
        assert!(checks[0].detail.contains("LDConfig.ldr"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_report_counts_warnings_and_failures() {
        let checks = [check(Level::Ok, "a", "x"), check(Level::Warn, "b", "y"), check(Level::Fail, "c", "z")];
        let text = render(&checks, false);
        assert!(render(&checks, true).contains("\x1b[31;1m"));
        assert!(text.contains("3 checks, 1 warning(s), 1 failure(s)"));
    }
}

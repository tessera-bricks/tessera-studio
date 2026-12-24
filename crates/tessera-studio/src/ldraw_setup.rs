//! Getting and keeping the LDraw library (desktop only; the browser build reads it from the server).
//!
//! * The library is downloaded from library.ldraw.org into Tessera's own data folder
//!   ([`install_dir`]) and is **never** part of the repository.
//! * `complete.zip` is the whole library; each release also has a zip of just the files it changed
//!   (`lcad2610.zip` for 2026-10). Tessera writes a marker file (`.tessera-release`) when it
//!   installs, because `LDConfig.ldr` does not say which release a library is.
//! * Updates apply the missing release zips in order when there are only a few, otherwise the
//!   complete archive is fetched again. A folder the user chose is only ever *updated in place*;
//!   a full (re)install always goes to Tessera's own folder and never deletes anything else.
//!
//! Downloads run on a thread ([`Job`]); the window polls [`Job::snapshot`].

use crate::library::is_library;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The addresses come from [`crate::links`] (the built-in ones, or those of the published `version.json`).
pub fn site() -> String {
    crate::links::get().ldraw_site
}
const MARKER: &str = ".tessera-release";
/// More missing releases than this and the complete archive is the better download.
const MAX_INCREMENTAL: usize = 6;

/// Tessera's own copy of the library: `<data folder>/ldraw`.
pub fn install_dir() -> Option<PathBuf> {
    crate::config::data_dir().map(|d| d.join("ldraw"))
}

fn release_zip_url(code: &str) -> String {
    crate::links::get().release_zip(code)
}

/// Downloads from the first address of `urls` that answers.
fn download_any(urls: &[String], path: &Path, item: &str, shared: &Arc<Mutex<Progress>>, cancel: &AtomicBool) -> Result<(), String> {
    let mut last = "no address to download from".to_string();
    for url in urls {
        match download(url, path, item, shared, cancel) {
            Ok(()) => return Ok(()),
            Err(e) if cancel.load(Ordering::Relaxed) => return Err(e),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Order of release codes: `YYNN`, where 90-99 are 1990-1999 (`9906` comes before `0001`).
fn rank(code: &str) -> u32 {
    let n: u32 = code.parse().unwrap_or(0);
    let (yy, nn) = (n / 100, n % 100);
    (if yy >= 90 { 1900 + yy } else { 2000 + yy }) * 100 + nn
}

/// `2610` -> `2026-10`, `9906` -> `1999-06`.
pub fn release_label(code: &str) -> String {
    if code.len() == 4 && code.bytes().all(|b| b.is_ascii_digit()) {
        let century = if code[..2].parse::<u32>().unwrap_or(0) >= 90 { "19" } else { "20" };
        format!("{century}{}-{}", &code[..2], &code[2..])
    } else {
        code.to_string()
    }
}

/// The release Tessera installed or updated to (`2610`), if it wrote a marker.
pub fn installed_release(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(MARKER)).ok()?;
    let code = text.trim();
    (code.len() == 4 && code.bytes().all(|b| b.is_ascii_digit())).then(|| code.to_string())
}

/// A short name of the library's version for the user: the release Tessera installed (`2026-10`), else the date in the
/// header of `LDConfig.ldr` (`0 !LDRAW_ORG Configuration UPDATE 2026-05-29`), else `None`.
pub fn library_version(dir: &Path) -> Option<String> {
    if let Some(code) = installed_release(dir) {
        return Some(release_label(&code));
    }
    let text = std::fs::read_to_string(dir.join("LDConfig.ldr")).ok()?;
    text.lines().take(12).find_map(|l| l.split_once("UPDATE").map(|(_, d)| d.trim().to_string())).filter(|d| !d.is_empty())
}

/// Where the previous copy of the library at `dir` is kept (`ldraw` -> `ldraw.bak`).
pub fn backup_dir(dir: &Path) -> PathBuf {
    let mut name = dir.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".bak");
    dir.with_file_name(name)
}

/// Puts the library at `dir` and its backup in each other's place: the previous version comes back, and the one undone becomes
/// the backup (calling it again redoes it). Errors when there is no backup.
pub fn rollback(dir: &Path) -> Result<(), String> {
    let bak = backup_dir(dir);
    if !bak.is_dir() {
        return Err(format!("no previous version ({} does not exist)", bak.display()));
    }
    let swap = dir.with_file_name(format!("{}.swap", dir.file_name().and_then(|n| n.to_str()).unwrap_or("ldraw")));
    let _ = std::fs::remove_dir_all(&swap);
    let step = |from: &Path, to: &Path| std::fs::rename(from, to).map_err(|e| format!("{} -> {}: {e}", from.display(), to.display()));
    step(dir, &swap)?;
    if let Err(e) = step(&bak, dir) {
        let _ = std::fs::rename(&swap, dir);
        return Err(e);
    }
    step(&swap, &bak)
}

/// A copy of the folder `from` at `to` (replacing it), for the backup of a library updated in place.
fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(to);
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?.flatten() {
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
        }
    }
    Ok(())
}

fn write_release(dir: &Path, code: &str) {
    let _ = std::fs::write(dir.join(MARKER), format!("{code}\n"));
}

/// Release codes (`0001` ... `2610`, oldest first) found in the updates page.
pub fn parse_releases(html: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find("updates/lcad") {
        rest = &rest[i + "updates/lcad".len()..];
        let code: String = rest.chars().take(4).collect();
        if code.len() == 4 && code.bytes().all(|b| b.is_ascii_digit()) && rest[4..].starts_with(".zip") && !out.contains(&code) {
            out.push(code);
        }
    }
    out.sort_by_key(|c| rank(c));
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    UpToDate,
    /// The release zips to apply, in order.
    Incremental(Vec<String>),
    Complete,
}

/// What to download to go from `installed` to the latest of `releases` (oldest first).
pub fn plan(installed: Option<&str>, releases: &[String]) -> Plan {
    let Some(latest) = releases.last() else { return Plan::UpToDate };
    let Some(installed) = installed else { return Plan::Complete };
    if rank(installed) >= rank(latest) {
        return Plan::UpToDate;
    }
    let missing: Vec<String> = releases.iter().filter(|r| rank(r) > rank(installed)).cloned().collect();
    if missing.len() <= MAX_INCREMENTAL {
        Plan::Incremental(missing)
    } else {
        Plan::Complete
    }
}

/// The system's `curl` (macOS, Linux and Windows 10+ ship it): no TLS code in Tessera, and nothing
/// extra to build for each platform.
fn curl() -> std::process::Command {
    let mut c = std::process::Command::new(if cfg!(target_os = "windows") { "curl.exe" } else { "curl" });
    c.args(["--fail", "--silent", "--show-error", "--location", "--user-agent", "Tessera (LDraw library setup)"]);
    c.stdin(std::process::Stdio::null());
    c
}

fn curl_error(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound {
        "curl was not found: install it, or download the library by hand (library.ldraw.org) and choose its folder".to_string()
    } else {
        e.to_string()
    }
}

/// Every release published so far, oldest first.
pub fn fetch_releases() -> Result<Vec<String>, String> {
    let page = crate::links::get().ldraw_updates_page;
    let out = curl().args(["--max-time", "30", &page]).output().map_err(curl_error)?;
    if !out.status.success() {
        return Err(format!("{page}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let list = parse_releases(&String::from_utf8_lossy(&out.stdout));
    if list.is_empty() {
        return Err("no release found on the LDraw.org updates page".into());
    }
    Ok(list)
}

/// The size of `url` in bytes, if the server says (the last `Content-Length` after redirects).
fn remote_size(url: &str) -> u64 {
    let Ok(out) = curl().args(["--head", "--max-time", "20", url]).output() else { return 0 };
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse().ok())).next_back().unwrap_or(0)
}

/// Extracts the `ldraw/` folder of a library archive into `dest` (without that top folder),
/// replacing files that exist. Entries that would leave `dest` are skipped. Returns how many
/// files were written.
pub fn extract_zip(zip_path: &Path, dest: &Path, cancel: &AtomicBool, progress: impl FnMut(usize, usize)) -> Result<usize, String> {
    extract_under(zip_path, Some("ldraw"), dest, cancel, progress)
}

/// [`extract_zip`] for the entries under the folder `top`, or for all of them (the unofficial
/// archive has `parts/` and `p/` at its root).
fn extract_under(zip_path: &Path, top: Option<&str>, dest: &Path, cancel: &AtomicBool, mut progress: impl FnMut(usize, usize)) -> Result<usize, String> {
    let file = std::fs::File::open(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let total = archive.len();
    let mut written = 0;
    for i in 0..total {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = entry.enclosed_name() else { continue };
        let mut parts = name.components();
        if let Some(top) = top {
            match parts.next() {
                Some(c) if c.as_os_str().eq_ignore_ascii_case(top) => {}
                _ => continue,
            }
        }
        let relative: PathBuf = parts.collect();
        if relative.as_os_str().is_empty() || entry.is_dir() {
            continue;
        }
        let target = dest.join(&relative);
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let mut out = std::fs::File::create(&target).map_err(|e| format!("{}: {e}", target.display()))?;
        std::io::copy(&mut entry, &mut out).map_err(|e| format!("{}: {e}", target.display()))?;
        written += 1;
        if i % 200 == 0 {
            progress(i, total);
        }
    }
    progress(total, total);
    Ok(written)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    Idle,
    Checking,
    Downloading,
    Extracting,
    Verifying,
    Done,
    Cancelled,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct Progress {
    pub stage: Stage,
    /// What is being fetched (`complete.zip`, `lcad2610.zip`).
    pub item: String,
    pub done: u64,
    pub total: u64,
    pub started: Instant,
    /// The release being installed (`2610`), once known.
    pub release: Option<String>,
    /// The folder the library ends up in, when [`Stage::Done`].
    pub installed: Option<PathBuf>,
}

impl Progress {
    fn new() -> Progress {
        Progress { stage: Stage::Checking, item: String::new(), done: 0, total: 0, started: Instant::now(), release: None, installed: None }
    }

    /// Bytes per second since the download began.
    pub fn speed(&self) -> f64 {
        self.done as f64 / self.started.elapsed().as_secs_f64().max(0.001)
    }

    pub fn finished(&self) -> bool {
        matches!(self.stage, Stage::Done | Stage::Cancelled | Stage::Failed(_))
    }
}

/// A download or update running on its own thread.
pub struct Job {
    shared: Arc<Mutex<Progress>>,
    cancel: Arc<AtomicBool>,
}

impl Job {
    pub fn snapshot(&self) -> Progress {
        self.shared.lock().map(|p| p.clone()).unwrap_or_else(|_| Progress::new())
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    fn spawn(work: impl FnOnce(&Arc<Mutex<Progress>>, &AtomicBool) -> Result<PathBuf, String> + Send + 'static) -> Job {
        let shared = Arc::new(Mutex::new(Progress::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let (s, c) = (shared.clone(), cancel.clone());
        std::thread::spawn(move || {
            let result = work(&s, &c);
            if let Ok(mut p) = s.lock() {
                match result {
                    Ok(dir) => {
                        p.stage = Stage::Done;
                        p.installed = Some(dir);
                    }
                    Err(e) if c.load(Ordering::Relaxed) => {
                        let _ = e;
                        p.stage = Stage::Cancelled;
                    }
                    Err(e) => p.stage = Stage::Failed(e),
                }
            }
        });
        Job { shared, cancel }
    }

    /// Downloads the complete library into Tessera's own folder (replacing a previous copy there).
    pub fn install() -> Job {
        Job::spawn(install_complete)
    }

    /// Downloads the parts not yet published into `dir/Unofficial`, replacing a previous copy.
    pub fn unofficial(dir: PathBuf) -> Job {
        Job::spawn(move |shared, cancel| install_unofficial(&dir, shared, cancel))
    }

    /// Brings the library in `dir` (which has a release marker) up to date: the missing release zips,
    /// or a complete install into Tessera's own folder when they are too many or the release is unknown.
    pub fn update(dir: PathBuf) -> Job {
        Job::spawn(move |shared, cancel| {
            let releases = fetch_releases()?;
            match plan(installed_release(&dir).as_deref(), &releases) {
                Plan::UpToDate => Ok(dir),
                Plan::Incremental(missing) => update_in_place(&dir, &missing, shared, cancel),
                Plan::Complete => install_complete(shared, cancel),
            }
        })
    }
}

fn set(shared: &Arc<Mutex<Progress>>, f: impl FnOnce(&mut Progress)) {
    if let Ok(mut p) = shared.lock() {
        f(&mut p);
    }
}

/// Downloads `url` into `path`, reporting progress by the size of the file; a partial file is
/// removed on failure or cancel.
fn download(url: &str, path: &Path, item: &str, shared: &Arc<Mutex<Progress>>, cancel: &AtomicBool) -> Result<(), String> {
    set(shared, |p| {
        p.stage = Stage::Downloading;
        p.item = item.to_string();
        p.done = 0;
        p.total = 0;
        p.started = Instant::now();
    });
    let total = remote_size(url);
    set(shared, |p| p.total = total);
    let _ = std::fs::remove_file(path);
    let mut child = curl().args(["--retry", "2"]).arg("--output").arg(path).arg(url).stderr(std::process::Stdio::piped()).spawn().map_err(curl_error)?;
    let result = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            break Err("cancelled".to_string());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut err = String::new();
                if let Some(mut e) = child.stderr.take() {
                    let _ = e.read_to_string(&mut err);
                }
                break if status.success() { Ok(()) } else { Err(format!("{url}: {}", err.trim())) };
            }
            Ok(None) => {
                let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                set(shared, |p| p.done = size);
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(e) => break Err(e.to_string()),
        }
    };
    match &result {
        Ok(()) => {
            let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            set(shared, |p| {
                p.done = size;
                p.total = size;
            });
        }
        Err(_) => {
            let _ = std::fs::remove_file(path);
        }
    }
    result
}

fn install_complete(shared: &Arc<Mutex<Progress>>, cancel: &AtomicBool) -> Result<PathBuf, String> {
    crate::update::refresh_links();
    let dest = install_dir().ok_or("no folder to install into")?;
    let parent = dest.parent().ok_or("bad install folder")?.to_path_buf();
    std::fs::create_dir_all(&parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    set(shared, |p| p.stage = Stage::Checking);
    let release = fetch_releases().ok().and_then(|r| r.last().cloned());
    set(shared, |p| p.release = release.clone());
    let zip = parent.join("complete.zip.part");
    download_any(&crate::links::get().ldraw_complete_zip, &zip, "complete.zip", shared, cancel)?;
    set(shared, |p| p.stage = Stage::Extracting);
    let staging = parent.join("ldraw.new");
    let _ = std::fs::remove_dir_all(&staging);
    let extracted = extract_zip(&zip, &staging, cancel, |done, total| set(shared, |p| {
        p.done = done as u64;
        p.total = total as u64;
    }));
    let _ = std::fs::remove_file(&zip);
    if let Err(e) = extracted {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    set(shared, |p| p.stage = Stage::Verifying);
    if !is_library(&staging) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err("the archive is not an LDraw library (LDConfig.ldr, parts/ or p/ missing)".into());
    }
    if let Some(code) = &release {
        write_release(&staging, code);
    }
    // the unofficial parts are not in the complete archive: they move on to the new copy
    let unofficial = dest.join("Unofficial");
    if unofficial.is_dir() {
        copy_dir(&unofficial, &staging.join("Unofficial"))?;
    }
    // Only Tessera's own folder is replaced, and the previous one stays as `ldraw.bak` (see `rollback`).
    let bak = backup_dir(&dest);
    if dest.exists() {
        let _ = std::fs::remove_dir_all(&bak);
        std::fs::rename(&dest, &bak).map_err(|e| format!("{}: {e}", dest.display()))?;
    }
    if let Err(e) = std::fs::rename(&staging, &dest) {
        let _ = std::fs::rename(&bak, &dest);
        return Err(format!("{}: {e}", dest.display()));
    }
    save_path(&dest)?;
    Ok(dest)
}

fn install_unofficial(dir: &Path, shared: &Arc<Mutex<Progress>>, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let zip = dir.join("ldrawunf.zip.part");
    download_any(&crate::links::get().ldraw_unofficial_zip, &zip, "ldrawunf.zip", shared, cancel)?;
    set(shared, |p| p.stage = Stage::Extracting);
    let staging = dir.join("Unofficial.new");
    let _ = std::fs::remove_dir_all(&staging);
    let extracted = extract_under(&zip, None, &staging, cancel, |done, total| set(shared, |p| {
        p.done = done as u64;
        p.total = total as u64;
    }));
    let _ = std::fs::remove_file(&zip);
    let checked = extracted.and_then(|_| staging.join("parts").is_dir().then_some(()).ok_or_else(|| "the archive has no parts/ folder".into()));
    if let Err(e) = checked {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    let dest = dir.join("Unofficial");
    if dest.exists() {
        std::fs::remove_dir_all(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    }
    std::fs::rename(&staging, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(dir.to_path_buf())
}

fn update_in_place(dir: &Path, missing: &[String], shared: &Arc<Mutex<Progress>>, cancel: &AtomicBool) -> Result<PathBuf, String> {
    apply_releases(dir, missing, shared, cancel, |code| {
        let zip = std::env::temp_dir().join(format!("tessera-lcad{code}.zip.part"));
        download(&release_zip_url(code), &zip, &format!("lcad{code}.zip"), shared, cancel)?;
        Ok(zip)
    })
}

/// Unpacks the zip `fetch` gives for each release over the library in `dir`. The library as it was is kept as
/// `<folder>.bak` (`rollback`); when a release fails or is cancelled, it is put back.
fn apply_releases(dir: &Path, missing: &[String], shared: &Arc<Mutex<Progress>>, cancel: &AtomicBool, mut fetch: impl FnMut(&str) -> Result<PathBuf, String>) -> Result<PathBuf, String> {
    if missing.is_empty() {
        return Ok(dir.to_path_buf());
    }
    copy_dir(dir, &backup_dir(dir))?;
    let mut apply = || -> Result<(), String> {
        for code in missing {
            set(shared, |p| p.release = Some(code.clone()));
            let zip = fetch(code)?;
            set(shared, |p| p.stage = Stage::Extracting);
            let result = extract_zip(&zip, dir, cancel, |_, _| {});
            let _ = std::fs::remove_file(&zip);
            result?;
            write_release(dir, code);
        }
        set(shared, |p| p.stage = Stage::Verifying);
        if !is_library(dir) {
            return Err("the library is no longer valid after the update".into());
        }
        Ok(())
    };
    match apply() {
        Ok(()) => Ok(dir.to_path_buf()),
        Err(e) => {
            // the half-updated folder leaves first, so that a failure here loses nothing
            rollback(dir).map_err(|r| format!("{e} (and the previous version could not be put back: {r})"))?;
            let _ = std::fs::remove_dir_all(backup_dir(dir));
            Err(e)
        }
    }
}

/// Remembers `dir` as the library folder in the preferences.
pub fn save_path(dir: &Path) -> Result<(), String> {
    let mut s = crate::config::Settings::load();
    s.ldraw_dir = Some(dir.to_path_buf());
    s.save()
}

/// Opens a folder in the file manager.
pub fn open_path(path: &Path) {
    open_with(&path.to_string_lossy());
}

/// Opens a web page in the browser.
pub fn open_url(url: &str) {
    open_with(url);
}

fn open_with(target: &str) {
    let result = if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(target).spawn()
    } else if cfg!(target_os = "windows") {
        std::process::Command::new("cmd").args(["/C", "start", "", target]).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(target).spawn()
    };
    if let Err(e) = result {
        eprintln!("tessera: cannot open {target}: {e}");
    }
}

/// A byte count as `147 Mo` / `1,0 Mo`-style text.
pub fn format_bytes(n: u64) -> String {
    if n >= 1 << 30 {
        format!("{:.1} Go", n as f64 / (1u64 << 30) as f64)
    } else if n >= 1 << 20 {
        format!("{:.0} Mo", n as f64 / (1u64 << 20) as f64)
    } else {
        format!("{:.0} Ko", n as f64 / 1024.0)
    }
}

/// Prints the progress of a job until it ends.
fn follow(job: Job) -> Result<(), String> {
    let mut last = String::new();
    loop {
        let p = job.snapshot();
        let line = match &p.stage {
            Stage::Downloading => format!("downloading {}  {} / {}  {}/s", p.item, format_bytes(p.done), format_bytes(p.total), format_bytes(p.speed() as u64)),
            Stage::Extracting => format!("extracting {} / {}", p.done, p.total),
            other => format!("{other:?}"),
        };
        if line != last && (p.stage != Stage::Downloading || p.done % (8 << 20) < (1 << 20) || p.finished()) {
            println!("{line}");
            last = line;
        }
        match p.stage {
            Stage::Done => {
                let d = p.installed.unwrap_or_default();
                println!("done: {} (release {})", d.display(), installed_release(&d).map(|r| release_label(&r)).unwrap_or_else(|| "unknown".into()));
                return Ok(());
            }
            Stage::Cancelled => return Err("cancelled".into()),
            Stage::Failed(e) => return Err(e),
            _ => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }
}

/// `tessera-tools ldraw status | install | update | unofficial | rollback`: the same steps as the setup window, in the terminal.
pub fn run_cli(args: &[String]) -> Result<(), String> {
    let found = crate::library::find_ldraw(None).ok();
    match args.first().map(String::as_str) {
        Some("status") | None => {
            match &found {
                Some(d) => println!("library: {} (release {}){}", d.display(), library_version(d).unwrap_or_else(|| "unknown".into()), if backup_dir(d).is_dir() { format!("; previous version kept in {}", backup_dir(d).display()) } else { String::new() }),
                None => println!("library: not found (install folder: {})", install_dir().map(|d| d.display().to_string()).unwrap_or_default()),
            }
            match fetch_releases() {
                Ok(r) => println!("latest release: {}   plan: {:?}", r.last().map(|c| release_label(c)).unwrap_or_default(), plan(found.as_deref().and_then(installed_release).as_deref(), &r)),
                Err(e) => println!("latest release: unknown ({e})"),
            }
            Ok(())
        }
        Some(cmd @ ("install" | "update")) => {
            let job = if cmd == "install" {
                Job::install()
            } else {
                Job::update(found.ok_or("no library to update: run `tessera-tools ldraw install`")?)
            };
            follow(job)
        }
        Some("unofficial") => follow(Job::unofficial(found.ok_or("no library: run `tessera-tools ldraw install` first")?)),
        Some("rollback") => {
            let dir = found.ok_or("no library")?;
            rollback(&dir)?;
            println!("back to {} (the other version is now {})", library_version(&dir).unwrap_or_else(|| "unknown".into()), backup_dir(&dir).display());
            Ok(())
        }
        Some(other) => Err(format!("unknown ldraw command {other} (status | install | update | unofficial | rollback)")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn releases(codes: &[&str]) -> Vec<String> {
        codes.iter().map(|c| c.to_string()).collect()
    }

    #[test]
    fn release_codes_are_read_from_the_page_and_sorted() {
        let html = r#"<a href="https://library.ldraw.org/library/updates/lcad2610.zip">x</a>
            <a href="https://library.ldraw.org/library/updates/lcad2609.zip">x</a>
            <a href="https://library.ldraw.org/library/updates/complete.zip">x</a>
            <a href="https://library.ldraw.org/library/updates/lcad0001.zip">x</a>
            <a href="https://library.ldraw.org/library/updates/lcad2609.zip">again</a>
            <a href="https://library.ldraw.org/library/updates/lcad9906.zip">1999</a>
            <a href="https://library.ldraw.org/library/updates/lcad26.zip">bad</a>"#;
        assert_eq!(parse_releases(html), releases(&["9906", "0001", "2609", "2610"]));
        assert_eq!(release_label("9906"), "1999-06");
        assert_eq!(release_label("2610"), "2026-10");
        assert_eq!(release_label("0001"), "2000-01");
    }

    #[test]
    fn the_plan_picks_the_smallest_download() {
        let all = releases(&["2601", "2602", "2603", "2604", "2605", "2606", "2607", "2608", "2609", "2610"]);
        assert_eq!(plan(Some("2610"), &all), Plan::UpToDate);
        assert_eq!(plan(Some("2609"), &all), Plan::Incremental(releases(&["2610"])));
        assert_eq!(plan(Some("2607"), &all), Plan::Incremental(releases(&["2608", "2609", "2610"])));
        assert_eq!(plan(Some("2601"), &all), Plan::Complete);
        assert_eq!(plan(None, &all), Plan::Complete);
        assert_eq!(plan(Some("2610"), &[]), Plan::UpToDate);
        // 1999 is older than 2000, not newer than 2026.
        let old = releases(&["9906", "0001", "2610"]);
        assert_eq!(plan(Some("9906"), &old), Plan::Incremental(releases(&["0001", "2610"])));
        assert_eq!(plan(Some("2610"), &old), Plan::UpToDate);
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tessera-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn make_zip(path: &Path, files: &[(&str, &str)]) {
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, body) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(body.as_bytes()).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn extraction_strips_the_ldraw_folder_and_refuses_to_escape() {
        let dir = temp("extract");
        let zip = dir.join("a.zip");
        make_zip(&zip, &[("ldraw/LDConfig.ldr", "cfg"), ("ldraw/parts/3001.dat", "p"), ("ldraw/p/stud.dat", "s"), ("../evil.txt", "x"), ("other/readme.txt", "r")]);
        let dest = dir.join("out");
        let n = extract_zip(&zip, &dest, &AtomicBool::new(false), |_, _| {}).unwrap();
        assert_eq!(n, 3);
        assert!(is_library(&dest));
        assert!(!dir.join("evil.txt").exists() && !dest.join("readme.txt").exists());
        // An update overwrites in place.
        make_zip(&zip, &[("ldraw/parts/3001.dat", "new")]);
        extract_zip(&zip, &dest, &AtomicBool::new(false), |_, _| {}).unwrap();
        assert_eq!(std::fs::read_to_string(dest.join("parts/3001.dat")).unwrap(), "new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_backup_swaps_back_and_forth() {
        let root = temp("rollback");
        let (lib, bak) = (root.join("ldraw"), root.join("ldraw.bak"));
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::create_dir_all(&bak).unwrap();
        std::fs::write(lib.join(".tessera-release"), "2610\n").unwrap();
        std::fs::write(bak.join(".tessera-release"), "2601\n").unwrap();
        assert_eq!(backup_dir(&lib), bak);
        assert_eq!(library_version(&lib).as_deref(), Some("2026-10"));
        rollback(&lib).unwrap();
        assert_eq!(library_version(&lib).as_deref(), Some("2026-01"));
        rollback(&lib).unwrap();
        assert_eq!(library_version(&lib).as_deref(), Some("2026-10"), "calling it again redoes it");
        std::fs::remove_dir_all(&bak).unwrap();
        assert!(rollback(&lib).is_err(), "no backup, nothing to go back to");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_release_marker_round_trips_and_ignores_junk() {
        let dir = temp("marker");
        assert_eq!(installed_release(&dir), None);
        write_release(&dir, "2610");
        assert_eq!(installed_release(&dir).as_deref(), Some("2610"));
        std::fs::write(dir.join(MARKER), "hello").unwrap();
        assert_eq!(installed_release(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_update_gives_the_library_back() {
        let root = std::env::temp_dir().join(format!("tessera-update-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("ldraw");
        std::fs::create_dir_all(dir.join("parts")).unwrap();
        std::fs::create_dir_all(dir.join("p")).unwrap();
        std::fs::write(dir.join("LDConfig.ldr"), "cfg").unwrap();
        std::fs::write(dir.join("parts/3001.dat"), "old").unwrap();
        let missing = ["2601".to_string(), "2602".to_string()];
        let (shared, cancel) = (Arc::new(Mutex::new(Progress::new())), AtomicBool::new(false));
        let release = |code: &str| {
            let zip = root.join(format!("{code}.zip"));
            make_zip(&zip, &[("ldraw/parts/3001.dat", code)]);
            zip
        };
        // the second release cannot be fetched: the first one is undone too
        let failed = apply_releases(&dir, &missing, &shared, &cancel, |code| if code == "2601" { Ok(release(code)) } else { Err("no network".into()) });
        assert_eq!(failed.unwrap_err(), "no network");
        assert_eq!(std::fs::read_to_string(dir.join("parts/3001.dat")).unwrap(), "old");
        // all of them: applied, and the version before is the backup
        apply_releases(&dir, &missing, &shared, &cancel, |code| Ok(release(code))).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("parts/3001.dat")).unwrap(), "2602");
        assert_eq!(std::fs::read_to_string(backup_dir(&dir).join("parts/3001.dat")).unwrap(), "old");
        let _ = std::fs::remove_dir_all(&root);
    }
}

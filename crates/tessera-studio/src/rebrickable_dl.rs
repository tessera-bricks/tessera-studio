//! Downloads the Rebrickable catalogue files (`elements`, `colors`, `part_relationships`) into the data folder, on its
//! own thread, with `curl` as for the LDraw library. Rebrickable's conditions ask for at most one automated download a day:
//! the time of the last one is kept, and [`wait`] says how long is left. The addresses come from [`crate::links`].

use crate::links;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// One download a day at most.
const EVERY: u64 = 24 * 3600;
const STAMP: &str = "downloaded.txt";

#[derive(Debug, Clone)]
pub struct File {
    pub name: &'static str,
    /// The size announced by the server (0: unknown).
    pub total: u64,
    pub done: u64,
    pub finished: bool,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub files: Vec<File>,
    pub error: Option<String>,
    pub finished: bool,
}

pub struct Job {
    state: Arc<Mutex<State>>,
    cancel: Arc<AtomicBool>,
}

impl Job {
    pub fn snapshot(&self) -> State {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Where the files go.
pub fn folder() -> Option<PathBuf> {
    crate::config::data_dir().map(|d| d.join("rebrickable"))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// When the files were last downloaded (seconds since 1970).
pub fn last(dir: &Path) -> Option<u64> {
    std::fs::read_to_string(dir.join(STAMP)).ok()?.trim().parse().ok()
}

/// The files the download brings.
const FILES: [&str; 3] = ["elements.csv", "color_mappings.csv", "part_relationships.csv"];

/// How long to wait before the next download is allowed (`None`: now). A file that is missing (an older version of
/// Tessera brought other ones) is downloaded without waiting: the limit is for refreshing what is there.
pub fn wait(dir: &Path) -> Option<Duration> {
    if FILES.iter().any(|f| !dir.join(f).is_file()) && last(dir).is_some() {
        return None;
    }
    let left = (last(dir)? + EVERY).saturating_sub(now());
    (left > 0).then(|| Duration::from_secs(left))
}

fn curl() -> std::process::Command {
    let mut c = std::process::Command::new(if cfg!(target_os = "windows") { "curl.exe" } else { "curl" });
    c.args(["--fail", "--silent", "--show-error", "--location", "--user-agent", "Tessera (Rebrickable data)"]);
    c.stdin(std::process::Stdio::null());
    c
}

fn remote_size(url: &str) -> u64 {
    let Ok(out) = curl().args(["--head", "--max-time", "20", url]).output() else { return 0 };
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse().ok())).next_back().unwrap_or(0)
}

/// The text of a `.gz` file.
fn gunzip(from: &Path, to: &Path) -> Result<(), String> {
    let input = std::fs::File::open(from).map_err(|e| format!("{}: {e}", from.display()))?;
    let mut out = std::fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?;
    std::io::copy(&mut flate2::read::GzDecoder::new(input).take(2 << 30), &mut out).map_err(|e| format!("{}: {e}", from.display()))?;
    Ok(())
}

fn set(state: &Arc<Mutex<State>>, edit: impl FnOnce(&mut State)) {
    if let Ok(mut s) = state.lock() {
        edit(&mut s);
    }
}

/// Starts the download; the time limit is the caller's to check ([`wait`]).
pub fn start() -> Result<Job, String> {
    let dir = folder().ok_or("no folder to install into")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let l = links::get();
    let list = [("elements.csv", l.rebrickable_elements), ("color_mappings.csv", l.rebrickable_color_mappings), ("part_relationships.csv", l.rebrickable_part_relationships)];
    let state = Arc::new(Mutex::new(State { files: list.iter().map(|(n, _)| File { name: n, total: 0, done: 0, finished: false }).collect(), ..Default::default() }));
    let cancel = Arc::new(AtomicBool::new(false));
    let (st, ca) = (state.clone(), cancel.clone());
    std::thread::Builder::new().name("tessera-rebrickable".into()).spawn(move || {
        let result = run(&dir, &list, &st, &ca);
        if let Err(e) = &result {
            // nothing half-written stays
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for f in entries.flatten().filter(|f| f.path().extension().is_some_and(|x| x == "part" || x == "gz")) {
                    let _ = std::fs::remove_file(f.path());
                }
            }
            if !ca.load(Ordering::Relaxed) {
                set(&st, |s| s.error = Some(e.clone()));
            }
        }
        set(&st, |s| s.finished = true);
    }).map_err(|e| e.to_string())?;
    Ok(Job { state, cancel })
}

fn run(dir: &Path, list: &[(&'static str, String)], state: &Arc<Mutex<State>>, cancel: &AtomicBool) -> Result<(), String> {
    for (i, (name, url)) in list.iter().enumerate() {
        let total = remote_size(url);
        set(state, |s| s.files[i].total = total);
        let gz = dir.join(format!("{name}.gz.part"));
        let mut child = curl().args(["--max-time", "600", "--output"]).arg(&gz).arg(url).stderr(std::process::Stdio::piped()).spawn().map_err(|e| e.to_string())?;
        let status = loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("cancelled".into());
            }
            let done = std::fs::metadata(&gz).map_or(0, |m| m.len());
            set(state, |s| s.files[i].done = done);
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break status;
            }
            std::thread::sleep(Duration::from_millis(150));
        };
        if !status.success() {
            let mut why = String::new();
            if let Some(mut e) = child.stderr.take() {
                let _ = e.read_to_string(&mut why);
            }
            return Err(format!("{url}: {}", why.trim()));
        }
        let csv = dir.join(format!("{name}.part"));
        gunzip(&gz, &csv)?;
        let _ = std::fs::remove_file(&gz);
        std::fs::rename(&csv, dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
        set(state, |s| {
            s.files[i].finished = true;
            s.files[i].done = s.files[i].total.max(s.files[i].done);
        });
    }
    std::fs::write(dir.join(STAMP), now().to_string()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_gz_file_is_unpacked() {
        let dir = std::env::temp_dir().join(format!("tessera-rb-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(b"element_id,part_num\n1,3001\n").unwrap();
        std::fs::write(dir.join("a.csv.gz"), enc.finish().unwrap()).unwrap();
        gunzip(&dir.join("a.csv.gz"), &dir.join("a.csv")).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("a.csv")).unwrap(), "element_id,part_num\n1,3001\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_download_waits_a_day() {
        let dir = std::env::temp_dir().join(format!("tessera-rb-wait-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(wait(&dir), None);
        for f in FILES {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        std::fs::write(dir.join(STAMP), now().to_string()).unwrap();
        assert!(wait(&dir).unwrap() > Duration::from_secs(23 * 3600));
        std::fs::write(dir.join(STAMP), (now() - EVERY - 5).to_string()).unwrap();
        assert_eq!(wait(&dir), None);
        std::fs::write(dir.join(STAMP), now().to_string()).unwrap();
        std::fs::remove_file(dir.join("color_mappings.csv")).unwrap();
        assert_eq!(wait(&dir), None, "a missing file is fetched at once");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

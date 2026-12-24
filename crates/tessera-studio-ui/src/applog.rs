//! The log files of the desktop application: `tessera.log` (the application) and `mcp.log` (what an assistant asked). Each
//! holds at most [`MAX_BYTES`], with [`KEPT`] older ones beside it. A line never holds the MCP token, and the user's folder
//! is written `~`. In the browser the lines go to the console.

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
pub const KEPT: usize = 3;

/// Which of the two files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Log {
    App,
    Mcp,
}

impl Log {
    pub fn file_name(self) -> &'static str {
        match self {
            Log::App => "tessera.log",
            Log::Mcp => "mcp.log",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Error,
    Warn,
    Info,
    Debug,
}

impl Level {
    pub fn tag(self) -> &'static str {
        match self {
            Level::Error => "ERROR",
            Level::Warn => "WARN",
            Level::Info => "INFO",
            Level::Debug => "DEBUG",
        }
    }

    /// The level a line of a log file was written at.
    pub fn of_line(line: &str) -> Option<Level> {
        let word = line.split_whitespace().nth(2)?;
        [Level::Error, Level::Warn, Level::Info, Level::Debug].into_iter().find(|l| l.tag() == word)
    }
}

pub fn error(line: &str) {
    write(Log::App, Level::Error, line);
}

pub fn warn(line: &str) {
    write(Log::App, Level::Warn, line);
}

pub fn info(line: &str) {
    write(Log::App, Level::Info, line);
}

/// Kept only when the application was started with `--verbose`.
pub fn debug(line: &str) {
    write(Log::App, Level::Debug, line);
}

/// `line` without what must not be kept: tokens, and the path of the user's folder.
pub fn scrub(line: &str, home: Option<&str>) -> String {
    let mut out = line.replace(['\n', '\r'], " ");
    if let Some(home) = home.filter(|h| h.len() > 1) {
        out = out.replace(home, "~");
    }
    // a token is a long run of hexadecimal digits, whatever surrounds it
    let mut kept = String::with_capacity(out.len());
    let mut run = String::new();
    for c in out.chars().chain(std::iter::once('\0')) {
        if c.is_ascii_hexdigit() {
            run.push(c);
            continue;
        }
        kept.push_str(if run.len() >= 32 { "…" } else { &run });
        run.clear();
        if c != '\0' {
            kept.push(c);
        }
    }
    kept
}

#[cfg(target_arch = "wasm32")]
pub fn write(_log: Log, level: Level, line: &str) {
    if level <= Level::Info {
        crate::platform::log(&format!("{} {line}", level.tag()));
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use std::io::Write as _;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};

    static DIR: OnceLock<PathBuf> = OnceLock::new();
    static VERBOSE: AtomicBool = AtomicBool::new(false);
    static WRITING: Mutex<()> = Mutex::new(());
    /// Seconds to add to UTC to get the local time, asked once (a `date` per line would be far too slow).
    static OFFSET: OnceLock<i64> = OnceLock::new();

    /// Where this system keeps an application's logs.
    pub fn default_dir() -> Option<PathBuf> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        if cfg!(target_os = "macos") {
            home.map(|h| h.join("Library").join("Logs").join("Tessera"))
        } else if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Tessera").join("logs"))
        } else {
            std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).or_else(|| home.map(|h| h.join(".local").join("state"))).map(|d| d.join("tessera"))
        }
    }

    /// Opens the logs in `dir` (the system's place when `None`) and has a crash write its cause in `tessera.log`. Until
    /// this is called nothing is written to disk: the tests leave the user's logs alone.
    pub fn init(dir: Option<PathBuf>, verbose: bool) {
        VERBOSE.store(verbose, Ordering::Relaxed);
        let Some(dir) = dir.or_else(default_dir) else { return };
        if std::fs::create_dir_all(&dir).is_err() || DIR.set(dir).is_err() {
            return;
        }
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            write(Log::App, Level::Error, &format!("crash: {info}"));
            if let Some(dir) = DIR.get() {
                crate::report::save_crash(dir);
            }
            before(info);
        }));
    }

    pub fn dir() -> Option<PathBuf> {
        DIR.get().cloned()
    }

    pub fn write(log: Log, level: Level, line: &str) {
        if level == Level::Debug && !VERBOSE.load(Ordering::Relaxed) {
            return;
        }
        let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).ok();
        let line = scrub(line, home.as_deref());
        // the terminal still gets the application's lines; an assistant's calls only go to their file
        if log == Log::App {
            eprintln!("tessera: {line}");
        }
        let Some(dir) = DIR.get() else { return };
        let _one_at_a_time = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        append(&dir.join(log.file_name()), &format!("{} {} {line}\n", stamp(), level.tag()), MAX_BYTES);
    }

    /// Adds `line` to `file`, first setting the file aside when the line would take it over `limit`.
    pub(super) fn append(file: &std::path::Path, line: &str, limit: u64) {
        let size = std::fs::metadata(file).map_or(0, |m| m.len());
        if size > 0 && size + line.len() as u64 > limit {
            let older = |n: usize| PathBuf::from(format!("{}.{n}", file.display()));
            let _ = std::fs::remove_file(older(KEPT));
            for n in (1..KEPT).rev() {
                let _ = std::fs::rename(older(n), older(n + 1));
            }
            let _ = std::fs::rename(file, older(1));
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
            let _ = f.write_all(line.as_bytes());
        }
    }

    /// The end of a log file, at most `bytes` of it, cut at a line.
    pub fn tail(log: Log, bytes: u64) -> String {
        use std::io::{Read as _, Seek as _, SeekFrom};
        let Some(mut f) = DIR.get().and_then(|d| std::fs::File::open(d.join(log.file_name())).ok()) else { return String::new() };
        let size = f.metadata().map_or(0, |m| m.len());
        let mut text = Vec::new();
        if f.seek(SeekFrom::Start(size.saturating_sub(bytes))).is_err() || f.read_to_end(&mut text).is_err() {
            return String::new();
        }
        let text = String::from_utf8_lossy(&text).into_owned();
        match text.find('\n') {
            Some(i) if size > bytes => text[i + 1..].to_string(),
            _ => text,
        }
    }

    fn offset() -> i64 {
        *OFFSET.get_or_init(|| {
            let out = std::process::Command::new("date").arg("+%z").output().ok();
            let text = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
            parse_offset(&text).unwrap_or(0)
        })
    }

    /// `+0130` as seconds.
    pub(super) fn parse_offset(text: &str) -> Option<i64> {
        let sign = match text.get(..1)? {
            "+" => 1,
            "-" => -1,
            _ => return None,
        };
        let (h, m): (i64, i64) = (text.get(1..3)?.parse().ok()?, text.get(3..5)?.parse().ok()?);
        Some(sign * (h * 3600 + m * 60))
    }

    fn stamp() -> String {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        format_stamp(secs + offset())
    }

    /// `2026-12-17 14:30:02` from seconds since 1970 (days to date: Howard Hinnant's `civil_from_days`).
    pub(super) fn format_stamp(secs: i64) -> String {
        let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}", rest / 3600, rest / 60 % 60, rest % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_keeps_neither_the_token_nor_the_users_folder() {
        let token = "0123456789abcdef0123456789abcdef";
        let line = scrub(&format!("open /Users/x/models/car.mpd\nwith Bearer {token}"), Some("/Users/x"));
        assert_eq!(line, "open ~/models/car.mpd with Bearer …");
        assert_eq!(scrub("part 3001.dat, colour 4", None), "part 3001.dat, colour 4");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_full_file_is_set_aside_and_only_three_are_kept() {
        let dir = std::env::temp_dir().join(format!("tessera-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tessera.log");
        for i in 0..6 {
            native::append(&file, &format!("line {i}\n"), 8);
        }
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
        assert_eq!((read("tessera.log"), read("tessera.log.1"), read("tessera.log.3")), ("line 5\n".into(), "line 4\n".into(), "line 2\n".into()));
        assert!(!dir.join("tessera.log.4").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn times_and_levels_are_read_back() {
        assert_eq!(native::format_stamp(0), "1970-01-01 00:00:00");
        assert_eq!(native::format_stamp(1_797_517_802), "2026-12-17 14:30:02");
        assert_eq!(native::parse_offset("-0130"), Some(-5400));
        assert_eq!(Level::of_line("2026-12-17 14:30:02 WARN 3 parts missing"), Some(Level::Warn));
        assert_eq!(Level::of_line("garbage"), None);
    }
}

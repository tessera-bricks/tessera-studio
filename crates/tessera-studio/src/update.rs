//! Is a newer Tessera published? One small JSON file is read (with the system's `curl`, as for the LDraw
//! library) when the studio starts and the setting "check for updates at start" is on. Nothing is
//! installed: the start screen only says that a version is out and links to its page. The file:
//!
//! ```json
//! { "version": "0.2.0", "url": "https://.../releases/tag/v0.2.0", "notes": "optional, one line" }
//! ```
//!
//! The request carries no data about the user: the program name and its version, as the User-Agent.
//! Downloading and replacing the application itself is not done: only the detection exists.

/// Where the version file is published (it does not exist until a release is: a failed read is silent).
pub const MANIFEST_URL: &str = "https://tessera-bricks.github.io/version.json";

/// Where the version file is read: `$TESSERA_MANIFEST` (an address or a `file://` path, to try an update or other addresses
/// without publishing anything), else [`MANIFEST_URL`].
fn manifest_url() -> String {
    std::env::var("TESSERA_MANIFEST").ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| MANIFEST_URL.to_string())
}

/// A published version newer than the running one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Available {
    pub version: String,
    pub url: String,
}

/// `1.2.3` as numbers (a `v` prefix and a `-suffix` are ignored); missing parts are 0.
fn numbers(v: &str) -> Option<[u64; 3]> {
    let core = v.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut out = [0u64; 3];
    for (i, part) in core.split('.').enumerate() {
        *out.get_mut(i)? = part.parse().ok()?;
    }
    Some(out)
}

/// What the version file says, if it is newer than `current`. Anything unreadable gives `None`.
pub fn parse(json: &str, current: &str) -> Option<Available> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let version = v.get("version")?.as_str()?.to_string();
    let url = v.get("url")?.as_str()?.to_string();
    // only a web address: the link is opened as it is
    if !url.starts_with("https://") {
        return None;
    }
    (numbers(&version)? > numbers(current)?).then_some(Available { version, url })
}

/// Where the search for an update stands, for the splash screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    /// Turned off in the preferences.
    Off,
    Running,
    /// The version file could not be read.
    Offline,
    /// Nothing newer is published.
    Current,
    Newer(String),
}

static PROGRESS: std::sync::Mutex<Progress> = std::sync::Mutex::new(Progress::Off);

pub fn progress() -> Progress {
    PROGRESS.lock().map(|p| p.clone()).unwrap_or(Progress::Off)
}

fn set_progress(p: Progress) {
    if let Ok(mut slot) = PROGRESS.lock() {
        *slot = p;
    }
}

/// Reads the version file now (blocking: call it from a thread).
pub fn check(current: &str) -> Option<Available> {
    parse(&fetch(current)?, current)
}

/// Reads the version file again to keep its addresses ([`crate::links`]), when the setting allows (blocking).
pub fn refresh_links() {
    if tessera_studio_ui::config::Settings::load().check_updates {
        if let Some(text) = fetch(env!("CARGO_PKG_VERSION")) {
            crate::links::remember(&text);
        }
    }
}

/// The text of the version file, `None` when it cannot be read.
fn fetch(current: &str) -> Option<String> {
    let mut c = std::process::Command::new(if cfg!(target_os = "windows") { "curl.exe" } else { "curl" });
    c.args(["--fail", "--silent", "--location", "--max-time", "10", "--user-agent", &format!("tessera-studio/{current}"), &manifest_url()]);
    c.stdin(std::process::Stdio::null());
    let out = c.output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Starts the check on its own thread when the setting asks for it; the answer lands where the start screen reads it.
pub fn check_in_background() {
    if !tessera_studio_ui::config::Settings::load().check_updates {
        set_progress(Progress::Off);
        return;
    }
    set_progress(Progress::Running);
    let _ = std::thread::Builder::new().name("tessera-update-check".into()).spawn(|| {
        let current = env!("CARGO_PKG_VERSION");
        let Some(text) = fetch(current) else {
            set_progress(Progress::Offline);
            return;
        };
        crate::links::remember(&text);
        match parse(&text, current) {
            Some(found) => {
                set_progress(Progress::Newer(found.version.clone()));
                if let Ok(mut slot) = tessera_studio_ui::start::UPDATE.lock() {
                    *slot = Some((found.version, found.url));
                }
            }
            None => set_progress(Progress::Current),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_version_is_reported() {
        let json = r#"{ "version": "0.2.0", "url": "https://example.org/v0.2.0" }"#;
        assert_eq!(parse(json, "0.1.0"), Some(Available { version: "0.2.0".into(), url: "https://example.org/v0.2.0".into() }));
        assert_eq!(parse(json, "0.2.0"), None);
        assert_eq!(parse(json, "0.10.0"), None, "numbers, not text: 0.10 is after 0.2");
        assert!(parse(r#"{ "version": "v0.10.1", "url": "https://x.org" }"#, "0.9.9").is_some());
    }

    #[test]
    fn a_bad_file_says_nothing() {
        assert_eq!(parse("not json", "0.1.0"), None);
        assert_eq!(parse(r#"{ "version": "9.0.0" }"#, "0.1.0"), None, "no link");
        assert_eq!(parse(r#"{ "version": "9.0.0", "url": "file:///etc/passwd" }"#, "0.1.0"), None, "only https links");
        assert_eq!(parse(r#"{ "version": "x", "url": "https://x.org" }"#, "0.1.0"), None);
    }
}

//! Translations of the interface.
//!
//! A catalog is a text file `locales/<code>.txt` embedded in the binary: one `key = value` per
//! line, `#` starts a comment, `{0}`, `{1}` are replaced by the arguments of the call. English is
//! the reference: a key missing from the current language falls back to English, then to the key
//! itself, so a gap is visible but never a crash.
//!
//! Adding a language: copy `locales/en.txt` to `locales/<code>.txt`, translate the values, add one
//! line to [`LANGUAGES`]. The tests check that every catalog has exactly the keys of English with
//! the same placeholders, and that every key used in the source exists.
//!
//! Plurals: [`tn`] looks up `key.one` or `key.other` (see [`is_one`] for each language's rule).
//! The language is global to the process; [`set_language`] switches it at run time.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// (code, name in its own language, catalog text). The first is the reference and the fallback.
pub const LANGUAGES: [(&str, &str, &str); 2] = [
    ("en", "English", include_str!("../locales/en.txt")),
    ("fr", "Français", include_str!("../locales/fr.txt")),
];

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static CATALOGS: OnceLock<Vec<HashMap<&'static str, &'static str>>> = OnceLock::new();

/// `key = value` lines of a catalog. Lines without `=` and comments are ignored.
pub fn parse_catalog(text: &'static str) -> HashMap<&'static str, &'static str> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                return None;
            }
            let (k, v) = l.split_once('=')?;
            Some((k.trim(), v.trim()))
        })
        .collect()
}

fn catalogs() -> &'static Vec<HashMap<&'static str, &'static str>> {
    CATALOGS.get_or_init(|| LANGUAGES.iter().map(|l| parse_catalog(l.2)).collect())
}

/// Index of a language code (`fr`, also `fr_FR.UTF-8` or `fr-CA`), `None` if unsupported.
pub fn find(code: &str) -> Option<usize> {
    let base = code.split(['_', '-', '.', '@']).next().unwrap_or("").to_lowercase();
    LANGUAGES.iter().position(|l| l.0 == base)
}

/// The language to start in: `--lang`, else `TESSERA_LANG`, else the system locale (`LANG`),
/// else English.
pub fn detect(explicit: Option<&str>, tessera_lang: Option<&str>, lang: Option<&str>) -> usize {
    [explicit, tessera_lang, lang].into_iter().flatten().find_map(find).unwrap_or(0)
}

/// The language of the system, for a program started from the Finder or the Dock (which gives it no `LANG`): the first of the
/// macOS preferred languages (`defaults read -g AppleLanguages`, e.g. `fr-FR`).
#[cfg(target_os = "macos")]
fn system_language() -> Option<String> {
    let out = std::process::Command::new("defaults").args(["read", "-g", "AppleLanguages"]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.split('"').nth(1).map(str::to_string)
}

#[cfg(not(target_os = "macos"))]
fn system_language() -> Option<String> {
    None
}

/// `--lang`, else `TESSERA_LANG`, else the language picked in the preferences, else the locale (`LANG`, or the system's own
/// language when the program was not started from a terminal), else English.
pub fn init_from_env(explicit: Option<&str>) {
    #[cfg(not(target_arch = "wasm32"))]
    let saved = crate::config::Settings::load().lang;
    #[cfg(target_arch = "wasm32")]
    let saved: Option<String> = None;
    let tessera = std::env::var("TESSERA_LANG").ok().filter(|l| find(l).is_some()).or(saved);
    let locale = std::env::var("LANG").ok().filter(|l| find(l).is_some()).or_else(system_language);
    set_language(detect(explicit, tessera.as_deref(), locale.as_deref()));
}

pub fn set_language(index: usize) {
    CURRENT.store(index.min(LANGUAGES.len() - 1), Ordering::Relaxed);
}

pub fn language() -> usize {
    CURRENT.load(Ordering::Relaxed)
}

/// Replaces `{0}`, `{1}`... in `text`.
fn fill(text: &str, args: &[&str]) -> String {
    let mut out = text.to_string();
    for (i, a) in args.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), a);
    }
    out
}

fn lookup(key: &str, lang: usize) -> Option<&'static str> {
    catalogs()[lang].get(key).copied().or_else(|| catalogs()[0].get(key).copied())
}

/// The text of `key` in `lang`, with arguments.
pub fn tr_in(lang: usize, key: &str, args: &[&str]) -> String {
    match lookup(key, lang) {
        Some(t) => fill(t, args),
        None => key.to_string(),
    }
}

/// The text of `key` in the current language.
pub fn t(key: &str) -> String {
    tr_in(language(), key, &[])
}

/// Like [`t`] with `{0}`, `{1}`... filled in.
pub fn ta(key: &str, args: &[&str]) -> String {
    tr_in(language(), key, args)
}

/// Does `n` take the singular form in this language? English: only 1. French: 0 and 1.
pub fn is_one(lang: usize, n: usize) -> bool {
    match LANGUAGES[lang].0 {
        "fr" => n < 2,
        _ => n == 1,
    }
}

/// Plural-aware text: `key.one` or `key.other`, with `{0}` = the number, then `args` as `{1}`...
pub fn tn(key: &str, n: usize, args: &[&str]) -> String {
    let lang = language();
    let form = if is_one(lang, n) { "one" } else { "other" };
    let count = n.to_string();
    let mut all = vec![count.as_str()];
    all.extend_from_slice(args);
    tr_in(lang, &format!("{key}.{form}"), &all)
}

/// A name written in a scene file (a setting, its section or one of its choices) in the current language. Scene files
/// are written in English: the `decor.*` entries of `en.txt` list what is known; any other text, such as a name the user
/// gave, is returned as it is.
pub fn decor(text: &str) -> String {
    static KEYS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    let keys = KEYS.get_or_init(|| find("en").map(|en| catalogs()[en].iter().filter(|(k, _)| k.starts_with("decor.")).map(|(k, v)| (*v, *k)).collect()).unwrap_or_default());
    keys.get(text).map_or_else(|| text.to_string(), |key| t(key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn placeholders(s: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut rest = s;
        while let Some(i) = rest.find('{') {
            if let Some(j) = rest[i..].find('}') {
                out.insert(rest[i..=i + j].to_string());
                rest = &rest[i + j + 1..];
            } else {
                break;
            }
        }
        out
    }

    #[test]
    fn every_catalog_has_the_keys_and_placeholders_of_english() {
        let english = &catalogs()[0];
        assert!(english.len() > 50);
        for (i, (code, _, text)) in LANGUAGES.iter().enumerate().skip(1) {
            let c = &catalogs()[i];
            // No line may be silently dropped (a line without `=`) or duplicated.
            let lines = text.lines().filter(|l| !l.trim().is_empty() && !l.trim().starts_with('#')).count();
            assert_eq!(lines, c.len(), "{code}: malformed or duplicated line");
            for (k, v) in english {
                let Some(t) = c.get(k) else { panic!("{code}: missing key {k}") };
                assert_eq!(placeholders(v), placeholders(t), "{code}: placeholders of {k}");
                assert!(!t.is_empty(), "{code}: empty {k}");
            }
            for k in c.keys() {
                assert!(english.contains_key(k), "{code}: extra key {k}");
            }
        }
        let en_lines = LANGUAGES[0].2.lines().filter(|l| !l.trim().is_empty() && !l.trim().starts_with('#')).count();
        assert_eq!(en_lines, english.len(), "en: malformed or duplicated line");
    }

    /// Every `t("key")`, `ta("key", ..)`, `tn("key", ..)` in the source names an existing key.
    #[test]
    fn every_key_used_in_the_source_exists() {
        // The catalog is shared: scan this crate and the apps of tessera-studio.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let dirs = [root.join("src"), root.join("../tessera-studio/src")];
        let english = &catalogs()[0];
        let mut used = 0;
        for entry in dirs.iter().flat_map(|d| std::fs::read_dir(d).unwrap().flatten()) {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "rs") || path.file_name().is_some_and(|n| n == "i18n.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for (func, plural) in [("t(\"", false), ("ta(\"", false), ("tn(\"", true)] {
                for (at, _) in text.match_indices(func) {
                    // Must be a call, not the tail of another identifier (`format(", `wait(`...).
                    if text[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let rest = &text[at + func.len()..];
                    let key = &rest[..rest.find('"').unwrap()];
                    used += 1;
                    let keys: Vec<String> = if plural { vec![format!("{key}.one"), format!("{key}.other")] } else { vec![key.to_string()] };
                    for k in keys {
                        assert!(english.contains_key(k.as_str()), "{}: unknown key {k}", path.display());
                    }
                }
            }
        }
        assert!(used > 30, "only {used} keys found: is the scan broken?");
    }

    #[test]
    fn language_choice_and_fallbacks() {
        assert_eq!(detect(None, None, None), 0);
        assert_eq!(detect(Some("fr"), Some("en"), None), 1);
        assert_eq!(detect(None, None, Some("fr_FR.UTF-8")), 1);
        assert_eq!(detect(Some("xx"), None, Some("fr-CA")), 1);
        assert_eq!(detect(None, Some("de"), Some("C")), 0);
        assert_eq!(tr_in(1, "no.such.key", &[]), "no.such.key");
        assert_eq!(fill("a {0} b {1} {0}", &["x", "y"]), "a x b y x");
        assert!(is_one(1, 0) && is_one(1, 1) && !is_one(1, 2));
        assert!(!is_one(0, 0) && is_one(0, 1) && !is_one(0, 2));
    }

    /// A scene added to the engine must have its names translated.
    #[test]
    fn every_name_of_the_scenes_has_a_translation() {
        let scenes = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tessera-engine/scenes");
        let catalog = &catalogs()[find("en").unwrap()];
        let known: std::collections::HashSet<&str> = catalog.iter().filter(|(k, _)| k.starts_with("decor.")).map(|(_, v)| *v).collect();
        let (mut seen, mut missing) = (0, std::collections::BTreeSet::new());
        for folder in std::fs::read_dir(&scenes).unwrap().flatten() {
            let Ok(text) = std::fs::read_to_string(folder.path().join("scene.json")) else { continue };
            let stage = tessera_stage::StageState::from_json(&text).expect("a scene of the engine reads");
            for p in &stage.params {
                for name in std::iter::once(&p.label).chain(&p.group).chain(&p.options) {
                    seen += 1;
                    if !known.contains(name.as_str()) {
                        missing.insert(name.clone());
                    }
                }
            }
        }
        assert!(seen > 100, "the scenes were not read ({seen} names)");
        assert!(missing.is_empty(), "add `decor.*` entries to the catalogs for: {missing:?}");
    }
}

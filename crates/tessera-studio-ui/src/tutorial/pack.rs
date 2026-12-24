//! A tutorial pack: a manifest, one file of steps per chapter, the texts in each language and, optionally, a model.
//!
//! A pack is data only: it names anchors of the interface and conditions out of a closed list
//! ([`Condition`]), and cannot run anything. [`Pack::load`] reads it from any source of files and checks it; a pack that does not
//! pass says why ([`PackError`]) and is never opened.

use super::check::Condition;
use crate::shell::ModeId;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

/// The version of the file format this build reads.
pub const FORMAT: u32 = 1;
/// Largest file read from a pack (a model, a picture), in bytes.
pub const MAX_FILE: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub version: String,
    pub format: u32,
    /// The oldest Tessera that can play this pack (`0.1.0`).
    #[serde(default)]
    pub requires: Option<String>,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub level: Level,
    #[serde(default)]
    pub minutes: u32,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub doc_url: Option<String>,
    #[serde(rename = "chapter")]
    pub chapters: Vec<ChapterRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Beginner,
    Intermediate,
    Advanced,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChapterRef {
    pub id: String,
    pub file: String,
    pub title: String,
    /// The mode it is played in: `viewer`, `edit`, `part` or `notice`.
    pub mode: String,
    /// A model of its own, opened (a copy of it) when the chapter begins: the notice needs a model with parts.
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct ChapterFile {
    #[serde(default, rename = "image")]
    images: Vec<Picture>,
    #[serde(rename = "step")]
    steps: Vec<RawStep>,
}

/// A step as written in the file: its conditions are still the open table of the format.
#[derive(Debug, Clone, Deserialize)]
struct RawStep {
    id: String,
    title: String,
    text: String,
    #[serde(default)]
    focus: Vec<String>,
    #[serde(default)]
    bubble: Option<Bubble>,
    #[serde(default)]
    slot: Option<OneOrMany>,
    #[serde(default)]
    hint: Option<String>,
    #[serde(default)]
    check: Vec<RawCheck>,
    #[serde(default = "yes")]
    manual: bool,
}

fn yes() -> bool {
    true
}

/// A condition as written: one key says which, the others tune it.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawCheck {
    /// The sentence shown beside the tick box (a key of the pack's texts).
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub tool: Option<String>,
    #[serde(default)]
    pub selected: Option<usize>,
    #[serde(default)]
    pub selected_part: Option<String>,
    #[serde(default)]
    pub part_added: Option<String>,
    #[serde(default)]
    pub min: Option<usize>,
    #[serde(default)]
    pub part_count: Option<String>,
    #[serde(default)]
    pub layout: Option<String>,
    #[serde(default)]
    pub quads_at: Option<Vec<[[f64; 3]; 4]>>,
    #[serde(default)]
    pub refs_at: Option<RefsAt>,
    #[serde(default)]
    pub edges_added: Option<usize>,
    #[serde(default)]
    pub camera_moved: Option<bool>,
    #[serde(default)]
    pub camera_orbited: Option<bool>,
    #[serde(default)]
    pub camera_panned: Option<bool>,
    #[serde(default)]
    pub camera_zoomed: Option<bool>,
    #[serde(default)]
    pub view: Option<String>,
    #[serde(default)]
    pub panel_open: Option<String>,
    #[serde(default)]
    pub key_pressed: Option<String>,
    #[serde(default)]
    pub clicked: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RefsAt {
    pub part: String,
    pub at: Vec<[f64; 3]>,
    #[serde(default)]
    pub scale: Option<[f64; 3]>,
}

/// A picture of the chapter to lay on a flat view of the part editor, to trace over.
#[derive(Debug, Clone, Deserialize)]
pub struct Picture {
    pub view: String,
    pub file: String,
    /// How wide it is, in LDraw units, and where its middle stands.
    pub width: f64,
    #[serde(default)]
    pub centre: [f64; 2],
    /// The file, read when the pack is loaded.
    #[serde(skip)]
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Bubble {
    pub anchor: String,
    pub text: String,
}

/// `slot = {…}` or `slot = [{…}, {…}]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(Slot),
    Many(Vec<Slot>),
}

impl OneOrMany {
    fn into_vec(self) -> Vec<Slot> {
        match self {
            OneOrMany::One(s) => vec![s],
            OneOrMany::Many(v) => v,
        }
    }
}

/// Where a part is to be put, shown as a grey ghost (drawn in the 3D view from step 3 of the plan on).
#[derive(Debug, Clone, Deserialize)]
pub struct Slot {
    pub part: String,
    pub at: [f64; 3],
    /// The turn of the part, row by row (the identity when absent).
    #[serde(default)]
    pub orient: Option<[f64; 9]>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Check {
    pub label: Option<String>,
    pub condition: Condition,
}

#[derive(Debug, Clone)]
pub struct Step {
    pub id: String,
    pub title: String,
    pub text: String,
    pub focus: Vec<String>,
    pub bubble: Option<Bubble>,
    /// Where the parts the step asks for go: shown as grey ghosts.
    pub slots: Vec<Slot>,
    pub hint: Option<String>,
    pub checks: Vec<Check>,
    /// "Next" is possible even when the conditions are not met. A step with a condition this Tessera does not know is manual whatever it says.
    pub manual: bool,
}

#[derive(Debug, Clone)]
pub struct Chapter {
    pub id: String,
    pub title: String,
    pub mode: ModeId,
    /// The chapter is played in the part editor (the editor's second screen).
    pub part: bool,
    pub steps: Vec<Step>,
    pub images: Vec<Picture>,
    /// The chapter's own model, when it has one: its file name and bytes.
    pub model: Option<(String, Vec<u8>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackError {
    Missing(String),
    Toml(String, String),
    Format(u32),
    TooNew(String),
    Invalid(String),
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PackError::Missing(p) => write!(f, "file missing: {p}"),
            PackError::Toml(p, e) => write!(f, "{p}: {e}"),
            PackError::Format(v) => write!(f, "format {v} is not read by this version"),
            PackError::TooNew(v) => write!(f, "needs Tessera {v} or newer"),
            PackError::Invalid(m) => write!(f, "{m}"),
        }
    }
}

/// A pack that passed the checks.
#[derive(Debug, Clone)]
pub struct Pack {
    pub manifest: Manifest,
    pub chapters: Vec<Chapter>,
    /// The model's file name and text, when the pack brings one.
    pub model: Option<(String, Vec<u8>)>,
    /// `(language code, key) -> text`.
    texts: HashMap<String, HashMap<String, String>>,
}

impl Pack {
    /// Reads and checks a pack. `read` gives the bytes of a file by its path in the pack (`tutorial.toml`, `chapters/01-a.toml`...), `None` when there is none.
    /// `tessera` is the version of the program, for `requires`.
    pub fn load(read: &dyn Fn(&str) -> Option<Vec<u8>>, tessera: &str) -> Result<Pack, PackError> {
        let get = |path: &str| -> Result<Vec<u8>, PackError> {
            if !safe_path(path) {
                return Err(PackError::Invalid(format!("unsafe path: {path}")));
            }
            let bytes = read(path).ok_or_else(|| PackError::Missing(path.to_string()))?;
            if bytes.len() > MAX_FILE {
                return Err(PackError::Invalid(format!("{path} is too large")));
            }
            Ok(bytes)
        };
        let text = |path: &str| -> Result<String, PackError> { String::from_utf8(get(path)?).map_err(|_| PackError::Invalid(format!("{path} is not text"))) };
        let manifest: Manifest = toml::from_str(&text("tutorial.toml")?).map_err(|e| PackError::Toml("tutorial.toml".into(), e.message().to_string()))?;
        if manifest.format != FORMAT {
            return Err(PackError::Format(manifest.format));
        }
        if let Some(need) = &manifest.requires {
            if numbers(need) > numbers(tessera) {
                return Err(PackError::TooNew(need.clone()));
            }
        }
        if !valid_id(&manifest.id) {
            return Err(PackError::Invalid(format!("bad id: {}", manifest.id)));
        }
        if manifest.chapters.is_empty() {
            return Err(PackError::Invalid("no chapter".into()));
        }
        // the texts: one catalogue per language the pack brings
        let mut texts = HashMap::new();
        for code in ["en", "fr"] {
            if let Some(bytes) = read(&format!("locales/{code}.txt")) {
                texts.insert(code.to_string(), catalog(&String::from_utf8_lossy(&bytes)));
            }
        }
        if !texts.contains_key("en") {
            return Err(PackError::Missing("locales/en.txt".into()));
        }
        let mut seen = HashSet::new();
        let mut chapters = Vec::new();
        for r in &manifest.chapters {
            if !valid_id(&r.id) || !seen.insert(r.id.clone()) {
                return Err(PackError::Invalid(format!("chapter id twice or bad: {}", r.id)));
            }
            let (mode, part) = match r.mode.as_str() {
                "part" => (ModeId::Edit, true),
                other => (ModeId::parse(other).ok_or_else(|| PackError::Invalid(format!("chapter {}: unknown mode {other}", r.id)))?, false),
            };
            let file: ChapterFile = toml::from_str(&text(&r.file)?).map_err(|e| PackError::Toml(r.file.clone(), e.message().to_string()))?;
            if file.steps.is_empty() {
                return Err(PackError::Invalid(format!("chapter {} has no step", r.id)));
            }
            let mut ids = HashSet::new();
            let mut steps = Vec::new();
            for s in file.steps {
                if !valid_id(&s.id) || !ids.insert(s.id.clone()) {
                    return Err(PackError::Invalid(format!("step id twice or bad: {}/{}", r.id, s.id)));
                }
                let checks: Vec<Check> = s.check.iter().map(|c| Check { label: c.label.clone(), condition: Condition::from_raw(c) }).collect();
                // a condition this version does not know leaves only the hand: the step is manual
                let manual = s.manual || checks.iter().any(|c| matches!(c.condition, Condition::Unknown));
                steps.push(Step { id: s.id, title: s.title, text: s.text, focus: s.focus, bubble: s.bubble, slots: s.slot.map(OneOrMany::into_vec).unwrap_or_default(), hint: s.hint, checks, manual });
            }
            let mut images = file.images;
            for i in &mut images {
                i.bytes = get(&i.file)?;
            }
            let own = match &r.model {
                Some(name) => Some((name.clone(), get(name)?)),
                None => None,
            };
            chapters.push(Chapter { id: r.id.clone(), title: r.title.clone(), mode, part, steps, images, model: own });
        }
        let model = match &manifest.model {
            Some(name) => Some((name.clone(), get(name)?)),
            None => None,
        };
        let pack = Pack { manifest, chapters, model, texts };
        pack.check_texts()?;
        Ok(pack)
    }

    /// Every text key a step, a chapter or the manifest names must exist in the reference language.
    fn check_texts(&self) -> Result<(), PackError> {
        let en = &self.texts["en"];
        let mut keys: Vec<&str> = vec![&self.manifest.title, &self.manifest.summary];
        for c in &self.chapters {
            keys.push(&c.title);
            for s in &c.steps {
                keys.push(&s.title);
                keys.push(&s.text);
                keys.extend(s.hint.as_deref());
                keys.extend(s.bubble.as_ref().map(|b| b.text.as_str()));
                keys.extend(s.slots.iter().filter_map(|b| b.note.as_deref()));
                keys.extend(s.checks.iter().filter_map(|c| c.label.as_deref()));
            }
        }
        match keys.into_iter().find(|k| !en.contains_key(*k)) {
            Some(k) => Err(PackError::Invalid(format!("text missing from locales/en.txt: {k}"))),
            None => Ok(()),
        }
    }

    /// A text in the language of the interface, else in English, else the key itself (so a gap shows and never crashes).
    pub fn text(&self, key: &str) -> String {
        self.text_in(crate::i18n::LANGUAGES[crate::i18n::language()].0, key)
    }

    pub fn text_in(&self, lang: &str, key: &str) -> String {
        self.texts.get(lang).and_then(|m| m.get(key)).or_else(|| self.texts.get("en").and_then(|m| m.get(key))).cloned().unwrap_or_else(|| key.to_string())
    }

    /// Number of steps of the whole pack.
    pub fn step_count(&self) -> usize {
        self.chapters.iter().map(|c| c.steps.len()).sum()
    }

    /// The pack that comes with the program: the sandbox of Technic parts.
    pub fn bundled() -> Vec<Pack> {
        bundled_files().into_iter().filter_map(|files| Pack::load(&|p| files.get(p).map(|b| b.to_vec()), env!("CARGO_PKG_VERSION")).ok()).collect()
    }
}

/// `key = value` lines (as the interface's catalogues); a `\n` in a value is a line break.
fn catalog(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                return None;
            }
            let (k, v) = l.split_once('=')?;
            Some((k.trim().to_string(), v.trim().replace("\\n", "\n")))
        })
        .collect()
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// A path inside the pack: relative, no `..`, no backslash.
fn safe_path(path: &str) -> bool {
    !path.is_empty() && !path.starts_with('/') && !path.contains('\\') && !path.split('/').any(|p| p == ".." || p.is_empty())
}

fn numbers(v: &str) -> [u64; 3] {
    let mut out = [0; 3];
    for (i, p) in v.split('.').take(3).enumerate() {
        out[i] = p.trim().parse().unwrap_or(0);
    }
    out
}

/// The files of the packs built into the program.
fn bundled_files() -> Vec<HashMap<&'static str, &'static [u8]>> {
    let sandbox: HashMap<&'static str, &'static [u8]> = [
        ("tutorial.toml", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/tutorial.toml")[..]),
        ("chapters/01-decouvrir.toml", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/chapters/01-decouvrir.toml")[..]),
        ("chapters/02-assembler.toml", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/chapters/02-assembler.toml")[..]),
        ("chapters/03-emboiter.toml", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/chapters/03-emboiter.toml")[..]),
        ("chapters/04-notice.toml", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/chapters/04-notice.toml")[..]),
        ("chapters/05-animer.toml", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/chapters/05-animer.toml")[..]),
        ("chapters/06-brique.toml", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/chapters/06-brique.toml")[..]),
        ("media/brick-top.png", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/media/brick-top.png")[..]),
        ("media/brick-bottom.png", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/media/brick-bottom.png")[..]),
        ("media/brick-front.png", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/media/brick-front.png")[..]),
        ("media/brick-back.png", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/media/brick-back.png")[..]),
        ("media/brick-right.png", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/media/brick-right.png")[..]),
        ("media/brick-left.png", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/media/brick-left.png")[..]),
        ("locales/en.txt", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/locales/en.txt")[..]),
        ("locales/fr.txt", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/locales/fr.txt")[..]),
        // an empty model: the tutorial has the user put every part, the dashed boxes show where
        ("model.mpd", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/model.mpd")[..]),
        // the finished gantry, for the chapter of the notice (a notice needs parts and steps)
        ("portique.mpd", &include_bytes!("../../assets/tutorials/bac-a-sable-technic/portique.mpd")[..]),
    ]
    .into_iter()
    .collect();
    vec![sandbox]
}

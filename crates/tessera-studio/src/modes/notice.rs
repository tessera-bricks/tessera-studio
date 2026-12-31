//! Notice mode: the pages of the building instructions, edited step by step.
//!
//! The pages are drawn **lazily, one after the other** (see `NoticeBuild`): the page on screen
//! first, then the ones the lists show, then the rest from where the reader is. Nothing waits for
//! all of them: a page appears as soon as it is done, and only the pages in view have a texture
//! (a small one for the lists, a full-size one for the page being edited), so a notice of hundreds
//! of pages neither freezes the window nor fills the graphics memory.
//!
//! The layout follows the mock-up: pages and steps on the left, the page in the middle with the
//! strip of pages under it, the step inspector on the right, the status bar at the bottom.
//! Left/Right (or PageUp/PageDown) change step.

mod custom;
mod lang_ui;
mod place;
mod place_ui;
#[cfg(not(target_arch = "wasm32"))]
mod mcp;
mod layout;
mod rows;
mod pages;
mod window;
use layout::draw;
use rows::{chapter_row, export_window, fold_button, list_row, page_card, page_settings, paint_thumb, paper_label, reused_sub_assemblies, section_row, small, tick_icon};

use crate::gpu::Win;
use crate::host::{Flow, Mode};
use crate::i18n::{language, t, ta, tr_in, LANGUAGES};
use crate::library::Loaded;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::Path;
use tessera_core::notice::{attachment, steps, Chapter, PageKind, PageMap, StepInfo};
use tessera_render::{default_arrow, encode_png, plan, Banner, BuildOptions, Canvas, CoverText, NoticeBuild, PageTexts, PreviewJob, Progress};
use tessera_stage::{scope_steps, AttachShare, Notice, Orientation, PageChoice, PageSplit, Scope};
use tessera_studio_ui::theme::ACCENT;
use tessera_studio_ui::widgets::{self, caption, card, segmented, switch_row, LINE, MUTED, TEXT, TEXT2};
use web_time::{Duration, Instant};
use winit::event::WindowEvent;
use winit::keyboard::{Key, NamedKey};

/// The memory the pages may take: a browser tab holds about 2 GB at most, a desktop has more. A
/// notice of hundreds of pages is drawn smaller to fit (see `NoticeBuild::scale`).
const PAGES_MEMORY: usize = if cfg!(target_arch = "wasm32") { 400 << 20 } else { 4 << 30 };

/// The credit line at the foot of the pages: the logo, the name and this program's version.
pub(crate) fn banner() -> Banner {
    Banner { name: "Tessera", version: env!("CARGO_PKG_VERSION") }
}

/// Height of the small copy of each page the lists show, in pixels.
const THUMB_HEIGHT: u32 = 160;
/// A change in the notice is applied this long after the last one, so a slider being dragged does not
/// start the whole notice again at every step of the drag.
const SETTLE: Duration = Duration::from_millis(200);
/// While a slider moves, the pages are drawn again at most this often.
const LIVE_EVERY: Duration = Duration::from_millis(90);
/// Pages asked for besides the one on screen.
const LOOK_AHEAD: usize = 24;
/// The paper, as the thumbnails show it.
const PAPER: egui::Color32 = egui::Color32::from_rgb(0xFA, 0xF8, 0xF2);

/// How the page is looked at in the middle of the window: zoom (1 = the whole page in view) and where it was moved.
#[derive(Clone, Copy)]
struct PageZoom {
    level: f32,
    pan: egui::Vec2,
    page: usize,
}

const ZOOM_MIN: f32 = 0.25;
const ZOOM_MAX: f32 = 8.0;

/// Which pages an export takes.
#[derive(Clone, Copy, PartialEq)]
enum ExportScope {
    All,
    Current,
    Selection,
    Range,
}

/// What the export menu shows and keeps between frames.
struct ExportUi {
    pdf: bool,
    scope: ExportScope,
    /// The typed pages: `1-5, 12, 20-25`.
    range: String,
    /// The languages ticked (indexes of `LANGUAGES`); none: the application's.
    langs: std::collections::BTreeSet<usize>,
    /// The window is shown.
    open: bool,
}

impl ExportUi {
    /// The languages an export is made in.
    fn languages(&self) -> Vec<usize> {
        if self.langs.is_empty() { vec![notice_lang()] } else { self.langs.iter().copied().collect() }
    }
}

/// An export the user asked for.
struct ExportRequest {
    pdf: bool,
    scope: ExportScope,
    range: String,
    langs: Vec<usize>,
}

/// An export waiting for its pages: the format, the pages (0-based, in order) and the languages still to write.
struct ExportJob {
    pdf: bool,
    pages: Vec<usize>,
    langs: Vec<usize>,
    /// The file names carry the language: there are several.
    tagged: bool,
    /// What has been written so far.
    written: Vec<String>,
}

impl ExportJob {
    fn new(pdf: bool, pages: Vec<usize>, langs: Vec<usize>) -> ExportJob {
        ExportJob { pdf, pages, tagged: langs.len() > 1, langs, written: vec![] }
    }
}

/// The pages of a notice drawn again in another language, for an export.
struct OtherPages {
    lang: usize,
    build: NoticeBuild,
    pages: Vec<Option<Canvas>>,
}

/// A PDF written page by page, each page drawn at full size and let go once it is in the file: for the browser, whose memory
/// is too small to keep every page at the size asked for, and for the languages other than the application's.
struct PdfStream {
    job: ExportJob,
    lang: usize,
    build: NoticeBuild,
    pdf: tessera_render::PdfWriter,
    /// Where it will be saved.
    file: String,
    /// The next page of the job (an index into `job.pages`) to put in the file.
    next: usize,
    /// Pages drawn ahead of `next`.
    held: std::collections::HashMap<usize, Canvas>,
}

/// The page on screen at full size, drawn apart when the notice is too big to keep every page at that size.
struct Sharp {
    build: NoticeBuild,
    /// The pages wanted now (the one on screen, and the next in the two-page view), and the ones drawn.
    wanted: Vec<usize>,
    done: Vec<(usize, Canvas)>,
    failed: bool,
}

impl Sharp {
    fn canvas(&self, page: usize) -> Option<&Canvas> {
        self.done.iter().find(|(p, _)| *p == page).map(|(_, c)| c)
    }
}

/// The file of an export: `notice.pdf`, `notice-fr.pdf`, `notice-p3-5.pdf`, `notice-fr-02.png`.
fn export_name(stem: &str, lang: Option<&str>, pdf: bool, first: usize, last: usize, whole: bool) -> String {
    let tag = lang.map(|l| format!("-{l}")).unwrap_or_default();
    match (pdf, whole) {
        (true, true) => format!("{stem}{tag}.pdf"),
        (true, false) => format!("{stem}{tag}-p{}-{}.pdf", first + 1, last + 1),
        (false, _) => format!("{stem}{tag}-{:02}.png", first + 1),
    }
}

impl NoticeMode {
    /// What the exported files are called: the model's name (the notice's file without its ending).
    pub(super) fn export_stem(&self) -> String {
        let name = self.save_path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let stem = name.trim_end_matches(".notice.json");
        if stem.is_empty() { "notice".into() } else { stem.into() }
    }
}

/// The pages `1-5, 12, 20-25` names (1-based in the text), 0-based, in order, without doubles, none past `count`.
fn parse_pages(text: &str, count: usize) -> Vec<usize> {
    let mut out = std::collections::BTreeSet::new();
    for part in text.split([',', ';', ' ']).map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (a.trim().parse::<usize>().ok(), b.trim().parse::<usize>().ok()),
            None => (part.parse().ok(), part.parse().ok()),
        };
        if let (Some(a), Some(b)) = (a, b) {
            for n in a.max(1)..=b.min(count) {
                out.insert(n - 1);
            }
        }
    }
    out.into_iter().collect()
}

/// The pages an export of `scope` takes.
fn export_pages(scope: ExportScope, range: &str, current: usize, count: usize, selected: &std::collections::BTreeSet<usize>) -> Vec<usize> {
    match scope {
        ExportScope::All => (0..count).collect(),
        ExportScope::Current => vec![current.min(count.saturating_sub(1))],
        ExportScope::Selection => selected.iter().copied().filter(|&p| p < count).collect(),
        ExportScope::Range => parse_pages(range, count),
    }
}

/// The language the notice is shown and edited in: `NO_PREVIEW` follows the application's.
static PREVIEW_LANG: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);

/// The language of the notice's words: the one picked on the page's corner, else the application's.
pub(super) fn notice_lang() -> usize {
    match PREVIEW_LANG.load(std::sync::atomic::Ordering::Relaxed) {
        l if l < LANGUAGES.len() => l,
        _ => language(),
    }
}

fn set_notice_lang(lang: usize) {
    PREVIEW_LANG.store(lang, std::sync::atomic::Ordering::Relaxed);
}

/// What the panels asked for during a frame.
#[derive(Default)]
struct Actions {
    /// The export in progress was cancelled.
    cancel_export: bool,
    /// The notice changed: pages must be drawn again.
    changed: bool,
    /// The change comes from a slider being dragged: the pages follow it while it moves, not only when it stops.
    live: bool,
    /// Draw the pages again without a step in the history (a gesture still going on).
    redraw: bool,
    /// Another language for the notice's words was picked (an index of `LANGUAGES`).
    lang: Option<usize>,
    /// Cmd/Ctrl + Z, Cmd/Ctrl + Shift + Z (or Y): step back or forward in the notice's history.
    undo: bool,
    redo: bool,
    /// An export was asked for.
    export: Option<ExportRequest>,
    /// Ctrl / Cmd + click on a page of the strip: add it to the selection or take it out.
    toggle_page: Option<usize>,
    /// Shift + click: select from the last page clicked to this one.
    range_to: Option<usize>,
    /// The user dragged in the step's picture by this many pixels: the view turns.
    turn: Option<(f64, f64)>,
    /// ... and let go: the new orientation is the step's.
    turn_done: bool,
    /// The picture taken hold of, on a page of several.
    pick: Option<Subject>,
    /// Take the orientation of the step before (or the nearest earlier one that has one).
    copy_prev: bool,
    /// The angles were typed or dragged in the panel.
    set_angles: Option<(Orientation, bool)>,
    /// Give the step's orientation to the steps of a scope (`false`), or take it back from them (`true`).
    apply: Option<(Scope, bool)>,
    /// A row of the list or a page of the strip was clicked.
    select: Option<Select>,
    /// A chapter was folded or unfolded, or all of them.
    fold: Option<Fold>,
    /// The author cut, joined or reset the chapters.
    chapter_edit: Option<ChapterEdit>,
    /// A custom page asked for at this place.
    add_custom: Option<tessera_stage::CustomPlace>,
    /// A custom page dragged to a place of the list: (its index, the place, among the others of that place).
    move_custom: Option<(usize, tessera_stage::CustomPlace, custom::Order)>,
    delete_custom: Option<usize>,
}

/// What was clicked to show something.
#[derive(Clone, Copy, PartialEq)]
enum Select {
    Step(u32),
    Page(usize),
}

#[derive(Clone, Copy, PartialEq)]
enum Fold {
    Toggle(usize),
    /// `true`: fold every chapter, `false`: unfold them.
    All(bool),
}

#[derive(Clone, Copy, PartialEq)]
enum ChapterEdit {
    /// Start a new chapter at the step on screen.
    Split,
    /// Join the chapter on screen to the one before it.
    Merge,
    /// The chapters follow the model's blocks again.
    Auto,
}

/// The view being turned: the step, the orientation the user has put it in, and the picture drawn from it
/// (shown over the page while the user drags, and until the pages are drawn again).
/// What a 3D picture belongs to: a step's page, the cover, or a chapter's opening page (by chapter index).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Subject {
    Step(u32),
    Cover,
    Chapter(usize),
    /// The sub-assembly of this chapter put on the model.
    Mount(usize),
}

struct Turning {
    subject: Subject,
    orientation: Orientation,
    /// The picture being drawn, if one is on its way back from the GPU.
    job: Option<PreviewJob>,
    texture: Option<egui::TextureHandle>,
    /// The orientation changed since the last picture was started.
    stale: bool,
    /// Kept as the step's orientation: dropped when its page has been drawn again.
    committed: bool,
}

/// What the panels show of the notice. Nothing here draws a page: it is all state to look at.
struct View<'a> {
    /// The pictures of the picture blocks as last drawn, and the framing each was drawn with (to preview a new one).
    block_pics: &'a HashMap<(u32, u32), (u64, tessera_render::Picture)>,
    block_crops: &'a HashMap<(u32, u32), tessera_stage::BlockCrop>,
    /// What the exported files are called.
    export_stem: String,
    infos: &'a [StepInfo],
    /// The chapters (empty when the notice has none to show).
    chapters: &'a [Chapter],
    /// The plan of the pages: the cover, the chapters' openers, the steps, the parts list.
    map: &'a PageMap,
    /// The page on screen, and whether it is a page of steps (the cover and the openers have no picture to turn).
    page_idx: usize,
    on_step_page: bool,
    /// The page on screen is the cover.
    on_cover: bool,
    /// The chapters folded away in the list.
    collapsed: &'a HashSet<usize>,
    /// The author chose where the chapters start.
    manual_chapters: bool,
    /// Small copies of the pages, `None` while not drawn yet.
    thumbs: &'a [Option<egui::TextureHandle>],
    /// The page on screen, full size.
    big: Option<&'a egui::TextureHandle>,
    /// The next page at the size of the view, for the two-page view.
    big_next: Option<(usize, &'a egui::TextureHandle)>,
    page_count: usize,
    /// Pages drawn / pages to draw, while a build is running.
    progress: Option<(usize, usize)>,
    scale: f32,
    /// Where each step's picture sits on its page, in the page's pixels.
    /// Where the 3D picture of the page on screen sits on it (page pixels), when the page has one to turn.
    pic_rect: Option<[i32; 4]>,
    /// The pictures of the other steps on the page: dragging in one makes its step the one on screen, and turns it.
    other_pics: Vec<(Subject, [i32; 4])>,
    /// The picture turned and spoken of is a sub-assembly put on the model.
    on_mount: bool,
    /// The last step of a chapter that the page on screen holds, when its sub-assembly can be put on the model.
    pose: Option<u32>,
    /// The picture of the step on screen as the user is turning it, when he is.
    preview: Option<&'a egui::TextureHandle>,
    /// Which way the step on screen is looked at, and whether the author turned it.
    orientation: Orientation,
    custom: bool,
    /// A step comes before the one on screen: its view can be copied.
    has_prev: bool,
    status: &'a str,
    /// The share of full size the kept pages are drawn at, when it is less (the notice is big).
    reduced: Option<f32>,
    /// The PDF being written: pages done, pages in all, language.
    export_card: Option<(usize, usize, &'a str)>,
    model_name: &'a str,
    /// Where the lists were scrolled last frame: they follow the keyboard only when the step changed.
    list_step: u32,
    list_page: usize,
    strip_page: usize,
    /// The pages picked for an export.
    selected: &'a std::collections::BTreeSet<usize>,
    /// The cameras and compositions of the scene a picture block can show: (id, name, is a composition).
    shots: &'a [(String, String, bool)],
}

/// What the panels say back: where they are looking, so the pages they show are drawn first.
#[derive(Default)]
struct Seen {
    pages: Vec<usize>,
    /// The view shows two pages.
    two: bool,
}

pub struct NoticeMode {
    loaded: Loaded,
    notice: Notice,
    infos: Vec<StepInfo>,
    /// Every page as it was drawn (full size), `None` until it is.
    pages: Vec<Option<Canvas>>,
    /// A small texture of each page, for the lists.
    thumbs: Vec<Option<egui::TextureHandle>>,
    /// The page on screen, as a full-size texture.
    big: Option<(usize, egui::TextureHandle)>,
    page_count: usize,
    /// The pages being drawn, if a build is running.
    build: Option<NoticeBuild>,
    /// Pages drawn out of the pages to draw, while a build is running.
    progress: (usize, usize),
    /// How the pages were drawn relative to the size asked for (1 = full size).
    scale: f32,
    /// The notice changed at this moment and the pages have not been started again yet.
    dirty_since: Option<Instant>,
    /// A slider is being dragged, and when the pages were last drawn for it.
    live_drag: bool,
    live_at: Option<Instant>,
    /// The notice as it was after the last change: what an undo goes back to (taken on the first frame).
    committed: Option<Notice>,
    /// The notices before each change, the latest last; and the ones an undo stepped back from.
    history: Vec<Notice>,
    future: Vec<Notice>,
    /// When the last change was put in the history: changes in quick succession (a drag, typing) make one step.
    history_at: Option<Instant>,
    /// The settings changed since « Save » last wrote them (they are also kept beside the model as they change).
    unsaved: bool,
    /// The pictures of the picture blocks, with what they were drawn from.
    custom_cache: HashMap<(u32, u32), (u64, tessera_render::Picture)>,
    /// The framing each cached picture was drawn with.
    custom_crop: HashMap<(u32, u32), tessera_stage::BlockCrop>,
    /// Pictures on their way back from the GPU (the browser cannot wait for them), with what they were drawn from.
    custom_pending: HashMap<(u32, u32), custom::PendingBlock>,
    /// The first build waits for one frame to be shown (the window must not stay blank).
    first_frame: bool,
    /// Where the notice settings are kept: `<model>.notice.json` next to the model.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    save_path: std::path::PathBuf,
    /// The model file the notice is of (what « Save as » puts in the archive).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    model_path: std::path::PathBuf,
    /// Shared with the other modes, and the revision the pages were built from.
    project: Option<(crate::project::SharedProject, u64)>,
    /// In the browser: what File > Save downloads (see `web_doc`).
    #[cfg(target_arch = "wasm32")]
    web_doc: Option<crate::web_doc::WebDoc>,
    step: u32,
    /// What the lists showed last frame, to draw those pages first.
    seen: Vec<usize>,
    list_step: u32,
    list_page: usize,
    strip_page: usize,
    /// An export waiting for its pages to be drawn.
    export_pending: Option<ExportJob>,
    /// The page on screen drawn again at full size, while the pages kept are smaller (see [`Sharp`]).
    sharp: Option<Sharp>,
    /// The full-size texture on screen is made from the sharp page.
    big_sharp: bool,
    /// The next page, for the two-page view: its texture, and whether it comes from the sharp page.
    big_next: Option<(usize, egui::TextureHandle, bool)>,
    /// The view shows two pages (said by the last frame).
    two_pages: bool,
    /// A PDF being written page by page (see [`PdfStream`]).
    stream: Option<PdfStream>,
    /// An export waits to become a [`PdfStream`] (the file is asked for, the build made, in the next frame).
    start_stream: bool,
    /// The pages of the language being exported, when it is not the application's.
    other: Option<OtherPages>,
    /// The pages picked in the strip for an export, and the one clicked last (where a shift + click starts).
    selected: std::collections::BTreeSet<usize>,
    anchor: usize,
    export_ui: ExportUi,
    chapters: Vec<Chapter>,
    /// The plan of the pages (what `NoticeBuild` builds), known before it is built.
    map: PageMap,
    /// The chapter whose picture on the model was taken hold of last (its page is its last step's).
    mount_held: Option<usize>,
    /// A page shown that is not the page of a step: the cover, a chapter's opener, a parts-list page.
    page_override: Option<usize>,
    /// The chapters folded away in the list.
    collapsed: HashSet<usize>,
    /// The chapters are folded once at the start, all but the one the reader is in.
    folded_at_start: bool,
    /// The LDraw library's release (`2026-10`), when Tessera installed it.
    release: Option<String>,
    /// A build is running (the build itself is kept after it, for the pictures drawn while turning a view).
    running: bool,
    /// Where each step's picture sits on its page.
    rects: HashMap<u32, [i32; 4]>,
    turning: Option<Turning>,
    /// How far the Apply and Reset buttons reach.
    scope: Scope,
    status: String,
}

impl NoticeMode {
    /// The page a step is on.
    fn page_of(&self, step: u32) -> usize {
        self.map.page_of_step(step).unwrap_or(0)
    }

    /// The page on screen: the one the user picked (the cover, an opener...), else the page of the step.
    fn current_page(&self) -> usize {
        self.page_override.filter(|&p| p < self.map.len()).unwrap_or_else(|| self.page_of(self.step))
    }

    /// Whether the page on screen is a page of steps.
    fn on_step_page(&self) -> bool {
        matches!(self.map.pages.get(self.current_page()), Some(PageKind::Steps(_) | PageKind::Attach { .. }))
    }

    /// Plans the pages again now and shows the custom page `i`.
    fn show_custom(&mut self, i: usize) {
        (self.chapters, self.map) = plan(&self.loaded.model, &self.notice);
        if let Some(p) = self.map.pages.iter().position(|k| *k == PageKind::Custom(i)) {
            self.anchor = p;
            self.select(Select::Page(p));
        }
    }

    /// Shows what was clicked in the list or in the strip.
    fn select(&mut self, what: Select) {
        match what {
            Select::Step(s) => {
                self.mount_held = None;
                self.step = s;
                self.page_override = None;
            }
            Select::Page(p) => match self.map.pages.get(p) {
                Some(PageKind::Steps(steps)) => {
                    self.step = steps[0];
                    self.page_override = None;
                }
                Some(PageKind::Attach { step, .. }) => {
                    self.step = *step;
                    self.page_override = None;
                }
                Some(PageKind::ChapterOpener { first_step, .. }) => {
                    self.step = *first_step;
                    self.page_override = Some(p);
                }
                Some(_) => self.page_override = Some(p),
                None => {}
            },
        }
    }
}

/// "land rover defender" -> "Land Rover Defender".
fn title_case(s: &str) -> String {
    s.split(' ').map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join(" ")
}

/// A date as `2026-11-23` from days since 1970-01-01 (civil calendar, proleptic Gregorian).
fn civil(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

/// Today's date, `2026-11-23`.
pub(crate) fn today() -> String {
    let secs = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    civil((secs / 86_400) as i64)
}

/// What a row of the left list is.
#[derive(Clone, Copy)]
enum Row {
    /// The heading of a chapter (folds its rows).
    Chapter(usize),
    /// The heading of the parts list (folds its pages).
    Parts,
    /// A page that is not a page of steps: the cover, a chapter's opener, a page of the parts list.
    Page(usize),
    Step(u32),
}

/// What is folded in the list for the parts list (a chapter is folded by its index).
const PARTS_FOLD: usize = usize::MAX;

impl NoticeMode {
    pub fn with_project(mut self, p: crate::project::SharedProject) -> Self {
        // built from the file on disk: an editor with changes not written yet has already moved the project past 0,
        // and what it holds is newer than the file
        self.project = Some((p, 0));
        self
    }

    /// The editor changed the model: the steps and pages follow.
    fn refresh(&mut self) {
        let Some((p, seen)) = &mut self.project else { return };
        let b = p.borrow();
        let Some((rev, text)) = b.newer_than(*seen) else { return };
        *seen = rev;
        if let Ok(l) = b.lib.load_text(text) {
            self.infos = steps(&l.model);
            self.step = self.step.min(self.infos.len().max(1) as u32);
            self.loaded = l;
            self.dirty_since = Some(Instant::now() - SETTLE);
        }
    }

    /// Notice settings that did not come from a file next to the model (an archive opened in a browser).
    /// In the browser: the model and file that File > Save puts in the archive it downloads.
    #[cfg(target_arch = "wasm32")]
    pub fn with_web_doc(mut self, doc: crate::web_doc::WebDoc) -> Self {
        self.web_doc = Some(doc);
        self
    }

    pub fn with_notice(mut self, json: Option<&str>) -> Self {
        if let Some(notice) = json.and_then(|s| Notice::from_json(s).ok()) {
            (self.chapters, self.map) = plan(&self.loaded.model, &notice);
            self.notice = notice;
        }
        self
    }

    pub fn new(_win: &mut Win, loaded: Loaded, model_path: &Path) -> NoticeMode {
        let infos = steps(&loaded.model);
        let save_path = model_path.with_extension("notice.json");
        let notice = std::fs::read_to_string(&save_path).ok().and_then(|s| Notice::from_json(&s).ok()).unwrap_or_default();
        let (initial_chapters, initial_map) = plan(&loaded.model, &notice);
        // the LDraw library's release, when Tessera installed it (the browser has no folder)
        #[cfg(not(target_arch = "wasm32"))]
        let release = crate::library::find_ldraw(None).ok().and_then(|d| crate::ldraw_setup::installed_release(&d)).map(|c| crate::ldraw_setup::release_label(&c));
        #[cfg(target_arch = "wasm32")]
        let release: Option<String> = None;
        // The pages are started by the first frames, after the window has been shown once.
        NoticeMode {
            loaded,
            notice,
            infos,
            pages: vec![],
            thumbs: vec![],
            big: None,
            page_count: 0,
            build: None,
            progress: (0, 0),
            scale: 1.0,
            dirty_since: Some(Instant::now() - SETTLE),
            live_drag: false,
            live_at: None,
            unsaved: false,
            committed: None,
            history: Vec::new(),
            future: Vec::new(),
            history_at: None,
            custom_cache: HashMap::new(),
            custom_crop: HashMap::new(),
            custom_pending: HashMap::new(),
            first_frame: true,
            save_path,
            model_path: model_path.to_path_buf(),
            project: None,
            #[cfg(target_arch = "wasm32")]
            web_doc: None,
            step: 1,
            seen: vec![],
            list_step: 0,
            list_page: usize::MAX,
            strip_page: usize::MAX,
            export_pending: None,
            sharp: None,
            big_sharp: false,
            big_next: None,
            two_pages: false,
            stream: None,
            start_stream: false,
            other: None,
            selected: Default::default(),
            anchor: 0,
            export_ui: ExportUi { pdf: true, scope: ExportScope::All, range: String::new(), langs: Default::default(), open: false },
            chapters: initial_chapters,
            map: initial_map,
            mount_held: None,
            page_override: None,
            collapsed: HashSet::new(),
            folded_at_start: false,
            release,
            running: false,
            rects: HashMap::new(),
            turning: None,
            scope: Scope::Step,
            status: String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_studio_ui::testkit::Screen;

    #[test]
    fn pages_typed_as_a_range_become_page_numbers() {
        assert_eq!(parse_pages("1-3, 7, 9-10", 20), vec![0, 1, 2, 6, 8, 9]);
        assert_eq!(parse_pages("5 2-3 3", 20), vec![1, 2, 4], "in order, without doubles, space or comma between");
        assert_eq!(parse_pages("18-30", 20), vec![17, 18, 19], "none past the last page");
        assert_eq!(parse_pages("0, abc, -", 20), Vec::<usize>::new(), "what is not a page is ignored");
    }

    #[test]
    fn days_since_the_epoch_become_a_date() {
        assert_eq!(civil(0), "1970-01-01");
        assert_eq!(civil(19_783), "2024-03-01");
        assert_eq!(civil(20_434), "2025-12-12");
        assert_eq!(civil(11_016), "2000-02-29");
    }

    #[test]
    fn a_file_name_becomes_a_subtitle() {
        assert_eq!(title_case("land rover defender"), "Land Rover Defender");
        assert_eq!(title_case(""), "");
    }

    /// What the panels are shown with: a model of two steps and the plan of its notice.
    struct Panels {
        notice: Notice,
        infos: Vec<StepInfo>,
        chapters: Vec<Chapter>,
        map: PageMap,
        step: u32,
        scope: Scope,
        export: ExportUi,
        shell: tessera_studio_ui::shell::Shell,
        collapsed: HashSet<usize>,
        selected: std::collections::BTreeSet<usize>,
    }

    impl Panels {
        fn new() -> Panels {
            let mem = tessera_core::MemSource::new();
            mem.add("parts/3001.dat", "0 Brick 2 x 4\n3 16 0 0 0 1 0 0 0 1 0\n");
            let colors = tessera_core::parse_ldconfig("0 !COLOUR Red CODE 4 VALUE #C91A09 EDGE #333333\n");
            let lib = crate::library::Library::Mem { mem, colors };
            let text = "1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 STEP\n1 4 0 -24 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
            let model = lib.load_text(text).expect("builds").model;
            let notice = Notice::default();
            let infos = steps(&model);
            let (chapters, map) = plan(&model, &notice);
            assert_eq!(infos.len(), 2);
            Panels { notice, infos, chapters, map, step: 1, scope: Scope::Step, export: ExportUi { pdf: true, scope: ExportScope::All, range: String::new(), langs: Default::default(), open: false }, shell: tessera_studio_ui::shell::Shell::new(tessera_studio_ui::shell::ModeId::Notice), collapsed: Default::default(), selected: Default::default() }
        }

        fn draw(&mut self, ui: &mut egui::Ui) -> Actions {
            let page_idx = self.map.page_of_step(self.step).unwrap_or(0);
            let (no_pics, no_crops) = (HashMap::new(), HashMap::new());
            let view = View {
                export_stem: "notice".to_string(),
                infos: &self.infos,
                chapters: &self.chapters,
                map: &self.map,
                page_idx,
                on_step_page: true,
                on_cover: false,
                collapsed: &self.collapsed,
                manual_chapters: false,
                thumbs: &[],
                big: None,
                page_count: self.map.len(),
                progress: None,
                scale: 1.0,
                pic_rect: None,
                other_pics: vec![],
                pose: None,
                on_mount: false,
                preview: None,
                orientation: Orientation::DEFAULT,
                block_pics: &no_pics,
                block_crops: &no_crops,
                custom: false,
                has_prev: self.step > 1,
                status: "",
                reduced: None,
                export_card: None,
                big_next: None,
                model_name: "car",
                list_step: 0,
                list_page: usize::MAX,
                strip_page: usize::MAX,
                selected: &self.selected,
                shots: &[],
            };
            draw(ui, &mut self.shell, &mut self.notice, &mut self.step, &mut self.scope, &mut self.export, &view, &mut Seen::default())
        }
    }

    fn open() -> (Screen, Panels) {
        let (mut screen, mut p) = (Screen::new(1500.0, 1800.0), Panels::new());
        screen.show(|ui| p.draw(ui));
        (screen, p)
    }

    #[test]
    fn showing_the_notice_asks_for_nothing() {
        let (mut screen, mut p) = open();
        let act = screen.show(|ui| p.draw(ui));
        assert!(!act.changed && !act.turn_done && !act.copy_prev);
        assert!(act.export.is_none() && act.select.is_none() && act.apply.is_none() && act.set_angles.is_none());
        assert!(act.fold.is_none() && act.chapter_edit.is_none() && act.turn.is_none());
        assert!(screen.sees("car") && screen.sees(&t("notice.drawing")), "{:?}", screen.written());
    }

    #[test]
    fn a_row_of_the_list_selects_its_step() {
        let (mut screen, mut p) = open();
        let act = screen.click(&ta("notice.step", &["2"]), |ui| p.draw(ui));
        assert!(act.select == Some(Select::Step(2)));
    }

    #[test]
    fn the_view_card_applies_and_resets_over_the_chosen_scope() {
        let (mut screen, mut p) = open();
        screen.click(&t("notice.scope_following"), |ui| p.draw(ui));
        assert!(p.scope == Scope::Following);
        let act = screen.click(&t("notice.apply"), |ui| p.draw(ui));
        assert!(act.apply == Some((Scope::Following, false)));
        let act = screen.click(&t("notice.reset_view"), |ui| p.draw(ui));
        assert!(act.apply == Some((Scope::Following, true)));
    }

    #[test]
    fn the_previous_view_can_be_copied_from_the_second_step_on() {
        let (mut screen, mut p) = open();
        assert!(!screen.sees(&t("notice.copy_prev_view")), "nothing comes before the first step");
        p.step = 2;
        screen.show(|ui| p.draw(ui));
        let act = screen.click(&t("notice.copy_prev_view"), |ui| p.draw(ui));
        assert!(act.copy_prev);
    }

    /// Opens the export window, as the menu command does.
    fn open_export(screen: &mut tessera_studio_ui::testkit::Screen, p: &mut Panels) {
        p.export.open = true;
        screen.show(|ui| p.draw(ui));
        screen.show(|ui| p.draw(ui));
    }

    #[test]
    fn the_export_window_asks_for_the_chosen_pages() {
        let (mut screen, mut p) = open();
        open_export(&mut screen, &mut p);
        assert!(screen.sees("PDF") && screen.sees("PNG"));
        let act = screen.click_last(&t("notice.export_go"), |ui| p.draw(ui));
        let asked = act.export.expect("an export");
        assert!(asked.pdf && asked.scope == ExportScope::All);
        assert!(!p.export.open, "the window closes when the export starts");
    }

    #[test]
    fn the_png_tab_asks_for_images() {
        let (mut screen, mut p) = open();
        open_export(&mut screen, &mut p);
        screen.click_last("PNG", |ui| p.draw(ui));
        screen.show(|ui| p.draw(ui));
        let act = screen.click_last(&t("notice.export_go"), |ui| p.draw(ui));
        assert!(!act.export.expect("an export").pdf);
    }

    #[test]
    fn ticking_a_second_language_asks_for_both() {
        let (mut screen, mut p) = open();
        open_export(&mut screen, &mut p);
        let other = (language() + 1) % LANGUAGES.len();
        screen.click_last(LANGUAGES[other].1, |ui| p.draw(ui));
        // the window grew by a line: let it settle before aiming at its button
        screen.show(|ui| p.draw(ui));
        let act = screen.click_last(&t("notice.export_go"), |ui| p.draw(ui));
        let mut langs = act.export.expect("an export").langs;
        langs.sort_unstable();
        assert_eq!(langs, (0..LANGUAGES.len()).collect::<Vec<_>>());
    }

    #[test]
    fn export_files_say_their_language_when_there_are_several() {
        assert_eq!(export_name("notice", None, true, 0, 11, true), "notice.pdf");
        assert_eq!(export_name("notice", Some("fr"), true, 0, 11, true), "notice-fr.pdf");
        assert_eq!(export_name("42110", Some("en"), true, 2, 4, false), "42110-en-p3-5.pdf");
        assert_eq!(export_name("notice", Some("fr"), false, 1, 1, false), "notice-fr-02.png");
    }

    #[test]
    fn the_pages_to_export_follow_the_scope() {
        let picked: std::collections::BTreeSet<usize> = [4, 1].into();
        assert_eq!(export_pages(ExportScope::All, "", 2, 3, &picked), vec![0, 1, 2]);
        assert_eq!(export_pages(ExportScope::Current, "", 2, 6, &picked), vec![2]);
        assert_eq!(export_pages(ExportScope::Selection, "", 2, 6, &picked), vec![1, 4]);
        assert_eq!(export_pages(ExportScope::Range, "2-3", 0, 6, &picked), vec![1, 2]);
    }
}

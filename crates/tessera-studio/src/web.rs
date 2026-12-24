//! The browser entry points, called from JavaScript:
//!
//! ```js
//! import init, { start_studio } from './studio/pkg/tessera_studio.js';
//! await init();
//! // the whole studio, four modes, on a model:
//! await start_studio('canvas', '/ldraw', './ldraw-parts.txt', '/path/model.mpd', 'fr', 'animate', '/scene.json', 'showroom');
//! // the part editor (mode 'part'; the model url is the part, or undefined for a new one), with the primitives list:
//! await start_studio('canvas', '/ldraw', './ldraw-index.txt', '/path/part.dat', 'fr', 'part');
//! ```
//!
//! The page needs a `<canvas id="canvas">` that fills the window (CSS), and the LDraw library
//! served at `ldraw_url` (`LDConfig.ldr`, `parts/`, `p/`). The list for the search box comes from
//! `index_url`: the parts (`tessera-studio index --parts`) to place in a model, the primitives
//! (`tessera-studio index`) to draw a part. Library files are fetched as the model or part asks.

use crate::gpu::AppEvent;
use crate::platform;
use tessera_core::MemSource;
use wasm_bindgen::prelude::*;
use winit::event_loop::EventLoopProxy;

fn err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

/// Is `url` a `.tsra` archive, by its extension?
fn is_archive(url: &str) -> bool {
    url.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case(tessera_player::archive::EXTENSION))
}

async fn fetch_archive(url: &str) -> Result<tessera_player::archive::Archive, JsError> {
    let bytes = platform::fetch_bytes(url).await.map_err(err)?.ok_or_else(|| err(format!("{url} not found")))?;
    tessera_player::archive::Archive::from_bytes(&bytes).map_err(|e| err(format!("{url}: {e}")))
}

/// Fetches what every editor needs before it starts: the colour table, the list of files for the
/// search box (optional) and the file to open (if a URL is given).
async fn gather(
    canvas_id: &str,
    ldraw_url: &str,
    index_url: &str,
    file_url: Option<String>,
    lang: Option<String>,
) -> Result<crate::library::WebStart, JsError> {
    console_error_panic_hook::set_once();
    crate::i18n::init_from_env(lang.or_else(platform::browser_language).as_deref());
    platform::set_canvas(canvas_id).map_err(err)?;
    let base = ldraw_url.trim_end_matches('/').to_string();

    let colors_text = platform::fetch_text(&format!("{base}/LDConfig.ldr"))
        .await
        .map_err(err)?
        .ok_or_else(|| err(format!("{base}/LDConfig.ldr not found")))?;
    load_manifest().await;
    // The list is a convenience: without it the search box is just empty.
    let index_text = platform::fetch_text(index_url).await.ok().flatten().unwrap_or_default();
    let mut archive = None;
    let (file_name, file_text) = match file_url {
        // an archive is a zip: its model is the file, the rest goes on the scene
        Some(url) if is_archive(&url) => {
            let found = fetch_archive(&url).await?;
            // an archive without a model (a scenery to visit) opens on an empty one, the scene applied to it
            let file = match found.model.as_ref() {
                Some(model) => (Some(model.file_name.clone()), Some(String::from_utf8_lossy(&model.bytes).into_owned())),
                None => (None, None),
            };
            archive = Some(found);
            file
        }
        Some(url) => {
            let text = platform::fetch_text(&url).await.map_err(err)?.ok_or_else(|| err(format!("{url} not found")))?;
            (url.rsplit('/').next().map(str::to_string), Some(text))
        }
        None => (None, None),
    };
    Ok(crate::library::WebStart { base, colors_text, index_text, file_name, file_text, archive })
}

/// Shows or hides the performance bubble (what F3 does, for browsers that keep the key for themselves); `on` sets it, none
/// toggles it. Gives whether it is shown.
#[wasm_bindgen]
pub fn toggle_perf(on: Option<bool>) -> bool {
    match on {
        Some(on) => crate::perf::set_enabled(on),
        None => crate::perf::toggle(),
    }
    crate::perf::enabled()
}

/// Works a ground job out (see `tessera_render::run_job`): called by `web/src/js/ground-worker.js`, in a worker, so that the page does not freeze
/// while the ground is rebuilt. An empty answer is a failure.
#[wasm_bindgen]
pub fn ground_job(job: &[u8]) -> Vec<u8> {
    tessera_render::run_job(job).unwrap_or_else(|e| {
        platform::log(&format!("ground job: {e}"));
        Vec::new()
    })
}

/// Starts the whole studio on the canvas: the four modes (Viewer, Edit, Animate, Notice) on one
/// model, as on the desktop. `model_url` is the model to open (none: an empty one to edit), `mode`
/// the mode to start in (`viewer`, `edit`, `animate`, `notice`), `scene_url` a scene saved by the
/// studio, `stage` the name of a setting.
#[wasm_bindgen]
pub async fn start_studio(
    canvas_id: String,
    ldraw_url: String,
    index_url: String,
    model_url: Option<String>,
    lang: Option<String>,
    mode: Option<String>,
    scene_url: Option<String>,
    stage: Option<String>,
    compare_url: Option<String>,
) -> Result<(), JsError> {
    let start = gather(&canvas_id, &ldraw_url, &index_url, model_url, lang).await?;
    let scene = match scene_url {
        Some(url) => Some(platform::fetch_text(&url).await.map_err(err)?.ok_or_else(|| err(format!("{url} not found")))?),
        None => None,
    };
    // `?compare=`: the reference the file opened is reviewed against (an address, or `library`)
    if let Some(reference) = compare_url.filter(|c| !c.is_empty()) {
        let (Some(name), Some(text)) = (start.file_name.clone(), start.file_text.clone()) else { return Err(err(crate::i18n::t("review.no_proposal"))) };
        let reference = if reference == "library" {
            if !crate::modes::is_part_file(&name) {
                return Err(err(crate::i18n::t("review.library_parts_only")));
            }
            let lower = name.to_lowercase();
            let mut found = None;
            for dir in ["parts", "p"] {
                if found.is_none() {
                    found = platform::fetch_text(&format!("{}/{dir}/{lower}", start.base)).await.ok().flatten();
                }
            }
            let text = found.ok_or_else(|| err(crate::i18n::ta("review.not_in_library", &[&lower])))?;
            crate::modes::compare::Document { name: crate::i18n::t("review.official"), text }
        } else {
            let (name, text) = if is_archive(&reference) {
                let model = fetch_archive(&reference).await?.model.ok_or_else(|| err(crate::i18n::t("archive.no_model_open")))?;
                (model.file_name, String::from_utf8_lossy(&model.bytes).into_owned())
            } else {
                let text = platform::fetch_text(&reference).await.map_err(err)?.ok_or_else(|| err(format!("{reference} not found")))?;
                (reference.rsplit('/').next().unwrap_or_default().to_string(), text)
            };
            if crate::modes::is_part_file(&name) != crate::modes::is_part_file(&start.file_name.clone().unwrap_or_default()) {
                return Err(err(crate::i18n::t("review.same_kind")));
            }
            crate::modes::compare::Document { name, text }
        };
        return crate::web_studio::review(start, reference, crate::modes::compare::Document { name, text }).await.map_err(err);
    }
    crate::web_studio::run(start, mode, scene, stage).await.map_err(err)
}

thread_local! {
    /// The files of the library (`ldraw-files.txt`, made by `web/build-app.sh`): lower-case path ->
    /// path as the server has it. Empty when the manifest is missing: then every folder is tried.
    static MANIFEST: std::cell::RefCell<std::collections::HashMap<String, String>> = Default::default();
}

/// Reads the manifest of the library next to the page (a missing one is not an error).
async fn load_manifest() {
    let text = platform::fetch_text("./ldraw-files.txt").await.ok().flatten().unwrap_or_default();
    let map = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| (l.to_lowercase(), l.to_string())).collect();
    MANIFEST.with(|m| *m.borrow_mut() = map);
}

/// Fetches `names` (as the library asks for them: `parts/`, then `p/`, then `models/`) into `mem`.
/// With the manifest only the folders that have the file are asked; without it, each in turn.
pub async fn fetch_into(mem: &MemSource, base: &str, names: Vec<String>) {
    let one = |name: String| {
        let (mem, base) = (mem.clone(), base.to_string());
        async move {
            for dir in ["parts", "p", "models"] {
                let key = format!("{dir}/{name}").to_lowercase().replace('\\', "/");
                let path = MANIFEST.with(|m| {
                    let m = m.borrow();
                    if m.is_empty() {
                        Some(format!("{dir}/{name}"))
                    } else {
                        m.get(&key).cloned()
                    }
                });
                let Some(path) = path else { continue };
                if let Ok(Some(text)) = platform::fetch_text(&format!("{base}/{path}")).await {
                    mem.add(&format!("{dir}/{name}"), &text);
                    return;
                }
            }
            mem.mark_absent(&name);
        }
    };
    // A few at a time: a part pulls in dozens of primitives.
    for chunk in names.chunks(32) {
        futures_util::future::join_all(chunk.iter().cloned().map(one)).await;
    }
}

/// Fetches `names` into `mem` in the background, then tells the editor to build again.
pub fn fetch_library(mem: MemSource, base: String, names: Vec<String>, proxy: EventLoopProxy<AppEvent>) {
    wasm_bindgen_futures::spawn_local(async move {
        fetch_into(&mem, &base, names).await;
        let _ = proxy.send_event(AppEvent::LibraryReady);
    });
}

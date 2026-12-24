//! What the MCP tools do in the Notice mode, on the main thread: the pages the author lays out by hand
//! (blocks of pictures and text, with arrows), the pages as pictures, the PDF, the save.

use super::*;
use crate::mcp::McpReply;
use serde_json::{json, Value};
use tessera_stage::{Block, CustomPlace};

fn text<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn json_reply(v: Value) -> Result<McpReply, String> {
    Ok(McpReply::Json(v))
}

/// Where a custom page goes: `place` is `start`, `after_cover` (the default), `after_contents`, `before_parts`,
/// `end`, or `before_chapter`, `after_opener`, `after_step` with the step in `step`.
fn place_of(args: &Value) -> Result<CustomPlace, String> {
    let step = || args.get("step").and_then(Value::as_u64).map(|s| s as u32).ok_or("this place wants a `step`");
    Ok(match text(args, "place").unwrap_or("after_cover") {
        "start" => CustomPlace::Start,
        "after_cover" => CustomPlace::AfterCover,
        "after_contents" => CustomPlace::AfterContents,
        "before_parts" => CustomPlace::BeforeParts,
        "end" => CustomPlace::End,
        "before_chapter" => CustomPlace::BeforeChapter(step()?),
        "after_opener" => CustomPlace::AfterOpener(step()?),
        "after_step" => CustomPlace::AfterStep(step()?),
        other => return Err(format!("unknown place `{other}` (start, after_cover, after_contents, before_parts, end, before_chapter, after_opener, after_step)")),
    })
}

fn kind_name(k: &PageKind) -> String {
    match k {
        PageKind::Cover => "cover".into(),
        PageKind::ChapterOpener { chapter, .. } => format!("chapter_opener:{}", chapter + 1),
        PageKind::Steps(s) => format!("steps:{}", s.iter().map(u32::to_string).collect::<Vec<_>>().join(",")),
        PageKind::Attach { step, .. } => format!("attach:{step}"),
        PageKind::PartsList(n) => format!("parts_list:{}", n + 1),
        PageKind::Contents => "contents".into(),
        PageKind::Credits => "credits".into(),
        PageKind::Custom(i) => format!("custom:{}", i),
    }
}

impl NoticeMode {
    /// The pages are to be drawn again now.
    fn mcp_changed(&mut self) {
        (self.chapters, self.map) = plan(&self.loaded.model, &self.notice);
        self.dirty_since = Some(Instant::now() - SETTLE);
        self.unsaved = true;
    }

    /// Pages are still to be drawn (a window that is not on screen draws no frame, so `running` can lag behind).
    fn is_building(&self) -> bool {
        self.dirty_since.is_some() || !self.custom_pending.is_empty() || self.drawn_count() < self.map.len()
    }

    fn drawn_count(&self) -> usize {
        self.pages.iter().filter(|p| p.is_some()).count()
    }

    fn mcp_state(&self, win: &Win) -> Value {
        let shots: Vec<Value> = win
            .ui
            .state
            .shots
            .cameras
            .iter()
            .map(|c| json!({"id": c.id, "name": c.name, "composition": false}))
            .chain(win.ui.state.stage.state.compositions.iter().map(|c| json!({"id": c.id, "name": c.name, "composition": true})))
            .collect();
        json!({
            "mode": "notice",
            "model": self.loaded.model.name,
            "unsaved": self.unsaved,
            "pages": self.map.len(),
            "drawn": self.drawn_count(),
            "building": self.is_building(),
            "page_on_screen": self.current_page() + 1,
            "page_kinds": self.map.pages.iter().enumerate().filter(|(_, k)| !matches!(k, PageKind::Steps(_))).map(|(i, k)| format!("{}: {}", i + 1, kind_name(k))).collect::<Vec<_>>(),
            "step_pages": "the other pages (not listed) are pages of build steps",
            "page_size": self.notice.layout.size(),
            "custom_pages": self.notice.custom,
            "pictures_can_show": shots,
            "notes": "pages are numbered from 1 in `capture` and `notice_export_pdf`; custom pages are found by their `id`; rects and arrow targets are fractions of the page; the pages are drawn a moment after each change (see `building` and `drawn`)",
        })
    }

    pub(super) fn mcp_exec(&mut self, win: &mut Win, tool: &str, args: &Value) -> Result<McpReply, String> {
        let answer = self.mcp_run(win, tool, args);
        // the pages are drawn from the frames: ask for one even when the window is hidden
        win.window.request_redraw();
        answer
    }

    fn mcp_run(&mut self, win: &mut Win, tool: &str, args: &Value) -> Result<McpReply, String> {
        match tool {
            "app_state" => json_reply(self.mcp_state(win)),
            "notice_page_add" => {
                let name = text(args, "name").unwrap_or("Page").to_string();
                let place = place_of(args)?;
                let i = self.notice.add_custom(&name, place);
                let id = self.notice.custom[i].id;
                if let Some(b) = args.get("blocks").filter(|b| !b.is_null()) {
                    let blocks: Vec<Block> = serde_json::from_value(b.clone()).map_err(|e| format!("`blocks`: {e}"))?;
                    self.notice.custom[i].blocks = blocks;
                }
                if let Some(c) = args.get("in_contents").and_then(Value::as_bool) {
                    self.notice.custom[i].in_contents = c;
                }
                self.mcp_changed();
                let at = self.map.pages.iter().position(|k| *k == PageKind::Custom(i)).map(|p| p + 1);
                json_reply(json!({"page_id": id, "page_number": at}))
            }
            "notice_page_remove" => {
                let id = args.get("page_id").and_then(Value::as_u64).ok_or("missing `page_id`")? as u32;
                let i = self.notice.custom.iter().position(|p| p.id == id).ok_or_else(|| format!("no custom page {id}"))?;
                self.notice.custom.remove(i);
                self.page_override = Some(0);
                self.mcp_changed();
                json_reply(json!({"pages": self.map.len()}))
            }
            "notice_block_set" => {
                let id = args.get("page_id").and_then(Value::as_u64).ok_or("missing `page_id`")? as u32;
                let mut value = args.get("block").cloned().ok_or("missing `block`")?;
                let page = self.notice.custom.iter_mut().find(|p| p.id == id).ok_or_else(|| format!("no custom page {id}"))?;
                // a block without an id is a new one
                if let Some(o) = value.as_object_mut() {
                    if !o.contains_key("id") {
                        o.insert("id".into(), json!(page.blocks.iter().map(|b| b.id).max().map_or(1, |m| m + 1)));
                    }
                }
                let block: Block = serde_json::from_value(value).map_err(|e| format!("`block`: {e}"))?;
                let block_id = block.id;
                match page.blocks.iter_mut().find(|b| b.id == block_id) {
                    Some(old) => *old = block,
                    None => page.blocks.push(block),
                }
                self.mcp_changed();
                json_reply(json!({"block_id": block_id, "blocks": self.notice.custom.iter().find(|p| p.id == id).map_or(0, |p| p.blocks.len())}))
            }
            "notice_block_remove" => {
                let id = args.get("page_id").and_then(Value::as_u64).ok_or("missing `page_id`")? as u32;
                let block = args.get("block_id").and_then(Value::as_u64).ok_or("missing `block_id`")? as u32;
                let page = self.notice.custom.iter_mut().find(|p| p.id == id).ok_or_else(|| format!("no custom page {id}"))?;
                let before = page.blocks.len();
                page.blocks.retain(|b| b.id != block);
                if page.blocks.len() == before {
                    return Err(format!("no block {block} on page {id}"));
                }
                self.custom_cache.remove(&(id, block));
                self.mcp_changed();
                json_reply(json!({"blocks": self.notice.custom.iter().find(|p| p.id == id).map_or(0, |p| p.blocks.len())}))
            }
            "notice_show_page" => {
                let n = args.get("page").and_then(Value::as_u64).ok_or("missing `page`")? as usize;
                if n == 0 || n > self.map.len() {
                    return Err(format!("page {n}: the notice has {} pages", self.map.len()));
                }
                self.select(Select::Page(n - 1));
                json_reply(json!({"page_on_screen": self.current_page() + 1}))
            }
            "capture" => {
                let n = args.get("page").and_then(Value::as_u64).map_or(self.current_page() + 1, |p| p as usize);
                if n == 0 || n > self.map.len() {
                    return Err(format!("page {n}: the notice has {} pages", self.map.len()));
                }
                let canvas = self.pages.get(n - 1).and_then(|c| c.as_ref()).ok_or_else(|| format!("page {n} is not drawn yet ({} of {}): ask again in a moment", self.drawn_count(), self.map.len()))?;
                let png = encode_png(canvas)?;
                Ok(McpReply::Png(png, json!({"page": n, "of": self.map.len(), "width": canvas.w, "height": canvas.h})))
            }
            "notice_export_pdf" => {
                let overwrite = args.get("overwrite").and_then(Value::as_bool).unwrap_or(false);
                let path = crate::mcp_access::access().write_file(text(args, "path").ok_or("missing `path`")?, &["pdf"], overwrite)?;
                if self.is_building() {
                    return Err(format!("the pages are still being drawn ({} of {}): ask again in a moment", self.drawn_count(), self.map.len()));
                }
                let pages: Vec<usize> = (0..self.map.len()).collect();
                // the pages move out of their slots for the writer, and back: nothing is copied
                let canvases: Vec<Canvas> = self.pages.iter_mut().filter_map(Option::take).collect();
                let built = self.build_pdf(&pages, &canvases);
                for (slot, c) in self.pages.iter_mut().zip(canvases) {
                    *slot = Some(c);
                }
                let pdf = built?;
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                }
                std::fs::write(&path, &pdf).map_err(|e| format!("{}: {e}", path.display()))?;
                json_reply(json!({"written": path, "pages": pages.len(), "bytes": pdf.len()}))
            }
            "notice_save" => {
                // the notice kept beside the model, then (with a path) written into a .tsra: the model and the notice
                // are updated, the staging, cameras and animation of the archive stay as they are
                crate::platform::write_file(&self.save_path, self.notice.to_json()).map_err(|e| e.to_string())?;
                self.unsaved = false;
                match text(args, "path") {
                    None => json_reply(json!({"written": self.save_path})),
                    Some(p) => {
                        let overwrite = args.get("overwrite").and_then(Value::as_bool).unwrap_or(false);
                        let path = crate::mcp_access::access().write_file(p, &["tsra"], overwrite)?;
                        let base = path.is_file().then_some(path.as_path());
                        crate::archive_io::save_model(&path, &self.model_path, base)?;
                        json_reply(json!({"written": path, "notice": self.save_path}))
                    }
                }
            }
            other if other.starts_with("edit_") => Err(format!("`{other}` needs the model editor: switch to the Edit mode")),
            other => Err(format!("`{other}` is not a tool of the Notice mode (the scene tools are in the Viewer)")),
        }
    }
}

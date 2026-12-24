//! What the MCP tools do in the model editor, on the main thread.
//!
//! Places are those of the LDraw file being edited: LDU, Y pointing down. Edits are exact (an
//! overlap is reported, not refused) and each call is one undo step.

use super::{bounds_of, ground, Data, EditMode, BACKGROUND};
use crate::gpu::Win;
use crate::mcp::McpReply;
use crate::workspace::Visibility;
use serde_json::{json, Value};
use tessera_core::math::Mat;
use tessera_core::{normalize_file_name, Placed};
use tessera_render::View;

fn text<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn flag(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(Value::as_bool)
}

fn int(args: &Value, key: &str) -> Option<i64> {
    args.get(key).and_then(Value::as_i64)
}

fn num(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(Value::as_f64)
}

fn numbers<const N: usize>(args: &Value, key: &str) -> Result<Option<[f64; N]>, String> {
    let Some(v) = args.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
    let list: Vec<f64> = v.as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
    list.try_into().map(Some).map_err(|_| format!("`{key}` wants {N} numbers"))
}

/// A part name as the file would write it.
fn part_name(name: &str) -> String {
    let n = normalize_file_name(name);
    if n.contains('.') {
        n
    } else {
        format!("{n}.dat")
    }
}

/// Row-major 3x4 from a position and, optionally, the nine numbers of a rotation.
fn place(position: [f64; 3], r: [f64; 9]) -> Mat {
    [r[0], r[1], r[2], position[0], r[3], r[4], r[5], position[1], r[6], r[7], r[8], position[2]]
}

fn rotation(m: &Mat) -> [f64; 9] {
    [m[0], m[1], m[2], m[4], m[5], m[6], m[8], m[9], m[10]]
}

fn axis(name: Option<&str>) -> Result<usize, String> {
    match name.unwrap_or("y") {
        "x" => Ok(0),
        "y" => Ok(1),
        "z" => Ok(2),
        other => Err(format!("unknown axis `{other}` (x, y, z)")),
    }
}

impl Data {
    fn line_json(&mut self, p: &Placed) -> Value {
        let seen = match self.ws.visibility(p.id) {
            Visibility::Shown => "shown",
            Visibility::Ghost => "ghost",
            Visibility::Hidden => "hidden",
        };
        let size = self.ws.aabb(&p.part, &p.matrix).map(|b| json!({"min": b.min, "max": b.max}));
        json!({
            "id": p.id,
            "part": p.part,
            "description": self.ws.builder.part_description(&p.part),
            "color": p.color,
            "position": [p.matrix[3], p.matrix[7], p.matrix[11]],
            "rotation": rotation(&p.matrix),
            "step": self.ws.ed.doc.step_of(p.id),
            "box": size,
            "selected": self.ws.is_selected(p.id),
            "visibility": seen,
        })
    }

    /// What most tools answer: the state of the selection after the call.
    fn summary(&mut self) -> Value {
        json!({
            "selection": self.ws.selection(),
            "lines": self.ws.ed.doc.len(),
            "overlapping_the_selection": self.ws.selection_overlaps(),
            "dirty": self.dirty(),
        })
    }

    fn edit_state(&mut self) -> Value {
        let files = self.ws.ed.doc.file_names();
        json!({
            "mode": "edit",
            "units": "LDU, Y points down; a stud is 20, a plate 8, a brick 24",
            "path": self.path,
            "dirty": self.dirty(),
            "files": files,
            "active_file": self.ws.ed.doc.active(),
            "lines": self.ws.ed.doc.len(),
            "steps": self.ws.ed.doc.step_count(),
            "selection": self.ws.selection(),
            "hidden": self.ws.hidden_count(),
            "avoid_overlaps": self.ws.avoid_overlaps,
            "rest_on_support": self.ws.gravity,
            "can_undo": self.ws.ed.can_undo(),
            "can_redo": self.ws.ed.can_redo(),
        })
    }

    /// The lines matching the filters of `args` (`ids`, `part`, `color`, `step`; no filter: all).
    fn matching(&self, args: &Value) -> Result<Vec<Placed>, String> {
        let ids: Option<Vec<u64>> = args.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect());
        if let Some(bad) = ids.iter().flatten().find(|id| !self.ws.ed.doc.parts().any(|p| p.id == **id)) {
            return Err(format!("no line {bad} in the file being edited"));
        }
        let part = text(args, "part").map(part_name);
        let (color, step) = (int(args, "color"), int(args, "step"));
        Ok(self
            .ws
            .ed
            .doc
            .parts()
            .filter(|p| ids.as_ref().is_none_or(|l| l.contains(&p.id)))
            .filter(|p| part.as_ref().is_none_or(|n| normalize_file_name(&p.part) == *n))
            .filter(|p| color.is_none_or(|c| p.color as i64 == c))
            .filter(|p| step.is_none_or(|s| self.ws.ed.doc.step_of(p.id).map(i64::from) == Some(s)))
            .cloned()
            .collect())
    }

    /// Why an edit was refused: the same part at that place, if that was it.
    fn refused(&mut self, otherwise: &str) -> String {
        if std::mem::take(&mut self.ws.refused_double) {
            "the same part is already there".into()
        } else {
            otherwise.into()
        }
    }

    fn need_selection(&self) -> Result<(), String> {
        if self.ws.selection().is_empty() {
            Err("nothing is selected: use edit_select first".into())
        } else {
            Ok(())
        }
    }

    fn known_part(&mut self, name: &str) -> Result<String, String> {
        let name = part_name(name);
        self.ws.info(&name).map(|_| name.clone()).ok_or_else(|| format!("part not found, or without geometry: {name}"))
    }

    /// The tools that only need the document. `Ok((answer, changed))`: `changed` asks for a redraw
    /// of the model.
    pub(super) fn mcp_edit(&mut self, tool: &str, args: &Value) -> Result<(Value, bool), String> {
        match tool {
            "app_state" => Ok((self.edit_state(), false)),
            "edit_list" => {
                let lines = self.matching(args)?;
                let offset = int(args, "offset").unwrap_or(0).max(0) as usize;
                let limit = int(args, "limit").unwrap_or(100).clamp(1, 1000) as usize;
                let page: Vec<Value> = lines.iter().skip(offset).take(limit).map(|p| self.line_json(p)).collect();
                Ok((json!({"total": lines.len(), "offset": offset, "lines": page}), false))
            }
            "edit_select" => {
                let filtered = ["ids", "part", "color", "step"].iter().any(|k| args.get(k).is_some_and(|v| !v.is_null()));
                let lines = if filtered || flag(args, "all") == Some(true) { self.matching(args)? } else { Vec::new() };
                if flag(args, "add") != Some(true) {
                    self.ws.select_only(None);
                }
                for p in lines {
                    if !self.ws.is_selected(p.id) {
                        self.ws.toggle_selected(p.id);
                    }
                }
                Ok((self.summary(), true))
            }
            "edit_move" => {
                self.need_selection()?;
                let d = numbers::<3>(args, "delta")?.ok_or("missing `delta`")?;
                if !self.ws.translate_selected(d, flag(args, "settle") == Some(true)) {
                    return Err(self.refused("the selection cannot be moved"));
                }
                Ok((self.summary(), true))
            }
            "edit_rotate" => {
                self.need_selection()?;
                let quarters = int(args, "quarters").unwrap_or(1) as i32;
                if !self.ws.turn_selected(axis(text(args, "axis"))?, quarters) {
                    return Err(self.refused("the selection cannot be turned (no geometry)"));
                }
                Ok((self.summary(), true))
            }
            "edit_place" => {
                let id = args.get("id").and_then(Value::as_u64).ok_or("missing `id`")?;
                let m = self.ws.ed.doc.parts().find(|p| p.id == id).map(|p| p.matrix).ok_or_else(|| format!("no line {id}"))?;
                let position = numbers::<3>(args, "position")?.unwrap_or([m[3], m[7], m[11]]);
                let r = numbers::<9>(args, "rotation")?.unwrap_or_else(|| rotation(&m));
                if !self.ws.set_place(id, place(position, r)) {
                    return Err(self.refused("the line cannot be placed there"));
                }
                self.ws.select_only(Some(id));
                Ok((self.summary(), true))
            }
            "edit_add" => {
                let part = self.known_part(text(args, "part").ok_or("missing `part`")?)?;
                let color = int(args, "color").map_or(self.color, |c| c as i32);
                let id = match numbers::<3>(args, "position")? {
                    Some(position) => {
                        let r = numbers::<9>(args, "rotation")?.unwrap_or([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
                        match self.ws.add_at(&part, color, place(position, r)) {
                            Some(id) => id,
                            None => return Err(self.refused("the part cannot be added there")),
                        }
                    }
                    // dropped like a part chosen in the palette: on the lattice, onto what is there
                    None => self.ws.add(&part, color, num(args, "x").unwrap_or(0.0), num(args, "z").unwrap_or(0.0)).ok_or("no free place for it there")?,
                };
                let mut out = self.summary();
                out["id"] = json!(id);
                Ok((out, true))
            }
            "edit_color" => {
                self.need_selection()?;
                self.ws.set_color_selected(int(args, "color").ok_or("missing `color`")? as i32);
                Ok((self.summary(), true))
            }
            "edit_delete" => {
                self.need_selection()?;
                self.ws.remove_selected();
                Ok((self.summary(), true))
            }
            "edit_duplicate" => {
                self.need_selection()?;
                if !self.ws.duplicate_selected() {
                    return Err("no free place beside the selection".into());
                }
                Ok((self.summary(), true))
            }
            "edit_clipboard" => {
                let done = match text(args, "action").ok_or("missing `action`")? {
                    "copy" => self.ws.copy_selected(),
                    "cut" => self.ws.cut_selected(),
                    "paste" => self.ws.paste(),
                    other => return Err(format!("unknown action `{other}` (copy, cut, paste)")),
                };
                if !done {
                    return Err("nothing to copy or paste".into());
                }
                Ok((self.summary(), true))
            }
            "edit_step" => {
                self.need_selection()?;
                let done = match (int(args, "move"), flag(args, "end_here")) {
                    (Some(d), _) => self.ws.move_selected_step(d as i32),
                    (None, Some(true)) => self.ws.end_step_after_selected(),
                    _ => return Err("give `move` (-1, 1...) or `end_here`".into()),
                };
                if !done {
                    return Err("no such step, or nothing to change".into());
                }
                let mut out = self.summary();
                out["step"] = json!(self.ws.selected_step().map(|s| s.0));
                Ok((out, true))
            }
            "edit_visibility" => {
                if let Some(ghost) = flag(args, "ghost") {
                    self.ws.ghost_rest = ghost;
                }
                match text(args, "action").ok_or("missing `action`")? {
                    "hide" => {
                        self.need_selection()?;
                        self.ws.hide_selected();
                    }
                    "hide_others" => {
                        self.need_selection()?;
                        self.ws.hide_others();
                    }
                    "show_all" => {
                        self.ws.show_all();
                    }
                    other => return Err(format!("unknown action `{other}` (hide, hide_others, show_all)")),
                }
                Ok((json!({"hidden": self.ws.hidden_count(), "selection": self.ws.selection()}), true))
            }
            "edit_open_file" => {
                let names = self.ws.ed.doc.file_names();
                let name = text(args, "name");
                let index = match name {
                    Some(n) => names.iter().position(|f| normalize_file_name(f) == normalize_file_name(n)).ok_or_else(|| format!("no file `{n}` (see app_state)"))?,
                    None => int(args, "index").ok_or("give `name` or `index`")?.max(0) as usize,
                };
                if index >= names.len() {
                    return Err(format!("no file {index}"));
                }
                self.ws.goto_file(index);
                Ok((self.edit_state(), true))
            }
            "edit_history" => {
                let count = int(args, "count").unwrap_or(1).clamp(1, 200);
                let redo = match text(args, "action").ok_or("missing `action`")? {
                    "undo" => false,
                    "redo" => true,
                    other => return Err(format!("unknown action `{other}` (undo, redo)")),
                };
                for _ in 0..count {
                    if redo {
                        self.ws.redo();
                    } else {
                        self.ws.undo();
                    }
                }
                Ok((self.summary(), true))
            }
            "edit_options" => {
                if let Some(v) = flag(args, "avoid_overlaps") {
                    self.ws.avoid_overlaps = v;
                }
                if let Some(v) = flag(args, "rest_on_support") {
                    self.ws.gravity = v;
                }
                Ok((self.edit_state(), false))
            }
            "edit_find_parts" => {
                self.poll_palette();
                if self.palette.is_empty() && self.palette_job.is_some() {
                    return Err("the parts list is still being read: try again in a few seconds".into());
                }
                let query = text(args, "query").ok_or("missing `query`")?.to_lowercase();
                let words: Vec<&str> = query.split_whitespace().collect();
                let limit = int(args, "limit").unwrap_or(30).clamp(1, 200) as usize;
                let found: Vec<usize> = (0..self.palette.len()).filter(|i| words.iter().all(|w| self.haystack[*i].contains(w))).collect();
                let parts: Vec<Value> = found.iter().take(limit).map(|i| json!({"part": self.palette[*i].0, "description": self.palette[*i].1})).collect();
                Ok((json!({"total": found.len(), "parts": parts}), false))
            }
            "edit_save" => {
                let overwrite = flag(args, "overwrite") == Some(true);
                let path = crate::mcp_access::access().write_file(text(args, "path").ok_or("missing `path`")?, &["ldr", "mpd"], overwrite)?;
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                }
                let content = self.ws.ed.doc.to_text();
                crate::platform::write_file(&path, &content).map_err(|e| format!("{}: {e}", path.display()))?;
                // writing over the file that is open leaves nothing unsaved
                if self.path.as_ref().and_then(|p| std::fs::canonicalize(p).ok()) == std::fs::canonicalize(&path).ok() {
                    self.saved = content;
                }
                Ok((json!({"written": path, "dirty": self.dirty()}), false))
            }
            other => Err(format!("`{other}` is not a tool of the model editor (switch to Viewer for the scene tools)")),
        }
    }
}

impl EditMode {
    pub(super) fn mcp_exec(&mut self, win: &mut Win, tool: &str, args: &Value) -> Result<McpReply, String> {
        match tool {
            "edit_view" => {
                self.mcp_refresh(win)?;
                let l = &mut self.live;
                if let Some(yaw) = num(args, "yaw_deg") {
                    l.camera.yaw = (yaw as f32).to_radians();
                }
                if let Some(pitch) = num(args, "pitch_deg") {
                    l.camera.pitch = (pitch.clamp(-89.0, 89.0) as f32).to_radians();
                }
                let points = match text(args, "frame") {
                    Some("selection") => l.sel.fit_points().to_vec(),
                    Some("all") => [l.scene.fit_points(), l.sel.fit_points()].concat(),
                    Some(other) => return Err(format!("unknown frame `{other}` (selection, all)")),
                    None => Vec::new(),
                };
                if !points.is_empty() {
                    l.camera.fit_to_points(&points, l.view_rect[2].max(1.0) / l.view_rect[3].max(1.0));
                }
                Ok(McpReply::Json(json!({"yaw_deg": l.camera.yaw.to_degrees(), "pitch_deg": l.camera.pitch.to_degrees()})))
            }
            "capture" => {
                self.mcp_refresh(win)?;
                let size = |key: &str, default: i64| int(args, key).unwrap_or(default).clamp(64, 4096) as u32;
                let (w, h) = (size("width", 1280), size("height", 720));
                let l = &self.live;
                let (lo, hi) = bounds_of(&l.scene, &l.sel);
                let views = [
                    View { scene: &l.scene, camera: &l.camera, rect: None, backdrop: (lo != hi).then(|| ground(&l.scene, &l.sel, &self.data.panels.placement, l.grid.as_ref())) },
                    View { scene: &l.sel, camera: &l.camera, rect: None, backdrop: None },
                ];
                let picture = win.renderer.picture_start((w, h), |r, v, size| {
                    r.render(v, size, BACKGROUND, &views);
                    r.outline(v, size, &tessera_render::Outline { occluders: &[&l.scene, &l.sel], selected: &l.sel, primary: &l.primary, camera: &l.camera, rect: None, scale: 1.0 });
                });
                let rgba = picture.wait(win.renderer.device())?;
                let png = tessera_player::shots::encode_png(&rgba, w, h)?;
                Ok(McpReply::Png(png, json!({"width": w, "height": h})))
            }
            _ => {
                let (answer, changed) = self.data.mcp_edit(tool, args)?;
                self.live.stale_all |= changed;
                Ok(McpReply::Json(answer))
            }
        }
    }

    /// Brings the picture up to date with the document before looking at it.
    fn mcp_refresh(&mut self, win: &mut Win) -> Result<(), String> {
        if self.live.stale_all || self.live.stale_sel {
            let (scene, sel, primary) = self.data.scenes(&mut win.renderer)?;
            // left marked as stale: the next frame also tells the other modes and the staging
            self.live.scene = scene;
            self.live.sel = sel;
            self.live.primary = primary;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> Option<Data> {
        let root = std::env::var_os("LDRAWDIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../_LEGO/ldraw"));
        if !root.join("LDConfig.ldr").is_file() {
            assert!(std::env::var_os("TESSERA_REQUIRE_LDRAW").is_none_or(|v| v == "0"), "the LDraw library is missing");
            eprintln!("SKIPPED: the LDraw library is missing");
            return None;
        }
        Data::open(None, &root).ok()
    }

    #[test]
    fn the_assistant_builds_selects_turns_and_undoes() {
        let Some(mut d) = data() else { return };
        let mut call = |tool: &str, args: Value| d.mcp_edit(tool, &args).map(|r| r.0);
        let a = call("edit_add", json!({"part": "3001", "color": 4, "position": [0, -24, 0]})).unwrap()["id"].as_u64().unwrap();
        call("edit_add", json!({"part": "3001.dat", "color": 1, "position": [100, -24, 0]})).unwrap();
        assert!(call("edit_add", json!({"part": "nothing-like-it"})).is_err());
        let state = call("app_state", Value::Null).unwrap();
        assert_eq!((state["lines"].as_u64(), state["mode"].as_str()), (Some(2), Some("edit")));
        assert_eq!(call("edit_select", json!({"color": 4})).unwrap()["selection"], json!([a]));
        call("edit_move", json!({"delta": [0, -8, 20]})).unwrap();
        let line = call("edit_list", json!({"ids": [a]})).unwrap()["lines"][0].clone();
        assert_eq!(line["position"], json!([0.0, -32.0, 20.0]));
        call("edit_rotate", json!({"axis": "y", "quarters": 1})).unwrap();
        assert_ne!(call("edit_list", json!({"ids": [a]})).unwrap()["lines"][0]["rotation"], line["rotation"]);
        call("edit_history", json!({"action": "undo", "count": 2})).unwrap();
        assert_eq!(call("edit_list", json!({"ids": [a]})).unwrap()["lines"][0]["position"], json!([0.0, -24.0, 0.0]));
        assert!(call("edit_select", json!({"ids": [999]})).is_err());
        assert_eq!(call("edit_select", json!({})).unwrap()["selection"], json!([]));
        assert!(call("edit_delete", json!({})).is_err(), "nothing selected");
        assert!(call("set_key", json!({})).is_err(), "a scene tool");
        assert!(call("edit_save", json!({"path": "../out.ldr"})).is_err(), "outside the folders");
    }
}

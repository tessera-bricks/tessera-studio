//! What the MCP tools do in the Viewer / Animate mode, on the main thread.

use super::{ViewMode, BACKGROUND, SCENE_FILE};
use crate::gpu::Win;
use crate::mcp::McpReply;
use serde_json::{json, Value};
use tessera_player::frame::FrameInput;
use tessera_render::{Scene, View};
use tessera_stage::ShotCamera;
use tessera_timeline::{Animatable, Easing};

type Reply = Result<McpReply, String>;

fn num(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(Value::as_f64)
}

fn text<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn need_text<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    text(args, key).ok_or_else(|| format!("missing `{key}`"))
}

fn need_num(args: &Value, key: &str) -> Result<f64, String> {
    num(args, key).ok_or_else(|| format!("missing the number `{key}`"))
}

fn easing(name: Option<&str>) -> Result<Easing, String> {
    Ok(match name.unwrap_or("smooth") {
        "smooth" => Easing::Smooth,
        "linear" => Easing::Linear,
        "step" | "hold" | "held" => Easing::Step,
        "in" => Easing::In,
        "out" => Easing::Out,
        "in_out" => Easing::InOut,
        "sine" => Easing::SineInOut,
        "cubic_in" => Easing::CubicIn,
        "cubic_out" => Easing::CubicOut,
        "expo" => Easing::ExpoInOut,
        "back" => Easing::BackOut,
        "elastic" => Easing::ElasticOut,
        "bounce" => Easing::BounceOut,
        other => return Err(format!("unknown easing `{other}`")),
    })
}

fn easing_name(e: Easing) -> &'static str {
    match e {
        Easing::Smooth => "smooth",
        Easing::Linear => "linear",
        Easing::Step => "step",
        Easing::In => "in",
        Easing::Out => "out",
        Easing::InOut => "in_out",
        Easing::SineInOut => "sine",
        Easing::CubicIn => "cubic_in",
        Easing::CubicOut => "cubic_out",
        Easing::ExpoInOut => "expo",
        Easing::BackOut => "back",
        Easing::ElasticOut => "elastic",
        Easing::BounceOut => "bounce",
        Easing::Bezier { .. } => "bezier",
    }
}

/// The folder of the model that is open: its files may be read (its scenes sit beside it).
fn model_folder(mode: &ViewMode) -> Vec<std::path::PathBuf> {
    mode.model_path.as_deref().and_then(|p| p.parent()).map(|d| vec![d.to_path_buf()]).unwrap_or_default()
}

impl ViewMode {
    pub(super) fn mcp_exec(&mut self, win: &mut Win, tool: &str, args: &Value) -> Reply {
        let json = |v: Value| Ok(McpReply::Json(v));
        match tool {
            "app_state" => json(self.mcp_state(win)),
            "list_params" => {
                let st = &mut win.ui.state;
                let mut scene = st.timeline.scene(&mut st.stage, &mut st.shots);
                let objects = match text(args, "object") {
                    Some(o) => vec![o.to_string()],
                    None => scene.objects(),
                };
                let mut out = serde_json::Map::new();
                for o in objects {
                    let mut params = serde_json::Map::new();
                    for p in scene.paths_of(&o) {
                        if let Some(v) = scene.get(&p) {
                            params.insert(p.strip_prefix(&format!("{o}/")).unwrap_or(&p).to_string(), json!(v));
                        }
                    }
                    out.insert(o, Value::Object(params));
                }
                json(Value::Object(out))
            }
            "get_params" => {
                let st = &mut win.ui.state;
                let mut scene = st.timeline.scene(&mut st.stage, &mut st.shots);
                let paths = args.get("paths").and_then(Value::as_array).ok_or("missing `paths`")?;
                let mut out = serde_json::Map::new();
                for p in paths.iter().filter_map(Value::as_str) {
                    out.insert(p.to_string(), scene.get(p).map_or(Value::Null, |v| json!(v)));
                }
                json(Value::Object(out))
            }
            "set_params" => {
                let st = &mut win.ui.state;
                let values = args.get("values").and_then(Value::as_array).ok_or("missing `values`")?;
                let mut out = serde_json::Map::new();
                for v in values {
                    let (path, value) = (need_text(v, "path")?, need_num(v, "value")?);
                    let ok = st.timeline.scene(&mut st.stage, &mut st.shots).set(path, value);
                    out.insert(path.to_string(), json!(ok));
                }
                st.stage.mark_changed();
                st.timeline.s.dirty = true;
                json(Value::Object(out))
            }
            "stage_preset" => {
                let name = need_text(args, "name")?;
                let mut stage = tessera_player::stage::Stage::with_preset(name).ok_or_else(|| format!("unknown preset `{name}` ({})", tessera_stage::PRESET_NAMES.join(", ")))?;
                stage.enabled = true;
                win.ui.state.stage = stage;
                json(json!({"preset": name}))
            }
            "add_camera" => self.mcp_camera(win, args, true),
            "update_camera" => self.mcp_camera(win, args, false),
            "remove_camera" => {
                let st = &mut win.ui.state;
                let i = camera_index(&st.shots.cameras, text(args, "camera")).ok_or("no such camera")?;
                st.shots.delete(i);
                st.timeline.s.dirty = true;
                json(json!({"removed": true}))
            }
            "look_through" => {
                let st = &mut win.ui.state;
                match text(args, "camera") {
                    Some(name) => {
                        let i = camera_index(&st.shots.cameras, Some(name)).ok_or_else(|| format!("no camera `{name}`"))?;
                        st.shots.look(Some(i));
                    }
                    None => st.shots.leave_in_place(),
                }
                json(json!({"looking": st.shots.looking.and_then(|i| st.shots.cameras.get(i)).map(|c| c.id.clone())}))
            }
            "set_key" => {
                let st = &mut win.ui.state;
                let (path, time, value) = (need_text(args, "path")?, need_num(args, "time")?, need_num(args, "value")?);
                if st.timeline.scene(&mut st.stage, &mut st.shots).get(path).is_none() {
                    return Err(format!("no parameter `{path}` (list_params shows them; a camera's depth of field exists only while it is on)"));
                }
                let e = easing(text(args, "easing"))?;
                if time > st.timeline.tl.duration {
                    st.timeline.s.tl.set_duration(time);
                }
                st.timeline.s.tl.set_key(path, time.max(0.0), value, e);
                st.timeline.s.dirty = true;
                json(json!({"path": path, "time": time, "value": value, "easing": easing_name(e)}))
            }
            "remove_key" => {
                let st = &mut win.ui.state;
                let removed = st.timeline.s.tl.remove_key(need_text(args, "path")?, need_num(args, "time")?);
                st.timeline.s.dirty = true;
                json(json!({"removed": removed}))
            }
            "set_formula" => {
                let st = &mut win.ui.state;
                st.timeline.s.tl.set_formula(need_text(args, "path")?, args.get("expression").and_then(Value::as_str).unwrap_or(""))?;
                st.timeline.s.dirty = true;
                json(json!({"ok": true}))
            }
            "add_cut" => {
                let st = &mut win.ui.state;
                let wanted = text(args, "camera");
                let id = camera_index(&st.shots.cameras, wanted).map(|i| st.shots.cameras[i].id.clone()).or_else(|| composition_id(&st.stage.state.compositions, wanted)).ok_or("no such camera or composition")?;
                let transition = match text(args, "transition") {
                    None | Some("cut") => None,
                    Some(name) => {
                        let kind = serde_json::from_value(json!(name)).map_err(|_| format!("no transition `{name}`"))?;
                        Some(tessera_timeline::Transition { kind, duration: num(args, "transition_duration").unwrap_or(1.0).clamp(0.05, 30.0), ..Default::default() })
                    }
                };
                let time = need_num(args, "time")?;
                if time > st.timeline.tl.duration {
                    st.timeline.s.tl.set_duration(time);
                }
                st.timeline.s.tl.set_cut(time, &id);
                st.timeline.s.tl.set_transition(time, transition);
                st.timeline.s.dirty = true;
                json(json!({"cut": {"time": time, "camera": id}}))
            }
            "clear_timeline" => {
                let st = &mut win.ui.state;
                let (d, f) = (st.timeline.tl.duration, st.timeline.tl.fps);
                st.timeline.s.tl = tessera_timeline::Timeline { duration: d, fps: f, ..Default::default() };
                st.timeline.s.dirty = true;
                json(json!({"cleared": true}))
            }
            "set_timeline" => {
                let st = &mut win.ui.state;
                if let Some(d) = num(args, "duration") {
                    st.timeline.s.tl.set_duration(d);
                }
                if let Some(f) = num(args, "fps") {
                    st.timeline.s.tl.fps = f.clamp(1.0, 240.0);
                }
                if let Some(z) = args.get("work_zone").and_then(Value::as_array) {
                    st.timeline.s.work = match (z.first().and_then(Value::as_f64), z.get(1).and_then(Value::as_f64)) {
                        (Some(a), Some(b)) => Some((a, b)),
                        _ => None,
                    };
                }
                json(json!({"duration": st.timeline.tl.duration, "fps": st.timeline.tl.fps, "work_zone": st.timeline.work}))
            }
            "set_time" => {
                let st = &mut win.ui.state;
                st.timeline.s.time = need_num(args, "seconds")?.clamp(0.0, st.timeline.tl.duration);
                st.timeline.s.dirty = true;
                json(json!({"time": st.timeline.time}))
            }
            "capture" => {
                let (w, h) = (args.get("width").and_then(Value::as_u64).unwrap_or(1280).clamp(64, 4096) as u32, args.get("height").and_then(Value::as_u64).unwrap_or(720).clamp(64, 4096) as u32);
                let rgba = self.render_frame(win, num(args, "time"), text(args, "camera"), w, h)?;
                let png = tessera_player::shots::encode_png(&rgba, w, h)?;
                Ok(McpReply::Png(png, json!({"width": w, "height": h, "time": win.ui.state.timeline.time, "camera": text(args, "camera")})))
            }
            "contact_sheet" => {
                let fw = args.get("frame_width").and_then(Value::as_u64).unwrap_or(480).clamp(96, 1280) as u32;
                let fh = fw * 9 / 16;
                let duration = win.ui.state.timeline.tl.duration;
                let times: Vec<f64> = match args.get("times").and_then(Value::as_array) {
                    Some(t) => t.iter().filter_map(Value::as_f64).collect(),
                    None => {
                        let n = args.get("count").and_then(Value::as_u64).unwrap_or(8).clamp(1, 24) as usize;
                        (0..n).map(|i| if n == 1 { 0.0 } else { duration * i as f64 / (n - 1) as f64 }).collect()
                    }
                };
                if times.is_empty() {
                    return Err("no times".into());
                }
                let cols = if times.len() <= 4 { times.len() } else { 4 } as u32;
                let rows = (times.len() as u32).div_ceil(cols);
                let (sw, sh) = (cols * fw, rows * fh);
                let mut sheet = vec![0u8; (sw * sh * 4) as usize];
                let before = win.ui.state.timeline.time;
                for (i, t) in times.iter().enumerate() {
                    let cell = self.render_frame(win, Some(*t), text(args, "camera"), fw, fh)?;
                    tessera_player::shots::blit(&mut sheet, sw, &cell, (i as u32 % cols) * fw, (i as u32 / cols) * fh, fw, fh);
                }
                let st = &mut win.ui.state;
                st.timeline.s.time = before;
                st.timeline.s.dirty = true;
                let png = tessera_player::shots::encode_png(&sheet, sw, sh)?;
                Ok(McpReply::Png(png, json!({"width": sw, "height": sh, "columns": cols, "frames_row_major_at_seconds": times})))
            }
            "render_sequence" => {
                let dir = crate::mcp_access::access().write_dir(need_text(args, "directory")?)?.display().to_string();
                let (w, h) = (args.get("width").and_then(Value::as_u64).unwrap_or(1280).clamp(64, 4096) as u32, args.get("height").and_then(Value::as_u64).unwrap_or(720).clamp(64, 4096) as u32);
                let every = args.get("every").and_then(Value::as_u64).unwrap_or(1).max(1) as usize;
                std::fs::create_dir_all(&dir).map_err(|e| format!("{dir}: {e}"))?;
                let (frames, before) = (win.ui.state.timeline.tl.frame_count(), win.ui.state.timeline.time);
                let mut written = 0;
                for n in (0..frames).step_by(every) {
                    let t = win.ui.state.timeline.tl.frame_time(n);
                    let rgba = self.render_frame(win, Some(t), text(args, "camera"), w, h)?;
                    let png = tessera_player::shots::encode_png(&rgba, w, h)?;
                    std::fs::write(format!("{dir}/frame_{:04}.png", written + 1), png).map_err(|e| e.to_string())?;
                    written += 1;
                }
                let st = &mut win.ui.state;
                st.timeline.s.time = before;
                st.timeline.s.dirty = true;
                json(json!({"frames_written": written, "directory": dir, "fps": st.timeline.tl.fps / every as f64, "size": [w, h]}))
            }
            "save_scene" => {
                let overwrite = args.get("overwrite").and_then(Value::as_bool).unwrap_or(false);
                let path = crate::mcp_access::access().write_file(need_text(args, "path")?, &["json"], overwrite)?;
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                }
                let msg = self.save_scene(&mut win.ui.state, &path.to_string_lossy());
                json(json!({"result": msg}))
            }
            "load_scene" => {
                let path = crate::mcp_access::access().read_file(need_text(args, "path")?, &["json", "tsra"], &model_folder(self))?;
                let msg = self.load_scene(&mut win.ui.state, &path.to_string_lossy());
                json(json!({"result": msg}))
            }
            other if other.starts_with("edit_") => Err(format!("`{other}` needs the model editor: switch to the Edit mode")),
            other => Err(format!("unknown tool `{other}`")),
        }
    }

    /// The model's place in the world, for placing cameras: its centre, and the radius that frames it.
    fn mcp_context(&self) -> tessera_stage::ModelContext {
        let (lo, hi) = self.scene.bounds().unwrap_or_default();
        crate::stage_panel::stage_context(lo, hi)
    }

    fn mcp_state(&self, win: &mut Win) -> Value {
        let ctx = self.mcp_context();
        let st = &mut win.ui.state;
        let cameras: Vec<Value> = st
            .shots
            .cameras
            .iter()
            .map(|c| {
                let (t, d, yaw, pitch) = c.orbit(&ctx);
                json!({
                    "id": c.id, "name": c.name, "fov": c.fov, "locked": c.locked,
                    "dof": c.dof.map(|d| json!({"focus": d.focus, "aperture": d.aperture})),
                    "orbit": {"target": t, "distance": d, "yaw_deg": yaw.to_degrees(), "pitch_deg": pitch.to_degrees()},
                })
            })
            .collect();
        let tl = &st.timeline.tl;
        let tracks: Vec<Value> = tl.tracks.iter().map(|t| json!({"path": t.path, "keys": t.keys.iter().map(|k| json!({"t": k.t, "value": k.value, "easing": easing_name(k.easing)})).collect::<Vec<_>>()})).collect();
        let objects = st.timeline.scene(&mut st.stage, &mut st.shots).objects();
        let tl = &st.timeline.tl;
        json!({
            "mode": st.shell.mode.key(),
            "model": {"name": self.info.name, "center": ctx.center, "radius": ctx.radius, "ground_y": ctx.ground_y, "steps": self.info.step_count},
            "time": st.timeline.time, "playing": st.timeline.playing,
            "timeline": {"duration": tl.duration, "fps": tl.fps, "work_zone": st.timeline.work, "looping": st.timeline.looping, "muted": tl.muted, "formulas": tl.formulas.iter().map(|f| json!({"path": f.dest, "expression": f.source})).collect::<Vec<_>>(), "cuts": tl.cuts.iter().map(|c| json!({"time": c.t, "camera": c.camera, "transition": c.transition.as_ref().map(|t| json!({"kind": t.kind, "duration": t.duration}))})).collect::<Vec<_>>(), "tracks": tracks},
            "cameras": cameras,
            "compositions": st.stage.state.compositions.iter().map(|c| json!({"id": c.id, "name": c.name, "layers": c.cells.iter().map(|l| json!({"id": l.id, "name": l.name, "visible": l.visible, "source": l.source})).collect::<Vec<_>>()})).collect::<Vec<_>>(),
            "looking": st.shots.looking.and_then(|i| st.shots.cameras.get(i)).map(|c| c.id.clone()),
            "output": st.shots.output,
            "stage": {"enabled": st.stage.enabled, "preset": st.stage.preset},
            "objects": objects,
            "notes": "the orbit in each camera is in world units (as is the model centre and radius). The timeline paths of a camera use model radii: cameras/<id>/orbit/distance and cameras/<id>/target/0..2 are in radii (world / radius), from the model centre; yaw and pitch in degrees. add_camera takes radii too. The front of this car faces -z: yaw 180 looks at its front, 0 at its back.",
        })
    }

    /// add_camera / update_camera: a camera placed by an orbit around a target (model radii).
    fn mcp_camera(&mut self, win: &mut Win, args: &Value, create: bool) -> Reply {
        let ctx = self.mcp_context();
        let st = &mut win.ui.state;
        let name = need_text(args, "name")?;
        let index = if create {
            let mut n = st.shots.cameras.len() + 1;
            let id = loop {
                let id = format!("cam{n}");
                if !st.shots.cameras.iter().any(|c| c.id == id) {
                    break id;
                }
                n += 1;
            };
            st.shots.cameras.push(ShotCamera::new(&id, name));
            st.shots.cameras.len() - 1
        } else {
            camera_index(&st.shots.cameras, Some(name)).ok_or_else(|| format!("no camera `{name}`"))?
        };
        let c = &mut st.shots.cameras[index];
        let (t0, d0, yaw0, pitch0) = if create { ([0.0; 3], 2.6 * ctx.radius, 35f64.to_radians(), 15f64.to_radians()) } else { c.orbit(&ctx) };
        let target = match args.get("target").and_then(Value::as_array) {
            Some(a) if a.len() == 3 => [0, 1, 2].map(|k| ctx.center[k] + a[k].as_f64().unwrap_or(0.0) * ctx.radius),
            _ if create => ctx.center,
            _ => t0,
        };
        let yaw = num(args, "yaw_deg").map_or(yaw0, f64::to_radians);
        let pitch = num(args, "pitch_deg").map_or(pitch0, f64::to_radians);
        let distance = num(args, "distance").map_or(d0, |d| d * ctx.radius);
        c.set_orbit(target, distance, yaw, pitch, &ctx);
        if let Some(f) = num(args, "fov") {
            c.fov = f.clamp(5.0, 120.0);
        }
        if let Some(l) = args.get("locked").and_then(Value::as_bool) {
            c.locked = l;
        }
        match args.get("dof").and_then(Value::as_bool) {
            Some(false) => c.dof = None,
            Some(true) => c.dof = Some(c.dof.unwrap_or_default()),
            None => {}
        }
        if num(args, "focus").is_some() || num(args, "aperture").is_some() {
            let mut d = c.dof.unwrap_or_default();
            if let Some(f) = num(args, "focus") {
                d.focus = f.clamp(0.15, 4.0);
            }
            if let Some(a) = num(args, "aperture") {
                d.aperture = a.clamp(4.0, 40.0);
            }
            c.dof = Some(d);
        }
        let id = c.id.clone();
        st.shots.selected = Some(index);
        st.timeline.s.dirty = true;
        Ok(McpReply::Json(json!({"id": id, "orbit_target_world": target, "distance_world": distance})))
    }

    /// The scene as the camera sees it at `time`, as RGBA pixels.
    pub(in crate::modes) fn render_frame(&mut self, win: &mut Win, time: Option<f64>, camera: Option<&str>, w: u32, h: u32) -> Result<Vec<u8>, String> {
        let ctx = self.mcp_context();
        let st = &mut win.ui.state;
        if let Some(t) = time {
            st.timeline.s.time = t.clamp(0.0, st.timeline.tl.duration);
            st.timeline.s.dirty = true;
        }
        let (which, composition) = match camera {
            Some(name) => match camera_index(&st.shots.cameras, Some(name)) {
                Some(i) => (Some(i), None),
                None => (None, Some(composition_id(&st.stage.state.compositions, Some(name)).ok_or_else(|| format!("no camera or composition `{name}`"))?)),
            },
            None => (None, None),
        };
        let last_step = self.info.step_count.max(1);
        let backdrop = self.scene.backdrop();
        let scenes: Vec<&Scene> = match &self.split {
            Some((rest, chosen)) => vec![rest, chosen],
            None => vec![&self.scene],
        };
        let input = FrameInput { ctx, scenes: &scenes, backdrop, view_rect: [0.0, 0.0, w as f32, h as f32], model: &self.info.name, background: BACKGROUND };
        // the animation at that time: the staging, the cameras, the model's placement...
        let _ = crate::live::frame(&mut st.stage, &mut st.shots, &mut st.timeline, &mut win.renderer, &mut self.camera, &input, Some((&mut st.step, last_step)));
        // a composition asked for, or (nothing asked) the composition or transition of the cuts, else the one looked at
        let (comps, cams) = (&st.stage.state.compositions, &st.shots.cameras);
        let plan = match (&composition, which, self.thumb_override) {
            (Some(id), _, _) => tessera_player::compose::picture_plan(comps, cams, id, None),
            (None, None, None) => tessera_player::compose::picture_at(comps, cams, &st.timeline.tl, st.timeline.time, true, st.shots.looking_comp.as_deref()),
            _ => None,
        };
        if let Some(plan) = plan {
            let poses = tessera_player::compose::plan_poses(&plan, cams, &self.camera, &ctx);
            return tessera_player::compose::render_plan(&mut win.renderer, &scenes, backdrop, &plan, &poses, (w, h), BACKGROUND);
        }
        // no camera asked for: the one the cuts choose at that time, else the view
        let which = which.or_else(|| {
            let id = st.timeline.tl.camera_at(st.timeline.time)?;
            st.shots.cameras.iter().position(|c| c.id == id)
        });
        let (cam, dof) = match (self.thumb_override, which) {
            (Some(c), _) => (c, None),
            (None, Some(i)) => (st.shots.camera_of(i, &ctx), st.shots.dof_of(i)),
            (None, None) => (self.camera, st.view.dof_setting(Some(&st.shots))),
        };
        let views: Vec<View> = scenes.iter().enumerate().map(|(k, sc)| View { scene: sc, camera: &cam, rect: None, backdrop: if k == 0 { backdrop } else { None } }).collect();
        win.renderer.set_dof(dof);
        let out = win.renderer.render_to_rgba((w, h), BACKGROUND, &views);
        win.renderer.set_dof(None);
        out
    }
}

fn composition_id(list: &[tessera_stage::Composition], which: Option<&str>) -> Option<String> {
    let w = which?;
    list.iter().find(|c| c.id == w).or_else(|| list.iter().find(|c| c.name.eq_ignore_ascii_case(w))).map(|c| c.id.clone())
}

fn camera_index(cameras: &[ShotCamera], which: Option<&str>) -> Option<usize> {
    let w = which?;
    cameras.iter().position(|c| c.id == w).or_else(|| cameras.iter().position(|c| c.name.eq_ignore_ascii_case(w)))
}

#[allow(dead_code)]
const _SCENE: &str = SCENE_FILE;

//! What differs between the desktop and the browser: saving a file, picking one, fetching a
//! library file, the page's canvas and language. Everything else is shared code.

/// Saves `text` as `name`. Desktop: writes the file (relative to the working directory unless
/// `name` is a path). Browser: offers it as a download. Returns where it went, for a message.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_text(name: &str, text: &str) -> Result<String, String> {
    save_bytes(name, text.as_bytes())
}

/// A line in the browser's console (stderr on the desktop).
#[cfg(not(target_arch = "wasm32"))]
pub fn log(line: &str) {
    crate::applog::info(line);
}

#[cfg(target_arch = "wasm32")]
pub use web_impl::*;

#[cfg(target_arch = "wasm32")]
mod web_impl {
    use std::cell::RefCell;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    thread_local! {
        static CANVAS: RefCell<Option<web_sys::HtmlCanvasElement>> = const { RefCell::new(None) };
    }

    fn js(e: JsValue) -> String {
        e.as_string().unwrap_or_else(|| format!("{e:?}"))
    }

    /// Remembers the page's canvas (by element id) for the window to be created on it.
    pub fn set_canvas(id: &str) -> Result<(), String> {
        let canvas = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id(id))
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
            .ok_or_else(|| format!("no <canvas id=\"{id}\"> in the page"))?;
        CANVAS.with(|c| *c.borrow_mut() = Some(canvas));
        Ok(())
    }

    pub fn canvas() -> Option<web_sys::HtmlCanvasElement> {
        CANVAS.with(|c| c.borrow().clone())
    }

    pub fn log(line: &str) {
        web_sys::console::log_1(&JsValue::from_str(line));
    }

    /// The browser's preferred language (`fr-FR`).
    pub fn browser_language() -> Option<String> {
        web_sys::window().and_then(|w| w.navigator().language())
    }

    /// Offers `text` as a download named `name`.
    pub fn save_text(name: &str, text: &str) -> Result<String, String> {
        let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
        let parts = js_sys::Array::of1(&JsValue::from_str(text));
        let opts = web_sys::BlobPropertyBag::new();
        opts.set_type("text/plain");
        let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts, &opts).map_err(js)?;
        let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(js)?;
        let a: web_sys::HtmlAnchorElement = doc.create_element("a").map_err(js)?.dyn_into().map_err(|_| "not an anchor")?;
        let file = name.rsplit('/').next().unwrap_or(name);
        click_download(&doc, &a, &url, file);
        Ok(file.to_string())
    }

    /// Clicks the link of a download. The link is put in the page first (Firefox ignores a click on a loose one) and the
    /// address is let go later: taking it back at once cancels the download in some browsers.
    fn click_download(doc: &web_sys::Document, a: &web_sys::HtmlAnchorElement, url: &str, file: &str) {
        a.set_href(url);
        a.set_download(file);
        a.set_attribute("style", "display:none").ok();
        if let Some(body) = doc.body() {
            let _ = body.append_child(a);
        }
        a.click();
        let (a, url) = (a.clone(), url.to_string());
        let later = wasm_bindgen::closure::Closure::once_into_js(move || {
            a.remove();
            let _ = web_sys::Url::revoke_object_url(&url);
        });
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(later.unchecked_ref(), 10_000);
        }
    }

    /// Offers `bytes` as a download named `name` (the last part of the path).
    pub fn save_bytes(name: &str, bytes: &[u8]) -> Result<String, String> {
        let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
        let array = js_sys::Uint8Array::from(bytes);
        let parts = js_sys::Array::of1(&array);
        let opts = web_sys::BlobPropertyBag::new();
        opts.set_type("application/octet-stream");
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts).map_err(js)?;
        let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(js)?;
        let a: web_sys::HtmlAnchorElement = doc.create_element("a").map_err(js)?.dyn_into().map_err(|_| "not an anchor")?;
        let file = name.rsplit('/').next().unwrap_or(name);
        click_download(&doc, &a, &url, file);
        Ok(file.to_string())
    }

    /// GET `url` as text; `None` for a 404.
    pub async fn fetch_text(url: &str) -> Result<Option<String>, String> {
        let window = web_sys::window().ok_or("no window")?;
        let resp: web_sys::Response = JsFuture::from(window.fetch_with_str(url)).await.map_err(js)?.dyn_into().map_err(|_| "not a response")?;
        if resp.status() == 404 {
            return Ok(None);
        }
        if !resp.ok() {
            return Err(format!("{url}: HTTP {}", resp.status()));
        }
        let text = JsFuture::from(resp.text().map_err(js)?).await.map_err(js)?;
        Ok(text.as_string())
    }

    /// GET `url` as bytes (an archive); `None` for a 404.
    pub async fn fetch_bytes(url: &str) -> Result<Option<Vec<u8>>, String> {
        let window = web_sys::window().ok_or("no window")?;
        let resp: web_sys::Response = JsFuture::from(window.fetch_with_str(url)).await.map_err(js)?.dyn_into().map_err(|_| "not a response")?;
        if resp.status() == 404 {
            return Ok(None);
        }
        if !resp.ok() {
            return Err(format!("{url}: HTTP {}", resp.status()));
        }
        let buffer = JsFuture::from(resp.array_buffer().map_err(js)?).await.map_err(js)?;
        Ok(Some(js_sys::Uint8Array::new(&buffer).to_vec()))
    }

    /// Opens the browser's file chooser (this must run from a click) and calls `done(name, text)`
    /// with the chosen file.
    pub fn pick_text_file(done: impl FnOnce(String, String) + 'static) -> Result<(), String> {
        let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
        let input: web_sys::HtmlInputElement = doc.create_element("input").map_err(js)?.dyn_into().map_err(|_| "not an input")?;
        input.set_type("file");
        input.set_accept(".dat,.ldr,.mpd,.txt");
        let picked = input.clone();
        let on_change = Closure::once(move |_: web_sys::Event| {
            let Some(file) = picked.files().and_then(|f| f.get(0)) else { return };
            let name = file.name();
            wasm_bindgen_futures::spawn_local(async move {
                if let Ok(text) = JsFuture::from(file.text()).await {
                    done(name, text.as_string().unwrap_or_default());
                }
            });
        });
        input.set_onchange(Some(on_change.as_ref().unchecked_ref()));
        on_change.forget();
        input.click();
        Ok(())
    }
}

/// Writes a file the user cares about: beside it first, then renamed over it, so that what was there stays whole if the
/// writing fails (full disk, program stopped). A link is followed, the permissions of the file are kept, and a read-only
/// file is refused.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_file(path: impl AsRef<std::path::Path>, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    let path = std::fs::canonicalize(path.as_ref()).unwrap_or_else(|_| path.as_ref().to_path_buf());
    let before = std::fs::metadata(&path).ok();
    if let Some(m) = &before {
        // a device or a pipe is written to, not replaced
        if !m.is_file() {
            return std::fs::write(&path, bytes);
        }
        if m.permissions().readonly() {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "read-only file"));
        }
    }
    let mut part = path.as_os_str().to_owned();
    part.push(format!(".{}.part", std::process::id()));
    let part = std::path::PathBuf::from(part);
    let done = std::fs::write(&part, bytes)
        .and_then(|()| before.map_or(Ok(()), |m| std::fs::set_permissions(&part, m.permissions())))
        .and_then(|()| std::fs::rename(&part, &path));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

/// Saves `bytes` as `name`: written to disk on the desktop (the folder is created), offered as a
/// download in the browser. Returns where it went.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_bytes(name: &str, bytes: &[u8]) -> Result<String, String> {
    if let Some(dir) = std::path::Path::new(name).parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_file(name, bytes).map_err(|e| e.to_string())?;
    // the whole path, so that the message says where to look
    Ok(std::path::absolute(name).map_or_else(|_| name.to_string(), |p| p.display().to_string()))
}

/// The `ffmpeg` arguments that turn `<dir>/<stem>-0001.png, -0002.png...` into `<dir>/<stem>.mp4`:
/// H.264 in yuv420p (plays everywhere), width and height rounded down to even numbers (the encoder
/// refuses odd sizes). Returns the arguments and the video's path.
pub fn video_args(dir: &str, stem: &str, fps: f64) -> (Vec<String>, String) {
    video_args_to(dir, stem, fps, &format!("{dir}/{stem}.mp4"))
}

/// [`video_args`] with the video written to `out`.
pub fn video_args_to(dir: &str, stem: &str, fps: f64, out: &str) -> (Vec<String>, String) {
    let out = out.to_string();
    let args = [
        "-y",
        "-framerate",
        &format!("{}", fps.max(1.0)),
        "-i",
        &format!("{dir}/{stem}-%04d.png"),
        "-vf",
        "scale=trunc(iw/2)*2:trunc(ih/2)*2",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        &out,
    ];
    (args.iter().map(|s| s.to_string()).collect(), out)
}

/// The `ffmpeg` arguments that write the model's credits (`title`, `artist`, `copyright`...) into the video's
/// metadata, then a note from Tessera. Empty values are left out.
pub fn metadata_args(credits: &[(String, String)]) -> Vec<String> {
    let note = format!("Made with Tessera {}", env!("CARGO_PKG_VERSION"));
    credits
        .iter()
        .filter(|(_, v)| !v.trim().is_empty())
        .map(|(k, v)| (k.as_str(), v.trim().to_string()))
        .chain([("comment", note)])
        .flat_map(|(k, v)| ["-metadata".to_string(), format!("{k}={v}")])
        .collect()
}

/// Assembles a rendered image sequence into an mp4 with the `ffmpeg` of [`ffmpeg_command`] (desktop
/// only: a browser cannot start a process). Runs on its own thread so the window does not freeze;
/// returns the video's path at once, and the file exists when `ffmpeg` is done. `Err` when `ffmpeg`
/// cannot be started (not installed): the images stay where they are.
#[cfg(not(target_arch = "wasm32"))]
pub fn encode_video(dir: &str, stem: &str, fps: f64) -> Result<String, String> {
    encode_video_to(dir, stem, fps, &format!("{dir}/{stem}.mp4"), false, None, &[])
}

/// Whether `p` is an `ffmpeg` that starts.
#[cfg(not(target_arch = "wasm32"))]
pub fn ffmpeg_works(p: &std::path::Path) -> bool {
    std::process::Command::new(p).arg("-version").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
}

/// The first line of `ffmpeg -version` (`ffmpeg version 7.1 ...`) of the program at `p`.
#[cfg(not(target_arch = "wasm32"))]
pub fn ffmpeg_version(p: &std::path::Path) -> Option<String> {
    let out = std::process::Command::new(p).arg("-version").stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok().filter(|o| o.status.success())?;
    String::from_utf8_lossy(&out.stdout).lines().next().map(|l| l.trim().to_string())
}

/// An `ffmpeg` found without the preferences: the one on the PATH, else one where the usual installers put it. A program started from
/// the Finder or the Dock has a minimal PATH (no `/opt/homebrew/bin`), so the PATH alone would not find a Homebrew install.
#[cfg(not(target_arch = "wasm32"))]
pub fn detect_ffmpeg() -> Option<std::path::PathBuf> {
    let plain = std::path::PathBuf::from("ffmpeg");
    if ffmpeg_works(&plain) {
        return Some(plain);
    }
    let mut places: Vec<std::path::PathBuf> = ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg", "/opt/local/bin/ffmpeg", "/usr/bin/ffmpeg", "/snap/bin/ffmpeg"].iter().map(std::path::PathBuf::from).collect();
    if cfg!(windows) {
        places.extend(["C:\\ffmpeg\\bin\\ffmpeg.exe", "C:\\Program Files\\ffmpeg\\bin\\ffmpeg.exe"].iter().map(std::path::PathBuf::from));
    }
    places.into_iter().find(|p| p.is_file() && ffmpeg_works(p))
}

/// The `ffmpeg` to start: the one chosen in the preferences when it starts, else [`detect_ffmpeg`] (`ffmpeg` itself when there is none,
/// so that the error message is the system's). Not cached: an install done while the studio runs is seen at once.
#[cfg(not(target_arch = "wasm32"))]
pub fn ffmpeg_command() -> std::path::PathBuf {
    if let Some(p) = crate::config::Settings::load().ffmpeg_path.filter(|p| ffmpeg_works(p)) {
        return p;
    }
    detect_ffmpeg().unwrap_or_else(|| std::path::PathBuf::from("ffmpeg"))
}

/// Whether `ffmpeg` can be started (see [`ffmpeg_command`]).
#[cfg(not(target_arch = "wasm32"))]
pub fn has_ffmpeg() -> bool {
    ffmpeg_works(&ffmpeg_command())
}

/// [`encode_video`] writing the video to `out` (its folder is created); with `remove_images`, the image folder `dir` is
/// deleted once `ffmpeg` is done (the images were only a step towards the video).
#[cfg(not(target_arch = "wasm32"))]
pub fn encode_video_to(dir: &str, stem: &str, fps: f64, out: &str, remove_images: bool, crf: Option<u32>, credits: &[(String, String)]) -> Result<String, String> {
    if let Some(parent) = std::path::Path::new(out).parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let (mut args, out) = video_args_to(dir, stem, fps, out);
    // the quality goes before the output's name, the last argument
    if let Some(crf) = crf {
        let at = args.len() - 1;
        args.splice(at..at, ["-crf".to_string(), crf.to_string()]);
    }
    let at = args.len() - 1;
    args.splice(at..at, metadata_args(credits));
    let dir = dir.to_string();
    let child = std::process::Command::new(ffmpeg_command())
        .args(&args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait_with_output();
        if remove_images {
            let _ = std::fs::remove_dir_all(&dir);
        }
    });
    Ok(out)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod encode_tests {
    use super::*;

    /// With ffmpeg installed: three images become a video at the chosen path, and the image folder goes.
    #[test]
    fn the_credits_and_a_note_of_tessera_go_in_the_metadata() {
        let a = metadata_args(&[("title".into(), "Car".into()), ("artist".into(), " ".into()), ("copyright".into(), "CC BY 4.0".into())]);
        assert_eq!(&a[..4], ["-metadata", "title=Car", "-metadata", "copyright=CC BY 4.0"]);
        assert!(a[5].starts_with("comment=Made with Tessera"), "{a:?}");
        assert_eq!(a.len(), 6, "the blank artist is left out");
    }

    #[test]
    fn a_video_is_written_where_asked_and_the_images_removed() {
        if !has_ffmpeg() {
            return;
        }
        let root = std::env::temp_dir().join(format!("tessera-encode-test-{}", std::process::id()));
        let (frames, out) = (root.join("frames"), root.join("out").join("clip.mp4"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&frames).unwrap();
        for i in 1..=3u8 {
            let img = image::RgbaImage::from_pixel(64, 48, image::Rgba([i * 60, 20, 200, 255]));
            img.save(frames.join(format!("seq-{i:04}.png"))).unwrap();
        }
        let path = encode_video_to(frames.to_str().unwrap(), "seq", 10.0, out.to_str().unwrap(), true, Some(23), &[]).unwrap();
        assert_eq!(path, out.to_str().unwrap());
        // ffmpeg runs on its own thread: wait for the video, then for the images to be removed
        for _ in 0..100 {
            if out.metadata().is_ok_and(|m| m.len() > 0) && !frames.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(out.metadata().is_ok_and(|m| m.len() > 0), "the video exists");
        assert!(!frames.exists(), "the temporary images are gone");
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod video_tests {
    use super::video_args;

    #[test]
    fn the_video_command_reads_the_numbered_images_and_writes_beside_them() {
        let (a, out) = video_args("tessera-shots/car-sequence", "car", 30.0);
        assert_eq!(out, "tessera-shots/car-sequence/car.mp4");
        assert_eq!(a.last().unwrap(), &out, "the output comes last");
        let i = a.iter().position(|x| x == "-i").unwrap();
        assert_eq!(a[i + 1], "tessera-shots/car-sequence/car-%04d.png", "same numbering as the sequence job");
        let r = a.iter().position(|x| x == "-framerate").unwrap();
        assert_eq!(a[r + 1], "30");
        assert!(a.contains(&"yuv420p".to_string()) && a.iter().any(|x| x.starts_with("scale=trunc")));
        // a nonsense rate never gives ffmpeg 0 or a negative one
        assert_eq!(video_args("d", "s", 0.0).0[2], "1");
    }

    #[cfg(unix)]
    #[test]
    fn writing_a_file_replaces_it_whole_and_follows_a_link() {
        use super::write_file;
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("tessera-write-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (file, link) = (root.join("a.ldr"), root.join("link.ldr"));
        std::fs::write(&file, "one").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        write_file(&link, "two").unwrap();
        assert!(link.symlink_metadata().unwrap().is_symlink(), "the link stays a link");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "two");
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o640);
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();
        assert!(write_file(&file, "three").is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "two");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 2, "nothing is left beside");
        let _ = std::fs::remove_dir_all(&root);
    }
}

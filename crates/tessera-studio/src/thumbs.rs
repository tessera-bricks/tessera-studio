//! Pictures of models for the Finder's preview (macOS Quick Look). The preview extension runs in a sandbox and cannot start the
//! renderer, so the program makes the pictures ahead of time and the extension reads them: one PNG per model file, in
//! `~/Library/Caches/Tessera/thumbnails/<key>.png`, where the key names the file as it is now (its path, date and size), so an edited
//! model gets a new picture. The key is FNV-1a 64 of `path|seconds|bytes`; `scripts/macos/preview/preview_html.m` computes the same.

use std::path::{Path, PathBuf};

/// The folder of the pictures.
pub fn cache_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(if cfg!(target_os = "macos") { home.join("Library/Caches/Tessera/thumbnails") } else { home.join(".cache/tessera/thumbnails") })
}

fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// The name of the picture of the model file `path`, as it is now: 16 hexadecimal digits.
pub fn key_of(path: &Path) -> Option<String> {
    let canonical = std::fs::canonicalize(path).ok()?;
    let meta = std::fs::metadata(&canonical).ok()?;
    let seconds = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(format!("{:016x}", fnv1a(&format!("{}|{}|{}", canonical.display(), seconds, meta.len()))))
}

/// Where the picture of `model` is (or would be).
pub fn picture_of(model: &Path) -> Option<PathBuf> {
    Some(cache_dir()?.join(format!("{}.png", key_of(model)?)))
}

/// For the start screen: where the picture of `model` is; when it does not exist yet (a model saved by this program, or by
/// another), it is made once in the background (the screen asks again a moment later).
pub fn picture_or_make(model: &Path) -> Option<PathBuf> {
    use std::sync::Mutex;
    static TRIED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let picture = picture_of(model)?;
    if !picture.is_file() && is_model(model) && std::env::var_os("TESSERA_NO_THUMBNAILS").is_none() {
        let key = picture.display().to_string();
        let mut tried = TRIED.lock().unwrap_or_else(|e| e.into_inner());
        if !tried.contains(&key) {
            tried.push(key);
            let model = model.to_path_buf();
            std::thread::spawn(move || {
                let _ = ensure(&model, false, None);
            });
        }
    }
    Some(picture)
}

/// Is `path` a file that can have a picture: an LDraw model?
pub fn is_model(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "mpd" | "ldr"))
}

/// Makes the picture of `model` unless it exists (or `force`): the model drawn with the default view, 640 x 360. Returns where it is.
pub fn ensure(model: &Path, force: bool, ldraw: Option<&str>) -> Result<PathBuf, String> {
    let picture = picture_of(model).ok_or_else(|| format!("{}: cannot read the file", model.display()))?;
    if picture.is_file() && !force {
        return Ok(picture);
    }
    if let Some(dir) = picture.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut args = vec![model.to_string_lossy().into_owned(), picture.to_string_lossy().into_owned(), "--size".into(), "640x360".into()];
    if let Some(dir) = ldraw {
        args.extend(["--ldraw".to_string(), dir.to_string()]);
    }
    // written beside, then moved: the extension never reads a half-written picture
    let tmp = picture.with_extension("part.png");
    args[1] = tmp.to_string_lossy().into_owned();
    crate::shot::run(&args)?;
    std::fs::rename(&tmp, &picture).map_err(|e| format!("{}: {e}", picture.display()))?;
    Ok(picture)
}

/// The picture of an archive that carries none: its model drawn with the default view, kept under the key of the archive.
pub fn ensure_for_archive(archive: &Path, model_name: &str, model: &[u8]) -> Option<PathBuf> {
    let picture = picture_of(archive)?;
    if picture.is_file() {
        return Some(picture);
    }
    std::fs::create_dir_all(picture.parent()?).ok()?;
    let dir = std::env::temp_dir().join(format!("tessera-archive-thumb-{}-{}", std::process::id(), key_of(archive)?));
    std::fs::create_dir_all(&dir).ok()?;
    let file = dir.join(Path::new(model_name).file_name()?);
    let tmp = picture.with_extension("part.png");
    let done = std::fs::write(&file, model).is_ok() && crate::shot::run(&[file.to_string_lossy().into_owned(), tmp.to_string_lossy().into_owned(), "--size".into(), "640x360".into()]).is_ok();
    let _ = std::fs::remove_dir_all(&dir);
    (done && std::fs::rename(&tmp, &picture).is_ok()).then_some(picture)
}

/// `tessera-studio thumbnail <model | folder>... [--force] [--ldraw DIR]`: makes the pictures the Finder's preview shows. A folder stands
/// for the models it holds (`.mpd`, `.ldr`).
pub fn run_cli(args: &[String]) -> Result<(), String> {
    let force = args.iter().any(|a| a == "--force");
    let ldraw = crate::library::opt(args, "--ldraw");
    let mut models: Vec<PathBuf> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--ldraw" {
            i += 2;
            continue;
        }
        if !args[i].starts_with("--") {
            let p = PathBuf::from(&args[i]);
            if p.is_dir() {
                let mut found: Vec<PathBuf> = std::fs::read_dir(&p).map_err(|e| format!("{}: {e}", p.display()))?.flatten().map(|e| e.path()).filter(|f| is_model(f)).collect();
                found.sort();
                models.extend(found);
            } else {
                models.push(p);
            }
        }
        i += 1;
    }
    if models.is_empty() {
        return Err("usage: thumbnail <model|folder>... [--force] [--ldraw DIR]".into());
    }
    let mut failed = 0;
    for m in &models {
        match ensure(m, force, ldraw) {
            Ok(p) => println!("{} -> {}", m.display(), p.display()),
            Err(e) => {
                failed += 1;
                eprintln!("{}: {e}", m.display());
            }
        }
    }
    if failed == models.len() { Err("no picture could be made".into()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_follows_the_file_and_has_sixteen_hex_digits() {
        let dir = std::env::temp_dir().join(format!("tessera-thumbs-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.mpd"), dir.join("b.mpd"));
        std::fs::write(&a, "0 FILE a.mpd\n").unwrap();
        std::fs::write(&b, "0 FILE a.mpd\n").unwrap();
        let (ka, kb) = (key_of(&a).unwrap(), key_of(&b).unwrap());
        assert!(ka.len() == 16 && ka.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(ka, kb, "the path is part of it");
        assert_eq!(ka, key_of(&a).unwrap(), "stable");
        std::fs::write(&a, "0 FILE a.mpd\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n").unwrap();
        assert_ne!(ka, key_of(&a).unwrap(), "an edited file gets another picture");
        assert!(is_model(&a) && !is_model(&dir.join("x.dat")));
        // the reference value of the hash, the same as in the Objective-C of the preview
        assert_eq!(fnv1a("hello"), 0xa430d84680aabd0b);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

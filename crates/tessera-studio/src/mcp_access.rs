//! Which folders the MCP server may read from and write to. A client that holds the token can name any path in a tool call; these
//! two lists are what keeps it inside the folders the user chose. Desktop only.
//!
//! A path is resolved before it is compared: links are followed (a link that leaves a folder does not give access to what is behind
//! it), a file that does not exist yet is judged by its nearest existing folder, and `..` is refused outright. The comparison is on
//! path components, so `/a/out` does not stand for `/a/output`.

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Access {
    read: Vec<PathBuf>,
    write: Vec<PathBuf>,
}

impl Access {
    /// The folders that can be read and written. A folder that exists is replaced by its real path; a write folder is created.
    pub fn new(read: &[PathBuf], write: &[PathBuf]) -> Access {
        let real = |p: &PathBuf, create: bool| {
            if create {
                let _ = std::fs::create_dir_all(p);
            }
            std::fs::canonicalize(p).ok()
        };
        let mut a = Access { read: read.iter().filter_map(|p| real(p, false)).collect(), write: write.iter().filter_map(|p| real(p, true)).collect() };
        a.read.dedup();
        a.write.dedup();
        a
    }

    pub fn read_roots(&self) -> &[PathBuf] {
        &self.read
    }

    pub fn write_roots(&self) -> &[PathBuf] {
        &self.write
    }

    /// A file to read: inside a read folder (or one of `extra`, such as the folder of the model that is open) or a write folder
    /// (what was written can be read back), with one of the extensions.
    pub fn read_file(&self, path: &str, exts: &[&str], extra: &[PathBuf]) -> Result<PathBuf, String> {
        let mut roots: Vec<PathBuf> = self.read.clone();
        roots.extend(extra.iter().filter_map(|p| std::fs::canonicalize(p).ok()));
        roots.extend(self.write.iter().cloned());
        let p = resolve(path, &roots)?;
        check_ext(&p, exts)?;
        if !p.is_file() {
            return Err(format!("{path}: not a file"));
        }
        Ok(p)
    }

    /// A file to write: inside a write folder, with one of the extensions; an existing file only with `overwrite`.
    pub fn write_file(&self, path: &str, exts: &[&str], overwrite: bool) -> Result<PathBuf, String> {
        let p = resolve(path, &self.write)?;
        check_ext(&p, exts)?;
        if p.is_dir() {
            return Err(format!("{path}: is a folder"));
        }
        if p.exists() && !overwrite {
            return Err(format!("{path}: already exists (pass `overwrite: true` to replace it)"));
        }
        Ok(p)
    }

    /// A folder to write into (a sequence of images): inside a write folder.
    pub fn write_dir(&self, path: &str) -> Result<PathBuf, String> {
        let p = resolve(path, &self.write)?;
        if p.exists() && !p.is_dir() {
            return Err(format!("{path}: not a folder"));
        }
        Ok(p)
    }
}

fn check_ext(p: &Path, exts: &[&str]) -> Result<(), String> {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
    if exts.iter().any(|e| e.eq_ignore_ascii_case(ext)) {
        Ok(())
    } else {
        Err(format!("{}: only {} files are allowed here", p.display(), exts.join(" / ")))
    }
}

/// The real path of `path` (relative ones start at the first folder of `roots`), when it lies inside one of the `roots`.
fn resolve(path: &str, roots: &[PathBuf]) -> Result<PathBuf, String> {
    if path.is_empty() {
        return Err("empty path".into());
    }
    let given = Path::new(path);
    if given.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("a path may not contain `..`".into());
    }
    let first = roots.first().ok_or("no folder is open to the MCP server for this (see --mcp-read / --mcp-write)")?;
    // a relative path is looked for in each folder in turn (the first one that has it), else it starts in the first
    let full = if given.is_absolute() { given.to_path_buf() } else { roots.iter().map(|r| r.join(given)).find(|p| p.exists()).unwrap_or_else(|| first.join(given)) };
    // the nearest ancestor that exists is made real (links followed); the rest is plain names
    let mut existing = full.as_path();
    let mut tail: Vec<&std::ffi::OsStr> = Vec::new();
    while !existing.exists() {
        // a link whose target does not exist: writing would follow it, wherever it leads
        if existing.symlink_metadata().is_ok() {
            return Err(format!("{path}: a link that leads nowhere"));
        }
        match (existing.file_name(), existing.parent()) {
            (Some(name), Some(parent)) => {
                tail.push(name);
                existing = parent;
            }
            _ => return Err(format!("{path}: no such folder")),
        }
    }
    let mut real = std::fs::canonicalize(existing).map_err(|e| format!("{path}: {e}"))?;
    real.extend(tail.iter().rev());
    if roots.iter().any(|r| real.starts_with(r)) {
        Ok(real)
    } else {
        Err(format!("{path}: outside the folders the MCP server may use"))
    }
}

static ACCESS: RwLock<Option<Arc<Access>>> = RwLock::new(None);

/// The folder a run writes to when none is given: the folder of the captures (`tessera-shots` where the
/// program runs, or `$TESSERA_SHOTS_DIR`), else the temporary folder.
pub fn default_write_dir() -> PathBuf {
    let here = std::env::current_dir().map(|d| d.join(crate::config::shots_dir()));
    match here {
        Ok(d) if std::fs::create_dir_all(&d).is_ok() => d,
        _ => std::env::temp_dir().join("tessera-shots"),
    }
}

/// Sets the folders for this run. `write` empty: [`default_write_dir`].
pub fn configure(read: &[PathBuf], write: &[PathBuf]) {
    let write = if write.is_empty() { vec![default_write_dir()] } else { write.to_vec() };
    set(Access::new(read, &write));
}

/// Replaces the folders (the MCP window edits them while the server runs; a call in progress keeps the ones it started with).
pub fn set(access: Access) {
    if let Ok(mut g) = ACCESS.write() {
        *g = Some(Arc::new(access));
    }
}

/// The folders of this run (the defaults when [`configure`] was not called).
pub fn access() -> Arc<Access> {
    if let Some(a) = ACCESS.read().ok().and_then(|g| g.clone()) {
        return a;
    }
    configure(&[], &[]);
    ACCESS.read().ok().and_then(|g| g.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tessera-access-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::canonicalize(&d).unwrap()
    }

    #[test]
    fn a_path_inside_a_write_folder_is_accepted_and_a_sibling_with_the_same_prefix_is_not() {
        let base = temp("prefix");
        let out = base.join("out");
        let outer = base.join("output");
        std::fs::create_dir_all(&outer).unwrap();
        let a = Access::new(&[], std::slice::from_ref(&out));
        assert!(a.write_file(out.join("a.json").to_str().unwrap(), &["json"], false).is_ok());
        assert!(a.write_file(outer.join("a.json").to_str().unwrap(), &["json"], false).unwrap_err().contains("outside"));
        // a relative path starts in the first write folder, and a new sub-folder is fine
        assert_eq!(a.write_file("sub/b.json", &["json"], false).unwrap(), out.join("sub").join("b.json"));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn parent_references_extensions_and_existing_files_are_refused() {
        let base = temp("rules");
        let a = Access::new(&[], std::slice::from_ref(&base));
        assert!(a.write_file("../x.json", &["json"], false).unwrap_err().contains(".."));
        assert!(a.write_file("a/../x.json", &["json"], false).is_err());
        assert!(a.write_file("x.tsra", &["json", "png"], false).unwrap_err().contains("only"));
        std::fs::write(base.join("x.json"), "{}").unwrap();
        assert!(a.write_file("x.json", &["json"], false).unwrap_err().contains("already exists"));
        assert!(a.write_file("x.json", &["json"], true).is_ok());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_link_that_leaves_the_folder_gives_no_access_to_what_is_behind_it() {
        let base = temp("link");
        let (inside, outside) = (base.join("in"), base.join("secret"));
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("s.json"), "{}").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, inside.join("door")).unwrap();
            let a = Access::new(std::slice::from_ref(&inside), std::slice::from_ref(&inside));
            assert!(a.read_file("door/s.json", &["json"], &[]).unwrap_err().contains("outside"));
            assert!(a.write_file("door/new.json", &["json"], false).unwrap_err().contains("outside"));
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn reading_is_allowed_in_read_folders_the_model_folder_and_write_folders_only() {
        let base = temp("read");
        let (r, w, m, other) = (base.join("r"), base.join("w"), base.join("m"), base.join("other"));
        for d in [&r, &w, &m, &other] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("f.json"), "{}").unwrap();
        }
        let a = Access::new(std::slice::from_ref(&r), std::slice::from_ref(&w));
        let get = |d: &PathBuf, extra: &[PathBuf]| a.read_file(d.join("f.json").to_str().unwrap(), &["json"], extra);
        assert!(get(&r, &[]).is_ok() && get(&w, &[]).is_ok());
        assert!(get(&m, &[]).is_err() && get(&m, std::slice::from_ref(&m)).is_ok());
        assert!(get(&other, std::slice::from_ref(&m)).is_err());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_relative_path_is_looked_for_in_each_folder_in_turn() {
        let base = temp("relative");
        let (a1, a2) = (base.join("one"), base.join("two"));
        std::fs::create_dir_all(&a1).unwrap();
        std::fs::create_dir_all(&a2).unwrap();
        std::fs::write(a2.join("only-in-two.json"), "{}").unwrap();
        let a = Access::new(&[a1.clone(), a2.clone()], &[]);
        assert_eq!(a.read_file("only-in-two.json", &["json"], &[]).unwrap(), a2.join("only-in-two.json"));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn without_any_folder_nothing_is_open() {
        let a = Access::default();
        assert!(a.write_file("x.json", &["json"], false).is_err());
        assert!(a.write_dir("frames").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_leads_nowhere_is_refused() {
        let root = std::env::temp_dir().join(format!("tessera-access-dangling-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (inside, outside) = (root.join("in"), root.join("out"));
        std::fs::create_dir_all(&outside).unwrap();
        let access = Access::new(&[], std::slice::from_ref(&inside));
        std::os::unix::fs::symlink(outside.join("new.png"), inside.join("shot.png")).unwrap();
        std::os::unix::fs::symlink(outside.join("new-folder"), inside.join("frames")).unwrap();
        assert!(access.write_file("shot.png", &["png"], true).unwrap_err().contains("leads nowhere"));
        assert!(access.write_dir("frames").unwrap_err().contains("leads nowhere"));
        assert!(access.write_file("frames/a.png", &["png"], false).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}

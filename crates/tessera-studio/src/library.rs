//! Locating the LDraw library and loading a model with it.

use tessera_core::{
    build_model_from_text, parse_ldconfig, ColorTable, DirSource, FileResolver, GeometryBuilder, ModelData,
};
use tessera_core::Source;
use std::path::{Path, PathBuf};

/// Whether `dir` is an LDraw library: the colour file and the `parts/` and `p/` folders.
pub fn is_library(dir: &Path) -> bool {
    dir.join("LDConfig.ldr").is_file() && dir.join("parts").is_dir() && dir.join("p").is_dir()
}

/// Where an LDraw library is usually put, for the "already have it" case.
pub fn known_locations() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    let mut out = Vec::new();
    if let Some(h) = &home {
        for n in ["ldraw", "LDraw", "Documents/LDraw", "Documents/ldraw", ".ldraw", "Library/LDraw"] {
            out.push(h.join(n));
        }
    }
    for p in ["/Library/LDraw", "/Applications/LDraw", "/usr/share/ldraw", "/usr/local/share/ldraw", "C:\\LDraw", "C:\\Program Files\\LDraw", "C:\\Program Files (x86)\\LDraw"] {
        out.push(PathBuf::from(p));
    }
    out
}

/// `--ldraw DIR`, else `$LDRAWDIR`, else the folder in the preferences, the one Tessera installed,
/// an `ldraw/` folder found next to the working directory or one of its parents (the layout of this
/// workspace), then the usual places.
pub fn find_ldraw(explicit: Option<&str>) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        let p = PathBuf::from(p);
        return is_library(&p).then_some(p.clone()).ok_or(format!("{} is not an LDraw library (LDConfig.ldr, parts/ and p/ expected)", p.display()));
    }
    if let Some(p) = std::env::var_os("LDRAWDIR").map(PathBuf::from) {
        if is_library(&p) {
            return Ok(p);
        }
    }
    if let Some(p) = crate::config::Settings::load().ldraw_dir {
        if is_library(&p) {
            return Ok(p);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(p) = crate::ldraw_setup::install_dir() {
        if is_library(&p) {
            return Ok(p);
        }
    }
    if let Ok(mut dir) = std::env::current_dir() {
        loop {
            for name in ["ldraw", "LDraw"] {
                if is_library(&dir.join(name)) {
                    return Ok(dir.join(name));
                }
            }
            if !dir.pop() {
                break;
            }
        }
    }
    known_locations().into_iter().find(|p| is_library(p)).ok_or_else(|| "LDraw library not found: use --ldraw DIR, set LDRAWDIR, or run `tessera-tools setup`".to_string())
}

pub struct Loaded {
    pub builder: GeometryBuilder<LibSource>,
    pub colors: ColorTable,
    pub model: ModelData,
    /// The parts the model says are built in the place of others.
    pub substitutes: Vec<tessera_core::Substitute>,
    /// The header of the model's first file (its title, author and licence), read from its text: the file may not exist
    /// (an archive, the browser), so the notice's credits and the video tags cannot read it again.
    pub header: tessera_core::Header,
}

/// Where the modes of the studio get library files when they build a model: a folder on the
/// desktop, the files the page fetched in the browser (see `web`).
#[derive(Clone)]
pub enum Library {
    Dir(PathBuf),
    Mem { mem: tessera_core::MemSource, colors: ColorTable },
}

impl Default for Library {
    fn default() -> Library {
        Library::Dir(PathBuf::new())
    }
}

impl Library {
    /// Builds a model from its text (what the editor holds).
    pub fn load_text(&self, text: &str) -> Result<Loaded, String> {
        let (source, colors) = match self {
            Library::Dir(ldraw) => {
                let colors = parse_ldconfig(&std::fs::read_to_string(ldraw.join("LDConfig.ldr")).map_err(|e| e.to_string())?);
                (LibSource::Dir(DirSource::new(ldraw)), colors)
            }
            Library::Mem { mem, colors } => (LibSource::Mem(mem.clone()), colors.clone()),
        };
        let mut resolver = FileResolver::new(source);
        let data = build_model_from_text(&mut resolver, text, Default::default())?;
        Ok(Loaded { builder: GeometryBuilder::new(resolver, colors.clone()), colors, model: data, substitutes: tessera_core::parse_substitutes(text), header: tessera_core::Document::from_text(text).header(0) })
    }
}

pub fn load_model(model: &Path, ldraw: &Path) -> Result<Loaded, String> {
    let text = std::fs::read(model).map_err(|e| format!("{}: {e}", model.display()))?;
    load_model_text(&String::from_utf8_lossy(&text), ldraw)
}

/// Builds a model from its text (what the editor holds), with the library in `ldraw`.
pub fn load_model_text(text: &str, ldraw: &Path) -> Result<Loaded, String> {
    Library::Dir(ldraw.to_path_buf()).load_text(text)
}

/// Tiny `--key value` option reader.
pub fn opt<'a>(args: &'a [String], key: &str) -> Option<&'a str> {
    args.iter().position(|a| a == key).and_then(|i| args.get(i + 1)).map(String::as_str)
}

/// (file name, description) of every part in `parts/`, sorted by name. Sub-parts, stickers and
/// other things that are not meant to be placed by hand (descriptions starting with `~`, `=` or
/// `_`) are left out. Only the first line of each file is read.
pub fn list_parts(ldraw: &Path) -> Vec<(String, String)> {
    use std::io::Read;
    let Ok(dir) = std::fs::read_dir(ldraw.join("parts")) else { return Vec::new() };
    let mut out = Vec::new();
    for e in dir.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".dat") {
            continue;
        }
        let mut buf = [0u8; 200];
        let Ok(n) = std::fs::File::open(e.path()).and_then(|mut f| f.read(&mut buf)) else { continue };
        let head = String::from_utf8_lossy(&buf[..n]);
        let first = head.lines().next().unwrap_or("");
        let Some(desc) = first.strip_prefix("0 ").map(str::trim) else { continue };
        if desc.is_empty() || desc.starts_with(['~', '=', '_']) {
            continue;
        }
        out.push((name, desc.to_string()));
    }
    out.sort();
    out
}

/// (name, description) of the sub-files a part can reference: primitives (`p/`, `p/48`, `p/8`) and
/// sub-parts (`parts/s`), named as they are written in a type-1 line (`stud.dat`, `48/1-4cyli.dat`,
/// `s/3001s01.dat`). Only the first line of each file is read; sorted by name.
pub fn list_subfiles(ldraw: &Path) -> Vec<(String, String)> {
    use std::io::Read;
    let mut out = Vec::new();
    for (dir, prefix) in [("p", ""), ("p/48", "48/"), ("p/8", "8/"), ("parts/s", "s/")] {
        let Ok(rd) = std::fs::read_dir(ldraw.join(dir)) else { continue };
        for e in rd.flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            if !file.ends_with(".dat") {
                continue;
            }
            let mut buf = [0u8; 160];
            let Ok(n) = std::fs::File::open(e.path()).and_then(|mut f| f.read(&mut buf)) else { continue };
            let head = String::from_utf8_lossy(&buf[..n]);
            let desc = head.lines().next().and_then(|l| l.strip_prefix("0 ")).map_or("", str::trim);
            out.push((format!("{prefix}{file}"), desc.to_string()));
        }
    }
    out.sort();
    out
}

/// Where an editor reads library files from: a folder on the desktop, memory in the browser (which
/// fetches what [`MemSource`] reports missing, see `modes::part`).
pub enum LibSource {
    Dir(tessera_core::DirSource),
    Mem(tessera_core::MemSource),
    /// The part editor on the desktop: the files lying beside the part come before the library.
    Part { beside: Option<PathBuf>, library: tessera_core::DirSource },
}

impl LibSource {
    /// The library under `ldraw`, with the neighbours of `part`. A part kept in the library's own
    /// `parts` or `p` has them already.
    pub fn for_part(ldraw: &Path, part: Option<&Path>) -> LibSource {
        let beside = part.map(|p| match p.parent() {
            Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
            _ => PathBuf::from("."),
        });
        let beside = beside.filter(|d| !d.starts_with(ldraw.join("parts")) && !d.starts_with(ldraw.join("p")));
        LibSource::Part { beside, library: tessera_core::DirSource::new(ldraw) }
    }
}

/// `rel` under `root`. LDraw names are searched in lower case: a neighbour written `Arm.dat` is
/// found on a file system that tells the two apart.
fn read_beside(root: &Path, rel: &str) -> Option<Vec<u8>> {
    if rel.split(['/', '\\']).any(|c| c == "..") {
        return None;
    }
    if let Ok(bytes) = std::fs::read(root.join(rel)) {
        return Some(bytes);
    }
    let mut at = root.to_path_buf();
    for part in rel.split('/') {
        at = std::fs::read_dir(&at).ok()?.flatten().find(|e| e.file_name().to_string_lossy().to_lowercase() == part)?.path();
    }
    std::fs::read(at).ok()
}

/// A neighbour of the part for the library path `rel`: `parts/x` is looked for beside it, and `p/x`
/// in the `p` folder next to a `parts` one (the layout of an unofficial library).
fn neighbour(beside: &Path, rel: &str) -> Option<Vec<u8>> {
    if let Some(name) = rel.strip_prefix("parts/") {
        return read_beside(beside, name);
    }
    let name = rel.strip_prefix("p/")?;
    let parts = beside.file_name().is_some_and(|n| n.eq_ignore_ascii_case("parts"));
    read_beside(&beside.parent().filter(|_| parts)?.join("p"), name)
}

impl Source for LibSource {
    fn read(&self, rel: &str) -> Result<Option<String>, String> {
        match self {
            LibSource::Dir(d) => d.read(rel),
            LibSource::Mem(m) => m.read(rel),
            LibSource::Part { beside, library } => match beside.as_deref().and_then(|d| neighbour(d, rel)) {
                Some(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
                None => library.read(rel),
            },
        }
    }

    fn read_bytes(&self, rel: &str) -> Result<Option<Vec<u8>>, String> {
        match self {
            LibSource::Dir(d) => d.read_bytes(rel),
            LibSource::Mem(m) => m.read_bytes(rel),
            LibSource::Part { beside, library } => match beside.as_deref().and_then(|d| neighbour(d, rel)) {
                Some(bytes) => Ok(Some(bytes)),
                None => library.read_bytes(rel),
            },
        }
    }
}

/// The browser's library: files fetched so far, and where to fetch more from.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct WebLib {
    pub mem: tessera_core::MemSource,
    pub base: String,
}

/// What a browser page hands over to start an editor (see `web`): the library address, the
/// colour table, the list of files for the search box, and the file to open (if any).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct WebStart {
    pub base: String,
    pub colors_text: String,
    pub index_text: String,
    pub file_name: Option<String>,
    pub file_text: Option<String>,
    /// The `.tsra` archive the file came out of: its staging, cameras, animation and notice go on it.
    pub archive: Option<tessera_player::archive::Archive>,
}

/// `tessera-studio index`: prints the sub-file list the browser editor loads instead of reading the
/// library folder (a browser cannot list a directory). One `name<TAB>description` per line.
pub fn run_index(args: &[String]) -> Result<(), String> {
    let ldraw = find_ldraw(opt(args, "--ldraw"))?;
    let mut out = String::new();
    // `--parts`: the parts of `parts/` (for the model editor); else the primitives and sub-parts.
    let list = if args.iter().any(|a| a == "--parts") { list_parts(&ldraw) } else { list_subfiles(&ldraw) };
    for (name, desc) in list {
        out.push_str(&format!("{name}\t{}\n", desc.replace('\t', " ")));
    }
    print!("{out}");
    Ok(())
}

/// The inverse of [`run_index`]: parses its output.
pub fn parse_index(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let (n, d) = l.split_once('\t').unwrap_or((l, ""));
            (!n.trim().is_empty()).then(|| (n.trim().to_string(), d.trim().to_string()))
        })
        .collect()
}

/// What the Rebrickable folder gave.
pub struct Rebrickable {
    pub elements: tessera_core::ElementColors,
    /// `part_relationships.csv`: how many mould links it holds, when the file is there.
    pub links: Option<usize>,
    /// The mould variants were pooled (the file is there and the option is on).
    pub pooled: bool,
    /// `color_mappings.csv`: how many Rebrickable colours it maps to LDraw codes, when the file is there.
    pub colors_mapped: Option<usize>,
}

/// Reads the Rebrickable folder: `elements.csv` (needed) and `part_relationships.csv` (optional, used when `pool` is on).
pub fn load_rebrickable(dir: &Path, pool: bool) -> Result<Rebrickable, String> {
    let file = dir.join("elements.csv");
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut elements = tessera_core::ElementColors::parse(&text);
    if elements.is_empty() {
        return Err(file.display().to_string());
    }
    // the Rebrickable colour numbers are not the LDraw ones
    let colors_mapped = std::fs::read_to_string(dir.join("color_mappings.csv")).ok().map(|m| elements.to_ldraw(&m));
    let relations = std::fs::read_to_string(dir.join("part_relationships.csv")).ok();
    let (links, pooled) = match relations {
        Some(rel) if pool => (Some(elements.pool_moulds(&rel)), true),
        Some(rel) => (Some(tessera_core::ElementColors::mould_links(&rel)), false),
        None => (None, false),
    };
    Ok(Rebrickable { elements, links, pooled, colors_mapped })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The browser's library is memory: the studio's modes build a model from it like from a folder.
    #[test]
    fn a_model_builds_from_the_in_memory_library() {
        let mem = tessera_core::MemSource::new();
        mem.add("parts/3001.dat", "0 Brick 2 x 4\n3 16 0 0 0 1 0 0 0 1 0\n");
        let colors = parse_ldconfig("0 !COLOUR Red CODE 4 VALUE #C91A09 EDGE #333333\n");
        let lib = Library::Mem { mem, colors };
        let loaded = lib.load_text("1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n").expect("builds");
        assert_eq!(loaded.model.instances.len(), 1);
        // A model that points to nothing the library has still builds (the part is just empty).
        assert!(lib.load_text("0 empty\n").is_ok());
    }
}

/// The parts of the library whose file name or description holds `filter` (at most `limit`), as `(file, description)`.
/// Descriptions are read only for the files whose name matches, or for the first thousands when the name does not.
pub fn search_parts(ldraw: &Path, filter: &str, limit: usize) -> Vec<(String, String)> {
    use std::io::Read;
    let filter = filter.trim().to_lowercase();
    if filter.is_empty() {
        return Vec::new();
    }
    let Ok(rd) = std::fs::read_dir(ldraw.join("parts")) else { return Vec::new() };
    let mut files: Vec<(String, std::path::PathBuf)> = rd.flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        name.ends_with(".dat").then(|| (name, e.path()))
    }).collect();
    files.sort();
    let describe = |path: &Path| -> String {
        let mut buf = [0u8; 160];
        let Ok(n) = std::fs::File::open(path).and_then(|mut f| f.read(&mut buf)) else { return String::new() };
        String::from_utf8_lossy(&buf[..n]).lines().next().and_then(|l| l.strip_prefix("0 ")).map_or(String::new(), |d| d.trim().to_string())
    };
    let mut out = Vec::new();
    // the names first: the numbers people know
    for (name, path) in &files {
        if name.to_lowercase().contains(&filter) {
            out.push((name.clone(), describe(path)));
            if out.len() >= limit {
                return out;
            }
        }
    }
    // then the descriptions
    for (name, path) in &files {
        if out.len() >= limit {
            break;
        }
        if name.to_lowercase().contains(&filter) {
            continue;
        }
        let d = describe(path);
        if d.to_lowercase().contains(&filter) {
            out.push((name.clone(), d));
        }
    }
    out
}

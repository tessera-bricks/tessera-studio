//! The local history of a model: a version at its opening, at each save and when one is marked, kept in the
//! application's folder (the model's own file is untouched), with the lines that changed and the way back.

use std::path::{Path, PathBuf};

/// Versions kept besides the marked ones, which are never taken away.
const KEPT: usize = 50;
/// The most lines that may differ for the differences to be worked out.
const MOST_CHANGES: usize = 3000;

/// Seconds since 1970. The browser keeps no history: it never asks the clock.
pub(crate) fn now() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
    }
    #[cfg(target_arch = "wasm32")]
    0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Opened,
    Saved,
    Marked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Version {
    pub id: u64,
    /// Seconds since 1970.
    pub time: u64,
    pub kind: Kind,
    /// The part lines it holds.
    pub parts: usize,
    /// The name given to a marked version.
    pub name: String,
}

/// The versions of one model, in a folder of their own: an index and one file a version.
#[derive(Debug, Clone)]
pub(crate) struct Store {
    dir: PathBuf,
}

fn part_lines(text: &str) -> usize {
    text.lines().filter(|l| l.trim_start().starts_with("1 ")).count()
}

impl Store {
    pub fn at(dir: PathBuf) -> Store {
        Store { dir }
    }

    /// The history of the model `file`, under `data`. Told apart by its full path.
    pub fn of(data: &Path, file: &Path) -> Store {
        let full = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
        // FNV-1a: the same from one run to the next, which the standard hasher does not promise
        let hash = full.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        Store::at(data.join("history").join(format!("{hash:016x}")))
    }

    fn index(&self) -> PathBuf {
        self.dir.join("index.txt")
    }

    fn file(&self, id: u64) -> PathBuf {
        self.dir.join(format!("{id}.mpd"))
    }

    /// The newest first.
    pub fn list(&self) -> Vec<Version> {
        let text = std::fs::read_to_string(self.index()).unwrap_or_default();
        let mut all: Vec<Version> = text.lines().filter_map(|line| {
            let mut f = line.splitn(5, '\t');
            let id = f.next()?.parse().ok()?;
            let time = f.next()?.parse().ok()?;
            let kind = match f.next()? {
                "open" => Kind::Opened,
                "save" => Kind::Saved,
                "mark" => Kind::Marked,
                _ => return None,
            };
            let parts = f.next()?.parse().ok()?;
            Some(Version { id, time, kind, parts, name: f.next().unwrap_or("").to_string() })
        }).collect();
        all.sort_by_key(|v| std::cmp::Reverse(v.id));
        all
    }

    pub fn text(&self, id: u64) -> Option<String> {
        std::fs::read_to_string(self.file(id)).ok()
    }

    /// Keeps `text`. Unless it is marked, a text the newest version already holds is not kept twice.
    pub fn record(&self, kind: Kind, name: &str, text: &str, time: u64) -> Result<(), String> {
        let mut all = self.list();
        if kind != Kind::Marked && all.first().and_then(|v| self.text(v.id)).is_some_and(|t| t == text) {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let id = all.first().map_or(1, |v| v.id + 1);
        std::fs::write(self.file(id), text).map_err(|e| e.to_string())?;
        all.insert(0, Version { id, time, kind, parts: part_lines(text), name: name.replace(['\t', '\n', '\r'], " ").trim().to_string() });
        let mut unmarked = 0;
        all.retain(|v| {
            unmarked += usize::from(v.kind != Kind::Marked);
            let keep = v.kind == Kind::Marked || unmarked <= KEPT;
            if !keep {
                let _ = std::fs::remove_file(self.file(v.id));
            }
            keep
        });
        let index: String = all.iter().rev().map(|v| {
            let kind = match v.kind {
                Kind::Opened => "open",
                Kind::Saved => "save",
                Kind::Marked => "mark",
            };
            format!("{}\t{}\t{kind}\t{}\t{}\n", v.id, v.time, v.parts, v.name)
        }).collect();
        std::fs::write(self.index(), index).map_err(|e| e.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sign {
    Same,
    Added,
    Removed,
}

/// The lines of `old` and `new` in order, each kept, added or removed (Myers' shortest edit).
/// `None` when more than [`MOST_CHANGES`] lines differ.
pub(crate) fn diff<'a>(old: &'a str, new: &'a str) -> Option<Vec<(Sign, &'a str)>> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (x_lines, y_lines) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let (n, m) = (x_lines.len() as isize, y_lines.len() as isize);
    let most = (n + m).min(MOST_CHANGES as isize);
    // v[k + most + 1]: how far along `old` the best path on diagonal k has gone; one copy a step, to walk back
    let at = |k: isize| (k + most + 1) as usize;
    let mut v = vec![0isize; 2 * most as usize + 3];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut found = None;
    'search: for d in 0..=most {
        trace.push(v.clone());
        for k in (-d..=d).step_by(2) {
            let mut x = if k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]) { v[at(k + 1)] } else { v[at(k - 1)] + 1 };
            let mut y = x - k;
            while x < n && y < m && x_lines[x as usize] == y_lines[y as usize] {
                x += 1;
                y += 1;
            }
            v[at(k)] = x;
            if x >= n && y >= m {
                found = Some(d);
                break 'search;
            }
        }
    }
    let mut middle = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (1..=found?).rev() {
        let v = &trace[d as usize];
        let k = x - y;
        let down = k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]);
        let before = if down { k + 1 } else { k - 1 };
        let (px, py) = (v[at(before)], v[at(before)] - before);
        let (sx, sy) = if down { (px, py + 1) } else { (px + 1, py) };
        while x > sx && y > sy {
            x -= 1;
            y -= 1;
            middle.push((Sign::Same, x_lines[x as usize]));
        }
        middle.push(if down { (Sign::Added, y_lines[py as usize]) } else { (Sign::Removed, x_lines[px as usize]) });
        (x, y) = (px, py);
    }
    while x > 0 && y > 0 {
        x -= 1;
        y -= 1;
        middle.push((Sign::Same, x_lines[x as usize]));
    }
    middle.reverse();
    let same = |lines: &[&'a str]| lines.iter().map(|l| (Sign::Same, *l)).collect::<Vec<_>>();
    let mut out = same(&a[..head]);
    out.extend(middle);
    out.extend(same(&a[a.len() - tail..]));
    Some(out)
}

/// How many lines were added and removed.
pub(crate) fn counts(lines: &[(Sign, &str)]) -> (usize, usize) {
    lines.iter().fold((0, 0), |(a, r), (s, _)| (a + usize::from(*s == Sign::Added), r + usize::from(*s == Sign::Removed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tessera-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn keeps_each_new_text_once_and_the_marked_ones_forever() {
        let dir = folder("keep");
        let store = Store::at(dir.clone());
        store.record(Kind::Opened, "", "1 a\n", 10).unwrap();
        store.record(Kind::Saved, "", "1 a\n", 11).unwrap();
        assert_eq!(store.list().len(), 1, "the same text is not kept twice");
        store.record(Kind::Marked, "cab\tdone", "1 a\n", 12).unwrap();
        for i in 0..KEPT + 5 {
            store.record(Kind::Saved, "", &format!("1 {i}\n0 STEP\n"), 20 + i as u64).unwrap();
        }
        let all = store.list();
        assert_eq!(all.len(), KEPT + 1);
        assert_eq!(all[0].parts, 1);
        let marked = all.last().unwrap();
        assert_eq!((marked.kind, marked.name.as_str()), (Kind::Marked, "cab done"));
        assert_eq!(store.text(marked.id).as_deref(), Some("1 a\n"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn finds_the_lines_that_changed() {
        use Sign::{Added, Removed, Same};
        assert_eq!(diff("a\nb\nc\n", "a\nc\nd\n").unwrap(), vec![(Same, "a"), (Removed, "b"), (Same, "c"), (Added, "d")]);
        assert_eq!(diff("", "a\n").unwrap(), vec![(Added, "a")]);
        assert_eq!(diff("a\n", "").unwrap(), vec![(Removed, "a")]);
        assert_eq!(diff("a\nb\n", "a\nb\n").unwrap(), vec![(Same, "a"), (Same, "b")]);
        // whatever the change, the old and the new text come back out of the lines
        let (old, new) = ("x\n1\n2\n3\ny\n4\n", "1\nz\n3\n2\ny\n4\n5\n");
        let lines = diff(old, new).unwrap();
        let side = |skip: Sign| lines.iter().filter(|(s, _)| *s != skip).map(|(_, l)| format!("{l}\n")).collect::<String>();
        assert_eq!((side(Added), side(Removed)), (old.to_string(), new.to_string()));
        assert_eq!(counts(&lines), (3, 2));
    }
}

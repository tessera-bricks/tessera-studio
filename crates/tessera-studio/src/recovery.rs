//! A copy of unsaved work, kept aside while editing, to get it back after a crash. One per document,
//! in `recovery/` of the settings folder (not a cache: it is the only copy of that work until it is
//! saved). Saving or discarding removes it.

use std::path::{Path, PathBuf};

/// How long after an input the copy is written.
pub const DELAY: std::time::Duration = std::time::Duration::from_secs(3);

/// Where the copy of `document` goes (`None`: a new model never saved).
pub fn file(folder: &Path, document: Option<&Path>, extension: &str) -> PathBuf {
    let full = document.map(|d| std::path::absolute(d).unwrap_or_else(|_| d.to_path_buf()));
    let key = full.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    // FNV-1a: the same name from one version of the program to the next
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    let stem = full.as_ref().and_then(|p| p.file_stem()).map_or_else(|| "untitled".into(), |s| s.to_string_lossy().into_owned());
    folder.join(format!("{stem}-{hash:016x}.{extension}"))
}

/// None in a browser: there are no copies there.
#[cfg(not(target_arch = "wasm32"))]
pub fn folder() -> Option<PathBuf> {
    // never from the tests: they would write beside the real work
    (!cfg!(test)).then(crate::config::config_dir).flatten().map(|d| d.join("recovery"))
}

/// The copy one open document has written.
#[derive(Default)]
pub struct Kept(Option<PathBuf>);

impl Kept {
    /// Writes `text` into `file`, or removes the copy when there is nothing unsaved (`None`).
    pub fn keep(&mut self, file: PathBuf, text: Option<&str>) {
        // saved under another name: the earlier copy goes
        if self.0.as_ref().is_some_and(|earlier| *earlier != file) {
            self.drop_copy();
        }
        let Some(text) = text else { return self.drop_copy() };
        if std::fs::read(&file).is_ok_and(|now| now == text.as_bytes()) {
            self.0 = Some(file);
            return;
        }
        // whole or not at all: a crash while writing must not spoil the earlier copy
        let partial = file.with_extension("part");
        let written = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&partial, text)).and_then(|()| std::fs::rename(&partial, &file));
        match written {
            Ok(()) => self.0 = Some(file),
            Err(e) => eprintln!("tessera: cannot keep a recovery copy in {}: {e}", file.display()),
        }
    }

    pub fn drop_copy(&mut self) {
        if let Some(file) = self.0.take() {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// Unsaved work of an earlier run, waiting for an answer. It sits beside the copy being kept
/// (`.draft`), so editing meanwhile does not write over it.
pub struct Draft {
    /// Where the autosave of this document writes.
    file: PathBuf,
    pub text: String,
    minutes: u64,
    /// When the copy was last written.
    pub modified: Option<std::time::SystemTime>,
    pub diff: Vec<Change>,
}

impl Draft {
    /// The copy left for `file`, if it differs from `current` (the document as just opened).
    pub fn find(file: PathBuf, current: &str) -> Option<Draft> {
        let held = file.with_extension("draft");
        // a newer copy (a crash while an older one waited) is the one to offer; the older one is kept aside
        if file.exists() {
            if held.exists() {
                let _ = std::fs::rename(&held, file.with_extension("ignored"));
            }
            let _ = std::fs::rename(&file, &held);
        }
        let text = std::fs::read_to_string(&held).ok()?;
        if text == current {
            let _ = std::fs::remove_file(&held);
            return None;
        }
        let minutes = std::fs::metadata(&held).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map_or(0, |d| d.as_secs() / 60);
        let modified = std::fs::metadata(&held).and_then(|m| m.modified()).ok();
        let diff = diff(current, &text);
        Some(Draft { file, text, minutes, modified, diff })
    }

    /// Like [`Draft::find`], but changes nothing on disk: for a mode that only tells a draft exists (the viewer).
    pub fn peek(file: PathBuf, current: &str) -> Option<Draft> {
        let held = file.with_extension("draft");
        let from = if file.exists() { &file } else { &held };
        let text = std::fs::read_to_string(from).ok()?;
        if text == current {
            return None;
        }
        let modified = std::fs::metadata(from).and_then(|m| m.modified()).ok();
        let minutes = modified.and_then(|t| t.elapsed().ok()).map_or(0, |d| d.as_secs() / 60);
        let diff = diff(current, &text);
        Some(Draft { file, text, minutes, modified, diff })
    }

    /// "3 minutes ago".
    pub fn age(&self) -> String {
        let minutes = self.minutes;
        match minutes {
            0..60 => crate::i18n::ta("recover.minutes", &[&minutes.to_string()]),
            60..2880 => crate::i18n::ta("recover.hours", &[&(minutes / 60).to_string()]),
            _ => crate::i18n::ta("recover.days", &[&(minutes / 1440).to_string()]),
        }
    }

    /// "6 lines added, 1 changed".
    pub fn summary(&self) -> String {
        let count = |s: Sign| self.diff.iter().filter(|c| c.sign == s).count();
        [(Sign::Added, "recover.added"), (Sign::Changed, "recover.changed"), (Sign::Removed, "recover.removed")]
            .into_iter()
            .filter(|(s, _)| count(*s) > 0)
            .map(|(s, key)| crate::i18n::ta(key, &[&count(s).to_string()]))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Set aside as `.ignored`, not erased.
    pub fn ignore(self) {
        let _ = std::fs::rename(self.file.with_extension("draft"), self.file.with_extension("ignored"));
    }

    /// The draft becomes the copy being kept, and its text goes into the editor.
    pub fn take(self, kept: &mut Kept) -> String {
        // what was kept while it waited is set aside too
        if self.file.exists() {
            let _ = std::fs::rename(&self.file, self.file.with_extension("replaced"));
        }
        let _ = std::fs::rename(self.file.with_extension("draft"), &self.file);
        kept.0 = Some(self.file);
        self.text
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    Added,
    Removed,
    Changed,
}

/// One line that differs between the saved document and the draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub sign: Sign,
    /// The saved line (removed or changed).
    pub old: String,
    /// The line of the draft (added or changed).
    pub new: String,
    /// The file of the document the line is in (`0 FILE name` of an MPD): empty for the main model.
    pub file: String,
}

/// The file each line of `text` is in: the name after the last `0 FILE` line, empty before the first.
fn files_of(text: &str) -> Vec<String> {
    let mut current = String::new();
    text.lines()
        .map(|l| {
            let mut words = l.split_whitespace();
            if (words.next(), words.next()) == (Some("0"), Some("FILE")) {
                current = words.collect::<Vec<_>>().join(" ");
            }
            current.clone()
        })
        .collect()
}

/// Line by line. Beyond a few thousand lines of differences, the alignment is given up and every
/// line counts as removed then added (paired as changed).
pub fn diff(old: &str, new: &str) -> Vec<Change> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let (files_a, files_b) = (files_of(old), files_of(new));
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let end = a[start..].iter().rev().zip(b[start..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (a, b): (Vec<(usize, &str)>, Vec<(usize, &str)>) = (a[start..a.len() - end].iter().enumerate().map(|(k, l)| (start + k, *l)).collect(), b[start..b.len() - end].iter().enumerate().map(|(k, l)| (start + k, *l)).collect());
    let (n, m) = (a.len(), b.len());
    // longest common subsequence from each pair of positions
    let table = (n.saturating_mul(m) <= 4_000_000).then(|| {
        let mut t = vec![0u32; (n + 1) * (m + 1)];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                t[i * (m + 1) + j] = if a[i].1 == b[j].1 { t[(i + 1) * (m + 1) + j + 1] + 1 } else { t[(i + 1) * (m + 1) + j].max(t[i * (m + 1) + j + 1]) };
            }
        }
        t
    });
    let mut out = Vec::new();
    let (mut gone, mut came): (Vec<(usize, &str)>, Vec<(usize, &str)>) = (Vec::new(), Vec::new());
    // a run of differences: pairs are changes, the rest is added or removed
    let flush = |gone: &mut Vec<(usize, &str)>, came: &mut Vec<(usize, &str)>, out: &mut Vec<Change>| {
        for k in 0..gone.len().max(came.len()) {
            let (o, c) = (gone.get(k), came.get(k));
            let sign = match (o, c) {
                (Some(_), Some(_)) => Sign::Changed,
                (None, _) => Sign::Added,
                _ => Sign::Removed,
            };
            // a line that came or changed is in the draft's file; one that went, in the saved one
            let file = match (o, c) {
                (_, Some((j, _))) => files_b[*j].clone(),
                (Some((i, _)), None) => files_a[*i].clone(),
                _ => String::new(),
            };
            out.push(Change { sign, old: o.map(|x| x.1).unwrap_or_default().to_string(), new: c.map(|x| x.1).unwrap_or_default().to_string(), file });
        }
        gone.clear();
        came.clear();
    };
    let Some(t) = table else {
        (gone, came) = (a.clone(), b.clone());
        flush(&mut gone, &mut came, &mut out);
        return out;
    };
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && a[i].1 == b[j].1 {
            flush(&mut gone, &mut came, &mut out);
            (i, j) = (i + 1, j + 1);
        } else if j >= m || (i < n && t[(i + 1) * (m + 1) + j] >= t[i * (m + 1) + j + 1]) {
            gone.push(a[i]);
            i += 1;
        } else {
            came.push(b[j]);
            j += 1;
        }
    }
    flush(&mut gone, &mut came, &mut out);
    out
}

pub use tessera_studio_ui::banner::{banner, Tone};

/// A part that differs between the saved model and its draft: what the comparison lists.
#[derive(Debug, Clone, PartialEq)]
pub struct PieceChange {
    pub sign: Sign,
    pub part: String,
    pub colour: i32,
    /// What happened to it, written for the list.
    pub what: String,
    /// How far it moved (LDU), for a part that is in both.
    pub delta: Option<[f64; 3]>,
    /// Where it is (LDU, in the file's own space): the draft's place, or the saved one for a part that went.
    pub at: Option<[f64; 3]>,
    /// Where it was in the saved model, when it is in both.
    pub old_at: Option<[f64; 3]>,
    /// The file it is in (empty: the main model).
    pub file: String,
}

/// A part line (`1 colour x y z a b c d e f g h i file`) read: colour, position, matrix, file.
fn part_line(line: &str) -> Option<(i32, [f64; 3], [f64; 9], String)> {
    let mut it = line.split_whitespace();
    if it.next()? != "1" {
        return None;
    }
    let colour = it.next()?.parse().ok()?;
    let nums: Vec<f64> = (0..12).map(|_| it.next().and_then(|v| v.parse().ok())).collect::<Option<_>>()?;
    let file = it.collect::<Vec<_>>().join(" ");
    (!file.is_empty()).then(|| (colour, [nums[0], nums[1], nums[2]], [nums[3], nums[4], nums[5], nums[6], nums[7], nums[8], nums[9], nums[10], nums[11]], file))
}

/// The parts that came, went or changed, read from the lines of the difference; and how many other lines differ
/// (steps, comments, sub-model headers).
pub fn piece_changes(draft: &Draft) -> (Vec<PieceChange>, usize) {
    let mut out = Vec::new();
    let mut others = 0;
    for c in &draft.diff {
        let (old, new) = (part_line(&c.old), part_line(&c.new));
        match (c.sign, old, new) {
            (Sign::Added, _, Some((colour, at, _, part))) => out.push(PieceChange { sign: Sign::Added, part, colour, what: crate::i18n::t("compare.added"), delta: None, at: Some(at), old_at: None, file: c.file.clone() }),
            (Sign::Removed, Some((colour, at, _, part)), _) => out.push(PieceChange { sign: Sign::Removed, part, colour, what: crate::i18n::t("compare.removed"), delta: None, at: Some(at), old_at: None, file: c.file.clone() }),
            // another part on the same line: one goes, one comes
            (Sign::Changed, Some((c0, a0, _, f0)), Some((c1, a1, _, f1))) if f0 != f1 => {
                out.push(PieceChange { sign: Sign::Removed, part: f0, colour: c0, what: crate::i18n::t("compare.removed"), delta: None, at: Some(a0), old_at: None, file: c.file.clone() });
                out.push(PieceChange { sign: Sign::Added, part: f1, colour: c1, what: crate::i18n::t("compare.added"), delta: None, at: Some(a1), old_at: None, file: c.file.clone() });
            }
            (Sign::Changed, Some((c0, p0, m0, f0)), Some((c1, p1, m1, f1))) => {
                let moved = ((p1[0] - p0[0]).powi(2) + (p1[1] - p0[1]).powi(2) + (p1[2] - p0[2]).powi(2)).sqrt();
                let turned = m0.iter().zip(&m1).any(|(a, b)| (a - b).abs() > 1e-6);
                let mut what = Vec::new();
                let _ = &f0;
                if moved > 1e-6 {
                    what.push(crate::i18n::ta("compare.moved", &[&format!("{moved:.0}")]));
                }
                if turned {
                    what.push(crate::i18n::t("compare.turned"));
                }
                if c0 != c1 {
                    what.push(crate::i18n::ta("compare.recoloured", &[&c0.to_string(), &c1.to_string()]));
                }
                out.push(PieceChange { sign: Sign::Changed, part: f1, colour: c1, what: what.join(" · "), delta: (moved > 1e-6).then_some([p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]]), at: Some(p1), old_at: Some(p0), file: c.file.clone() });
            }
            _ => others += 1,
        }
    }
    (out, others)
}

/// When every difference is the same move (the whole model slid, e.g. put back at 0/0/0): by how much.
pub fn whole_shift(pieces: &[PieceChange]) -> Option<[f64; 3]> {
    let first = pieces.first()?.delta?;
    (pieces.len() >= 2 && pieces.iter().all(|c| c.sign == Sign::Changed && c.delta.is_some_and(|d| d.iter().zip(&first).all(|(a, b)| (a - b).abs() < 1e-6)))).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_that_came_moved_or_went_are_read_from_the_difference() {
        let draft = Draft {
            file: PathBuf::new(),
            text: String::new(),
            minutes: 0,
            modified: None,
            diff: vec![
                Change { sign: Sign::Added, old: String::new(), new: "1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat".into(), file: String::new() },
                Change { sign: Sign::Changed, old: "1 1 0 0 0 1 0 0 0 1 0 0 0 1 3004.dat".into(), new: "1 1 40 0 0 1 0 0 0 1 0 0 0 1 3004.dat".into(), file: String::new() },
                Change { sign: Sign::Removed, old: "1 14 0 0 0 1 0 0 0 1 0 0 0 1 3020.dat".into(), new: String::new(), file: String::new() },
                Change { sign: Sign::Added, old: String::new(), new: "0 STEP".into(), file: String::new() },
            ],
        };
        let (pieces, others) = piece_changes(&draft);
        assert_eq!(others, 1);
        assert_eq!(pieces.iter().map(|p| (p.sign, p.part.as_str())).collect::<Vec<_>>(), [(Sign::Added, "3001.dat"), (Sign::Changed, "3004.dat"), (Sign::Removed, "3020.dat")]);
        assert!(pieces[1].what.contains("40"), "{}", pieces[1].what);
        assert_eq!(whole_shift(&pieces), None);
        let slid: Vec<PieceChange> = (0..3).map(|_| PieceChange { sign: Sign::Changed, part: "3001.dat".into(), colour: 4, what: String::new(), delta: Some([10.0, 0.0, -5.0]), at: None, old_at: None, file: String::new() }).collect();
        assert_eq!(whole_shift(&slid), Some([10.0, 0.0, -5.0]));
    }

    #[test]
    fn a_copy_is_written_followed_and_removed() {
        let dir = std::env::temp_dir().join(format!("tessera-recovery-{}", std::process::id()));
        let (a, b) = (file(&dir, Some(Path::new("/x/phare.mpd")), "mpd"), file(&dir, Some(Path::new("/y/phare.mpd")), "mpd"));
        assert_ne!(a, b, "same name, another folder");
        assert_eq!(a, file(&dir, Some(Path::new("/x/phare.mpd")), "mpd"));
        let mut kept = Kept::default();
        kept.keep(a.clone(), Some("0 one\n"));
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "0 one\n");
        // saved under another name, still unsaved
        kept.keep(b.clone(), Some("0 two\n"));
        assert!(!a.exists() && b.exists());
        kept.keep(b.clone(), None);
        assert!(!b.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_draft_waits_aside_until_it_is_taken_or_ignored() {
        let dir = std::env::temp_dir().join(format!("tessera-draft-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("p.dat");
        std::fs::write(&file, "a\n").unwrap();
        assert!(Draft::find(file.clone(), "a\n").is_none() && !file.with_extension("draft").exists(), "same text: nothing to offer");
        std::fs::write(&file, "a\nb\n").unwrap();
        let draft = Draft::find(file.clone(), "a\n").unwrap();
        assert!(!file.exists() && file.with_extension("draft").exists());
        // editing meanwhile does not write over it
        let mut kept = Kept::default();
        kept.keep(file.clone(), Some("c\n"));
        assert_eq!(std::fs::read_to_string(file.with_extension("draft")).unwrap(), "a\nb\n");
        assert_eq!(draft.take(&mut kept), "a\nb\n");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "a\nb\n");
        Draft::find(file.clone(), "a\n").unwrap().ignore();
        assert!(file.with_extension("ignored").exists() && Draft::find(file.clone(), "a\n").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_difference_pairs_changed_lines() {
        let d = diff("0 a\n3 16 x\n2 old\n", "0 a\n3 4 x\n2 old\n4 new\n");
        let signs: Vec<Sign> = d.iter().map(|c| c.sign).collect();
        assert_eq!(signs, [Sign::Changed, Sign::Added]);
        assert_eq!((d[0].old.as_str(), d[0].new.as_str()), ("3 16 x", "3 4 x"));
        assert!(diff("a\n", "a\n").is_empty());
    }

    #[test]
    fn a_difference_knows_the_file_of_the_model_it_is_in() {
        let saved = "0 FILE main.mpd\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 cab.ldr\n0 FILE cab.ldr\n1 1 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n1 1 20 0 0 1 0 0 0 1 0 0 0 1 3001.dat";
        let draft = "0 FILE main.mpd\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 cab.ldr\n0 FILE cab.ldr\n1 1 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n1 1 60 0 0 1 0 0 0 1 0 0 0 1 3001.dat";
        let changes = diff(saved, draft);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].file, "cab.ldr");
        let added = diff("0 FILE main.mpd\n0 STEP", "0 FILE main.mpd\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 STEP");
        assert_eq!(added[0].file, "main.mpd");
    }
}

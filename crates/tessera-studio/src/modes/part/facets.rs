//! Telling contiguous faces apart: a colour for each ("Facettes"), a thin line around each. Both
//! are only the picture, written into a copy of the part before it is drawn.

use super::*;
use std::collections::{HashMap, HashSet};
use tessera_core::colors::DIRECT_COLOR;
use tessera_core::partedit::edit::Edit;

/// Six colours, neither amber nor turquoise: those say what is selected.
const PALETTE: [i32; 6] = [0x3B6FD8, 0x3DA35D, 0xD9534F, 0x8E5BD0, 0xD873B0, 0x7A8794];
/// Lighter than the black of the edges of the part.
const OUTLINE: i32 = DIRECT_COLOR | 0x45474F;

/// A corner, whatever the writing of its numbers.
type Corner = [i64; 3];
type Side = (Corner, Corner);

fn side(a: P3, b: P3) -> Side {
    let key = |p: P3| p.map(|v| (v * 100.0).round() as i64);
    let (a, b) = (key(a), key(b));
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn sides(points: &[P3]) -> impl Iterator<Item = (P3, P3)> + '_ {
    (0..points.len()).map(|i| (points[i], points[(i + 1) % points.len()]))
}

/// Gives each face and sub-file one of the colours; two faces that share a side never the same.
fn colour(doc: &PartDoc) -> Edit {
    let mut around: HashMap<Side, Vec<u64>> = HashMap::new();
    for (id, prim) in doc.prims() {
        if let Prim::Tri { .. } | Prim::Quad { .. } = prim {
            for (a, b) in sides(&prim.points()) {
                around.entry(side(a, b)).or_default().push(id);
            }
        }
    }
    let mut given: HashMap<u64, usize> = HashMap::new();
    let mut used = [0usize; PALETTE.len()];
    let mut edit = Edit::default();
    for (id, prim) in doc.prims() {
        let near: HashSet<usize> = match prim {
            Prim::Tri { .. } | Prim::Quad { .. } => {
                let corners = prim.points();
                sides(&corners).flat_map(|(a, b)| around[&side(a, b)].iter().filter_map(|other| given.get(other).copied())).collect()
            }
            Prim::Ref { .. } => HashSet::new(),
            _ => continue,
        };
        // the least used of those left, so that all of them show
        let pick = (0..PALETTE.len()).filter(|c| !near.contains(c)).min_by_key(|c| used[*c]).unwrap_or(0);
        used[pick] += 1;
        given.insert(id, pick);
        let color = DIRECT_COLOR | PALETTE[pick];
        let mut new = prim.clone();
        match &mut new {
            Prim::Tri { color: c, .. } | Prim::Quad { color: c, .. } | Prim::Ref { color: c, .. } => *c = color,
            _ => {}
        }
        edit.set(id, new);
    }
    edit
}

/// A line along each side of the faces, once, and none where the part has an edge of its own.
fn outlines(doc: &PartDoc) -> Edit {
    let mut done: HashSet<Side> = doc.prims().filter_map(|(_, q)| match q {
        Prim::Line { p, .. } => Some(side(p[0], p[1])),
        _ => None,
    }).collect();
    let mut edit = Edit::default();
    for (_, prim) in doc.prims() {
        if let Prim::Tri { .. } | Prim::Quad { .. } = prim {
            for (a, b) in sides(&prim.points()) {
                if done.insert(side(a, b)) {
                    edit.add(Prim::Line { color: OUTLINE, p: [a, b] });
                }
            }
        }
    }
    edit
}

/// Prepares the copy of the part that is drawn.
pub(super) fn dress(doc: &mut PartDoc, facets: bool, outlined: bool) {
    if facets {
        let edit = colour(doc);
        doc.apply(&edit);
    }
    if outlined {
        let edit = outlines(doc);
        doc.apply(&edit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_that_share_a_side_differ_and_each_side_is_lined_once() {
        // two triangles that make a square, with an edge of the part along one side
        let mut doc = PartDoc::from_text("3 16 0 0 0 10 0 0 10 0 10\n3 16 0 0 0 10 0 10 0 0 10\n2 24 0 0 0 10 0 0\n");
        dress(&mut doc, true, true);
        let colours: Vec<i32> = doc.prims().filter(|(_, q)| matches!(q, Prim::Tri { .. })).map(|(_, q)| q.color()).collect();
        assert_ne!(colours[0], colours[1]);
        assert!(colours.iter().all(|c| PALETTE.contains(&(c - DIRECT_COLOR))));
        // five sides, one of them already an edge
        assert_eq!(doc.prims().filter(|(_, q)| q.color() == OUTLINE).count(), 4);
        assert!(doc.to_text().contains("0x245474F"));
    }
}

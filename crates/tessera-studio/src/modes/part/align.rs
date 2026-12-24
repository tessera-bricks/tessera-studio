//! Alignment while a selection is dragged: the part brought level with the origin and with the
//! corners of the rest of the part, and the lines that show it.

use super::*;
use std::collections::HashSet;

/// A line between the moved part and what it is level with.
pub(super) type Guide = [P3; 2];

/// `whole` (the move since the press) brought level, along each axis seen across the view, with the
/// origin or a corner of what does not move, when within `reach`; and the guides drawn for it.
pub(super) fn level(held: &[Held], whole: P3, doc: &PartDoc, hidden: &HashSet<u64>, view: [f64; 3], reach: f64) -> (P3, Vec<Guide>) {
    let moved: Vec<P3> = held.iter().flat_map(|h| h.prim.points()).map(|p| std::array::from_fn(|k| p[k] + whole[k])).collect();
    if moved.is_empty() {
        return (whole, Vec::new());
    }
    let mut skip = hidden.clone();
    skip.extend(held.iter().map(|h| h.id));
    let mut targets = guides::anchors(doc, &skip);
    targets.push([0.0; 3]);
    let (mut lo, mut hi) = (moved[0], moved[0]);
    for p in &moved {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let mid: P3 = std::array::from_fn(|k| (lo[k] + hi[k]) * 0.5);
    let mut out = whole;
    let mut fix = [None::<(f64, P3)>; 3];
    for k in 0..3 {
        // along the line of sight nothing can be seen to line up
        if view[k].abs() > 0.5 {
            continue;
        }
        let mut best: Option<(f64, f64, P3)> = None;
        for feature in [lo[k], mid[k], hi[k]] {
            for t in &targets {
                let gap = t[k] - feature;
                if gap.abs() <= reach && best.is_none_or(|b| gap.abs() < b.0.abs()) {
                    best = Some((gap, t[k], *t));
                }
            }
        }
        if let Some((gap, _, target)) = best {
            out[k] += gap;
            fix[k] = Some((gap, target));
        }
    }
    // the guides, once corrected: from the middle of what moves to the point it is level with
    let mid: P3 = std::array::from_fn(|k| mid[k] + out[k] - whole[k]);
    let guides = (0..3).filter_map(|k| fix[k].map(|(_, t)| {
        let mut from = mid;
        from[k] = t[k];
        [from, t]
    })).collect();
    (out, guides)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_dragged_near_the_origin_comes_level_with_it() {
        let held = vec![Held { id: 1, prim: Prim::Tri { color: 16, p: [[10.0, 0.0, 50.0], [30.0, 0.0, 50.0], [20.0, 0.0, 70.0]] }, corners: Corners::default(), picked: true }];
        let doc = PartDoc::default();
        // seen from above (the line of sight is Y): X is brought to 0 by the middle (20) after a move of -19
        let (out, guides) = level(&held, [-19.0, 0.0, 0.0], &doc, &HashSet::new(), [0.0, 1.0, 0.0], 3.0);
        assert_eq!(out[0], -20.0);
        assert_eq!(out[2], 0.0, "Z is too far from anything");
        assert_eq!(guides.len(), 1);
    }
}

//! The marks on the holes of a part while a pin or an axle is dragged: a digit on each round hole,
//! a letter on each cross hole, counted from the left of the screen (from the top when the part
//! stands up). The key of a mark threads the dragged part into that hole.
//!
//! Digits go 1 to 9 then 0 (the first ten holes; the others have no key, the pointer takes them).
//! Letters go A, B, C… without T and R, which are the keys of the drag (flip, turn).

use tessera_core::connect::ConnectorKind;

/// One hole of the part, as seen: its kind and where its middle is on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoleAt {
    pub kind: ConnectorKind,
    pub x: f32,
    pub y: f32,
}

const LETTERS: &str = "ABCDEFGHIJKLMNOPQSUVWXYZ";

/// The mark of each hole, in the order of `holes`; `None` past the keys there are.
pub fn marks(holes: &[HoleAt]) -> Vec<Option<String>> {
    let (xs, ys) = (spread(holes.iter().map(|h| h.x)), spread(holes.iter().map(|h| h.y)));
    // a part seen standing up is counted from the top
    let upright = ys > xs * 1.5;
    let key = |h: &HoleAt| if upright { h.y } else { h.x };
    let mut order: Vec<usize> = (0..holes.len()).collect();
    order.sort_by(|&a, &b| key(&holes[a]).total_cmp(&key(&holes[b])).then(a.cmp(&b)));
    let mut out = vec![None; holes.len()];
    let (mut rounds, mut crosses) = (0usize, 0usize);
    for i in order {
        out[i] = match holes[i].kind {
            ConnectorKind::RoundHole => {
                rounds += 1;
                match rounds {
                    1..=9 => Some(rounds.to_string()),
                    10 => Some("0".to_string()),
                    _ => None,
                }
            }
            ConnectorKind::CrossHole => {
                crosses += 1;
                LETTERS.chars().nth(crosses - 1).map(String::from)
            }
            _ => None,
        };
    }
    out
}

fn spread(values: impl Iterator<Item = f32>) -> f32 {
    let (lo, hi) = values.fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if hi >= lo {
        hi - lo
    } else {
        0.0
    }
}

/// The mark a key stands for: a digit, or a letter other than T and R; upper case.
pub fn mark_of_key(key: &str) -> Option<String> {
    let mut chars = key.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    let c = c.to_ascii_uppercase();
    (c.is_ascii_digit() || LETTERS.contains(c)).then(|| c.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ConnectorKind::{CrossHole, RoundHole};

    fn at(kind: ConnectorKind, x: f32, y: f32) -> HoleAt {
        HoleAt { kind, x, y }
    }

    #[test]
    fn round_holes_take_digits_and_cross_holes_letters_from_the_left() {
        // 1 A 2 3 B, given in a shuffled order
        let holes = [at(RoundHole, 207.0, 10.0), at(CrossHole, 319.0, 10.0), at(RoundHole, 95.0, 10.0), at(CrossHole, 151.0, 10.0), at(RoundHole, 263.0, 10.0)];
        let m = marks(&holes);
        assert_eq!(m, vec![Some("2".into()), Some("B".into()), Some("1".into()), Some("A".into()), Some("3".into())]);
    }

    #[test]
    fn the_count_starts_again_from_the_other_side_when_the_part_is_seen_from_behind() {
        let front = [at(RoundHole, 0.0, 0.0), at(RoundHole, 50.0, 0.0), at(RoundHole, 100.0, 0.0)];
        let behind = [at(RoundHole, 100.0, 0.0), at(RoundHole, 50.0, 0.0), at(RoundHole, 0.0, 0.0)];
        assert_eq!(marks(&front), vec![Some("1".into()), Some("2".into()), Some("3".into())]);
        assert_eq!(marks(&behind), vec![Some("3".into()), Some("2".into()), Some("1".into())]);
    }

    #[test]
    fn a_part_standing_up_is_counted_from_the_top() {
        let holes = [at(RoundHole, 10.0, 200.0), at(RoundHole, 12.0, 100.0), at(RoundHole, 11.0, 150.0)];
        assert_eq!(marks(&holes), vec![Some("3".into()), Some("1".into()), Some("2".into())]);
    }

    #[test]
    fn ten_holes_have_keys_and_the_eleventh_has_none() {
        let holes: Vec<HoleAt> = (0..11).map(|i| at(RoundHole, i as f32 * 10.0, 0.0)).collect();
        let m = marks(&holes);
        assert_eq!(m[8].as_deref(), Some("9"));
        assert_eq!(m[9].as_deref(), Some("0"));
        assert_eq!(m[10], None);
    }

    #[test]
    fn letters_skip_the_keys_of_the_drag() {
        let holes: Vec<HoleAt> = (0..24).map(|i| at(CrossHole, i as f32 * 10.0, 0.0)).collect();
        let m = marks(&holes);
        assert!(m.iter().flatten().all(|s| s != "T" && s != "R"));
        assert_eq!(m[17].as_deref(), Some("S"));
        assert_eq!(mark_of_key("t"), None);
        assert_eq!(mark_of_key("r"), None);
        assert_eq!(mark_of_key("a").as_deref(), Some("A"));
        assert_eq!(mark_of_key("3").as_deref(), Some("3"));
        assert_eq!(mark_of_key("ab"), None);
    }
}

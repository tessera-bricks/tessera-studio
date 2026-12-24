//! Where panels go: the drop bands along the window's edges, the insertion bar, the snapping of
//! floating panels. Pure geometry, no drawing.

use super::{Place, Side};
use crate::rail::TAB_SIZE;

/// Distance (points) at which a dragged panel snaps to an edge of the window.
pub const MAGNET: f32 = 24.0;
/// Width of a rail strip and of a dock column (points).
pub const RAIL_W: f32 = TAB_SIZE + 12.0;
pub const DOCK_W: f32 = 300.0;
/// How far under the top of the 3D area a card attached to the left rail starts: below the View chip.
pub const CHIP_CLEARANCE: f32 = 50.0;

/// The state a panel dropped at `pointer` takes in a window of `screen`: the rail strip along an
/// edge makes it an icon, the dock column next to it a card, the middle leaves it floating.
pub fn drop_zone(pointer: [f32; 2], screen: egui::Rect) -> Option<Place> {
    let x = pointer[0];
    if x < screen.left() + RAIL_W {
        Some(Place::Rail(Side::Left))
    } else if x < screen.left() + RAIL_W + DOCK_W {
        Some(Place::Dock(Side::Left))
    } else if x > screen.right() - RAIL_W {
        Some(Place::Rail(Side::Right))
    } else if x > screen.right() - RAIL_W - DOCK_W {
        Some(Place::Dock(Side::Right))
    } else {
        None
    }
}

/// How far down the window's edge a drop still *creates* a column (points): a panel dropped lower
/// than this, where no column is open yet, stays floating.
pub const CREATE_H: f32 = 160.0;

/// Like [`drop_zone`], knowing which columns are open (`[left, right]`): a column that exists takes
/// a drop anywhere along it, a missing one only near the top of the window.
pub fn drop_target(pointer: [f32; 2], screen: egui::Rect, open: [bool; 2]) -> Option<Place> {
    match drop_zone(pointer, screen) {
        Some(Place::Dock(side)) if !open[(side == Side::Right) as usize] && pointer[1] >= screen.top() + CREATE_H => None,
        z => z,
    }
}

/// The band a drop on `place` lands in: [`zone_rect`], cut to the top for a column not yet open.
pub fn target_rect(place: Place, screen: egui::Rect, open: [bool; 2]) -> Option<egui::Rect> {
    let r = zone_rect(place, screen)?;
    match place {
        Place::Dock(side) if !open[(side == Side::Right) as usize] => Some(egui::Rect::from_min_max(r.min, egui::pos2(r.max.x, (r.min.y + CREATE_H).min(r.max.y)))),
        _ => Some(r),
    }
}

/// The band of the window that `place` (a rail or a dock) covers.
pub fn zone_rect(place: Place, screen: egui::Rect) -> Option<egui::Rect> {
    let (lo, hi) = match place {
        Place::Rail(Side::Left) => (screen.left(), screen.left() + RAIL_W),
        Place::Dock(Side::Left) => (screen.left() + RAIL_W, screen.left() + RAIL_W + DOCK_W),
        Place::Rail(Side::Right) => (screen.right() - RAIL_W, screen.right()),
        Place::Dock(Side::Right) => (screen.right() - RAIL_W - DOCK_W, screen.right() - RAIL_W),
        Place::Float(_) => return None,
    };
    Some(egui::Rect::from_min_max(egui::pos2(lo, screen.top()), egui::pos2(hi, screen.bottom())))
}

/// Where the insertion bar goes: the y of the gap before the first of `rects` whose centre is below
/// `y`, or just under the last one; `top` when the group is empty.
pub fn insertion_y(rects: &[egui::Rect], y: f32, top: f32) -> f32 {
    match rects.iter().find(|r| r.center().y > y) {
        Some(r) => r.top() - 2.0,
        None => rects.last().map_or(top, |r| r.bottom() + 2.0),
    }
}

/// The top-left of a floating panel of `size`, pulled onto the window's edges when within [`MAGNET`].
pub fn snap_to_edges(pos: [f32; 2], size: [f32; 2], screen: egui::Rect) -> [f32; 2] {
    let snap = |p: f32, extent: f32, lo: f32, hi: f32| {
        if (p - lo).abs() < MAGNET {
            lo
        } else if (p + extent - hi).abs() < MAGNET {
            hi - extent
        } else {
            p
        }
    };
    [snap(pos[0], size[0], screen.left(), screen.right()), snap(pos[1], size[1], screen.top(), screen.bottom())]
}

/// Where the card of a rail icon opens: against the rail, level with the icon.
pub fn attached_pos(side: Side, icon: egui::Rect, width: f32) -> [f32; 2] {
    match side {
        Side::Right => [icon.left() - 8.0 - width, icon.top()],
        Side::Left => [icon.right() + 8.0, icon.top()],
    }
}


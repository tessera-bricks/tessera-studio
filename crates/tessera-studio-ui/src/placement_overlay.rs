//! The model editor's bounding box: the box that holds the model, dashed over the view, with its three dimensions
//! (width, length, height) in the unit the user chose. The grid and the tint of the footprint are drawn by the renderer
//! (`tessera_render::Placement`); this is the part that is lines and labels.

use crate::i18n::t;
use crate::light_gizmos::{project, GizmoView};
use egui::{Color32, FontId, Pos2, Rect, Stroke, Vec2};
use glam::Vec3;

const ORANGE: Color32 = Color32::from_rgb(255, 176, 0);

/// The unit of the dimensions. 1 stud = 20 LDU = 8 mm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DimUnit {
    #[default]
    Studs,
    Mm,
    Ldu,
}

impl DimUnit {
    pub const ALL: [DimUnit; 3] = [DimUnit::Studs, DimUnit::Mm, DimUnit::Ldu];

    pub fn label(self) -> String {
        t(match self {
            DimUnit::Studs => "view.unit_studs",
            DimUnit::Mm => "view.unit_mm",
            DimUnit::Ldu => "view.unit_ldu",
        })
    }

    /// A length in LDU as a number of this unit.
    pub fn of_ldu(self, ldu: f32) -> f32 {
        match self {
            DimUnit::Studs => ldu / 20.0,
            DimUnit::Mm => ldu * 0.4,
            DimUnit::Ldu => ldu,
        }
    }

    /// "12 studs", "96 mm", "2,8 studs": one decimal at most, the decimal comma in French.
    pub fn text(self, ldu: f32) -> String {
        let v = (self.of_ldu(ldu) * 10.0).round() / 10.0;
        let number = if (v - v.round()).abs() < 1e-3 { format!("{}", v.round() as i64) } else { format!("{v:.1}") };
        let number = if crate::i18n::find("fr") == Some(crate::i18n::language()) { number.replace('.', ",") } else { number };
        let unit = match self {
            DimUnit::Studs => t("view.unit_studs").to_lowercase(),
            _ => self.label(),
        };
        format!("{number} {unit}")
    }
}

/// What the editor shows of the placement: the grid, the bounding box and its dimensions, and in which unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacementUi {
    pub grid: bool,
    pub footprint: bool,
    pub unit: DimUnit,
}

impl Default for PlacementUi {
    fn default() -> Self {
        PlacementUi { grid: true, footprint: true, unit: DimUnit::Studs }
    }
}

/// An edge of the box that carries a dimension: its two ends and the length to write.
struct Edge {
    a: Pos2,
    b: Pos2,
    length: f32,
    label: String,
}

/// Draws the box `lo`..`hi` (renderer space, LDU) with its three dimensions.
pub fn draw(painter: &egui::Painter, ppp: f32, view: &GizmoView, lo: Vec3, hi: Vec3, ui: &PlacementUi) {
    if !ui.footprint || hi.x - lo.x < 1e-3 && hi.z - lo.z < 1e-3 {
        return;
    }
    let at = |p: Vec3| project(&view.camera, view.rect, [f64::from(p.x), f64::from(p.y), f64::from(p.z)]).map(|s| Pos2::new(s[0] / ppp, s[1] / ppp));
    let corner = |i: usize| Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 4 == 0 { lo.y } else { hi.y }, if i & 2 == 0 { lo.z } else { hi.z });
    let pts: Vec<Option<Pos2>> = (0..8).map(|i| at(corner(i))).collect();
    let stroke = Stroke::new(1.6, ORANGE);
    // twelve edges: along x (bit 1), z (bit 2), y (bit 4)
    for i in 0..8usize {
        for bit in [1usize, 2, 4] {
            if i & bit == 0 {
                if let (Some(a), Some(b)) = (pts[i], pts[i | bit]) {
                    painter.extend(egui::Shape::dashed_line(&[a, b], stroke, 7.0, 5.0));
                }
            }
        }
    }
    let visible: Vec<Pos2> = pts.iter().flatten().copied().collect();
    if visible.len() < 8 {
        return;
    }
    let centre = visible.iter().fold(Vec2::ZERO, |s, p| s + p.to_vec2()) / 8.0;
    let (dx, dz, dy) = (hi.x - lo.x, hi.z - lo.z, hi.y - lo.y);
    // the edge nearest the viewer (lowest on the screen) of each direction carries the dimension
    let lowest = |bit: usize| -> Option<(usize, usize)> {
        (0..8usize).filter(|i| i & bit == 0).filter_map(|i| Some((i, i | bit, pts[i]?.y.max(pts[i | bit]?.y)))).max_by(|a, b| a.2.total_cmp(&b.2)).map(|(a, b, _)| (a, b))
    };
    let (short_bit, long_bit) = if dx <= dz { (1usize, 2usize) } else { (2, 1) };
    let (short, long) = (dx.min(dz), dx.max(dz));
    let edges = [(short_bit, short, "view.dim_width"), (long_bit, long, "view.dim_length"), (4, dy, "view.dim_height")];
    for (bit, length, key) in edges {
        if length < 1e-3 {
            continue;
        }
        let Some((a, b)) = lowest(bit) else { continue };
        let edge = Edge { a: pts[a].unwrap(), b: pts[b].unwrap(), length, label: t(key) };
        label(painter, &edge, centre, ui.unit);
    }
}

fn label(painter: &egui::Painter, e: &Edge, centre: Vec2, unit: DimUnit) {
    let mid = Pos2::new((e.a.x + e.b.x) * 0.5, (e.a.y + e.b.y) * 0.5);
    let away = (mid.to_vec2() - centre).normalized();
    let away = if away.length() < 0.5 { Vec2::new(0.0, 1.0) } else { away };
    let text = format!("{}  {}", e.label, unit.text(e.length));
    let font = FontId::proportional(12.0);
    let galley = painter.layout_no_wrap(text, font, Color32::from_rgb(29, 31, 36));
    let size = galley.size() + Vec2::new(18.0, 8.0);
    let at = mid + away * (size.x * 0.5 * away.x.abs() + size.y * 0.5 * away.y.abs() + 10.0);
    painter.line_segment([e.a, e.b], Stroke::new(2.0, ORANGE));
    // the label stays inside the view
    let clip = painter.clip_rect().shrink(6.0);
    let mut rect = Rect::from_center_size(at, size);
    let shift = Vec2::new((clip.min.x - rect.min.x).max(0.0) - (rect.max.x - clip.max.x).max(0.0), (clip.min.y - rect.min.y).max(0.0) - (rect.max.y - clip.max.y).max(0.0));
    rect = rect.translate(shift);
    painter.rect_filled(rect, size.y * 0.5, ORANGE);
    painter.galley(rect.center() - galley.size() * 0.5, galley, Color32::from_rgb(29, 31, 36));
}

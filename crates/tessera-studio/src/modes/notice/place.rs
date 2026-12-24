//! Placing the blocks of a page laid out by hand: aligning, distributing, filling the margins, and the magnets that
//! help a block drag. Pure geometry, no interface: a rectangle is `[x, y, width, height]` in fractions of the page.

pub type Rect = [f32; 4];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Left,
    CentreH,
    Right,
    Top,
    CentreV,
    Bottom,
}

/// What blocks are aligned on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AlignTo {
    Page,
    Margins,
    Selection,
}

/// The rectangle of the page inside its margins, as fractions of the page.
pub fn margin_rect(page_mm: [f32; 2], margin_mm: f32) -> Rect {
    let (mx, my) = ((margin_mm / page_mm[0]).clamp(0.0, 0.45), (margin_mm / page_mm[1]).clamp(0.0, 0.45));
    [mx, my, 1.0 - 2.0 * mx, 1.0 - 2.0 * my]
}

/// The smallest rectangle holding all of `rects`.
pub fn bounds(rects: &[Rect]) -> Option<Rect> {
    let first = rects.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first[0], first[1], first[0] + first[2], first[1] + first[3]);
    for r in rects {
        x0 = x0.min(r[0]);
        y0 = y0.min(r[1]);
        x1 = x1.max(r[0] + r[2]);
        y1 = y1.max(r[1] + r[3]);
    }
    Some([x0, y0, x1 - x0, y1 - y0])
}

/// The area to align on. `Selection` with one block is the page's margins: there is nothing else to align with.
pub fn area(to: AlignTo, page_mm: [f32; 2], margin_mm: f32, selection: &[Rect]) -> Rect {
    match to {
        AlignTo::Page => [0.0, 0.0, 1.0, 1.0],
        AlignTo::Margins => margin_rect(page_mm, margin_mm),
        AlignTo::Selection if selection.len() >= 2 => bounds(selection).unwrap_or([0.0, 0.0, 1.0, 1.0]),
        AlignTo::Selection => margin_rect(page_mm, margin_mm),
    }
}

/// Puts every rectangle's `edge` on the same edge of `area`.
pub fn align(rects: &mut [Rect], edge: Edge, area: Rect) {
    for r in rects {
        match edge {
            Edge::Left => r[0] = area[0],
            Edge::CentreH => r[0] = area[0] + (area[2] - r[2]) / 2.0,
            Edge::Right => r[0] = area[0] + area[2] - r[2],
            Edge::Top => r[1] = area[1],
            Edge::CentreV => r[1] = area[1] + (area[3] - r[3]) / 2.0,
            Edge::Bottom => r[1] = area[1] + area[3] - r[3],
        }
    }
}

/// The index order of the rectangles along an axis.
fn order(rects: &[Rect], horizontal: bool) -> Vec<usize> {
    let k = if horizontal { 0 } else { 1 };
    let mut idx: Vec<usize> = (0..rects.len()).collect();
    idx.sort_by(|&a, &b| rects[a][k].total_cmp(&rects[b][k]));
    idx
}

/// Spreads the rectangles along an axis so the gaps between neighbours are equal. With `gap` the first stays and the
/// others follow at that gap; without, the first and the last stay and the gap is what is left. Fewer than three
/// rectangles (without `gap`: fewer than two with one) is left alone. Returns the gap used.
pub fn distribute(rects: &mut [Rect], horizontal: bool, gap: Option<f32>) -> Option<f32> {
    if rects.len() < if gap.is_some() { 2 } else { 3 } {
        return None;
    }
    let (p, s) = if horizontal { (0, 2) } else { (1, 3) };
    let idx = order(rects, horizontal);
    let g = match gap {
        Some(g) => g,
        None => {
            let first = &rects[idx[0]];
            let last = &rects[*idx.last().unwrap()];
            let span = last[p] + last[s] - first[p];
            let used: f32 = idx.iter().map(|&i| rects[i][s]).sum();
            (span - used) / (idx.len() - 1) as f32
        }
    };
    let mut at = rects[idx[0]][p];
    for &i in &idx {
        rects[i][p] = at;
        at += rects[i][s] + g;
    }
    Some(g)
}

/// The rectangle that fills the page inside its margins.
pub fn fill_margins(page_mm: [f32; 2], margin_mm: f32) -> Rect {
    margin_rect(page_mm, margin_mm)
}

/// The rectangle moved to the middle of the page.
pub fn centred(r: Rect) -> Rect {
    [(1.0 - r[2]) / 2.0, (1.0 - r[3]) / 2.0, r[2], r[3]]
}

/// The columns and rows of the layout grid, as spans `[start, end]` in fractions of the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    pub cols: Vec<[f32; 2]>,
    pub rows: Vec<[f32; 2]>,
}

impl Grid {
    /// `n` columns inside the margins, `gutter_mm` apart. The rows have the columns' pitch (their height is the
    /// columns' width), so the cells are square and the same step runs both ways.
    pub fn new(page_mm: [f32; 2], margin_mm: f32, n: u32, gutter_mm: f32) -> Grid {
        let n = n.clamp(1, 24) as f32;
        let inner = [page_mm[0] - 2.0 * margin_mm, page_mm[1] - 2.0 * margin_mm];
        if inner[0] <= 0.0 || inner[1] <= 0.0 {
            return Grid::default();
        }
        let mut g = gutter_mm.max(0.0);
        if (inner[0] - (n - 1.0) * g) / n <= 1.0 {
            g = 0.0;
        }
        let cw = (inner[0] - (n - 1.0) * g) / n;
        let cols = (0..n as usize).map(|c| {
            let x = margin_mm + c as f32 * (cw + g);
            [x / page_mm[0], (x + cw) / page_mm[0]]
        });
        let mut rows = Vec::new();
        let mut y = margin_mm;
        while y + cw <= page_mm[1] - margin_mm + 1e-3 {
            rows.push([y / page_mm[1], (y + cw) / page_mm[1]]);
            y += cw + g;
        }
        Grid { cols: cols.collect(), rows }
    }

    /// Every edge of the columns, then of the rows.
    pub fn col_edges(&self) -> Vec<f32> {
        self.cols.iter().flat_map(|c| [c[0], c[1]]).collect()
    }

    pub fn row_edges(&self) -> Vec<f32> {
        self.rows.iter().flat_map(|c| [c[0], c[1]]).collect()
    }

    /// The columns (first, last) a block covers: the ones whose edges are nearest to its own.
    pub fn columns_of(&self, r: Rect) -> Option<(usize, usize)> {
        if self.cols.is_empty() {
            return None;
        }
        let nearest = |at: f32, end: usize| (0..self.cols.len()).min_by(|&a, &b| (self.cols[a][end] - at).abs().total_cmp(&(self.cols[b][end] - at).abs())).unwrap_or(0);
        let (a, b) = (nearest(r[0], 0), nearest(r[0] + r[2], 1));
        Some((a.min(b), b.max(a)))
    }

    /// `r` set to run from column `a` to column `b` (inclusive, in any order).
    pub fn span(&self, r: Rect, a: usize, b: usize) -> Rect {
        let last = self.cols.len().saturating_sub(1);
        let (a, b) = (a.min(b).min(last), a.max(b).min(last));
        match (self.cols.get(a), self.cols.get(b)) {
            (Some(x), Some(y)) => [x[0], r[1], y[1] - x[0], r[3]],
            _ => r,
        }
    }

    /// The blocks side by side, left to right, each over the same share of the columns (the last one takes what is
    /// left), at their own height and place down the page.
    pub fn fill(&self, rects: &mut [Rect]) {
        let n = rects.len();
        if n == 0 || self.cols.len() < n {
            return;
        }
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| rects[a][0].total_cmp(&rects[b][0]));
        let share = self.cols.len() / n;
        for (k, &i) in order.iter().enumerate() {
            let a = k * share;
            let b = if k + 1 == n { self.cols.len() - 1 } else { a + share - 1 };
            rects[i] = self.span(rects[i], a, b);
        }
    }
}

/// A line the magnets drew, to show what a block has caught on.
#[derive(Clone, Debug, PartialEq)]
pub enum Guide {
    /// A line across the page: `at` is the fraction of the page's width (vertical line) or height (horizontal one).
    Line { vertical: bool, at: f32, label: &'static str },
    /// An equal gap between two edges, to be drawn with its size: along an axis from `from` to `to`, at `cross`
    /// on the other axis. `mm` is its length.
    Gap { vertical: bool, from: f32, to: f32, cross: f32, mm: f32 },
}

/// What the magnets may catch on, besides the other blocks.
#[derive(Clone, Copy, Debug)]
pub struct Targets<'a> {
    pub page: bool,
    pub margins: Option<Rect>,
    /// The edges of the grid's columns (across the page) and rows (down it), in fractions of the page.
    pub cols: &'a [f32],
    pub rows: &'a [f32],
}

impl Targets<'_> {
    fn grid_lines(&self, horizontal: bool) -> &[f32] {
        if horizontal { self.cols } else { self.rows }
    }
}

/// A feature of a rectangle on one axis: where it is, and what it is called in a guide.
fn features(lo: f32, size: f32) -> [(f32, &'static str); 3] {
    [(lo, "edge"), (lo + size / 2.0, "centre"), (lo + size, "edge")]
}

/// The offset (in fractions of the page) that puts one of `r`'s features on a target line, if one is near enough.
fn catch_axis(r: Rect, horizontal: bool, others: &[Rect], t: Targets<'_>, near: f32) -> Option<(f32, f32, &'static str)> {
    let (p, s) = if horizontal { (0, 2) } else { (1, 3) };
    let mut lines: Vec<(f32, &'static str)> = Vec::new();
    if t.page {
        lines.extend([(0.0, "page"), (0.5, "page centre"), (1.0, "page")]);
    }
    if let Some(m) = t.margins {
        lines.extend([(m[p], "margin"), (m[p] + m[s], "margin")]);
    }
    for o in others {
        for (at, what) in features(o[p], o[s]) {
            lines.push((at, if what == "centre" { "centre of a block" } else { "edge of a block" }));
        }
    }
    let mut best: Option<(f32, f32, &'static str)> = None;
    for (n, (at, _)) in features(r[p], r[s]).into_iter().enumerate() {
        // the grid's edges take the block's edges, not its centre
        if n != 1 {
            for &line in t.grid_lines(horizontal) {
                let d = line - at;
                if d.abs() <= near && best.is_none_or(|b| d.abs() < b.0.abs()) {
                    best = Some((d, line, "grid"));
                }
            }
        }
        for &(line, what) in &lines {
            let d = line - at;
            if d.abs() <= near && best.is_none_or(|b| d.abs() < b.0.abs()) {
                best = Some((d, line, what));
            }
        }
    }
    best
}

/// The neighbours on each side of `r` along an axis that overlap it on the other one: the nearest on the low side
/// and the nearest on the high side, by the distance of their facing edges.
fn neighbours(r: Rect, horizontal: bool, others: &[Rect]) -> (Option<Rect>, Option<Rect>) {
    let (p, s, q, t) = if horizontal { (0, 2, 1, 3) } else { (1, 3, 0, 2) };
    let (mut lo, mut hi): (Option<Rect>, Option<Rect>) = (None, None);
    for o in others {
        if o[q] >= r[q] + r[t] || o[q] + o[t] <= r[q] {
            continue; // does not share the row (or column)
        }
        if o[p] + o[s] <= r[p] + 1e-4 {
            if lo.is_none_or(|b| o[p] + o[s] > b[p] + b[s]) {
                lo = Some(*o);
            }
        } else if o[p] >= r[p] + r[s] - 1e-4 && hi.is_none_or(|b| o[p] < b[p]) {
            hi = Some(*o);
        }
    }
    (lo, hi)
}

/// The magnets of a block being dragged: the offset to add to its position, and the guides to draw. `near` is the
/// reach of a magnet in fractions of the page, per axis. `page_mm` gives the gaps their size.
pub fn snap_move(r: Rect, others: &[Rect], t: Targets<'_>, near: [f32; 2], page_mm: [f32; 2]) -> ([f32; 2], Vec<Guide>) {
    let mut delta = [0.0f32; 2];
    let mut guides = Vec::new();
    for horizontal in [true, false] {
        let k = if horizontal { 0 } else { 1 };
        let (p, s) = if horizontal { (0, 2) } else { (1, 3) };
        // equal gaps first: the block between two neighbours is centred in the space they leave
        let (lo, hi) = neighbours(r, horizontal, others);
        let mut caught = false;
        if let (Some(a), Some(b)) = (lo, hi) {
            let room = b[p] - (a[p] + a[s]);
            let want = a[p] + a[s] + (room - r[s]) / 2.0;
            if room > r[s] && (want - r[p]).abs() <= near[k] {
                delta[k] = want - r[p];
                let gap = (room - r[s]) / 2.0;
                let cross = if horizontal { r[1] + r[3] / 2.0 } else { r[0] + r[2] / 2.0 };
                let mm = gap * page_mm[k];
                guides.push(Guide::Gap { vertical: !horizontal, from: a[p] + a[s], to: want, cross, mm });
                guides.push(Guide::Gap { vertical: !horizontal, from: want + r[s], to: b[p], cross, mm });
                caught = true;
            }
        }
        if !caught {
            if let Some((d, line, what)) = catch_axis(r, horizontal, others, t, near[k]) {
                delta[k] = d;
                guides.push(Guide::Line { vertical: horizontal, at: line, label: what });
            }
        }
    }
    (delta, guides)
}

/// The magnets of a block being resized: only the edges that move can catch. `moving` is (left, top, right, bottom).
/// Returns the new rectangle and the guides.
pub fn snap_resize(r: Rect, moving: [bool; 4], others: &[Rect], t: Targets<'_>, near: [f32; 2]) -> (Rect, Vec<Guide>) {
    let mut out = r;
    let mut guides = Vec::new();
    for horizontal in [true, false] {
        let k = if horizontal { 0 } else { 1 };
        let (p, s) = if horizontal { (0, 2) } else { (1, 3) };
        let (lo_moves, hi_moves) = if horizontal { (moving[0], moving[2]) } else { (moving[1], moving[3]) };
        let mut lines: Vec<(f32, &'static str)> = Vec::new();
        if t.page {
            lines.extend([(0.0, "page"), (0.5, "page centre"), (1.0, "page")]);
        }
        if let Some(m) = t.margins {
            lines.extend([(m[p], "margin"), (m[p] + m[s], "margin")]);
        }
        for o in others {
            lines.extend([(o[p], "edge of a block"), (o[p] + o[s] / 2.0, "centre of a block"), (o[p] + o[s], "edge of a block")]);
        }
        lines.extend(t.grid_lines(horizontal).iter().map(|&l| (l, "grid")));
        let try_edge = |at: f32, is_lo: bool, out: &mut Rect, guides: &mut Vec<Guide>| {
            let best = lines.iter().filter(|(l, _)| (l - at).abs() <= near[k]).min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs()));
            if let Some(&(line, what)) = best {
                if is_lo {
                    let hi = out[p] + out[s];
                    out[p] = line;
                    out[s] = hi - line;
                } else {
                    out[s] = line - out[p];
                }
                guides.push(Guide::Line { vertical: horizontal, at: line, label: what });
            }
        };
        if lo_moves {
            try_edge(out[p], true, &mut out, &mut guides);
        }
        if hi_moves {
            try_edge(out[p] + out[s], false, &mut out, &mut guides);
        }
    }
    (out, guides)
}

pub fn from_mm(mm: f32, page_mm: f32) -> f32 {
    mm / page_mm
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: [f32; 2] = [210.0, 297.0];
    const NONE: Targets<'static> = Targets { page: false, margins: None, cols: &[], rows: &[] };

    #[test]
    fn blocks_align_on_the_page_the_margins_or_each_other() {
        let mut rs = [[0.3, 0.2, 0.2, 0.1], [0.5, 0.6, 0.3, 0.2]];
        let on_page = area(AlignTo::Page, A4, 8.0, &rs);
        align(&mut rs, Edge::Left, on_page);
        assert_eq!((rs[0][0], rs[1][0]), (0.0, 0.0));
        let m = margin_rect(A4, 8.0);
        align(&mut rs, Edge::Right, m);
        assert!((rs[0][0] + rs[0][2] - (m[0] + m[2])).abs() < 1e-6);
        let sel = [[0.1, 0.1, 0.2, 0.2], [0.6, 0.5, 0.2, 0.2]];
        let mut moved = sel;
        align(&mut moved, Edge::CentreV, area(AlignTo::Selection, A4, 8.0, &sel));
        assert!((moved[0][1] + moved[0][3] / 2.0 - moved[1][1] - moved[1][3] / 2.0).abs() < 1e-6, "same middle");
        assert!(moved[0][1] > 0.1 && moved[1][1] < 0.5, "both moved towards the middle of the selection");
    }

    #[test]
    fn distributing_equalises_the_gaps_and_keeps_the_ends() {
        let mut rs = [[0.0, 0.0, 0.1, 0.1], [0.2, 0.0, 0.2, 0.1], [0.8, 0.0, 0.2, 0.1]];
        let g = distribute(&mut rs, true, None).unwrap();
        assert_eq!(rs[0][0], 0.0);
        assert!((rs[2][0] + rs[2][2] - 1.0).abs() < 1e-6);
        let gaps = [rs[1][0] - (rs[0][0] + rs[0][2]), rs[2][0] - (rs[1][0] + rs[1][2])];
        assert!((gaps[0] - gaps[1]).abs() < 1e-6 && (gaps[0] - g).abs() < 1e-6);
        // with two blocks only, nothing to spread
        assert!(distribute(&mut rs[..2], true, None).is_none());
        // a chosen gap, from the first block on
        distribute(&mut rs, true, Some(0.05));
        assert!((rs[1][0] - (rs[0][0] + rs[0][2]) - 0.05).abs() < 1e-6);
    }

    #[test]
    fn a_block_catches_the_edge_and_the_centre_of_the_page_and_of_others() {
        let r = [0.298, 0.2, 0.2, 0.1];
        let other = [[0.3, 0.6, 0.2, 0.1]];
        let (d, g) = snap_move(r, &other, NONE, [0.01, 0.01], A4);
        assert!((d[0] - 0.002).abs() < 1e-6, "{d:?}");
        // its left edge, its centre and its right edge are all 0.002 from the other block's: one of them is caught
        assert!(g.iter().any(|g| matches!(g, Guide::Line { vertical: true, at, .. } if [0.3, 0.4, 0.5].iter().any(|l| (*at - l).abs() < 1e-6))));
        // too far: nothing
        let far = snap_move([0.4, 0.4, 0.2, 0.1], &[], NONE, [0.01, 0.01], A4);
        assert_eq!(far.0, [0.0, 0.0]);
        // the centre of the page
        let (d, _) = snap_move([0.395, 0.0, 0.2, 0.1], &[], Targets { page: true, margins: None, cols: &[], rows: &[] }, [0.01, 0.01], A4);
        assert!((d[0] - 0.005).abs() < 1e-6, "{d:?}");
        // the margins
        let m = margin_rect(A4, 8.0);
        let (d, g) = snap_move([m[0] - 0.003, 0.3, 0.2, 0.1], &[], Targets { page: false, margins: Some(m), cols: &[], rows: &[] }, [0.01, 0.01], A4);
        assert!((d[0] - 0.003).abs() < 1e-6 && matches!(g[0], Guide::Line { label: "margin", .. }));
    }

    #[test]
    fn between_two_neighbours_the_gaps_come_out_equal_and_are_measured() {
        let others = [[0.0, 0.4, 0.2, 0.2], [0.8, 0.4, 0.2, 0.2]];
        let (d, g) = snap_move([0.405, 0.4, 0.2, 0.2], &others, NONE, [0.02, 0.02], A4);
        assert!((405.0 + d[0] * 1000.0 - 400.0).abs() < 0.01, "centred between them: {d:?}");
        let gaps: Vec<f32> = g.iter().filter_map(|g| if let Guide::Gap { mm, .. } = g { Some(*mm) } else { None }).collect();
        assert_eq!(gaps.len(), 2);
        assert!((gaps[0] - 0.2 * 210.0).abs() < 0.01 && (gaps[0] - gaps[1]).abs() < 1e-3);
    }

    #[test]
    fn twelve_columns_with_gutters_fill_the_margins_and_three_blocks_take_four_each() {
        let g = Grid::new(A4, 10.0, 12, 4.0);
        assert_eq!(g.cols.len(), 12);
        assert!((g.cols[0][0] - 10.0 / 210.0).abs() < 1e-6 && (g.cols[11][1] - 200.0 / 210.0).abs() < 1e-6);
        let gap = (g.cols[1][0] - g.cols[0][1]) * 210.0;
        assert!((gap - 4.0).abs() < 1e-3, "{gap}");
        // the rows have the columns' pitch
        let (cw, rh) = ((g.cols[0][1] - g.cols[0][0]) * 210.0, (g.rows[0][1] - g.rows[0][0]) * 297.0);
        assert!((cw - rh).abs() < 1e-3);
        let mut rs = [[0.7, 0.1, 0.1, 0.1], [0.1, 0.5, 0.1, 0.2], [0.4, 0.3, 0.1, 0.1]];
        g.fill(&mut rs);
        assert_eq!(g.columns_of(rs[1]), Some((0, 3)));
        assert_eq!(g.columns_of(rs[2]), Some((4, 7)));
        assert_eq!(g.columns_of(rs[0]), Some((8, 11)));
        assert_eq!(rs[1][1], 0.5, "the height and the place down the page are kept");
        // too few columns for the blocks: left alone
        let mut many = [[0.0, 0.0, 0.1, 0.1]; 13];
        g.fill(&mut many);
        assert_eq!(many[0], [0.0, 0.0, 0.1, 0.1]);
    }

    #[test]
    fn the_columns_catch_the_edges_of_a_block() {
        let g = Grid::new(A4, 10.0, 12, 4.0);
        let (cols, rows) = (g.col_edges(), g.row_edges());
        let t = Targets { page: false, margins: None, cols: &cols, rows: &rows };
        let at = g.cols[4][0];
        let (d, gs) = snap_move([at + 0.002, 0.3, 0.1, 0.1], &[], t, [0.01, 0.01], A4);
        assert!((d[0] + 0.002).abs() < 1e-6, "{d:?}");
        assert!(gs.iter().any(|g| matches!(g, Guide::Line { label: "grid", .. })));
    }

    #[test]
    fn a_resize_only_catches_with_the_edges_that_move() {
        let others = [[0.5, 0.5, 0.2, 0.2]];
        let (r, g) = snap_resize([0.1, 0.1, 0.395, 0.2], [false, false, true, false], &others, NONE, [0.01, 0.01]);
        assert!((r[0] + r[2] - 0.5).abs() < 1e-6 && r[0] == 0.1, "the right edge reached 0.5, the left stayed: {r:?}");
        assert_eq!(g.len(), 1);
        let (still, g) = snap_resize([0.1, 0.1, 0.395, 0.2], [false, false, false, true], &others, NONE, [0.01, 0.01]);
        assert_eq!(still, [0.1, 0.1, 0.395, 0.2]);
        assert!(g.is_empty());
    }
}

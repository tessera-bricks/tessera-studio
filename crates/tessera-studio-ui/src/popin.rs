//! Popins (the floating windows): a margin inside the content, the title bar left as it is, and
//! Esc closing the one on top.

use egui::{Context, Frame, InnerResponse, LayerId, Margin, Ui};
use std::sync::atomic::{AtomicU64, Ordering};

/// Space between the window edge and its content, under the title bar.
pub const PAD: i8 = 12;

/// The last pass in which a popin was showing with no field being edited: Esc is then for the popin.
static ESC_PASS: AtomicU64 = AtomicU64::new(0);

#[derive(Default, Clone)]
struct Seen {
    pass: u64,
    prev: Vec<LayerId>,
    cur: Vec<LayerId>,
}

/// A popin is up and Esc would close it: the mode must not also react to the key.
pub fn owns_escape(ctx: &Context) -> bool {
    ctx.cumulative_pass_nr().saturating_sub(ESC_PASS.load(Ordering::Relaxed)) <= 1 && ESC_PASS.load(Ordering::Relaxed) != 0
}

/// Is `layer` the popin on top, among those showing?
fn on_top(ctx: &Context, layer: LayerId) -> bool {
    let id = egui::Id::NULL.with("popin_seen");
    let mut seen: Seen = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let pass = ctx.cumulative_pass_nr();
    if seen.pass != pass {
        seen.prev = std::mem::take(&mut seen.cur);
        seen.pass = pass;
    }
    if !seen.cur.contains(&layer) {
        seen.cur.push(layer);
    }
    let top = ctx.memory(|m| m.layer_ids().filter(|l| seen.prev.contains(l) || seen.cur.contains(l)).last());
    ctx.data_mut(|d| d.insert_temp(id, seen));
    top == Some(layer)
}

/// Does Esc close the popin whose layer is `layer`? True when it is the one on top and no field is being edited (the key is then consumed).
pub(crate) fn escape_closes(ctx: &Context, layer: LayerId, editing: bool) -> bool {
    if editing {
        return false;
    }
    ESC_PASS.store(ctx.cumulative_pass_nr(), Ordering::Relaxed);
    on_top(ctx, layer) && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
}

pub trait PopinExt {
    /// Shows the window with a margin around its content. `open`: the window's own close state,
    /// which Esc also clears when this is the popin on top (and no field has the keyboard).
    fn show_popin<R>(self, ctx: &Context, open: Option<&mut bool>, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<Option<R>>>;
    /// A window with no close button of its own (a question): true when Esc dismissed it.
    fn show_dialog<R>(self, ctx: &Context, add: impl FnOnce(&mut Ui) -> R) -> bool;
}

impl PopinExt for egui::Window<'_> {
    fn show_popin<R>(self, ctx: &Context, open: Option<&mut bool>, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<Option<R>>> {
        let editing = ctx.memory(|m| m.focused()).is_some();
        let mut flag = open.as_deref().copied().unwrap_or(true);
        let window = match &open {
            Some(_) => self.open(&mut flag),
            None => self,
        };
        let shown = window.show(ctx, |ui| Frame::new().inner_margin(Margin::same(PAD)).show(ui, add).inner);
        if !editing {
            if let Some(r) = &shown {
                ESC_PASS.store(ctx.cumulative_pass_nr(), Ordering::Relaxed);
                if on_top(ctx, r.response.layer_id) && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                    flag = false;
                }
            }
        }
        if let Some(o) = open {
            *o = flag;
        }
        shown
    }

    fn show_dialog<R>(self, ctx: &Context, add: impl FnOnce(&mut Ui) -> R) -> bool {
        let mut still = true;
        let window = self;
        let editing = ctx.memory(|m| m.focused()).is_some();
        let shown = window.show(ctx, |ui| Frame::new().inner_margin(Margin::same(PAD)).show(ui, add).inner);
        if !editing {
            if let Some(r) = &shown {
                ESC_PASS.store(ctx.cumulative_pass_nr(), Ordering::Relaxed);
                if on_top(ctx, r.response.layer_id) && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                    still = false;
                }
            }
        }
        !still
    }
}

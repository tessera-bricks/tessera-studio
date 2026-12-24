//! Picking a position in the 3D scene for a field of three numbers.
//!
//! A target button next to an `x y z` field starts the pick (`begin`); the next click in the scene (the viewer calls
//! [`deliver`] with the world point under the cursor) goes back to that field, which turns it into its own units. The
//! panel and the viewer share nothing but egui's memory, so any panel can offer it. The viewer also says, every frame,
//! what the model is ([`set_context`]): a window that cannot pick (the part editor) never says it, and the buttons stay hidden.

use tessera_stage::ModelContext;

fn key(name: &str) -> egui::Id {
    egui::Id::NULL.with(("tessera_pick", name))
}

/// The viewer can pick right now, for a model laid out as `model`.
pub fn set_context(ctx: &egui::Context, model: ModelContext) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(key("context"), (now, model)));
}

/// The model as the viewer last said it, unless that was a while ago (this window does not pick).
pub fn model_context(ctx: &egui::Context) -> Option<ModelContext> {
    let now = ctx.input(|i| i.time);
    ctx.data(|d| d.get_temp::<(f64, ModelContext)>(key("context"))).filter(|(t, _)| now - t < 1.0).map(|(_, m)| m)
}

/// The field waiting for a click in the scene.
pub fn pending(ctx: &egui::Context) -> Option<String> {
    ctx.data(|d| d.get_temp::<String>(key("pending"))).filter(|s| !s.is_empty())
}

pub fn begin(ctx: &egui::Context, field: &str) {
    ctx.data_mut(|d| d.insert_temp(key("pending"), field.to_string()));
}

pub fn cancel(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(key("pending"), String::new()));
}

/// The click: `world` goes to the field that asked, and the wait is over. False when nothing was waiting.
pub fn deliver(ctx: &egui::Context, world: [f64; 3]) -> bool {
    let Some(field) = pending(ctx) else { return false };
    ctx.data_mut(|d| d.insert_temp(key(&format!("result/{field}")), world));
    cancel(ctx);
    ctx.request_repaint();
    true
}

/// What was picked for `field`, once.
pub fn take(ctx: &egui::Context, field: &str) -> Option<[f64; 3]> {
    let k = key(&format!("result/{field}"));
    let got = ctx.data(|d| d.get_temp::<[f64; 3]>(k));
    if got.is_some() {
        ctx.data_mut(|d| d.remove::<[f64; 3]>(k));
    }
    got
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_goes_back_to_the_field_that_asked_and_only_to_it() {
        let ctx = egui::Context::default();
        assert!(!deliver(&ctx, [1.0, 2.0, 3.0]), "nothing was waiting");
        begin(&ctx, "cam1/eye");
        assert_eq!(pending(&ctx).as_deref(), Some("cam1/eye"));
        assert!(deliver(&ctx, [1.0, 2.0, 3.0]));
        assert_eq!(pending(&ctx), None);
        assert_eq!(take(&ctx, "cam1/aim"), None);
        assert_eq!(take(&ctx, "cam1/eye"), Some([1.0, 2.0, 3.0]));
        assert_eq!(take(&ctx, "cam1/eye"), None, "once");
    }

    #[test]
    fn the_viewer_says_it_can_pick_only_while_it_keeps_saying_so() {
        let ctx = egui::Context::default();
        assert!(model_context(&ctx).is_none());
        set_context(&ctx, ModelContext { center: [0.0; 3], radius: 1.0, ground_y: 0.0 });
        assert!(model_context(&ctx).is_some());
    }
}

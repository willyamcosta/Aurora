//! Where the overlay's panels are, kept outside the overlay window.
//!
//! The window overlay is its own egui viewport, shown only while it is open
//! (or while pinned panels float over the game). egui keeps window positions
//! per viewport and drops them when the viewport closes (`Memory::begin_pass`
//! retains only live viewports' areas), so every reopen put the panels back
//! at their default spots. The context's persisted data is shared by all
//! viewports and saved with the app, so positions survive both.

use egui::{AreaState, Context, Id, LayerId, Order};

fn key(panel: Id) -> Id {
    panel.with("ov-layout")
}

/// Put a panel back where the user left it, once egui has forgotten it.
pub(super) fn restore(ctx: &Context, panel: Id) {
    if AreaState::load(ctx, panel).is_some() {
        return;
    }
    let Some(state) = ctx.data_mut(|d| d.get_persisted::<AreaState>(key(panel))) else { return };
    ctx.memory_mut(|m| m.areas_mut().set_state(LayerId::new(Order::Middle, panel), state));
}

/// Remember where a panel is after it was shown.
pub(super) fn save(ctx: &Context, panel: Id) {
    if let Some(state) = AreaState::load(ctx, panel) {
        ctx.data_mut(|d| d.insert_persisted(key(panel), state));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, RawInput, Rect, ViewportBuilder, ViewportId, pos2, vec2};

    fn overlay() -> ViewportId {
        ViewportId::from_hash_of("test-overlay")
    }

    fn run(ctx: &Context, raw: RawInput, ui: impl FnMut(&mut egui::Ui)) {
        // Nothing draws these textures; egui insists they are handled.
        ctx.run_ui(raw, ui).textures_delta.clear();
    }

    /// A main-window pass, which keeps the overlay viewport alive only
    /// while it shows it.
    fn main_pass(ctx: &Context, overlay_shown: bool) {
        run(ctx, RawInput::default(), |ui| {
            if overlay_shown {
                ui.ctx().show_viewport_deferred(overlay(), ViewportBuilder::default(), |_, _| {});
            }
        });
    }

    /// An overlay pass showing one panel, optionally dragged to `drag_to`.
    fn overlay_pass(ctx: &Context, drag_to: Option<Pos2>) -> Pos2 {
        let mut raw = RawInput {
            viewport_id: overlay(),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            ..Default::default()
        };
        raw.viewports.insert(overlay(), egui::ViewportInfo::default());
        let panel = Id::unique("test-panel");
        let mut at = Pos2::ZERO;
        run(ctx, raw, |ui| {
            restore(ui.ctx(), panel);
            let mut window = egui::Window::new("panel").id(panel).title_bar(false).default_pos(pos2(40.0, 120.0));
            if let Some(p) = drag_to {
                window = window.current_pos(p);
            }
            if let Some(shown) = window.show(ui.ctx(), |ui| ui.label("body")) {
                at = shown.response.rect.min;
            }
            save(ui.ctx(), panel);
        });
        at
    }

    #[test]
    fn moved_panel_stays_put_after_the_overlay_closes_and_reopens() {
        let ctx = Context::default();
        ctx.set_embed_viewports(false);
        main_pass(&ctx, true);
        overlay_pass(&ctx, None);
        assert_eq!(overlay_pass(&ctx, Some(pos2(600.0, 400.0))), pos2(600.0, 400.0));

        main_pass(&ctx, false);
        main_pass(&ctx, true);

        assert_eq!(overlay_pass(&ctx, None), pos2(600.0, 400.0));
    }
}

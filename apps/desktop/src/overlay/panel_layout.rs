//! Where the overlay's panels are, kept outside the overlay window.
//!
//! The window overlay is its own egui viewport, shown only while it is open
//! (or while pinned panels float over the game). egui keeps window positions
//! per viewport and drops them when the viewport closes (`Memory::begin_pass`
//! retains only live viewports' areas), so every reopen put the panels back
//! at their default spots. The context's persisted data is shared by all
//! viewports and saved with the app, so positions survive both.
//!
//! Only the user's moves are saved. egui also moves a panel on its own to
//! keep it on screen, e.g. while the reopened viewport still has Aurora's
//! monitor size before Hyprland places it over the game's bigger monitor;
//! saving that would lose the user's position for good.

use egui::{AreaState, Context, Id, LayerId, Order};

/// The resize handles egui gives a window (`do_resize_interaction`).
const EDGES: [&str; 8] = ["left", "right", "top", "bottom", "left_top", "right_top", "left_bottom", "right_bottom"];

fn key(panel: Id) -> Id {
    panel.with("ov-layout")
}

fn layer(panel: Id) -> LayerId {
    LayerId::new(Order::Middle, panel)
}

/// The user is dragging the panel, or one of its edges.
fn user_reshaping(ctx: &Context, panel: Id) -> bool {
    let Some(dragged) = ctx.dragged_id() else { return false };
    let edges = Id::unique(layer(panel)).with("edge_drag");
    dragged == panel.with("move") || EDGES.iter().any(|edge| dragged == edges.with(edge))
}

/// Put a panel where the user left it, every pass: whatever egui clamped it
/// to for a smaller screen is redone from there.
pub(super) fn restore(ctx: &Context, panel: Id) {
    if user_reshaping(ctx, panel) {
        return;
    }
    let Some(saved) = ctx.data_mut(|d| d.get_persisted::<AreaState>(key(panel))) else { return };
    let mut state = AreaState::load(ctx, panel).unwrap_or(saved);
    state.pivot = saved.pivot;
    state.pivot_pos = saved.pivot_pos;
    ctx.memory_mut(|m| m.areas_mut().set_state(layer(panel), state));
}

/// Remember where a panel is while the user moves or resizes it.
pub(super) fn save(ctx: &Context, panel: Id) {
    if !user_reshaping(ctx, panel) {
        return;
    }
    if let Some(state) = AreaState::load(ctx, panel) {
        ctx.data_mut(|d| d.insert_persisted(key(panel), state));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2, ViewportBuilder, ViewportId, pos2, vec2};

    const WIDE: f32 = 2560.0;
    const NARROW: f32 = 1920.0;

    fn overlay() -> ViewportId {
        ViewportId::from_hash_of("test-overlay")
    }

    thread_local! {
        static CLOCK: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
    }

    fn run(ctx: &Context, mut raw: RawInput, ui: impl FnMut(&mut egui::Ui)) {
        // A real backend gives every pass the wall-clock time; without it a
        // new viewport starts its clock over and window fades go wrong.
        raw.time = Some(CLOCK.with(|c| {
            c.set(c.get() + 1.0 / 60.0);
            c.get()
        }));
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

    /// Close the overlay viewport and open it again.
    fn reopen(ctx: &Context) {
        main_pass(ctx, false);
        main_pass(ctx, true);
    }

    /// An overlay pass `width` wide showing one panel; returns its rect.
    fn overlay_pass(ctx: &Context, width: f32, events: Vec<Event>) -> Rect {
        let mut raw = RawInput {
            viewport_id: overlay(),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 1080.0))),
            events,
            ..Default::default()
        };
        raw.viewports.insert(overlay(), egui::ViewportInfo::default());
        let panel = Id::unique("test-panel");
        let mut rect = Rect::NOTHING;
        run(ctx, raw, |ui| {
            restore(ui.ctx(), panel);
            let window = egui::Window::new("panel").id(panel).title_bar(false).default_pos(pos2(40.0, 120.0));
            if let Some(shown) = window.show(ui.ctx(), |ui| ui.allocate_space(vec2(240.0, 120.0))) {
                rect = shown.response.rect;
            }
            save(ui.ctx(), panel);
        });
        rect
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    /// The user drags with the mouse from `from` by `by`.
    fn drag(ctx: &Context, from: Pos2, by: Vec2) -> Rect {
        overlay_pass(ctx, WIDE, vec![Event::PointerMoved(from)]);
        overlay_pass(ctx, WIDE, vec![button(from, true)]);
        for step in 1..=10 {
            overlay_pass(ctx, WIDE, vec![Event::PointerMoved(from + by * (step as f32 / 10.0))]);
        }
        overlay_pass(ctx, WIDE, vec![button(from + by, false)]);
        overlay_pass(ctx, WIDE, vec![Event::PointerGone])
    }

    fn open_dragged_far_right(ctx: &Context) -> Rect {
        ctx.set_embed_viewports(false);
        main_pass(ctx, true);
        let start = overlay_pass(ctx, WIDE, vec![]);
        let moved = drag(ctx, start.center(), vec2(1960.0, 0.0));
        assert_eq!(moved.min.x, start.min.x + 1960.0);
        moved
    }

    #[test]
    fn moved_panel_stays_put_after_the_overlay_closes_and_reopens() {
        let ctx = Context::default();
        let moved = open_dragged_far_right(&ctx);
        reopen(&ctx);
        assert_eq!(overlay_pass(&ctx, WIDE, vec![]).min, moved.min);
    }

    #[test]
    fn reopening_on_a_smaller_viewport_keeps_the_saved_position() {
        // The viewport opens at Aurora's monitor size before Hyprland moves
        // it over the game's bigger monitor; egui clamps the panel meanwhile.
        let ctx = Context::default();
        let moved = open_dragged_far_right(&ctx);
        reopen(&ctx);
        assert!(overlay_pass(&ctx, NARROW, vec![]).max.x <= NARROW);
        assert_eq!(overlay_pass(&ctx, WIDE, vec![]).min, moved.min);
        reopen(&ctx);
        assert_eq!(overlay_pass(&ctx, WIDE, vec![]).min, moved.min);
    }

    #[test]
    fn panel_resized_from_its_left_edge_keeps_its_new_position() {
        let ctx = Context::default();
        ctx.set_embed_viewports(false);
        main_pass(&ctx, true);
        let start = overlay_pass(&ctx, WIDE, vec![]);
        // Just outside the frame only the resize handle can take the press.
        let resized = drag(&ctx, pos2(start.min.x - 2.0, start.center().y), vec2(-30.0, 0.0));
        assert_eq!(resized.min.x, start.min.x - 30.0);
        reopen(&ctx);
        assert_eq!(overlay_pass(&ctx, WIDE, vec![]).min, resized.min);
    }
}

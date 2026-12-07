use super::{Ctx, TEST_APP, Theme, test_store};
use crate::builtin::store::{review_color, w};
use egui::{Color32, Context, Rect, Shape, epaint::ClippedShape};

#[test]
fn store_cards_keep_their_padding_at_overlay_widths() {
    let theme = Theme::default();
    for width in [210.0, 270.0, 980.0] {
        let shapes = store_shapes(&theme, width);
        let purchase = label_rect(&shapes, "Play Test game");
        let review_icon = label_rect(&shapes, ui::icons::CHATS);
        let review_fill = w::mix(theme.surface, review_color(&theme, 9), 0.10);
        let purchase_card = containing_card(&shapes, theme.surface, purchase);
        let review_card = containing_card(&shapes, review_fill, review_icon);
        assert_eq!(purchase.left() - purchase_card.left(), 18.0, "purchase inset at {width} px");
        assert!(review_icon.left() - review_card.left() >= 20.0, "reviews inset at {width} px");
        let gutter = (width * 0.04_f32).min(28.0);
        assert!((purchase_card.right() - (purchase_card.left() + width - 2.0 * gutter)).abs() <= 1.0);
        assert!((review_card.right() - purchase_card.right()).abs() <= 1.0);
        assert!(purchase_card.contains_rect(label_rect(&shapes, "Add to library")));
        assert!(review_card.contains_rect(label_rect(&shapes, "Read reviews")));
    }
}

fn store_shapes(theme: &Theme, width: f32) -> Vec<ClippedShape> {
    let egui = Context::default();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let mut store = test_store(rt.handle().clone(), egui.clone());
    let (tx, _commands) = tokio::sync::mpsc::unbounded_channel();
    let client = client::Client::from_sender(tx);
    let mut registry = extensions::Registry::default();
    let mut actions = Vec::new();
    let state = client::State::default();
    let local = local::LocalState::default();
    let mut ctx = Ctx::new(&state, &local, theme, 1.0, &client, &mut registry, &mut actions);
    theme.apply(&egui);
    let mut output = egui.run_ui(egui::RawInput::default(), |ui| {
        ui.set_width(width);
        store.app_page(ui, theme, &mut ctx, TEST_APP);
    });
    output.textures_delta.clear();
    output.shapes
}

fn label_rect(shapes: &[ClippedShape], label: &str) -> Rect {
    shapes.iter().find_map(|painted| match &painted.shape {
        Shape::Text(text) if text.galley.text().contains(label) => {
            Some(text.galley.rect.translate(text.pos.to_vec2()))
        }
        _ => None,
    }).unwrap_or_else(|| panic!("missing label {label}"))
}

fn containing_card(shapes: &[ClippedShape], fill: Color32, label: Rect) -> Rect {
    shapes.iter().find_map(|painted| match &painted.shape {
        Shape::Rect(card) if card.fill == fill && card.rect.contains_rect(label) => Some(card.rect),
        _ => None,
    }).unwrap_or_else(|| panic!("missing card for label at {label:?}"))
}

use super::*;
use egui::{Context, FontId, RawInput};

#[test]
fn offscreen_rows_reserve_their_current_height() {
    let ctx = Context::default();
    let visible = Rect::EVERYTHING;
    let offscreen = Rect::from_min_size(egui::pos2(0.0, 100.0), vec2(400.0, 100.0));

    let (height, draws) = laid_out_row(&ctx, visible, 30);
    assert!(draws >= 2);
    assert_eq!(laid_out_row(&ctx, offscreen, 30), (height, 0));
    let (taller, draws) = laid_out_row(&ctx, visible, 50);
    assert!(taller > height);
    assert!(draws >= 2);
    assert_eq!(laid_out_row(&ctx, offscreen, 50), (taller, 0));
    assert_eq!(laid_out_row(&ctx, visible, 50), (taller, 2));
}

fn laid_out_row(ctx: &Context, clip: Rect, height: u16) -> (f32, usize) {
    let mut draws = 0;
    let mut occupied = 0.0;
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ui.set_clip_rect(clip);
        ui.set_width(400.0);
        let top = ui.next_widget_position().y;
        let content = |ui: &mut Ui, _| {
            draws += usize::from(!ui.is_sizing_pass());
            ui.allocate_space(vec2(80.0, f32::from(height)));
        };
        let layout = ReflowColumns::new(ui, "row", 8.0, 0.0);
        layout.show_visible(ui, content);
        occupied = ui.next_widget_position().y - top;
    });
    output.textures_delta.clear();
    (occupied, draws)
}

#[test]
fn a_longer_title_moves_status_below_the_main_column() {
    let ctx = Context::default();
    assert!(!status_below_title(&ctx, "Short"));
    assert!(status_below_title(
        &ctx,
        "A much longer title that needs space to wrap without squeezing the description"
    ));
    assert!(!status_below_title(&ctx, "Short"));
}

#[test]
fn a_larger_body_font_reflows_without_clearing_sizes() {
    let ctx = Context::default();
    let title = "Changing the font size";
    assert!(!status_below_title(&ctx, title));
    ctx.all_styles_mut(|style| {
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(30.0));
    });
    assert!(status_below_title(&ctx, title));
}

fn status_below_title(ctx: &Context, title: &str) -> bool {
    let mut stacked = false;
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ui.set_width(285.0);
        let top = ui.next_widget_position().y;
        let content = |ui: &mut Ui, column| match column {
            Column::Main { .. } => {
                ui.label(title);
            }
            Column::Side => {
                if !ui.is_sizing_pass() {
                    stacked = ui.next_widget_position().y > top;
                }
                ui.allocate_space(vec2(120.0, 20.0));
            }
        };
        let layout = ReflowColumns::new(ui, "title row", 8.0, 0.0);
        layout.show(ui, content);
    });
    output.textures_delta.clear();
    stacked
}

#[test]
fn steady_layout_draws_once_without_sizing_or_discarding() {
    let ctx = Context::default();
    for frame in 0..8 {
        let mut drawn_columns = 0;
        let mut drawn_groups = 0;
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            ui.set_width(320.0);
            ReflowColumns::new(ui, "row", 8.0, 0.0).show(ui, |ui, _| {
                assert!(!ui.is_sizing_pass());
                drawn_columns += 1;
                ui.label("Column");
            });
            ui.horizontal_wrapped(|ui| {
                flow_group(ui, "group", |ui| {
                    assert!(!ui.is_sizing_pass());
                    drawn_groups += 1;
                    ui.label("Group");
                });
            });
        });
        output.textures_delta.clear();
        if frame >= 2 {
            assert_eq!(drawn_columns, 2);
            assert_eq!(drawn_groups, 1);
            assert_eq!(output.platform_output.num_completed_passes, 1);
            assert!(output.platform_output.request_discard_reasons.is_empty());
        }
    }
}

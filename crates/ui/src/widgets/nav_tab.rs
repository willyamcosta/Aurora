use super::{CONTROL_LG, active_fill, focus_ring, font, font_medium, mix};
use crate::{Theme, theme::WidgetStyle};
use egui::{Align2, Color32, FontId, Galley, Rect, Response, Sense, Ui, pos2, vec2};
use std::sync::Arc;

const TAB_PADDING: f32 = 12.0;
const TAB_ICON_WIDTH: f32 = 22.0;

pub fn nav_tab(ui: &mut Ui, t: &Theme, label: &str, selected: bool, height: f32) -> Response {
    nav_tab_icon(ui, t, None, label, selected, height)
}

/// Fit a single-line tab within a full row, exposing an elided label on hover.
pub fn nav_tab_fitting(ui: &mut Ui, t: &Theme, icon: Option<&str>, label: &str, selected: bool, height: f32, max_width: f32) -> Response {
    draw_nav_tab(ui, t, icon, label, selected, height, max_width)
}

/// Navigation button: a filled tab with an optional icon, centered in a row.
pub fn nav_tab_icon(ui: &mut Ui, t: &Theme, icon: Option<&str>, label: &str, selected: bool, height: f32) -> Response {
    draw_nav_tab(ui, t, icon, label, selected, height, f32::INFINITY)
}

fn draw_nav_tab(ui: &mut Ui, t: &Theme, icon: Option<&str>, label: &str, selected: bool, height: f32, max_width: f32) -> Response {
    let font_size = if height >= 48.0 { 13.5 } else { 13.0 };
    let padding = 2.0 * TAB_PADDING + if icon.is_some() { TAB_ICON_WIDTH } else { 0.0 };
    let galley = tab_galley(ui, label, font_medium(font_size), (max_width - padding).max(0.0));
    let elided = galley.elided;
    let width = if elided { max_width } else { galley.size().x + padding };
    let height = height.max(galley.size().y + 8.0);
    let (_, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    paint_nav_tab(ui, t, &response, icon, galley, selected);
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if elided { response.on_hover_text(label) } else { response }
}

fn tab_galley(ui: &Ui, label: &str, font: FontId, width: f32) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(label.replace(['\r', '\n'], " "), font, Color32::PLACEHOLDER);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.painter().layout_job(job)
}

fn paint_nav_tab(ui: &Ui, t: &Theme, response: &Response, icon: Option<&str>, galley: Arc<Galley>, selected: bool) {
    let (fill, text) = nav_tab_colors(ui, t, response, selected);
    let rect = response.rect;
    let height = rect.height().min(CONTROL_LG).max(galley.size().y + 8.0);
    let pill = Rect::from_center_size(rect.center(), vec2(rect.width(), height));
    let p = ui.painter();
    p.rect_filled(pill, t.corner_small(), fill);
    let mut x = pill.left() + TAB_PADDING;
    if let Some(icon) = icon {
        p.text(pos2(x + 7.0, pill.center().y), Align2::CENTER_CENTER, icon, font(15.0), text);
        x += TAB_ICON_WIDTH;
    }
    p.galley(pos2(x, pill.center().y - galley.size().y / 2.0), galley, text);
    focus_ring(ui, t, response, pill);
}

fn nav_tab_colors(ui: &Ui, t: &Theme, response: &Response, selected: bool) -> (Color32, Color32) {
    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.12);
    let sel = ui.ctx().animate_bool_with_time(response.id.with("sel"), selected, 0.15);
    let fill = mix(mix(t.raised, t.surface_hover, hover), active_fill(t), sel);
    let selected_color = if t.widget_style == WidgetStyle::Adwaita { t.text } else { t.accent_text() };
    (fill, mix(mix(t.text_dim, t.text, hover), selected_color, sel))
}

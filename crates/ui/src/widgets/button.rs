use super::{Kind, Size, control_height, focus_ring, font_medium, mix};
use crate::{Theme, theme::WidgetStyle};
use egui::{Color32, Galley, Rect, Response, Sense, Ui, vec2};

/// The one button. `icon` is a glyph from [`crate::icons`].
pub fn button(ui: &mut Ui, t: &Theme, icon: Option<&str>, label: &str, kind: Kind, size: Size) -> Response {
    draw_button(ui, t, icon, label, kind, size, f32::INFINITY)
}

/// Keep a button together in a wrapping row, even when its label needs multiple lines.
pub fn wrapping_button(ui: &mut Ui, t: &Theme, icon: Option<&str>, label: &str, kind: Kind, size: Size) -> Response {
    draw_button(ui, t, icon, label, kind, size, ui.available_width())
}

fn draw_button(ui: &mut Ui, t: &Theme, icon: Option<&str>, label: &str, kind: Kind, size: Size, max_width: f32) -> Response {
    let (height, font_size, padding) = button_metrics(t, size);
    let (background, foreground) = button_colors(t, kind);
    let text = button_text(icon, label);
    let font = font_medium(font_size);
    let mut galley = ui.painter().layout_no_wrap(text, font.clone(), foreground);
    let natural = galley.size().x + 2.0 * padding;
    let width = if label.is_empty() { height } else { natural.min(max_width) };
    if !label.is_empty() && natural > max_width {
        galley = ui.painter().layout(galley.text().to_owned(), font, foreground, (max_width - 2.0 * padding).max(0.0));
    }
    let height = height.max(galley.size().y + 2.0 * ui.spacing().button_padding.y);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if ui.is_rect_visible(rect) {
        paint_button(ui, t, &response, rect, galley, kind, [background, foreground]);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn button_metrics(t: &Theme, size: Size) -> (f32, f32, f32) {
    let (height, font_size, padding) = match size {
        Size::Sm => (28.0, 13.0, 12.0),
        Size::Md => (34.0, 13.5, 16.0),
        Size::Lg => (44.0, 15.0, 22.0),
    };
    let padding = t.native_metrics.map_or(padding, |m| m.padding[1].max(m.padding[3]));
    (control_height(t, height), font_size, padding)
}

fn button_text(icon: Option<&str>, label: &str) -> String {
    match icon {
        Some(i) if !label.is_empty() => format!("{i}  {label}"),
        Some(i) => i.to_string(),
        None => label.to_string(),
    }
}

fn button_colors(t: &Theme, kind: Kind) -> (Color32, Color32) {
    match kind {
        Kind::Primary => (t.accent, t.on_accent),
        Kind::Play => (t.play, Color32::WHITE),
        Kind::Danger => (t.danger.gamma_multiply(0.16), t.danger),
        Kind::Secondary => (if t.widget_style == WidgetStyle::Adwaita { t.chrome } else { t.raised }, t.text),
        Kind::Ghost => (Color32::TRANSPARENT, t.text_dim),
    }
}

fn paint_button(ui: &Ui, t: &Theme, response: &Response, rect: Rect, galley: std::sync::Arc<Galley>, kind: Kind, [bg, fg]: [Color32; 2]) {
    let enabled = ui.is_enabled();
    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered() && enabled, 0.12);
    let pressed = response.is_pointer_button_down_on();
    let native = t.widget_style == WidgetStyle::Adwaita && kind == Kind::Secondary
        && crate::native_style::paint_button(ui, t.dark, rect, response.hovered(), pressed, enabled);
    if !native {
        let fill = button_fill(t, bg, kind, hover, pressed, enabled);
        ui.painter().rect_filled(rect, t.corner_small(), fill);
    }
    let fg = if enabled && kind == Kind::Ghost { mix(fg, t.text, hover) } else { fg };
    let fg = if enabled { fg } else { fg.gamma_multiply(0.6) };
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    focus_ring(ui, t, response, rect);
}

fn button_fill(t: &Theme, bg: Color32, kind: Kind, hover: f32, pressed: bool, enabled: bool) -> Color32 {
    let fill = match kind {
        Kind::Ghost => mix(Color32::TRANSPARENT, t.surface_hover, hover),
        Kind::Secondary => mix(bg, t.surface_hover, hover),
        _ => mix(bg, mix(bg, Color32::WHITE, 0.10), hover),
    };
    let fill = if pressed { mix(fill, Color32::BLACK, 0.12) } else { fill };
    if enabled { fill } else { fill.gamma_multiply(0.45) }
}

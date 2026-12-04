use egui::emath::GuiRounding;
use egui::{Align, AsIdSalt, Id, Layout, Rect, TextStyle, Ui, UiBuilder, Vec2, vec2};

#[derive(Clone, Copy)]
pub enum Column {
    /// The width available to decorations that fill the column.
    Main {
        width: f32,
    },
    Side,
}

type ColumnSizes = [Vec2; 2];

#[derive(Clone, Copy, PartialEq)]
struct DrawnColumns {
    sizes: ColumnSizes,
    row_height: Option<f32>,
}

pub struct ReflowColumns {
    id: Id,
    previous: Option<DrawnColumns>,
    widths: Option<[f32; 2]>,
    total: f32,
    stack_gap: f32,
    readable_line: f32,
    natural_side: bool,
}

impl ReflowColumns {
    pub fn new(ui: &Ui, salt: impl AsIdSalt, gap: f32, preferred_side: f32) -> Self {
        let id = ui.make_persistent_id(salt);
        let total = ui.available_width();
        let previous: Option<DrawnColumns> = remembered_size(ui, id);
        let readable_line = TextStyle::Body.resolve(ui.style()).size * 20.0;
        let widths = previous.and_then(|drawn| column_widths(drawn.sizes, total, gap, readable_line, preferred_side));
        Self {
            id,
            previous,
            widths,
            total,
            stack_gap: gap,
            readable_line,
            natural_side: preferred_side == 0.0,
        }
    }

    pub fn with_stack_gap(mut self, gap: f32) -> Self {
        self.stack_gap = gap;
        self
    }

    pub fn is_stacked(&self) -> bool {
        self.widths.is_none()
    }

    pub fn show(&self, ui: &mut Ui, mut content: impl FnMut(&mut Ui, Column)) {
        self.draw_and_remember(ui, None, &mut content);
    }

    /// Draw more content aligned with the same columns.
    pub fn show_aligned(&self, ui: &mut Ui, mut content: impl FnMut(&mut Ui, Column)) {
        self.draw(ui, self.id.with("aligned"), false, &mut content);
    }

    /// Draw a read-only row, reserving its last drawn height outside the viewport.
    pub fn show_visible(&self, ui: &mut Ui, mut content: impl FnMut(&mut Ui, Column)) {
        let top = ui.next_widget_position();
        let reserved = self
            .previous
            .and_then(|previous| previous.row_height)
            .map(|height| Rect::from_min_size(top, vec2(self.total, height)));
        if let Some(bounds) = reserved
            && !ui.is_rect_visible(bounds)
        {
            ui.advance_cursor_after_rect(bounds);
            return;
        }
        self.draw_and_remember(ui, Some(top.y), &mut content);
    }

    fn draw_and_remember(
        &self,
        ui: &mut Ui,
        row_top: Option<f32>,
        content: &mut impl FnMut(&mut Ui, Column),
    ) {
        let sizes = self.draw(ui, self.id, true, content);
        ui.set_min_width(self.total);
        let row_height = if ui.is_sizing_pass() {
            self.previous.and_then(|previous| previous.row_height)
        } else {
            row_top.map(|top| (ui.min_rect().bottom() - top).round_ui())
        };
        remember_size(
            ui,
            self.id,
            self.previous,
            DrawnColumns { sizes, row_height },
        );
    }

    fn draw(
        &self,
        ui: &mut Ui,
        id: Id,
        observe: bool,
        content: &mut impl FnMut(&mut Ui, Column),
    ) -> ColumnSizes {
        if let Some(widths) = self.widths {
            return self.draw_columns(ui, id, widths, observe, content);
        }
        self.draw_stacked(ui, id, content)
    }

    fn draw_stacked(
        &self, ui: &mut Ui, id: Id, content: &mut impl FnMut(&mut Ui, Column),
    ) -> ColumnSizes {
        let bounds = ui.available_rect_before_wrap();
        let main = column(ui, id, Column::Main { width: self.total }, bounds, Align::Min, content);
        ui.advance_cursor_after_rect(main);
        ui.add_space(self.stack_gap);
        let align = if self.natural_side { Align::Max } else { Align::Min };
        let side = column(ui, id, Column::Side, ui.available_rect_before_wrap(), align, content);
        ui.advance_cursor_after_rect(side);
        [main.size().round_ui(), side.size().round_ui()]
    }

    fn draw_columns(
        &self,
        ui: &mut Ui,
        id: Id,
        [main, side]: [f32; 2],
        observe: bool,
        content: &mut impl FnMut(&mut Ui, Column),
    ) -> ColumnSizes {
        let bounds = ui.available_rect_before_wrap();
        // Give newly wrapped content room to report its width up to twenty body-font ems.
        let main_width = if observe {
            main.max(self.readable_line.min(self.total))
        } else {
            main
        };
        let main_bounds = bounds.with_max_x(bounds.left() + main_width);
        let (side_width, align) = if observe && self.natural_side {
            (self.total, Align::Max)
        } else {
            (side, Align::Min)
        };
        let side_bounds = bounds.with_min_x(bounds.right() - side_width);
        let main = column(
            ui,
            id,
            Column::Main { width: main },
            main_bounds,
            Align::Min,
            content,
        );
        let side = column(ui, id, Column::Side, side_bounds, align, content);
        ui.advance_cursor_after_rect(main | side);
        [main.size().round_ui(), side.size().round_ui()]
    }
}

fn column_widths([main, side]: ColumnSizes, total: f32, gap: f32, readable_line: f32, preferred_side: f32) -> Option<[f32; 2]> {
    let room = total - gap - main.x.min(readable_line);
    let needed = if preferred_side > 0.0 { side.x.min(preferred_side) } else { side.x };
    (needed <= room).then(|| {
        let side = preferred_side.clamp(needed, room);
        [total - gap - side, side]
    })
}

fn column(
    ui: &mut Ui,
    id: Id,
    which: Column,
    bounds: Rect,
    align: Align,
    content: &mut impl FnMut(&mut Ui, Column),
) -> Rect {
    let salt = if matches!(which, Column::Side) {
        "side"
    } else {
        "main"
    };
    let mut child = ui.new_child(
        UiBuilder::new()
            .scope_id(id.with(salt))
            .max_rect(bounds)
            .layout(Layout::top_down(align)),
    );
    content(&mut child, which);
    child.min_rect()
}

fn remembered_size<T: 'static + Clone + Send + Sync>(ui: &Ui, id: Id) -> Option<T> {
    ui.data(|data| data.get_temp(id))
}

fn remember_size<T: 'static + Copy + PartialEq + Send + Sync>(
    ui: &Ui,
    id: Id,
    previous: Option<T>,
    size: T,
) {
    if previous != Some(size) {
        ui.data_mut(|data| data.insert_temp(id, size));
        ui.ctx().request_discard("reflow content size changed");
        if !ui.ctx().will_discard() {
            ui.ctx().request_repaint();
        }
    }
}

/// Allocate adjacent controls as one item in a wrapping row.
pub fn flow_group(ui: &mut Ui, salt: impl AsIdSalt, content: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(salt);
    let previous: Option<Vec2> = remembered_size(ui, id);
    let width = ui.available_width();
    let desired = previous.unwrap_or_default().min(vec2(width, f32::INFINITY));
    let (_, slot) = ui.allocate_space(desired);
    let from_right = ui.layout().prefer_right_to_left();
    let (bounds, align) = if from_right {
        (slot.with_min_x(slot.right() - width), Align::Max)
    } else {
        (slot.with_max_x(slot.left() + width), Align::Min)
    };
    let mut group = ui.new_child(
        UiBuilder::new()
            .scope_id(id)
            .max_rect(bounds)
            .layout(Layout::top_down(align)),
    );
    content(&mut group);
    remember_size(ui, id, previous, group.min_size().round_ui());
}
#[cfg(test)]
mod tests;

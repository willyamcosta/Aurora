use super::{Downloads, page::download_art};
use egui::{Rect, Sense, Ui, vec2};
use extensions::Ctx;
use i18n::t;
use model::{AppId, DownloadStatus};
use ui::{Theme, icons, widgets as w};

#[derive(Clone, Copy)]
enum QueueMove {
    Down,
    Up,
    Next,
}

impl Downloads {
    /// Queued games, in download order; the one downloading is never listed
    /// twice. Drag a row by its handle, or use the arrows, to reorder.
    pub(super) fn queued(&mut self, ui: &mut Ui, t: &Theme, ctx: &mut Ctx, running: &[DownloadStatus]) {
        let queue = self.display_queue(ctx, running);
        if self.dragging.is_some_and(|id| !queue.contains(&id)) {
            self.dragging = None;
        }
        let mut moved = None;
        let mut rows = Vec::with_capacity(queue.len());
        for (index, &id) in queue.iter().enumerate() {
            let (rect, action) = ui.push_id(id, |ui| self.queue_row(ui, t, ctx, id, index, queue.len())).inner;
            rows.push((id, rect));
            if let Some(action) = action {
                moved = Some(reorder_queue(&queue, index, action));
            }
            ui.add_space(4.0);
        }
        if let Some(order) = self.dragged_queue(ui, t, &rows).or(moved) {
            ctx.send(client::Command::ReorderDownloads(order.clone()));
            self.pending_order = Some(order);
        }
    }

    fn display_queue(&mut self, ctx: &Ctx, running: &[DownloadStatus]) -> Vec<AppId> {
        let engine: Vec<_> = ctx.state.download_queue.iter().copied().filter(|id| !running.iter().any(|d| d.app_id == *id)).collect();
        // Until the engine reports the order we sent, show that one.
        match &self.pending_order {
            Some(pending) if *pending == engine => {
                self.pending_order = None;
                engine
            }
            Some(pending) if pending.len() == engine.len() && pending.iter().all(|id| engine.contains(id)) => pending.clone(),
            _ => engine,
        }
    }

    fn queue_row(&mut self, ui: &mut Ui, t: &Theme, ctx: &Ctx, id: AppId, index: usize, len: usize) -> (Rect, Option<QueueMove>) {
        let dragged = self.dragging == Some(id);
        let row = ui.horizontal_wrapped(|ui| {
            if queue_drag_handle(ui, t, dragged).drag_started() {
                self.dragging = Some(id);
            }
            download_art(ui, t, id, vec2(92.0, 43.0));
            w::flow_group(ui, "queued game", |ui| draw_queued_game(ui, t, ctx, id, index));
            queue_controls(ui, t, ctx, id, index, len)
        });
        let rect = row.response.rect;
        if dragged {
            ui.painter().rect_filled(rect.expand(3.0), t.corner_small(), t.accent.gamma_multiply(0.12));
        }
        (rect, row.inner)
    }

    fn dragged_queue(&mut self, ui: &Ui, t: &Theme, rows: &[(AppId, Rect)]) -> Option<Vec<AppId>> {
        let id = self.dragging?;
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        let others: Vec<_> = rows.iter().copied().filter(|(other, _)| *other != id).collect();
        let moved = ui.ctx().pointer_latest_pos().and_then(|pos| drop_location(ui, t, rows, &others, id, pos.y));
        if !ui.input(|i| i.pointer.any_down()) {
            self.dragging = None;
        }
        moved
    }
}

fn queue_drag_handle(ui: &mut Ui, t: &Theme, dragged: bool) -> egui::Response {
    let color = if dragged { t.accent } else { t.text_faint };
    ui.add(egui::Label::new(w::text(icons::DOTS, 18.0, color)).sense(Sense::drag()))
        .on_hover_cursor(egui::CursorIcon::Grab)
        .on_hover_text(t!("Drag to change the order"))
}

fn draw_queued_game(ui: &mut Ui, t: &Theme, ctx: &Ctx, id: AppId, index: usize) {
    let name = ctx.state.app_name(id).unwrap_or_default();
    ui.label(w::text_medium(name, 14.0, t.text));
    ui.label(w::text(t!("Queued · #{n}", n = index + 1), 12.5, t.text_faint));
}

fn queue_controls(ui: &mut Ui, t: &Theme, ctx: &Ctx, id: AppId, index: usize, len: usize) -> Option<QueueMove> {
    if w::icon_button(ui, t, icons::X, t!("Remove from queue"), false, 0).clicked() {
        ctx.send(client::Command::CancelDownload { app_id: id });
    }
    let width = w::icon_button_width(t, 32.0);
    let down = reorder_button(ui, t, index + 1 < len, icons::CARET_DOWN, t!("Move down"), width);
    let up = reorder_button(ui, t, index > 0, icons::CARET_UP, t!("Move up"), width);
    let next = index > 1 && w::icon_button(ui, t, icons::LIGHTNING, t!("Download next"), false, 0).clicked();
    [(next, QueueMove::Next), (up, QueueMove::Up), (down, QueueMove::Down)]
        .into_iter().find_map(|(clicked, action)| clicked.then_some(action))
}

fn reorder_button(ui: &mut Ui, t: &Theme, enabled: bool, icon: &str, tooltip: &str, width: f32) -> bool {
    let response = ui.allocate_ui_with_layout(egui::Vec2::splat(width), egui::Layout::top_down(egui::Align::Min), |ui| {
        if !enabled {
            ui.disable();
        }
        w::icon_button(ui, t, icon, tooltip, false, 0)
    });
    response.inner.clicked()
}

fn reorder_queue(queue: &[AppId], index: usize, movement: QueueMove) -> Vec<AppId> {
    let mut order = queue.to_vec();
    match movement {
        QueueMove::Up => order.swap(index, index - 1),
        QueueMove::Down => order.swap(index, index + 1),
        QueueMove::Next => {
            let id = order.remove(index);
            order.insert(0, id);
        }
    }
    order
}

fn drop_location(ui: &Ui, t: &Theme, rows: &[(AppId, Rect)], others: &[(AppId, Rect)], id: AppId, y: f32) -> Option<Vec<AppId>> {
    let at = others.iter().filter(|(_, rect)| rect.center().y < y).count();
    let (_, first) = rows.first()?;
    let (_, last) = rows.last()?;
    let y = others.get(at).map_or(last.bottom() + 2.0, |(_, rect)| rect.top() - 2.0);
    ui.painter().hline(first.left()..=first.right(), y, egui::Stroke::new(2.0, t.accent));
    if !ui.input(|i| i.pointer.any_released()) {
        return None;
    }
    let mut order: Vec<_> = others.iter().map(|(id, _)| *id).collect();
    order.insert(at, id);
    (!order.iter().copied().eq(rows.iter().map(|(id, _)| *id))).then_some(order)
}

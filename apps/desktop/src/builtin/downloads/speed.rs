use super::{Downloads, HISTORY, running};
use egui::{Align2, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use extensions::Ctx;
use i18n::t;
use model::DownloadStatus;
use ui::{Theme, widgets as w};

impl Downloads {
    pub(super) fn speed_card(&self, ui: &mut Ui, t: &Theme, ctx: &Ctx) {
        let active: Vec<_> = running(ctx.state).collect();
        w::card(t).show(ui, |ui| {
            ui.set_width(ui.available_width());
            self.speed_stats(ui, t, ctx, &active);
            ui.add_space(8.0);
            self.speed_graph(ui, t, &active);
        });
    }

    fn speed_stats(&self, ui: &mut Ui, t: &Theme, ctx: &Ctx, active: &[&DownloadStatus]) {
        let installed = super::super::install_summary(ctx.state, ctx.local, None);
        let (speed, disk) = active.iter().filter(|d| !d.paused)
            .fold((0, 0), |(net, disk), d| (net + d.speed, disk + d.disk_speed));
        let stats = [
            (t!("Current speed"), self.rate(speed)),
            (t!("Disk"), format!("{}/s", ui::bytes(disk))),
            (t!("Installed"), t!("{n} games · {size}", n = installed.games, size = ui::bytes(installed.bytes))),
            (t!("Libraries"), ctx.local.libraries.len().to_string()),
        ];
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x += 28.0;
            for (index, (label, value)) in stats.iter().enumerate() {
                w::flow_group(ui, index, |ui| w::stat(ui, t, label, value));
            }
        });
    }

    fn speed_graph(&self, ui: &mut Ui, t: &Theme, active: &[&DownloadStatus]) {
        // Network speed over the last two minutes (disk speed as a fainter line).
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 70.0), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, t.corner_small(), t.raised);
        for i in 1..4 {
            let y = rect.top() + rect.height() * i as f32 / 4.0;
            p.hline(rect.x_range(), y, Stroke::new(1.0, t.border));
        }
        if self.history.len() >= 2 && active.iter().any(|d| !d.paused) {
            self.draw_speed_history(&p, t, rect);
            return;
        }
        let message = graph_message(active);
        let galley = p.layout(message, w::font(12.5), t.text_faint, rect.width());
        p.galley(Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect).min, galley, t.text_faint);
    }

    fn draw_speed_history(&self, p: &egui::Painter, t: &Theme, rect: Rect) {
        let inner = rect.shrink2(vec2(0.0, 6.0));
        let peak = self.history.iter().map(|(net, disk)| (*net).max(*disk)).max().unwrap_or(0).max(1_000_000);
        let net = self.speed_points(inner, peak, |(n, _)| *n);
        let disk = self.speed_points(inner, peak, |(_, d)| *d);
        let fill = t.accent.gamma_multiply(0.18);
        for pair in net.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let quad = vec![a, b, pos2(b.x, rect.bottom()), pos2(a.x, rect.bottom())];
            p.add(Shape::convex_polygon(quad, fill, Stroke::NONE));
        }
        p.add(Shape::line(net, Stroke::new(1.5, t.accent)));
        p.add(Shape::line(disk, Stroke::new(1.5, t.text_faint)));
    }

    fn speed_points(&self, rect: Rect, peak: u64, speed: impl Fn(&(u64, u64)) -> u64) -> Vec<Pos2> {
        self.history.iter().enumerate().map(|(i, sample)| {
            let x = rect.right() - (self.history.len() - 1 - i) as f32 * rect.width() / (HISTORY - 1) as f32;
            let y = rect.bottom() - rect.height() * speed(sample) as f32 / peak as f32;
            pos2(x, y)
        }).collect()
    }
}

fn graph_message(active: &[&DownloadStatus]) -> String {
    if active.is_empty() {
        return t!("No active downloads").to_string();
    }
    if active.iter().all(|d| d.paused) {
        return t!("Paused").to_string();
    }
    // Checking files (no transfer yet) shows what it is doing.
    active.first().map(|d| i18n::tr_dyn(d.activity()).to_string()).unwrap_or_default()
}

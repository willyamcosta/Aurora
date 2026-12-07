use super::{Downloads, running};
use egui::{Margin, Sense, Ui, UiBuilder, Vec2, vec2};
use extensions::Ctx;
use i18n::t;
use model::{AppId, InstallState, InstalledGame, art};
use ui::{Theme, icons, widgets as w};

const DOWNLOAD_COLUMN_MAX: f32 = 1100.0;
const DOWNLOAD_COLUMN_GUTTER: f32 = 32.0;

impl Downloads {
    pub(super) fn download_page(&mut self, ui: &mut Ui, ctx: &mut Ctx) {
        let t = ctx.theme.clone();
        self.sync_limits(ctx);
        self.sample(ctx);
        if running(ctx.state).next().is_some() {
            // Keep the speed and graph moving while the page is open.
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(26.0);
            download_heading(ui, &t);
            w::centered(ui, DOWNLOAD_COLUMN_MAX, DOWNLOAD_COLUMN_GUTTER, |ui| self.download_body(ui, &t, ctx));
        });
    }

    fn download_body(&mut self, ui: &mut Ui, t: &Theme, ctx: &mut Ctx) {
        self.speed_card(ui, t, ctx);
        ui.add_space(20.0);
        self.active(ui, t, ctx);
        next_updates(ui, t, ctx);
        ui.add_space(20.0);
        recent_updates(ui, t, ctx);
        ui.add_space(40.0);
    }
}

fn download_heading(ui: &mut Ui, t: &Theme) {
    let width = ui.available_width();
    let column = (width - 2.0 * DOWNLOAD_COLUMN_GUTTER).clamp(0.0, DOWNLOAD_COLUMN_MAX);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space((width - column) / 2.0);
        ui.vertical(|ui| w::page_title(ui, t, t!("Downloads"), None));
    });
}

fn next_updates(ui: &mut Ui, t: &Theme, ctx: &mut Ctx) {
    let mut queue: Vec<_> = ctx.local.games.iter().filter(|game| is_up_next(ctx, game)).collect();
    queue.sort_by(|a, b| model::cmp_ignore_case(&a.name, &b.name));
    w::section(ui, t, &t!("Up next ({n})", n = queue.len()), None);
    if queue.is_empty() {
        return up_to_date(ui, t);
    }
    for game in queue {
        let detail = if game.state == InstallState::Downloading { t!("Downloading") } else { t!("Update required") };
        update_row(ui, t, ctx, game, detail, &ui::bytes(game.size_on_disk), true);
    }
}

fn is_up_next(ctx: &Ctx, game: &InstalledGame) -> bool {
    matches!(game.state, InstallState::UpdateRequired | InstallState::Downloading)
        && !ctx.state.download_queue.contains(&game.app_id)
        && !running(ctx.state).any(|d| d.app_id == game.app_id)
}

fn up_to_date(ui: &mut Ui, t: &Theme) {
    w::card(t).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(w::text(icons::CHECK, 22.0, t.play));
            w::flow_group(ui, "up to date", |ui| {
                ui.label(w::text_semibold(t!("Everything is up to date"), 15.0, t.text));
                ui.label(w::text(t!("Updates show up here when a game needs one."), 13.0, t.text_dim));
            });
        });
    });
}

fn recent_updates(ui: &mut Ui, t: &Theme, ctx: &mut Ctx) {
    let mut recent: Vec<_> = ctx.local.games.iter().filter(|g| g.last_updated.is_some()).collect();
    recent.sort_by_key(|g| std::cmp::Reverse(g.last_updated));
    w::section(ui, t, t!("Recently updated"), None);
    if recent.is_empty() {
        ui.label(w::text(t!("No games installed on this PC yet."), 13.5, t.text_faint));
    }
    for game in recent.into_iter().take(12) {
        let when = game.last_updated.map(ui::ago).unwrap_or_default();
        let updated = t!("Updated {when}", when = when);
        let detail = game.last_update_bytes.map_or(updated.clone(), |b| {
            format!("{updated}  ·  {}", t!("{size} downloaded", size = ui::bytes(b)))
        });
        update_row(ui, t, ctx, game, &detail, &t!("{size} on disk", size = ui::bytes(game.size_on_disk)), false);
    }
}

fn update_row(ui: &mut Ui, t: &Theme, ctx: &mut Ctx, game: &InstalledGame, detail: &str, size: &str, pending: bool) {
    let app_id = game.app_id;
    let response = ui.scope_builder(UiBuilder::new().sense(Sense::click()), |ui| {
        let mut card = w::card(t).inner_margin(Margin::same(10)).begin(ui);
        draw_update_row(&mut card.content_ui, t, ctx, game, detail, size, pending);
        let hovered = card.allocate_space(ui).hovered();
        let hover = ui.ctx().animate_bool_with_time(ui.scope_id().with(app_id), hovered, 0.1);
        card.frame.fill = w::mix(t.surface, t.surface_hover, hover);
        card.paint(ui);
    }).response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        ctx.navigate("library", Some(app_id.to_string()));
    }
    response.context_menu(|ui| update_row_menu(ui, ctx, game));
    ui.add_space(8.0);
}

fn draw_update_row(ui: &mut Ui, t: &Theme, ctx: &mut Ctx, game: &InstalledGame, detail: &str, size: &str, pending: bool) {
    ui.set_width(ui.available_width());
    ui.horizontal_wrapped(|ui| {
        download_art(ui, t, game.app_id, vec2(116.0, 54.0));
        w::flow_group(ui, "updated game", |ui| {
            ui.label(w::text_semibold(&game.name, 15.0, t.text));
            ui.label(w::text(format!("{detail}  ·  {size}"), 12.5, if pending { t.away } else { t.text_dim }));
        });
        update_row_button(ui, t, ctx, game.app_id, pending);
    });
}

fn update_row_button(ui: &mut Ui, t: &Theme, ctx: &mut Ctx, app_id: AppId, pending: bool) {
    if pending {
        if w::wrapping_button(ui, t, Some(icons::DOWNLOAD), t!("Update"), w::Kind::Primary, w::Size::Sm).clicked()
            && !ctx.request(&format!("update:{app_id}"))
        {
            // No library to ask (turned off): its page does it.
            ctx.navigate("library", Some(format!("update:{app_id}")));
        }
    } else if w::wrapping_button(ui, t, Some(icons::NOTE), t!("What's new"), w::Kind::Ghost, w::Size::Sm).clicked() {
        ctx.navigate("library", Some(format!("news:{app_id}")));
    }
}

fn update_row_menu(ui: &mut Ui, ctx: &mut Ctx, game: &InstalledGame) {
    ui.set_min_width(220.0);
    let app_id = game.app_id;
    let mut go = |ui: &mut Ui, icon: &str, label: &str, arg: String| {
        if ui.button(format!("{icon}   {label}")).clicked() {
            ctx.navigate("library", Some(arg));
            ui.close();
        }
    };
    go(ui, icons::BOOKS, t!("Open game page"), app_id.to_string());
    go(ui, icons::NOTE, t!("See what's new"), format!("news:{app_id}"));
    go(ui, icons::SHIELD, t!("Verify game files"), format!("verify:{app_id}"));
    go(ui, icons::SLIDERS, t!("Properties…"), format!("props:{app_id}"));
    if ui.button(format!("{}   {}", icons::FOLDER, t!("Browse local files"))).clicked() {
        local::open_folder(&game.install_dir);
        ui.close();
    }
}

pub(super) fn download_art(ui: &mut Ui, t: &Theme, app_id: AppId, size: Vec2) {
    let scale = (ui.available_width() / size.x).clamp(0.0, 1.0);
    let (rect, _) = ui.allocate_exact_size(size * scale, Sense::hover());
    w::image_or_skeleton(ui, t, rect, &art::header(app_id), t.corner_small());
}

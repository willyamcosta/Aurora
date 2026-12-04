//! A game's achievements: yours, and optionally a friend's side by side,
//! like Steam's "Compare achievements".

use super::{HubView, Io, View};
use client::Command;
use client::hub::Request;
use egui::{Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Rect, Sense, Style, Ui, UiBuilder, vec2};
use i18n::t;
use model::{Achievement, AchievementProgress, AppId, SteamId, art};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
use ui::{Theme, icons, widgets as w};

pub(super) fn show(hv: &mut HubView, ui: &mut Ui, t: &Theme, io: &mut Io, app: AppId, friend: Option<SteamId>) {
    let lang = io.lang();
    let have = io.state.achievement_list.contains_key(&app);
    if hv.should_request(format!("ach{app}"), have) {
        io.send(Command::LoadAchievements { app_id: app, language: lang.clone() });
    }
    if let Some(f) = friend {
        let have = io.state.hub.achievements.contains_key(&(f, app));
        hv.ask(io, format!("ach{app}/{f}"), have, || Request::Achievements { steam_id: f, app_id: app, language: lang.clone() });
    }
    let name = io.state.app_name(app).unwrap_or_default().to_string();
    ui.add_space(14.0);
    // Header: the game and the page.
    ui.horizontal_wrapped(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(138.0, 64.0), Sense::click());
        w::image_or_title(ui, t, r, &art::header(app), &name, CornerRadius::same(4));
        if resp.on_hover_text(t!("Community hub")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            io.go(View::Hub { app, tab: super::HubTab::All });
        }
        let caption = t!("Achievements");
        w::flow_group(ui, "achievement header", |ui| {
            ui.label(w::text_bold(&name, if io.overlay { 18.0 } else { 24.0 }, t.text));
            ui.label(w::text(caption, 13.5, t.text_dim));
        });
    });
    ui.add_space(12.0);
    let state = io.state;
    let mine = match state.achievement_list.get(&app) {
        None => return w::loading(ui, t, &t!("Loading achievements…")),
        Some(Err(e)) => {
            if super::error(ui, t, &t!("Couldn't load achievements: {error}", error = e)) {
                io.send(Command::LoadAchievements { app_id: app, language: lang });
            }
            return;
        }
        Some(Ok(l)) if l.is_empty() => return w::empty(ui, t, icons::TROPHY, t!("No achievements"), t!("This game has no achievements.")),
        Some(Ok(l)) => l,
    };
    let theirs: Option<Result<HashMap<_, _>, &String>> = friend
        .and_then(|f| state.hub.achievements.get(&(f, app)))
        .map(|r| r.as_ref().map(|list| list.iter().map(|a| (key(a), a)).collect()));

    // Summary bars.
    w::card(t).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let done = mine.iter().filter(|a| a.unlocked).count();
        summary(ui, t, &art::avatar(io.state.me().and_then(|m| m.avatar_hash.as_deref())), &t!("You"), done, mine.len());
        if let Some(f) = friend {
            ui.add_space(10.0);
            let p = io.state.persona(f);
            match &theirs {
                None => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().color(t.accent));
                        ui.label(w::text(t!("Loading {name}'s achievements…", name = p.name), 13.0, t.text_dim));
                    });
                }
                Some(Err(e)) if e.as_str() == "private" => {
                    ui.label(w::text(t!("{name}'s game details are private.", name = p.name), 13.0, t.text_dim));
                }
                Some(Err(e)) if e.as_str() == "none" => {
                    ui.label(w::text(t!("{name} doesn't have this game, or keeps game details private.", name = p.name), 13.0, t.text_dim));
                }
                Some(Err(e)) => {
                    ui.label(w::text(t!("Couldn't load {name}'s achievements: {error}", name = p.name, error = e), 13.0, t.danger));
                }
                Some(Ok(map)) => {
                    let done = map.values().filter(|a| a.unlocked).count();
                    let avatar = summary(ui, t, &art::avatar(p.avatar_hash.as_deref()), &p.name, done, mine.len());
                    crate::friend_game::context_menu(&avatar, t, io.state, &p, &mut io.actions);
                }
            }
        }
    });
    ui.add_space(10.0);

    // Compare picker, filter and order.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        ui.label(w::text(t!("Compare with"), 13.0, t.text_dim));
        let current = friend.map(|f| io.state.persona(f).name).unwrap_or_else(|| t!("Nobody").to_string());
        let mut pick: Option<Option<SteamId>> = None;
        egui::ComboBox::from_id_salt(("ach-compare", app)).selected_text(current).width(0.0).show_ui(ui, |ui| {
            if ui.selectable_label(friend.is_none(), t!("Nobody")).clicked() {
                pick = Some(None);
            }
            for p in io.state.friend_list() {
                let choice = ui.selectable_label(friend == Some(p.steam_id), &p.name);
                crate::friend_game::context_menu(&choice, t, io.state, &p, &mut io.actions);
                if choice.clicked() {
                    pick = Some(Some(p.steam_id));
                }
            }
        });
        if let Some(f) = pick {
            if io.overlay {
                // Stay in this window: swap the view in place.
                if let Some(last) = hv.stack.last_mut() {
                    *last = View::Achievements { app, friend: f };
                }
            } else {
                io.go(View::Achievements { app, friend: f });
            }
        }
        w::segmented_buttons(ui, t, &mut hv.ach_filter, &[(0, &t!("All")), (1, &t!("Unlocked")), (2, &t!("Locked"))]);
        w::segmented_buttons(ui, t, &mut hv.ach_sort, &[(0, &t!("Default order")), (1, &t!("Recently unlocked")), (2, &t!("Rarest first"))]);
    });
    ui.add_space(10.0);

    let mut list: Vec<&Achievement> = mine
        .iter()
        .filter(|a| match hv.ach_filter {
            1 => a.unlocked,
            2 => !a.unlocked,
            _ => true,
        })
        .collect();
    match hv.ach_sort {
        1 => list.sort_by(|a, b| b.unlocked.cmp(&a.unlocked).then(b.unlock_time.cmp(&a.unlock_time))),
        2 => list.sort_by(|a, b| a.global_percent.total_cmp(&b.global_percent)),
        _ => {}
    }
    if list.is_empty() {
        ui.label(w::text(t!("Nothing to show with this filter."), 13.0, t.text_faint));
        return;
    }
    let styles = AchievementRowStyles::new(ui);
    for a in list {
        let other = match &theirs {
            Some(Ok(map)) => map.get(&key(a)).copied(),
            _ => None,
        };
        row(ui, t, &styles, a, other, friend.is_some());
        ui.add_space(4.0);
    }
}

/// Achievements are matched by their picture (names are translated alike).
fn key(a: &Achievement) -> (&str, &str) {
    (&a.icon, &a.name)
}

fn summary(ui: &mut Ui, t: &Theme, avatar: &str, who: &str, done: usize, all: usize) -> egui::Response {
    ui.horizontal(|ui| {
        let avatar = w::avatar(ui, t, avatar, 34.0, None);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let pct = if all == 0 { 0 } else { done * 100 / all };
            egui::containers::Sides::new().shrink_left().wrap().show(
                ui,
                |ui| ui.label(w::text_semibold(who, 13.5, t.text)),
                |ui| ui.label(w::text(t!("{done} of {all} ({pct}%)", done = done, all = all, pct = pct), 12.5, t.text_dim)),
            );
            w::progress(ui, t, if all == 0 { 0.0 } else { done as f32 / all as f32 }, ui.available_width());
        });
        avatar
    }).inner
}

struct AchievementRowStyles {
    text: Arc<Style>,
    rarity: Arc<Style>,
}

impl AchievementRowStyles {
    fn new(ui: &Ui) -> Self {
        let mut text = (**ui.style()).clone();
        text.spacing.item_spacing.y = 3.0;
        let mut rarity = text.clone();
        rarity.spacing.interact_size.y = 0.0;
        Self { text: Arc::new(text), rarity: Arc::new(rarity) }
    }
}

fn row(ui: &mut Ui, t: &Theme, styles: &AchievementRowStyles, a: &Achievement, other: Option<&Achievement>, compare: bool) {
    let mut frame = egui::Frame::new()
        .inner_margin(Margin::same(8))
        .corner_radius(t.corner_small())
        .begin(ui);
    let content = &mut frame.content_ui;
    let gap = content.spacing().item_spacing.x;
    let layout = w::ReflowColumns::new(content, ("achievement columns", key(a)), gap, 0.0).with_stack_gap(0.0);
    layout.show_visible(content, achievement_columns(t, styles, a, other, compare, layout.is_stacked()));
    let response = frame.allocate_space(ui);
    frame.frame.fill = if response.hovered() { t.surface_hover } else { t.surface };
    frame.paint(ui);
}

fn achievement_columns<'a>(
    t: &'a Theme, styles: &'a AchievementRowStyles, a: &'a Achievement, other: Option<&'a Achievement>, compare: bool, stacked: bool,
) -> impl FnMut(&mut Ui, w::Column) + 'a {
    let secret = a.hidden && !a.unlocked && !other.is_some_and(|o| o.unlocked);
    move |ui, column| match column {
        w::Column::Main { width } => {
            let rarity = t!("{pct}% of players", pct = format!("{:.1}", a.global_percent));
            achievement_description(ui, t, styles, a, secret, &rarity, width);
        }
        w::Column::Side => {
            let mine = status(t, Some(a), !secret);
            let theirs = compare.then(|| status(t, other, !secret));
            achievement_status(ui, t, &styles.text, &mine, theirs.as_ref(), stacked);
        }
    }
}

fn achievement_description(ui: &mut Ui, t: &Theme, styles: &AchievementRowStyles, a: &Achievement, secret: bool, rarity: &str, width: f32) {
    let bounds = ui.available_rect_before_wrap();
    let icon_rect = Rect::from_min_size(bounds.min, vec2(56.0, 56.0));
    let icon = if a.unlocked || a.icon_gray.is_empty() { &a.icon } else { &a.icon_gray };
    if !ui.is_sizing_pass() && ui.is_rect_visible(icon_rect) {
        w::image_or_skeleton(ui, t, icon_rect, icon, CornerRadius::same(4));
    }
    let text_left = icon_rect.right() + ui.spacing().item_spacing.x;
    let text_bounds = bounds.with_min_x(text_left).with_max_x(bounds.right().max(text_left));
    let mut description = ui.new_child(
        UiBuilder::new().max_rect(text_bounds).layout(Layout::top_down(Align::Min)).style(styles.text.clone()),
    );
    let width = (bounds.left() + width - text_left).max(0.0);
    draw_description(&mut description, t, styles, a, secret, rarity, width);
    ui.advance_cursor_after_rect(icon_rect | description.min_rect());
}

fn draw_description(ui: &mut Ui, t: &Theme, styles: &AchievementRowStyles, a: &Achievement, secret: bool, rarity: &str, width: f32) {
    let name = if secret { t!("Hidden achievement") } else { &a.name };
    let desc = if secret { t!("Details are revealed once unlocked.") } else { &a.description };
    let color = if a.unlocked { t.text } else { t.text_dim };
    paint_label(ui, name, w::font_semibold(14.0), color, ui.available_width());
    paint_label(ui, desc, w::font(12.0), t.text_faint, ui.available_width());
    ui.set_style(styles.rarity.clone());
    ui.horizontal_wrapped(|ui| {
        paint_label(ui, rarity, w::font(11.0), t.text_faint, ui.available_width());
        // The bar fills remaining space without contributing a minimum column width.
        let (_, rect) = ui.allocate_space(vec2(0.0, 6.0));
        let width = (ui.max_rect().left() + width - rect.left()).clamp(0.0, 220.0);
        w::paint_progress(ui, t, a.global_percent / 100.0, rect.with_max_x(rect.left() + width));
    });
}

fn paint_label(ui: &mut Ui, label: &str, font: FontId, color: Color32, wrap_width: f32) {
    let align = ui.layout().horizontal_placement();
    let mut job = egui::text::LayoutJob::simple(label.to_owned(), font, color, wrap_width);
    job.halign = align;
    let galley = ui.painter().layout_job(job);
    let (_, rect) = ui.allocate_space(galley.size());
    if ui.is_rect_visible(rect) {
        ui.painter().galley(Align2([align, Align::Min]).pos_in_rect(&rect), galley, color);
    }
}

struct AchievementStatus {
    icon: &'static str,
    label: Cow<'static, str>,
    color: egui::Color32,
    progress: Option<AchievementProgress>,
}

fn status(t: &Theme, achievement: Option<&Achievement>, reveal: bool) -> AchievementStatus {
    let progress = achievement.filter(|a| reveal && !a.unlocked).and_then(|a| a.progress);
    let (icon, label, color) = match achievement {
        Some(a) if a.unlocked && a.unlock_time > 0 => (
            icons::CHECK,
            t!("Unlocked {date}", date = ui::date(a.unlock_time)).into(),
            t.in_game,
        ),
        Some(a) if a.unlocked => (icons::CHECK, t!("Unlocked").into(), t.in_game),
        Some(_) => {
            let label = progress.map_or_else(|| t!("Locked").into(), |p| p.label().into());
            (icons::LOCK_SIMPLE, label, t.text_faint)
        }
        None => (icons::LOCK_SIMPLE, "—".into(), t.text_faint),
    };
    AchievementStatus { icon, label, color, progress }
}

fn achievement_status(ui: &mut Ui, t: &Theme, style: &Arc<Style>, mine: &AchievementStatus, theirs: Option<&AchievementStatus>, stacked: bool) {
    let draw = |ui: &mut Ui, status: &AchievementStatus| {
        ui.set_style(style.clone());
        if stacked { status_line(ui, status) } else { status_column(ui, status) }
        if let Some(progress) = status.progress {
            w::progress(ui, t, progress.fraction(), ui.available_width().min(90.0));
        }
    };
    let Some(theirs) = theirs else {
        draw(ui, mine);
        return;
    };
    ui.with_layout(Layout::right_to_left(Align::Min).with_main_wrap(true), |ui| {
        w::flow_group(ui, "their status", |ui| draw(ui, theirs));
        w::flow_group(ui, "my status", |ui| draw(ui, mine));
    });
}

fn status_line(ui: &mut Ui, status: &AchievementStatus) {
    let gap = ui.spacing().item_spacing.x;
    let p = ui.painter();
    let icon = p.layout_no_wrap(status.icon.to_string(), w::font(15.0), status.color);
    let width = (ui.available_width() - icon.size().x - gap).max(0.0);
    let label = p.layout(status.label.to_string(), w::font(11.5), status.color, width);
    let size = vec2(icon.size().x + gap + label.size().x, icon.size().y.max(label.size().y));
    let (_, rect) = ui.allocate_space(size);
    let p = ui.painter();
    let icon_pos = Align2::LEFT_CENTER.align_size_within_rect(icon.size(), rect).min;
    let label_pos = Align2::RIGHT_CENTER.align_size_within_rect(label.size(), rect).min;
    p.galley(icon_pos, icon, status.color);
    p.galley(label_pos, label, status.color);
}

fn status_column(ui: &mut Ui, status: &AchievementStatus) {
    paint_label(ui, status.icon, w::font(15.0), status.color, f32::INFINITY);
    paint_label(ui, &status.label, w::font(11.5), status.color, ui.available_width());
}

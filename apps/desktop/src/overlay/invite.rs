//! The game's "Invite friends" button: a list of friends to invite to what
//! the game asked for (its lobby, or its connect string), one click each.

use super::{STRIP, Win, ov_window};
use crate::app::SteamApp;
use crate::shell::Invite;
use egui::{Align, Layout, Ui, pos2, vec2};
use extensions::Action;
use i18n::t;
use model::{AppId, Persona, PersonaState, SteamId, art};
use std::collections::BTreeSet;
use ui::{Theme, icons, widgets as w};

/// An open invite list: what it invites to, and who was already invited.
pub(crate) struct InviteList {
    pub invite: Invite,
    pub sent: BTreeSet<SteamId>,
    pub search: String,
}

/// What a game's invite request invites to. `dialog` and `target` are what
/// the game sent: `invite` with its lobby, or `invite_connect` with its join
/// string. Without either, the game's own lobby (if it has one) or just the
/// game.
pub(crate) fn invite_for_request(app_id: AppId, dialog: &str, target: &str, state: &client::State) -> Option<Invite> {
    let fallback = || match state.game_lobby.filter(|_| state.playing == Some(app_id)) {
        Some(lobby) => Invite::Lobby(app_id, lobby),
        None => Invite::Play(app_id),
    };
    match dialog {
        "invite" => Some(target.trim().parse::<u64>().ok().filter(|&l| l != 0).map_or_else(fallback, |l| Invite::Lobby(app_id, l))),
        "invite_connect" => Some(match target.trim() {
            "" => fallback(),
            connect => Invite::Game(app_id, connect.to_string()),
        }),
        _ => None,
    }
}

/// Friends worth inviting, best first: in a game, online, then offline.
fn candidates<'a>(state: &'a client::State, search: &str) -> Vec<&'a Persona> {
    let q = search.trim().to_lowercase();
    let mut list: Vec<&Persona> = state.friend_refs().into_iter().filter_map(|(_, p)| p).filter(|p| model::contains_ignore_case(&p.display_name(), &q)).collect();
    list.sort_by_key(|p| (p.state == PersonaState::Offline, !p.in_game(), p.display_name().to_lowercase()));
    list
}

pub(super) fn window(app: &mut SteamApp, ctx: &egui::Context, t: &Theme, actions: &mut Vec<Action>) {
    if app.overlay.invite.is_none() {
        return;
    }
    let screen = ctx.content_rect();
    let pos = pos2(screen.center().x - 200.0, STRIP + 60.0);
    ov_window(app, ctx, t, Win::Invite, &t!("Invite friends"), pos, vec2(400.0, 560.0), |app, ui| {
        let Some(mut list) = app.overlay.invite.take() else { return };
        w::search(ui, t, &mut list.search, &t!("Search friends"), ui.available_width());
        ui.add_space(8.0);
        let mut chosen = None;
        egui::ScrollArea::vertical().id_salt("ov-invite-list").auto_shrink([false, false]).show(ui, |ui| {
            for p in candidates(&app.state, &list.search) {
                if row(ui, t, &app.state, p, list.sent.contains(&p.steam_id)) {
                    chosen = Some(p.clone());
                }
            }
        });
        if let Some(friend) = chosen {
            crate::shell::send_invite(app, &friend, list.invite.clone(), actions);
            list.sent.insert(friend.steam_id);
        }
        app.overlay.invite = Some(list);
    });
    if !app.overlay.win(Win::Invite).open {
        app.overlay.invite = None;
    }
}

/// One friend with an Invite button; `true` when it was clicked.
fn row(ui: &mut Ui, t: &Theme, state: &client::State, p: &Persona, sent: bool) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        w::avatar(ui, t, &art::avatar(p.avatar_hash.as_deref()), 32.0, Some(crate::shell::status_color(t, p)));
        // The button first, so a long status line is cut before it.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if sent {
                ui.label(w::text(format!("{}  {}", icons::CHECK, t!("Invited")), 12.5, t.text_dim));
            } else {
                clicked = w::button(ui, t, Some(icons::USER_PLUS), t!("Invite"), w::Kind::Secondary, w::Size::Sm).clicked();
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add(egui::Label::new(w::text_medium(p.display_name(), 13.5, t.text)).truncate());
                let status = crate::shell::status_text(state, p);
                ui.add(egui::Label::new(w::text(status, 11.5, crate::shell::status_color(t, p))).truncate());
            });
        });
    });
    ui.add_space(4.0);
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: AppId = 5037200;

    #[test]
    fn a_games_invite_request_invites_to_what_it_asked_for() {
        let state = client::State::default();
        assert_eq!(invite_for_request(GAME, "invite", "109775241", &state), Some(Invite::Lobby(GAME, 109775241)));
        assert_eq!(invite_for_request(GAME, "invite_connect", "+connect 1.2.3.4", &state), Some(Invite::Game(GAME, "+connect 1.2.3.4".into())));
        assert_eq!(invite_for_request(GAME, "friends", "", &state), None);
    }

    #[test]
    fn without_a_lobby_the_invite_is_to_the_games_own_lobby_or_the_game() {
        let mut state = client::State { playing: Some(GAME), ..Default::default() };
        assert_eq!(invite_for_request(GAME, "invite", "0", &state), Some(Invite::Play(GAME)));
        state.game_lobby = Some(42);
        assert_eq!(invite_for_request(GAME, "invite", "0", &state), Some(Invite::Lobby(GAME, 42)));
    }
}

//! A friend's game in their menu, like Steam's: join them in it, or start it
//! yourself.

use extensions::{Action, Ctx};
use egui::{Response, Ui};
use i18n::t;
use model::{AppId, Persona, SteamId};
use ui::{Theme, icons, widgets as w};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GameItem {
    /// Their game says how to join: these launch arguments.
    Join(String),
    /// Their game says it can be joined but hasn't said how yet.
    JoinWhenReady,
    /// Start the game (you own it and it isn't the one you're playing).
    Launch,
}

/// What a friend's menu offers for the game they're in.
pub(crate) fn game_items(state: &client::State, persona: &Persona) -> Vec<GameItem> {
    let Some(game) = persona.game_app_id.filter(|_| persona.in_game()) else { return Vec::new() };
    let mut items = Vec::new();
    match persona.join_args() {
        Some(connect) => items.push(GameItem::Join(connect)),
        None if persona.joinable => items.push(GameItem::JoinWhenReady),
        None => {}
    }
    let owned = state.apps.as_ref().is_some_and(|apps| apps.contains_key(&game));
    if owned && state.playing != Some(game) {
        items.push(GameItem::Launch);
    }
    items
}

/// The friend's game items in a menu; returns whether one was chosen.
pub fn menu_items(ui: &mut Ui, state: &client::State, persona: &Persona, actions: &mut Vec<Action>) -> bool {
    let Some(app_id) = persona.game_app_id else { return false };
    let mut chosen = false;
    for item in game_items(state, persona) {
        let (label, hint) = match &item {
            GameItem::Join(connect) => (t!("Join game"), Some(connect.clone())),
            GameItem::JoinWhenReady => (t!("Join game"), None),
            GameItem::Launch => (t!("Launch game"), None),
        };
        let mut button = ui.button(format!("{}  {}", icons::PLAY, label));
        if let Some(hint) = hint {
            button = button.on_hover_text(hint);
        }
        if button.clicked() {
            actions.push(action(item, app_id, persona.steam_id));
            chosen = true;
        }
    }
    chosen
}

/// A short friend menu for places that show only a friend's avatar (a game's
/// "Friends playing now"): message, their game, profile.
pub fn avatar_menu(ui: &mut Ui, theme: &Theme, state: &client::State, persona: &Persona, actions: &mut Vec<Action>) {
    ui.label(w::text_semibold(persona.display_name(), 14.0, theme.text));
    if persona.nickname.is_some() && !persona.name.is_empty() {
        ui.label(w::text(&persona.name, 12.0, theme.text_dim));
    }
    ui.separator();
    if ui.button(format!("{}  {}", icons::CHAT, t!("Send a message"))).clicked() {
        actions.push(Action::OpenChat(persona.steam_id));
        ui.close();
    }
    if menu_items(ui, state, persona, actions) {
        ui.close();
    }
    if ui.button(format!("{}  {}", icons::USER_CIRCLE, t!("View profile"))).clicked() {
        actions.push(Action::Navigate { page: "profile".into(), arg: Some(persona.steam_id.to_string()) });
        ui.close();
    }
}

pub fn context_menu(response: &Response, theme: &Theme, state: &client::State, persona: &Persona, actions: &mut Vec<Action>) {
    if persona.steam_id == state.steam_id || state.friends.get(&persona.steam_id) != Some(&model::Relationship::Friend) {
        return;
    }
    response.container_context_menu(|ui| avatar_menu(ui, theme, state, persona, actions));
}

pub fn page_context_menu(response: &Response, theme: &Theme, ctx: &mut Ctx<'_>, persona: &Persona) {
    let mut actions = Vec::new();
    context_menu(response, theme, ctx.state, persona, &mut actions);
    for action in actions {
        ctx.act(action);
    }
}

fn action(item: GameItem, app_id: AppId, friend: SteamId) -> Action {
    match item {
        GameItem::Join(connect) => Action::JoinGame { app_id, connect },
        GameItem::JoinWhenReady => Action::JoinFriendGame(friend),
        GameItem::Launch => Action::JoinGame { app_id, connect: String::new() },
    }
}

/// A join waiting for the friend's game to say how (Steam's "Joining Game").
pub(crate) struct JoinWait {
    pub friend: SteamId,
    pub app_id: AppId,
}

pub(crate) enum JoinStep {
    Wait,
    Join(String),
    Give,
}

/// What a waiting join does now that the friend's persona is `persona`.
pub(crate) fn join_step(wait: &JoinWait, persona: &Persona) -> JoinStep {
    if persona.game_app_id != Some(wait.app_id) || !persona.in_game() {
        return JoinStep::Give;
    }
    match persona.join_args() {
        Some(connect) => JoinStep::Join(connect),
        None => JoinStep::Wait,
    }
}

/// The "Joining Game" dialog; `true` when cancelled.
pub(crate) fn waiting_dialog(ctx: &egui::Context, theme: &Theme, wait: &JoinWait) -> bool {
    let mut cancel = false;
    let modal = w::modal(ctx, egui::Id::new(("join-wait", wait.friend))).show(ctx, |ui| {
        ui.set_width(340.0);
        ui.label(w::text_bold(t!("Joining game"), 18.0, theme.text));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(w::text(t!("Waiting for connection information…"), 13.0, theme.text_dim));
        });
        ui.add_space(10.0);
        cancel = w::button(ui, theme, None, t!("Cancel"), w::Kind::Secondary, w::Size::Md).clicked();
    });
    cancel || modal.should_close()
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::OwnedApp;

    const GAME: AppId = 5037200;

    fn state(owned: bool, playing: Option<AppId>) -> client::State {
        let apps = owned.then(|| [(GAME, OwnedApp { app_id: GAME, ..Default::default() })].into_iter().collect());
        client::State { apps, playing, ..Default::default() }
    }

    fn friend(joinable: bool, lobby: Option<u64>) -> Persona {
        Persona { steam_id: 7, game_app_id: Some(GAME), joinable, lobby, ..Default::default() }
    }

    #[test]
    fn a_game_you_own_can_be_launched_from_a_friends_menu() {
        assert_eq!(game_items(&state(true, None), &friend(false, None)), [GameItem::Launch]);
    }

    #[test]
    fn the_game_youre_already_playing_isnt_offered_again() {
        assert_eq!(game_items(&state(true, Some(GAME)), &friend(false, Some(42))), [GameItem::Join("+connect_lobby 42".into())]);
    }

    #[test]
    fn a_joinable_game_without_a_connect_string_waits_for_one() {
        assert_eq!(game_items(&state(false, None), &friend(true, None)), [GameItem::JoinWhenReady]);
        let wait = JoinWait { friend: 7, app_id: GAME };
        assert!(matches!(join_step(&wait, &friend(true, None)), JoinStep::Wait));
        assert!(matches!(join_step(&wait, &friend(true, Some(42))), JoinStep::Join(c) if c == "+connect_lobby 42"));
        assert!(matches!(join_step(&wait, &Persona { steam_id: 7, ..Default::default() }), JoinStep::Give));
    }

    #[test]
    fn a_friend_not_in_a_game_offers_nothing() {
        assert!(game_items(&state(true, None), &Persona { steam_id: 7, ..Default::default() }).is_empty());
    }
}

#[cfg(test)]
mod click_tests {
    use super::*;

    /// Clicks the one item a friend's menu draws; returns what it did.
    fn click_only_item(state: &client::State, persona: &Persona) -> Vec<Action> {
        let ctx = egui::Context::default();
        let mut actions = Vec::new();
        let mut at = None;
        for step in 0..4 {
            let events = match (at, step) {
                (Some(pos), 1) => vec![egui::Event::PointerMoved(pos)],
                (Some(pos), 2 | 3) => vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: step == 2, modifiers: egui::Modifiers::NONE }],
                _ => Vec::new(),
            };
            let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let item = ui.scope(|ui| menu_items(ui, state, persona, &mut actions));
                    at = at.or_else(|| item.response.rect.is_positive().then(|| item.response.rect.center()));
                });
            });
            out.textures_delta.clear();
        }
        actions
    }

    #[test]
    fn launch_game_starts_the_friends_game_without_joining() {
        let state = client::State {
            apps: Some([(5037200, model::OwnedApp { app_id: 5037200, ..Default::default() })].into_iter().collect()),
            ..Default::default()
        };
        let friend = Persona { steam_id: 7, game_app_id: Some(5037200), ..Default::default() };
        let actions = click_only_item(&state, &friend);
        assert!(matches!(actions.as_slice(), [Action::JoinGame { app_id: 5037200, connect }] if connect.is_empty()), "{actions:?}");
    }

    #[test]
    fn join_game_waits_when_the_game_hasnt_said_how() {
        let friend = Persona { steam_id: 7, game_app_id: Some(5037200), joinable: true, ..Default::default() };
        let actions = click_only_item(&client::State::default(), &friend);
        assert!(matches!(actions.as_slice(), [Action::JoinFriendGame(7)]), "{actions:?}");
    }
}

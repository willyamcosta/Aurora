use model::AppId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum GameDisplayServer {
    #[default]
    XWayland,
    NativeWayland,
}

static GAME_DISPLAY_SERVERS: Mutex<BTreeMap<AppId, GameDisplayServer>> = Mutex::new(BTreeMap::new());

pub fn game_display_server(app_id: AppId) -> GameDisplayServer {
    GAME_DISPLAY_SERVERS.lock().unwrap().get(&app_id).copied().unwrap_or_default()
}

pub fn set_game_display_server(app_id: AppId, choice: GameDisplayServer) {
    let mut choices = GAME_DISPLAY_SERVERS.lock().unwrap();
    let changed = match choice {
        GameDisplayServer::XWayland => choices.remove(&app_id).is_some(),
        GameDisplayServer::NativeWayland => choices.insert(app_id, choice) != Some(choice),
    };
    drop(choices);
    if changed {
        crate::preferences_changed();
    }
}

pub fn game_display_servers() -> BTreeMap<AppId, GameDisplayServer> {
    GAME_DISPLAY_SERVERS.lock().unwrap().clone()
}

pub fn set_game_display_servers(choices: BTreeMap<AppId, GameDisplayServer>) {
    *GAME_DISPLAY_SERVERS.lock().unwrap() = choices;
}

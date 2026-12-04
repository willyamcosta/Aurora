//! Built-in extensions. Every page in the app lives here and uses the same
//! public API as third-party extensions. To add your own, write a type that
//! implements `extensions::Extension` and register it below. For scripts that
//! users install themselves, see the `plugins` crate.

pub mod community;
pub mod community_home;
mod chat_image_picker;
pub mod chat_render;
pub mod group_chat;
pub(crate) mod downloads;
pub mod hub;
pub mod inventory;
pub mod library;
mod plugins;
mod screenshots;
mod servers;
mod support;
pub(crate) mod profile;
mod reviews;
pub mod settings;
mod settings_account;
mod settings_controller;
mod storage_ui;
pub mod store;
mod workshop;

use extensions::Registry;

pub fn registry(
    rt: tokio::runtime::Handle,
    ctx: egui::Context,
    flags: settings::SharedFlags,
    themes: crate::app::SharedThemeManager,
    library_layout: crate::app::SharedLibraryLayout,
) -> Registry {
    let mut r = Registry::default();
    r.register(store::Store::new(rt.clone(), ctx.clone()));
    r.register(library::Library::new(rt.clone(), ctx.clone(), flags.clone(), library_layout));
    r.register(community_home::CommunityHome::new(rt.clone(), ctx.clone()));
    r.register(community::Community::default());
    r.register(profile::Profile::new(flags.clone()));
    r.register(downloads::Downloads::new(flags.clone()));
    r.register(workshop::Workshop::default());
    r.register(hub::Hub::default());
    r.register(inventory::Inventory::default());
    r.register(screenshots::Screenshots::new(rt.clone(), ctx.clone()));
    r.register(servers::Servers::default());
    r.register(support::Support::default());
    r.register(plugins::Plugins::new());
    r.register(settings::Settings::new(flags, themes));
    r
}

/// One row of the library: owned and/or installed.
pub struct Entry<'a> {
    pub app_id: model::AppId,
    pub name: &'a str,
    pub installed: Option<&'a model::InstalledGame>,
    pub owned: Option<&'a model::OwnedApp>,
}

impl Entry<'_> {
    /// Like Steam, the library lists games and demos, not tools, servers,
    /// SDKs or soundtracks. Apps without app info (e.g. not owned) count.
    pub fn is_game(&self) -> bool {
        self.owned.is_none_or(|o| is_game_kind(&o.kind))
    }
}

/// App types the library shows by default. Unknown types count as games.
fn is_game_kind(kind: &str) -> bool {
    matches!(kind, "game" | "demo" | "")
}

/// Merge owned apps (from Steam) with games found on disk.
pub fn entries<'a>(state: &'a client::State, local: &'a local::LocalState) -> Vec<Entry<'a>> {
    let mut installed: std::collections::HashMap<_, _> = local.games.iter().map(|g| (g.app_id, g)).collect();
    let mut out = Vec::with_capacity(state.apps.as_ref().map_or(0, |apps| apps.len()) + installed.len());
    if let Some(apps) = &state.apps {
        for a in apps.values() {
            let on_disk = installed.remove(&a.app_id);
            // DLC with its own appmanifest must not come back below as an
            // unowned game.
            if !a.is_dlc() {
                out.push(Entry { app_id: a.app_id, name: &a.name, installed: on_disk, owned: Some(a) });
            }
        }
    }
    for g in &local.games {
        if installed.remove(&g.app_id).is_some() {
            out.push(Entry { app_id: g.app_id, name: &g.name, installed: Some(g), owned: None });
        }
    }
    out
}

/// Installed games, as the library, Big Picture and Downloads count them.
pub fn installed_games<'a>(state: &'a client::State, local: &'a local::LocalState) -> Vec<&'a model::InstalledGame> {
    entries(state, local).into_iter().filter(Entry::is_game).filter_map(|e| e.installed).collect()
}

/// What's installed, in one library folder or in all of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InstallSummary {
    /// Counted like [`installed_games`].
    pub games: usize,
    /// Every installed app: tools and soundtracks take space too.
    pub bytes: u64,
}

pub fn install_summary(state: &client::State, local: &local::LocalState, library: Option<&std::path::Path>) -> InstallSummary {
    let in_library = |g: &&model::InstalledGame| library.is_none_or(|lib| g.library == lib);
    InstallSummary {
        games: installed_games(state, local).into_iter().filter(in_library).count(),
        bytes: local.games.iter().filter(in_library).map(|g| g.size_on_disk).sum(),
    }
}

/// The games whose page data (store details, news…) is kept in memory: the
/// most recently shown ones. Older games' data is dropped; it comes back
/// from the disk cache (`store::disk`) when the game is shown again.
pub(crate) struct RecentApps {
    order: std::collections::VecDeque<model::AppId>,
    cap: usize,
}

impl Default for RecentApps {
    fn default() -> Self {
        Self::new(16)
    }
}

impl RecentApps {
    /// `cap` must be above the number of games one screen shows at once.
    pub fn new(cap: usize) -> Self {
        Self { order: Default::default(), cap }
    }

    /// Mark `id` as just shown; returns the game to forget, if any.
    pub fn touch(&mut self, id: model::AppId) -> Option<model::AppId> {
        if self.order.back() == Some(&id) {
            return None;
        }
        self.order.retain(|x| *x != id);
        self.order.push_back(id);
        if self.order.len() > self.cap { self.order.pop_front() } else { None }
    }

    pub fn clear(&mut self) {
        self.order.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::{InstallState, InstalledGame, OwnedApp};

    fn owned(app_id: model::AppId, kind: &str) -> OwnedApp {
        OwnedApp { app_id, name: format!("app {app_id}"), kind: kind.into(), ..OwnedApp::default() }
    }

    fn on_disk(app_id: model::AppId, state: InstallState) -> InstalledGame {
        InstalledGame {
            app_id,
            name: format!("app {app_id}"),
            install_dir: Default::default(),
            library: Default::default(),
            size_on_disk: 1,
            last_updated: None,
            last_update_bytes: None,
            last_played: None,
            playtime_minutes: None,
            state,
        }
    }

    #[test]
    fn installed_games_skip_tools_soundtracks_and_dlc() {
        let apps = [
            owned(10, "game"),
            owned(11, "game"),
            owned(12, "demo"),
            owned(13, "game"),
            owned(20, "tool"),
            owned(21, "music"),
            owned(22, "dlc"),
        ];
        let state = client::State { apps: Some(apps.into_iter().map(|a| (a.app_id, a)).collect()), ..client::State::default() };
        let local = local::LocalState {
            games: vec![
                on_disk(10, InstallState::Installed),
                on_disk(11, InstallState::UpdateRequired),
                on_disk(12, InstallState::Downloading),
                on_disk(20, InstallState::Installed),
                on_disk(21, InstallState::Installed),
                on_disk(22, InstallState::Installed),
                on_disk(30, InstallState::Installed),
            ],
            ..local::LocalState::default()
        };
        let mut ids: Vec<_> = installed_games(&state, &local).iter().map(|g| g.app_id).collect();
        ids.sort_unstable();
        assert_eq!(ids, [10, 11, 12, 30]);
    }

    #[test]
    fn install_summary_counts_games_but_sizes_everything() {
        let state = client::State { apps: Some([owned(10, "game"), owned(21, "music")].into_iter().map(|a| (a.app_id, a)).collect()), ..client::State::default() };
        let in_lib = |app_id, lib: &str, size| InstalledGame { library: lib.into(), size_on_disk: size, ..on_disk(app_id, InstallState::Installed) };
        let local = local::LocalState { games: vec![in_lib(10, "a", 100), in_lib(21, "a", 10), in_lib(30, "b", 1)], ..local::LocalState::default() };
        assert_eq!(install_summary(&state, &local, Some("a".as_ref())), InstallSummary { games: 1, bytes: 110 });
        assert_eq!(install_summary(&state, &local, None), InstallSummary { games: 2, bytes: 111 });
    }
}

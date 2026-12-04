//! Which of a game's launch options Play starts: Steam's "Selected Launch
//! Option" per game, or the one the player picked when asked.

use model::{AppId, LaunchOption, OwnedApp};
use std::collections::BTreeMap;
use std::sync::Mutex;

/// The option the player selected for each game (index into its launch options).
static SELECTED: Mutex<BTreeMap<AppId, usize>> = Mutex::new(BTreeMap::new());
/// The option picked when asked, for the run that is starting.
static THIS_RUN: Mutex<BTreeMap<AppId, usize>> = Mutex::new(BTreeMap::new());

/// The game's selected option; `None` asks when it starts (with a choice).
pub fn selected_launch(app: AppId) -> Option<usize> {
    SELECTED.lock().unwrap().get(&app).copied()
}

pub fn set_selected_launch(app: AppId, entry: Option<usize>) {
    let mut map = SELECTED.lock().unwrap();
    let changed = match entry {
        Some(i) => map.insert(app, i) != Some(i),
        None => map.remove(&app).is_some(),
    };
    drop(map);
    if changed {
        crate::preferences_changed();
    }
}

/// Every game's selected option (saved with the preferences).
pub fn selected_launches() -> BTreeMap<AppId, usize> {
    SELECTED.lock().unwrap().clone()
}

pub fn set_selected_launches(map: BTreeMap<AppId, usize>) {
    *SELECTED.lock().unwrap() = map;
}

/// Remember the option picked for the run that is starting (none: the selected one).
pub(crate) fn start_run_with(app: AppId, entry: Option<usize>) {
    let mut map = THIS_RUN.lock().unwrap();
    match entry {
        Some(i) => map.insert(app, i),
        None => map.remove(&app),
    };
}

/// The option a launch of `app` starts, if the player chose one.
pub(crate) fn wanted(app: AppId) -> Option<usize> {
    THIS_RUN.lock().unwrap().get(&app).copied().or_else(|| selected_launch(app))
}

/// The options Play can offer among the build `in_build` (Linux or Windows):
/// ones with a program, not meant for a beta branch, in Steam's order.
pub(crate) fn offered(app: &OwnedApp, in_build: impl Fn(&LaunchOption) -> bool) -> Vec<usize> {
    app.launch
        .iter()
        .enumerate()
        .filter(|(_, o)| !o.executable.is_empty() && o.beta_key.is_empty() && in_build(o))
        .map(|(i, _)| i)
        .collect()
}

/// The option to start among `in_build`: the wanted one if it's offered, else
/// the first offered, else the build's first option with a program.
pub(crate) fn pick(app: &OwnedApp, in_build: impl Fn(&LaunchOption) -> bool, wanted: Option<usize>) -> Option<&LaunchOption> {
    let offered = offered(app, &in_build);
    let index = wanted.filter(|i| offered.contains(i)).or_else(|| offered.first().copied());
    index
        .map(|i| &app.launch[i])
        .or_else(|| app.launch.iter().find(|o| !o.executable.is_empty() && in_build(o)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(exe: &str, description: &str, beta_key: &str) -> LaunchOption {
        LaunchOption {
            executable: exe.into(),
            description: description.into(),
            os_list: "windows".into(),
            beta_key: beta_key.into(),
            ..Default::default()
        }
    }

    /// Like a game offering several renderers, plus developer entries.
    fn renderers() -> OwnedApp {
        OwnedApp {
            launch: vec![
                option("Game.exe", "using Vulkan", ""),
                option("Game.exe", "using DirectX 12", ""),
                option("Game.console.exe", "with console", "dev"),
                option("Game.exe", "using OpenGL", ""),
                option("", "broken", ""),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn beta_only_and_programless_options_are_not_offered() {
        assert_eq!(offered(&renderers(), |_| true), vec![0, 1, 3]);
    }

    #[test]
    fn the_wanted_option_starts_when_offered_else_the_first() {
        let app = renderers();
        assert_eq!(pick(&app, |_| true, Some(3)).unwrap().description, "using OpenGL");
        assert_eq!(pick(&app, |_| true, Some(2)).unwrap().description, "using Vulkan");
        assert_eq!(pick(&app, |_| true, None).unwrap().description, "using Vulkan");
    }

    #[test]
    fn an_option_outside_the_build_that_runs_is_ignored() {
        let mut app = renderers();
        app.launch.push(LaunchOption { executable: "game.sh".into(), os_list: "linux".into(), ..Default::default() });
        let windows = |o: &LaunchOption| o.os_list == "windows";
        assert_eq!(pick(&app, windows, Some(5)).unwrap().description, "using Vulkan");
    }

    #[test]
    fn a_choice_for_this_run_wins_over_the_selected_option() {
        const APP: AppId = 4_000_001;
        set_selected_launch(APP, Some(1));
        start_run_with(APP, Some(3));
        assert_eq!(wanted(APP), Some(3));
        start_run_with(APP, None);
        assert_eq!(wanted(APP), Some(1));
        set_selected_launch(APP, None);
        assert_eq!(wanted(APP), None);
    }
}

//! Which launch option to start, for a game that has several (renderers,
//! launchers): Steam's "Selected Launch Option" and its question on Play.

use egui::Context;
use i18n::t;
use model::{AppId, LaunchOption, OwnedApp};
use std::path::PathBuf;
use ui::{Theme, icons, widgets as w};

/// A launch paused until the player picks one of `choices`.
pub(crate) struct LaunchChoice {
    pub app_id: AppId,
    pub install_dir: PathBuf,
    pub args: client::LaunchArgs,
    /// Indices into the game's launch options.
    pub choices: Vec<usize>,
    /// The one highlighted in the list.
    pub picked: usize,
}

pub(crate) enum Answer {
    Play(usize),
    Cancel,
}

/// A launch option as Steam names it: "Play using Vulkan", or "Play <game>".
pub(crate) fn option_label(option: &LaunchOption, game: &str) -> String {
    match option.description.trim() {
        "" => t!("Play {name}", name = game).to_string(),
        what => t!("Play {what}", what = what).to_string(),
    }
}

/// Labels for `choices` among `app`'s launch options.
pub(crate) fn labels(app: &OwnedApp, choices: &[usize]) -> Vec<String> {
    choices.iter().filter_map(|&i| app.launch.get(i)).map(|o| option_label(o, &app.name)).collect()
}

/// Ask which option to start; `Some` once the player answered.
pub(crate) fn ask(ctx: &Context, theme: &Theme, game: &str, labels: &[String], notice: &mut LaunchChoice) -> Option<Answer> {
    let mut answer = None;
    let modal = w::modal(ctx, egui::Id::unique(("launch-choice", notice.app_id))).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.label(w::text_bold(game, 20.0, theme.text));
        ui.add_space(4.0);
        ui.label(w::text(t!("Choose how to start the game."), 14.0, theme.text_dim));
        ui.add_space(10.0);
        for (row, label) in labels.iter().enumerate() {
            w::radio_value(ui, theme, &mut notice.picked, row, label.as_str());
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if w::button(ui, theme, None, t!("Cancel"), w::Kind::Secondary, w::Size::Md).clicked() {
                answer = Some(Answer::Cancel);
            }
            let play = w::button(ui, theme, Some(icons::PLAY), t!("Play"), w::Kind::Primary, w::Size::Md);
            w::autofocus(&play, true);
            if play.clicked() {
                answer = Some(Answer::Play(notice.choices[notice.picked]));
            }
        });
    });
    if answer.is_none() && modal.should_close() {
        answer = Some(Answer::Cancel);
    }
    answer
}

/// The "Selected launch option" picker for a game's properties; `true` when
/// the player changed it.
pub(crate) fn selected_option_picker(ui: &mut egui::Ui, app: &OwnedApp, choices: &[usize]) -> bool {
    let current = client::selected_launch(app.app_id).filter(|i| choices.contains(i));
    let label_of = |i: Option<usize>| match i.and_then(|i| app.launch.get(i)) {
        Some(o) => option_label(o, &app.name),
        None => t!("Ask when starting game").to_string(),
    };
    let mut picked = current;
    egui::ComboBox::from_id_salt(("launch-option", app.app_id)).selected_text(label_of(current)).width(260.0).show_ui(ui, |ui| {
        ui.selectable_value(&mut picked, None, label_of(None));
        for &i in choices {
            ui.selectable_value(&mut picked, Some(i), label_of(Some(i)));
        }
    });
    if picked == current {
        return false;
    }
    client::set_selected_launch(app.app_id, picked);
    true
}

#[cfg(target_os = "linux")]
pub(crate) fn display_server_picker(ui: &mut egui::Ui, app_id: AppId) {
    use client::GameDisplayServer::{NativeWayland, XWayland};
    let label = |choice| match choice {
        XWayland => t!("XWayland"),
        NativeWayland => t!("Native Wayland when possible"),
    };
    let current = client::game_display_server(app_id);
    let mut picked = current;
    egui::ComboBox::from_id_salt(("display-server", app_id)).selected_text(label(current)).width(260.0).show_ui(ui, |ui| {
        for choice in [XWayland, NativeWayland] {
            ui.selectable_value(&mut picked, choice, label(choice));
        }
    });
    if picked != current {
        client::set_game_display_server(app_id, picked);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> OwnedApp {
        let option = |description: &str| LaunchOption { executable: "Game.exe".into(), description: description.into(), ..Default::default() };
        OwnedApp { name: "Pratfall".into(), launch: vec![option("using Vulkan"), option(""), option("using OpenGL")], ..Default::default() }
    }

    #[test]
    fn options_read_like_steams_launch_menu() {
        assert_eq!(labels(&app(), &[0, 1, 2]), ["Play using Vulkan", "Play Pratfall", "Play using OpenGL"]);
    }
}

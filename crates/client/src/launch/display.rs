use crate::GameDisplayServer;
use std::ffi::OsString;
use std::process::Command;

#[derive(Clone, Copy)]
pub(super) enum GameDisplayRuntime {
    Native,
    Proton,
}

pub(super) fn apply(
    command: &mut Command,
    choice: GameDisplayServer,
    runtime: GameDisplayRuntime,
    session_var: impl Fn(&str) -> Option<OsString>,
) {
    if !has_wayland(session_var) {
        return;
    }
    match (choice, runtime) {
        (GameDisplayServer::NativeWayland, GameDisplayRuntime::Native) => {}
        (GameDisplayServer::NativeWayland, GameDisplayRuntime::Proton) => {
            // GE processes the legacy alias after the documented switch.
            command.env_remove("PROTON_USE_WAYLAND").env("PROTON_ENABLE_WAYLAND", "1");
        }
        (GameDisplayServer::XWayland, runtime) => force_xwayland(command, runtime),
    }
}

fn has_wayland(session_var: impl Fn(&str) -> Option<OsString>) -> bool {
    session_var("XDG_SESSION_TYPE").is_some_and(|kind| kind == "wayland")
        || ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"].iter().any(|name| session_var(name).is_some_and(|value| !value.is_empty()))
}

fn force_xwayland(command: &mut Command, runtime: GameDisplayRuntime) {
    match runtime {
        GameDisplayRuntime::Native => {
            // GLFW can still discover the default Wayland socket without WAYLAND_DISPLAY.
            command.env("XDG_SESSION_TYPE", "x11")
                .env_remove("WAYLAND_DISPLAY").env_remove("WAYLAND_SOCKET")
                .env("SDL_VIDEODRIVER", "x11").env("SDL_VIDEO_DRIVER", "x11")
                .env("GDK_BACKEND", "x11").env("QT_QPA_PLATFORM", "xcb");
        }
        GameDisplayRuntime::Proton => {
            command.env_remove("PROTON_ENABLE_WAYLAND").env_remove("PROTON_USE_WAYLAND")
                .env("WINE_GRAPHICS_DRIVER", "x11");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn configured(
        choice: GameDisplayServer,
        runtime: GameDisplayRuntime,
        session: &[(&str, &str)],
    ) -> BTreeMap<String, Option<String>> {
        let mut command = Command::new("test-game");
        let session = BTreeMap::from_iter(session.iter().copied());
        apply(&mut command, choice, runtime, |name| session.get(name).map(OsString::from));
        command.get_envs().map(|(name, value)| {
            (name.to_str().unwrap().into(), value.map(|value| value.to_str().unwrap().into()))
        }).collect()
    }

    const WAYLAND: &[(&str, &str)] = &[("WAYLAND_DISPLAY", "wayland-1"), ("DISPLAY", ":42")];

    #[test]
    fn x11_sessions_keep_the_inherited_environment_for_either_runtime() {
        let x11 = &[("XDG_SESSION_TYPE", "x11"), ("DISPLAY", ":42"), ("WAYLAND_DISPLAY", "")];
        for choice in [GameDisplayServer::XWayland, GameDisplayServer::NativeWayland] {
            for runtime in [GameDisplayRuntime::Native, GameDisplayRuntime::Proton] {
                assert!(configured(choice, runtime, x11).is_empty());
            }
        }
    }

    #[test]
    fn xwayland_forces_native_toolkits_onto_x11() {
        let native = configured(GameDisplayServer::XWayland, GameDisplayRuntime::Native, WAYLAND);
        assert_eq!(native, BTreeMap::from([
            ("WAYLAND_DISPLAY".into(), None),
            ("WAYLAND_SOCKET".into(), None),
            ("XDG_SESSION_TYPE".into(), Some("x11".into())),
            ("SDL_VIDEODRIVER".into(), Some("x11".into())),
            ("SDL_VIDEO_DRIVER".into(), Some("x11".into())),
            ("GDK_BACKEND".into(), Some("x11".into())),
            ("QT_QPA_PLATFORM".into(), Some("xcb".into())),
        ]));
    }

    #[test]
    fn xwayland_selects_the_wine_x11_driver_and_disables_proton_wayland() {
        let proton = configured(GameDisplayServer::XWayland, GameDisplayRuntime::Proton, WAYLAND);
        assert_eq!(proton, BTreeMap::from([
            ("PROTON_ENABLE_WAYLAND".into(), None),
            ("PROTON_USE_WAYLAND".into(), None),
            ("WINE_GRAPHICS_DRIVER".into(), Some("x11".into())),
        ]));
    }

    #[test]
    fn native_wayland_keeps_native_environment_and_opts_in_for_proton() {
        let choice = GameDisplayServer::NativeWayland;
        assert!(configured(choice, GameDisplayRuntime::Native, WAYLAND).is_empty());
        assert_eq!(configured(choice, GameDisplayRuntime::Proton, WAYLAND), BTreeMap::from([
            ("PROTON_ENABLE_WAYLAND".into(), Some("1".into())),
            ("PROTON_USE_WAYLAND".into(), None),
        ]));
    }

    #[test]
    fn launch_option_assignments_override_the_display_choice_through_a_wrapper() {
        let mut command = Command::new("test-game");
        apply(&mut command, GameDisplayServer::XWayland, GameDisplayRuntime::Native, |name| {
            (name == "WAYLAND_DISPLAY").then(|| OsString::from("wayland-1"))
        });
        let options = super::super::UserOptions::parse("XDG_SESSION_TYPE=wayland SDL_VIDEO_DRIVER=wayland env %command%");
        let wrapped = options.wrap(command);
        let env = wrapped.get_envs().collect::<BTreeMap<_, _>>();
        use std::ffi::OsStr;
        assert_eq!(env.get(OsStr::new("SDL_VIDEO_DRIVER")), Some(&Some(OsStr::new("wayland"))));
        assert_eq!(env.get(OsStr::new("XDG_SESSION_TYPE")), Some(&Some(OsStr::new("wayland"))));
        assert_eq!(env.get(OsStr::new("WAYLAND_DISPLAY")), Some(&None));
    }

    #[test]
    fn wayland_session_and_inherited_socket_are_recognized_without_a_display_name() {
        for session in [&[("WAYLAND_SOCKET", "3")][..], &[("XDG_SESSION_TYPE", "wayland")][..]] {
            let env = configured(GameDisplayServer::XWayland, GameDisplayRuntime::Native, session);
            assert_eq!(env.get("WAYLAND_SOCKET"), Some(&None));
        }
    }
}

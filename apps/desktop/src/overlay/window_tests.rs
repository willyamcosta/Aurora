use super::{Win, content};
use crate::app::SteamApp;
use crate::builtin::{
    group_chat::ChatTarget,
    hub::{HubTab, View},
};
use egui::{Pos2, Sense, Ui, Vec2, vec2};
use model::AppId;
use std::time::Instant;
use ui::Theme;

const PROBE_ENV: &str = "AURORA_OVERLAY_WINDOW_TEST";
const DEMO_GAME: AppId = 1145360;

#[test]
fn overlay_panels_keep_window_size() {
    if std::env::var_os(PROBE_ENV).is_some() {
        check_panels();
        return;
    }

    let probe = std::env::temp_dir().join(format!("aurora-overlay-test-{}", std::process::id()));
    std::fs::create_dir(&probe).unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "--nocapture",
            "--",
            "overlay::window_tests::overlay_panels_keep_window_size",
            "--demo",
            "--no-local",
            "--lang=en",
        ])
        .env(PROBE_ENV, "1")
        .env("XDG_CONFIG_HOME", probe.join("config"))
        .env("XDG_DATA_HOME", probe.join("data"))
        .env("XDG_CACHE_HOME", probe.join("cache"))
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            format!("unix:path={}", probe.join("bus").display()),
        )
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output();
    std::fs::remove_dir_all(probe).unwrap();
    let output = output.unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn check_panels() {
    let mut failures = Vec::new();
    for (theme_name, theme) in [
        ("default", Theme::default()),
        ("Adwaita", Theme::adwaita(false)),
    ] {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = SteamApp::new(&cc, None);
        ctx.loaders().bytes.lock().clear();
        theme.apply(&ctx);
        app.drain_events(&ctx, &mut Vec::new());
        setup_panels(&mut app);
        for win in Win::ALL {
            check_panel(&mut app, &ctx, &theme, theme_name, win, &mut failures);
        }
        open_wide_preview(&mut app);
        check_panel(
            &mut app,
            &ctx,
            &theme,
            theme_name,
            Win::Pages,
            &mut failures,
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn check_panel(
    app: &mut SteamApp,
    ctx: &egui::Context,
    theme: &Theme,
    theme_name: &str,
    win: Win,
    failures: &mut Vec<String>,
) {
    if win == Win::Chat {
        app.overlay.chat_with = Some(ChatTarget::Friend(*app.state.friends.keys().min().unwrap()));
    }
    app.overlay.show_panel(win);
    let sizes = window_sizes(app, ctx, theme, win);
    if sizes[6..]
        .iter()
        .any(|size| (*size - sizes[5]).length() >= 0.5)
    {
        failures.push(format!("{theme_name} {win:?}: {:?}", &sizes[5..]));
    }
    app.overlay.close_panel(win);
}

fn open_wide_preview(app: &mut SteamApp) {
    app.registry.register(WidePreview);
    app.overlay.show_page("wide-preview".into(), None);
}

struct WidePreview;

impl extensions::Extension for WidePreview {
    fn manifest(&self) -> extensions::Manifest {
        extensions::Manifest {
            id: "wide-preview",
            ..extensions::Manifest::DEFAULT
        }
    }

    fn pages(&self) -> Vec<extensions::PageSpec> {
        vec![extensions::PageSpec::new(
            "wide-preview",
            "Layout preview",
            "",
        )]
    }

    fn page(&mut self, _page: &str, ui: &mut Ui, _ctx: &mut extensions::Ctx<'_>) {
        ui.allocate_exact_size(vec2(ui.available_width() + 4.0, 28.0), Sense::hover());
    }
}

fn setup_panels(app: &mut SteamApp) {
    app.overlay.open = true;
    app.overlay.game = Some((DEMO_GAME, Instant::now()));
    for win in Win::ALL {
        app.overlay.close_panel(win);
    }
    app.overlay.community.open(
        View::Hub {
            app: DEMO_GAME,
            tab: HubTab::All,
        },
        true,
    );
    app.overlay.show_page("downloads".into(), None);
    app.overlay.close_panel(Win::Pages);
}

fn window_sizes(app: &mut SteamApp, ctx: &egui::Context, theme: &Theme, win: Win) -> Vec<Vec2> {
    let mut sizes = Vec::new();
    for frame in 0..40 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            time: Some(ctx.input(|i| i.time) + 1.0 / 60.0),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            content(app, ui, theme, &mut Vec::new(), true);
        });
        output.textures_delta.clear();
        let rect = ctx.memory(|m| m.area_rect(egui::Id::unique(("ov-window", win as u8))));
        sizes.push(
            rect.unwrap_or_else(|| panic!("{win:?} missing at frame {frame}"))
                .size(),
        );
    }
    sizes
}

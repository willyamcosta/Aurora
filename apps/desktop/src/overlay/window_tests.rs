mod reflow_issues;

use super::{Win, content, open_store};
use crate::app::SteamApp;
use crate::builtin::{
    group_chat::ChatTarget,
    hub::{HubTab, View},
};
use egui::{Context, Event, Id, LayerId, Order, Pos2, RawInput, Rect, Sense, Ui, Vec2, pos2, vec2};
use model::AppId;
use std::time::Instant;
use ui::Theme;

const PROBE_ENV: &str = "AURORA_OVERLAY_WINDOW_TEST";
const DEMO_GAME: AppId = 1145360;

#[test]
fn overlay_panels_keep_window_size() {
    isolated(
        "overlay::window_tests::overlay_panels_keep_window_size",
        check_panels,
    );
}

#[test]
fn overlay_controls_and_content_fit() {
    isolated(
        "overlay::window_tests::overlay_controls_and_content_fit",
        check_reflow,
    );
}

#[test]
fn achievement_status_stacks_before_the_description_gets_squeezed() {
    isolated(
        "overlay::window_tests::achievement_status_stacks_before_the_description_gets_squeezed",
        check_achievement_status_reflow,
    );
}

fn check_achievement_status_reflow() {
    let theme = Theme::default();
    let mut probe = PanelProbe::new(&theme, Win::Achievements);
    for _ in 0..8 {
        probe.frame(vec![]);
    }
    probe.resize(600.0);
    let wide = probe.frame(vec![]);
    assert!((probe.rect().width() - 600.0).abs() < 1.0);
    let title = text_bounds(&wide, |text| text == "Escaped Tartarus");
    let wide_description = text_bounds(&wide, |text| text.starts_with("Clear Tartarus"));
    let (wide_check, wide_date) = achievement_unlock_bounds(&wide);
    assert!(wide_check.left() > title.right() && wide_check.bottom() <= wide_date.top());

    probe.resize(320.0);
    let narrow = probe.frame(vec![]);
    assert!((probe.rect().width() - 320.0).abs() < 1.0);
    let description = text_bounds(&narrow, |text| text.starts_with("Clear Tartarus"));
    let rarity = text_bounds(&narrow, |text| text == "92.1% of players");
    let (check, date) = achievement_unlock_bounds(&narrow);
    assert!(
        (description.width() - wide_description.width()).abs() < 1.0
            && check.top() >= rarity.bottom()
            && check.top() - rarity.bottom() <= 16.0
            && (check.center().y - date.center().y).abs() < 2.0
            && check.right() <= date.left(),
        "320 px should leave room for the full description and put status below it: \
         wide description {wide_description:?}, narrow {description:?}, rarity {rarity:?}, check {check:?}, date {date:?}"
    );
}

fn achievement_unlock_bounds(shapes: &[egui::epaint::ClippedShape]) -> (Rect, Rect) {
    (
        text_bounds(shapes, |text| text == ui::icons::CHECK),
        text_bounds(shapes, |text| text.starts_with("Unlocked ")),
    )
}

fn isolated(test: &str, check: fn()) {
    if std::env::var_os(PROBE_ENV).is_some() {
        check();
        return;
    }

    let probe = std::env::temp_dir().join(format!(
        "aurora-{}-{}",
        test.rsplit("::").next().unwrap(),
        std::process::id()
    ));
    std::fs::create_dir(&probe).unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "--nocapture",
            "--",
            test,
            "--demo",
            "--no-local",
            "--lang=en",
        ])
        .env(PROBE_ENV, "1")
        .env("STEAM_ROOT", probe.join("steam"))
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
    show_test_panel(app, win);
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

fn show_test_panel(app: &mut SteamApp, win: Win) {
    if win == Win::Invite {
        app.overlay.show_invites(crate::shell::Invite::Play(DEMO_GAME));
    } else {
        app.overlay.show_panel(win);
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

fn check_reflow() {
    let mut failures = Vec::new();
    for (name, theme) in [
        ("default", Theme::default()),
        ("Adwaita", Theme::adwaita(false)),
    ] {
        reflow_issues::check_downloads_content(&theme);
        for win in Win::ALL {
            let mut probe = PanelProbe::new(&theme, win);
            for width in [None, Some(320.0), Some(260.0)] {
                if let Some(width) = width {
                    probe.resize(width);
                }
                probe.check(name, width, &mut failures);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

struct PanelProbe<'a> {
    ctx: Context,
    app: SteamApp,
    theme: &'a Theme,
    layer: LayerId,
    win: Win,
    ui_passes: usize,
    discard_requested: bool,
}

impl<'a> PanelProbe<'a> {
    fn new(theme: &'a Theme, win: Win) -> Self {
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = SteamApp::new(&cc, None);
        theme.apply(&ctx);
        app.drain_events(&ctx, &mut Vec::new());
        setup_panels(&mut app);
        if win == Win::Chat {
            app.overlay.chat_with =
                Some(ChatTarget::Friend(*app.state.friends.keys().min().unwrap()));
        }
        if win == Win::Pages {
            seed_store(&mut app, theme);
            open_store(&mut app, DEMO_GAME);
        }
        show_test_panel(&mut app, win);
        let id = Id::unique(("ov-window", win as u8));
        Self {
            ctx,
            app,
            theme,
            layer: LayerId::new(Order::Middle, id),
            win,
            ui_passes: 0,
            discard_requested: false,
        }
    }

    fn rect(&self) -> Rect {
        self.ctx.memory(|m| m.area_rect(self.layer.id)).unwrap()
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<egui::epaint::ClippedShape> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            time: Some(self.ctx.input(|i| i.time) + 1.0 / 60.0),
            events,
            ..Default::default()
        };
        let mut shapes = Vec::new();
        let mut output = self.ctx.run_ui(input, |ui| {
            content(&mut self.app, ui, self.theme, &mut Vec::new(), true);
            shapes = self.ctx.graphics(|graphics| {
                graphics
                    .get(self.layer)
                    .unwrap()
                    .all_entries()
                    .cloned()
                    .collect()
            });
        });
        output.textures_delta.clear();
        self.ui_passes = output.platform_output.num_completed_passes;
        self.discard_requested = !output.platform_output.request_discard_reasons.is_empty();
        shapes
    }

    fn resize(&mut self, width: f32) {
        let rect = self.rect();
        let edge = pos2(rect.right() - 0.5, rect.center().y);
        let target = edge + vec2(width - rect.width(), 0.0);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(edge)]);
        self.frame(vec![button(edge, true)]);
        self.frame(vec![Event::PointerMoved(target)]);
        self.frame(vec![button(target, false), Event::PointerGone]);
    }

    fn check(&mut self, theme: &str, requested_width: Option<f32>, failures: &mut Vec<String>) {
        let mut worst = (0.0, String::new());
        for n in 0..40 {
            let shapes = self.frame(vec![]);
            if n >= 6 {
                check_paint(&shapes, self.rect(), &mut worst);
            }
            if n == 39 && self.win == Win::Achievements && requested_width.is_none() {
                check_achievements_layout(&shapes, failures);
            }
        }
        let width = self.rect().width();
        if self.ui_passes != 1 || self.discard_requested {
            failures.push(format!(
                "{theme} {:?} at {width:.0} px: {} UI passes or discard after settling",
                self.win, self.ui_passes
            ));
        }
        if requested_width.is_some_and(|requested| (width - requested).abs() >= 1.0) {
            failures.push(format!(
                "{theme} {:?}: expected {requested_width:?}, got {width}",
                self.win
            ));
        }
        if worst.0 > 1.0 {
            failures.push(format!(
                "{theme} {:?} at {width:.0} px: {:.1} px overflow ({})",
                self.win, worst.0, worst.1
            ));
        }
    }
}

fn seed_store(app: &mut SteamApp, theme: &Theme) {
    use crate::builtin::store::{Store, tests::seed_store_page};
    let env = extensions::Env {
        state: &app.state,
        local: &app.local,
        theme,
        zoom: 1.0,
        client: &app.client,
        actions: &mut Vec::new(),
    };
    app.registry
        .with_ext::<Store, _>("store", env, |store, _| seed_store_page(store, DEMO_GAME))
        .unwrap();
}

fn check_paint(shapes: &[egui::epaint::ClippedShape], area: Rect, worst: &mut (f32, String)) {
    let inner = area.shrink(15.0);
    for painted in shapes {
        let bounds = match &painted.shape {
            // Glyph meshes include transparent atlas padding outside the layout box.
            egui::Shape::Text(text) => text.galley.rect.translate(text.pos.to_vec2()),
            shape => shape.visual_bounding_rect(),
        };
        if bounds.top() >= painted.clip_rect.bottom() || bounds.bottom() <= painted.clip_rect.top()
        {
            continue;
        }
        if painted.clip_rect.left() < inner.left() - 2.0
            && painted.clip_rect.right() > inner.right() + 2.0
        {
            continue;
        }
        let overflow = (inner.left() - bounds.left()).max(bounds.right() - inner.right());
        if overflow > worst.0 {
            let item = match &painted.shape {
                egui::Shape::Text(text) => text.galley.text().to_owned(),
                shape => format!("{:?} {bounds:?}", std::mem::discriminant(shape)),
            };
            *worst = (overflow, item);
        }
    }
}

fn check_achievements_layout(shapes: &[egui::epaint::ClippedShape], failures: &mut Vec<String>) {
    let compare = text_bounds(shapes, |text| text == "Compare with")
        .center()
        .y;
    for label in ["Nobody", "All", "Unlocked", "Locked"] {
        let y = text_bounds(shapes, |text| text == label).center().y;
        if (y - compare).abs() > 5.0 {
            failures.push(format!(
                "Achievements at 600 px moved {label} off the filter row"
            ));
        }
    }
    let title = text_bounds(shapes, |text| text == "Escaped Tartarus");
    let status = text_bounds(shapes, |text| text.starts_with("Unlocked "));
    let check = text_bounds(shapes, |text| text == ui::icons::CHECK);
    if status.left() <= title.right()
        || check.left() <= title.right()
        || check.bottom() > status.top()
    {
        failures.push(
            "Achievements at 600 px did not keep the check above the status on the right".into(),
        );
    }
}

fn text_bounds(shapes: &[egui::epaint::ClippedShape], matches: impl Fn(&str) -> bool) -> Rect {
    shapes
        .iter()
        .find_map(|painted| match &painted.shape {
            egui::Shape::Text(text) if matches(text.galley.text()) => {
                Some(text.galley.rect.translate(text.pos.to_vec2()))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected text missing"))
}

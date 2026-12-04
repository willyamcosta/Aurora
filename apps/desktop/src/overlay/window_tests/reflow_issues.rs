use super::{DEMO_GAME, PanelProbe, Theme, Win, check_paint, isolated};
use egui::epaint::ClippedShape;

pub(super) fn check_downloads_content(theme: &Theme) {
    let mut probe = narrow_pages(theme);
    probe.app.overlay.show_page("downloads".into(), None);
    let shapes = settled_shapes(&mut probe);
    let heading = page_heading(&shapes, "Downloads");
    assert_eq!(heading.galley.rows.len(), 1, "Downloads heading breaks the word");
    let mut worst = (0.0, String::new());
    check_paint(&shapes, probe.rect(), &mut worst);
    assert!(worst.0 <= 1.0, "Downloads paints outside the overlay: {worst:?}");
    for label in ["Current speed", "Disk", "Installed", "Libraries"] {
        assert_download_stat(&shapes, label);
    }
}

fn page_heading<'a>(shapes: &'a [ClippedShape], label: &str) -> &'a egui::epaint::TextShape {
    shapes.iter().rev().find_map(|painted| match &painted.shape {
        egui::Shape::Text(text) if text.galley.text() == label => Some(text),
        _ => None,
    }).unwrap_or_else(|| panic!("missing {label} text"))
}

fn assert_download_stat(shapes: &[ClippedShape], label: &str) {
    let stat = shapes.iter().find_map(|painted| match &painted.shape {
        egui::Shape::Text(text) if text.galley.text() == label => Some((painted.clip_rect, text)),
        _ => None,
    }).unwrap_or_else(|| panic!("Downloads stat {label} is outside the painted page"));
    let (clip, text) = stat;
    let bounds = text.galley.rect.translate(text.pos.to_vec2());
    assert_eq!(text.galley.rows.len(), 1, "Downloads stat {label} wraps by character");
    assert!(bounds.right() <= clip.right(), "Downloads stat {label} is clipped");
}

#[test]
fn long_steam_page_tabs_stay_on_one_line() {
    isolated(
        "overlay::window_tests::reflow_issues::long_steam_page_tabs_stay_on_one_line",
        check_steam_tab,
    );
}

fn check_steam_tab() {
    let theme = Theme::default();
    let mut probe = narrow_pages(&theme);
    probe.app.overlay.show_page("hub".into(), Some("292030".into()));
    probe.app.overlay.show_page("store".into(), Some(format!("app:{DEMO_GAME}")));
    let shapes = settled_shapes(&mut probe);
    check_single_line(&shapes, "The Witcher 3: Wild Hunt");
}

#[test]
fn long_store_navigation_tabs_stay_on_one_line() {
    isolated(
        "overlay::window_tests::reflow_issues::long_store_navigation_tabs_stay_on_one_line",
        check_store_tabs,
    );
}

fn check_store_tabs() {
    let theme = Theme::default();
    let mut probe = narrow_pages(&theme);
    let label = "An exceptionally long name for an independent game studio";
    for kind in ["search", "developer", "publisher"] {
        probe.app.overlay.show_page("store".into(), Some(format!("{kind}:{label}")));
        let shapes = settled_shapes(&mut probe);
        let prefix = if kind == "search" { "“An exceptionally long" } else { "An exceptionally long" };
        check_single_line(&shapes, prefix);
    }
}

fn check_single_line(shapes: &[ClippedShape], prefix: &str) {
    let tab = shapes.iter().find_map(|painted| match &painted.shape {
        egui::Shape::Text(text) if text.galley.text().starts_with(prefix) => Some(&text.galley),
        _ => None,
    }).unwrap_or_else(|| panic!("missing tab starting with {prefix}"));
    assert_eq!(tab.rows.len(), 1, "tab {prefix} wrapped inside the control");
    assert!(tab.elided, "the long tab needs an ellipsis");
}

#[test]
fn comparison_statuses_align_their_icons_in_the_stacked_row() {
    isolated(
        "overlay::window_tests::reflow_issues::comparison_statuses_align_their_icons_in_the_stacked_row",
        check_comparison_statuses,
    );
}

fn check_comparison_statuses() {
    let theme = Theme::default();
    let mut probe = PanelProbe::new(&theme, Win::Achievements);
    let friend = *probe.app.state.friends.keys().min().unwrap();
    let own = probe.app.state.achievement_list.get(&DEMO_GAME).unwrap().as_ref().unwrap();
    let mut locked = own[0].clone();
    locked.unlocked = false;
    locked.unlock_time = 0;
    probe.app.state.hub.achievements.insert((friend, DEMO_GAME), Ok(vec![locked]));
    probe.app.overlay.achievements.open(super::View::Achievements { app: DEMO_GAME, friend: Some(friend) }, true);
    settled_shapes(&mut probe);
    probe.resize(320.0);
    let shapes = settled_shapes(&mut probe);
    let rarity = super::text_bounds(&shapes, |text| text == "92.1% of players");
    assert_stacked_status(&shapes, rarity, ui::icons::CHECK, "Unlocked ");
    assert_stacked_status(&shapes, rarity, ui::icons::LOCK_SIMPLE, "Locked");

    let compared = probe.app.state.hub.achievements.get_mut(&(friend, DEMO_GAME)).unwrap().as_mut().unwrap();
    compared[0].progress = model::AchievementProgress::new(37.0, 0.0, 100.0);
    let own = probe.app.state.achievement_list.get_mut(&DEMO_GAME).unwrap().as_mut().unwrap();
    own.iter_mut().find(|achievement| achievement.hidden).unwrap().progress =
        model::AchievementProgress::new(25.0, 0.0, 100.0);
    let shapes = settled_shapes(&mut probe);
    assert_stacked_status(&shapes, rarity, ui::icons::LOCK_SIMPLE, "37 / 100");
    assert_progress_bar(&shapes, &theme);
    assert!(shapes.iter().all(|painted| !matches!(&painted.shape,
        egui::Shape::Text(text) if text.galley.text() == "25 / 100")));
}

fn assert_progress_bar(shapes: &[ClippedShape], theme: &Theme) {
    let label = super::text_bounds(shapes, |text| text == "37 / 100");
    assert!(shapes.iter().any(|painted| match &painted.shape {
        egui::Shape::Rect(bar) => bar.fill == theme.accent
            && (bar.rect.height() - 6.0).abs() < 1.0
            && bar.rect.top() >= label.bottom()
            && bar.rect.top() - label.bottom() < 10.0,
        _ => false,
    }), "the stacked progress count is missing its bar");
}

fn assert_stacked_status(shapes: &[ClippedShape], rarity: egui::Rect, icon: &str, label: &str) {
    let bounds_below_rarity = |prefix: &str| {
        shapes.iter().find_map(|painted| match &painted.shape {
            egui::Shape::Text(text) if text.galley.text().starts_with(prefix) => {
                let bounds = text.galley.rect.translate(text.pos.to_vec2());
                (bounds.top() >= rarity.bottom()).then_some(bounds)
            }
            _ => None,
        }).unwrap_or_else(|| panic!("missing stacked status {prefix}"))
    };
    let glyph = bounds_below_rarity(icon);
    let label = bounds_below_rarity(label);
    assert!((glyph.center().y - label.center().y).abs() < 2.0 && glyph.right() <= label.left());
}

fn narrow_pages(theme: &Theme) -> PanelProbe<'_> {
    let mut probe = PanelProbe::new(theme, Win::Pages);
    settled_shapes(&mut probe);
    probe.resize(260.0);
    assert!((probe.rect().width() - 260.0).abs() < 1.0);
    probe
}

fn settled_shapes(probe: &mut PanelProbe<'_>) -> Vec<ClippedShape> {
    for _ in 0..7 {
        probe.frame(vec![]);
    }
    probe.frame(vec![])
}

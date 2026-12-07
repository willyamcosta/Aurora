use super::SteamApp;
use egui::{Key, Margin, Stroke, Ui};
use extensions::Action;
use i18n::t;
use ui::{Theme, icons, widgets as w};

pub(super) fn steam_pages_tabs(app: &mut SteamApp, ui: &mut Ui, t: &Theme, actions: &mut Vec<Action>) {
    let specs = app.registry.pages();
    egui::Frame::new()
        .fill(t.chrome)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(t.corner_small())
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                page_menu(app, ui, &specs);
                for (id, title) in page_tab_titles(app, &specs) {
                    w::flow_group(ui, id, |ui| draw_page_tab(app, ui, t, id, &title));
                }
            });
            steam_link_input(app, ui, t, actions);
        });
}

fn page_menu(app: &mut SteamApp, ui: &mut Ui, specs: &[extensions::PageSpec]) {
    ui.menu_button(format!("{} {}", icons::PLUS, icons::CARET_DOWN), |ui| {
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for page in specs {
                if ui.button(i18n::tr_dyn(&page.title)).clicked() {
                    app.overlay.show_page(page.id.clone(), None);
                    ui.close();
                }
            }
        });
    }).response.on_hover_text(t!("Open a tab"));
}

fn page_tab_titles(app: &SteamApp, specs: &[extensions::PageSpec]) -> Vec<(u64, String)> {
    app.overlay.pages.iter().map(|tab| {
        let title = match (tab.page.as_str(), tab.arg.as_deref()) {
            ("store", Some(arg)) => arg.strip_prefix("app:").and_then(|id| id.parse().ok())
                .and_then(|id| app.state.app_name(id)).map(str::to_owned),
            (page, arg) => crate::builtin::hub::View::from_page(page, arg).map(|view| view.title(&app.state)),
        };
        let title = title.unwrap_or_else(|| specs.iter().find(|page| page.id == tab.page)
            .map(|page| i18n::tr_dyn(&page.title)).unwrap_or_else(|| tab.page.clone()));
        (tab.id, title)
    }).collect()
}

fn draw_page_tab(app: &mut SteamApp, ui: &mut Ui, t: &Theme, id: u64, title: &str) {
    let selected = app.overlay.tab == Some(id);
    let (tab, close) = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let close_size = 24.0;
        let close_width = w::icon_button_width(t, close_size);
        let width = ui.available_width() - close_width - ui.spacing().item_spacing.x;
        let tab = w::nav_tab_fitting(ui, t, None, title, selected, 32.0, width);
        let close = w::icon_button_sized(ui, t, icons::X, t!("Close tab"), false, 0, close_size);
        (tab, close)
    }).inner;
    if tab.clicked() {
        app.overlay.tab = Some(id);
    }
    if close.clicked() {
        close_page_tab(app, id, selected);
    }
}

fn close_page_tab(app: &mut SteamApp, id: u64, selected: bool) {
    app.overlay.pages.retain(|tab| tab.id != id);
    if selected {
        app.overlay.tab = app.overlay.pages.last().map(|tab| tab.id);
    }
}

fn steam_link_input(app: &mut SteamApp, ui: &mut Ui, t: &Theme, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.label(w::text(icons::LINK, 15.0, t.link_color()));
        let (input, open) = egui::containers::Sides::new().shrink_left().show(
            ui,
            |ui| ui.add(egui::TextEdit::singleline(&mut app.overlay.steam_link)
                .hint_text(t!("Paste a Steam link"))
                .char_limit(2048)
                .desired_width(f32::INFINITY)),
            |ui| w::button(ui, t, None, t!("Open"), w::Kind::Secondary, w::Size::Sm).clicked(),
        );
        if open || (input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
            submit_steam_link(app, ui, actions);
        }
    });
}

fn submit_steam_link(app: &mut SteamApp, ui: &Ui, actions: &mut Vec<Action>) {
    let raw = app.overlay.steam_link.trim();
    if crate::links::is_aurora_link(raw) {
        app.overlay.pending_steam_links.push(raw.to_owned());
        app.overlay.steam_link.clear();
        ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
    } else if !raw.is_empty() {
        actions.push(Action::Toast(t!("This Steam link isn't supported.").into()));
    }
}

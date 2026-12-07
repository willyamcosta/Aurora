use super::{Store, more::CartPopup, review_color, thousands};
use crate::builtin::reviews::ReviewWindow;
use egui::{Color32, Margin, Stroke, Ui, vec2};
use extensions::Ctx;
use i18n::t;
use model::{AppId, ReviewFilter, ReviewKind, ReviewOrder};
use store::{Details, browse::Reviews};
use ui::{Theme, icons, widgets as w};

impl Store {
    pub(super) fn purchase_card(&mut self, ui: &mut Ui, t: &Theme, ctx: &mut Ctx, id: AppId, details: &Details, owned: bool) {
        w::card(t).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                purchase_heading(ui, t, details);
                if owned {
                    self.owned_purchase(ui, t, ctx, id, details);
                } else if details.is_free {
                    self.free_license_button(ui, t, ctx, id);
                } else {
                    self.unowned_purchase(ui, t, ctx, id, details);
                }
            });
        });
    }

    fn owned_purchase(&mut self, ui: &mut Ui, t: &Theme, ctx: &mut Ctx, id: AppId, details: &Details) {
        if w::wrapping_button(ui, t, Some(icons::BOOKS), t!("In your library"), w::Kind::Play, w::Size::Lg).clicked() {
            ctx.navigate("library", Some(id.to_string()));
        }
        // Like Steam: you can still buy copies, as gifts.
        let Some(package) = details.package_id.filter(|_| !details.is_free) else { return };
        purchase_spacing(ui, 8.0);
        let price = details.price.as_ref().map(|p| (p.label(), p.original_label(), p.discount));
        self.cart_button(ui, t, ctx, id, package, &details.name, price.clone(), true);
        purchase_spacing(ui, 8.0);
        if let Some((label, original, discount)) = &price {
            w::price_tag(ui, t, label, original.as_deref(), *discount);
        }
    }

    fn free_license_button(&mut self, ui: &mut Ui, t: &Theme, ctx: &Ctx, id: AppId) {
        // Like Steam's "Play Game": the free license goes on the account.
        w::flow_group(ui, "free license", |ui| {
            let pending = self.free_pending == Some(id);
            let label = if pending { t!("Adding…") } else { t!("Add to library") };
            let button = ui.add_enabled_ui(!pending, |ui| {
                w::wrapping_button(ui, t, Some(icons::PLUS), label, w::Kind::Play, w::Size::Lg)
            }).inner;
            if button.on_hover_text(t!("Free to play: adds it to your account, then you can install it")).clicked() {
                self.free_pending = Some(id);
                ctx.send(client::Command::RequestFreeLicense { app_id: id });
            }
        });
    }

    fn unowned_purchase(&mut self, ui: &mut Ui, t: &Theme, ctx: &mut Ctx, id: AppId, details: &Details) {
        if details.coming_soon {
            w::pill(ui, t!("Coming soon"), t.text, t.raised);
            purchase_spacing(ui, 8.0);
        }
        let wished = self.is_wishlisted(ctx, id);
        let tip = if wished { t!("On wishlist") } else { t!("Add to wishlist") };
        if w::heart_button(ui, t, wished, tip).clicked() {
            self.toggle_wishlist(ctx, id, wished);
        }
        if details.coming_soon {
            return;
        }
        let price = details.price.as_ref().map(|p| (p.label(), p.original_label(), p.discount));
        if let Some(package) = details.package_id {
            self.cart_button(ui, t, ctx, id, package, &details.name, price, false);
        }
        purchase_spacing(ui, 8.0);
        self.purchase_price(ui, t, id, details);
    }

    fn purchase_price(&mut self, ui: &mut Ui, t: &Theme, id: AppId, details: &Details) {
        if let Some(price) = &details.price {
            if let Some(cents) = price.final_ {
                self.log_price(id, cents);
            }
            w::price_tag(ui, t, &price.label(), price.original_label().as_deref(), price.discount);
        } else {
            ui.label(w::text_semibold(details.price_text.as_deref().unwrap_or_default(), 15.0, t.text));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn cart_button(&mut self, ui: &mut Ui, t: &Theme, ctx: &mut Ctx, id: AppId, package: u32, name: &str, price: Option<(String, Option<String>, u8)>, owned: bool) {
        let copies = ctx.state.cart.as_ref().map(|cart| cart.iter().filter(|line| line.package_id == package).count()).unwrap_or(0);
        purchase_spacing(ui, 6.0);
        if copies == 0 {
            if w::wrapping_button(ui, t, Some(icons::CART), t!("Add to cart"), w::Kind::Primary, w::Size::Lg).clicked() {
                self.add_to_cart(ctx, id, package, name, price, owned);
            }
            return;
        }
        let label = if copies > 1 { t!("In cart ({n})", n = copies) } else { t!("In cart").to_string() };
        if w::wrapping_button(ui, t, Some(icons::CART), &label, w::Kind::Play, w::Size::Lg).on_hover_text(t!("Add another copy, or make one a gift")).clicked() {
            self.cart_popup = Some(CartPopup { app: id, package, name: name.to_string(), price, owned, waiting: false });
        }
    }

    /// Reviews, right under the purchase box like on Steam: the score, and
    /// big buttons to read what players say or write your own.
    pub(super) fn reviews_card(&mut self, ui: &mut Ui, t: &Theme, id: AppId, name: &str, owned: bool) {
        let info = self.browse_info(id);
        let reviews = info.as_ref().and_then(|info| info.reviews.as_ref());
        let tint = reviews.map_or(t.accent, |r| review_color(t, r.score));
        review_frame(t, tint).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                review_summary(ui, t, name, reviews, tint);
                self.review_buttons(ui, t, id, name, owned);
            });
            ui.add_space(10.0);
            self.review_filter_buttons(ui, t, id, name, owned);
        });
    }

    fn review_buttons(&mut self, ui: &mut Ui, t: &Theme, id: AppId, name: &str, owned: bool) {
        if owned && w::wrapping_button(ui, t, Some(icons::NOTE), t!("Write a review"), w::Kind::Play, w::Size::Lg).clicked() {
            self.reviews = Some(ReviewWindow::new(id, name, owned, true));
        }
        if w::wrapping_button(ui, t, Some(icons::THUMBS_UP), t!("Read reviews"), w::Kind::Primary, w::Size::Lg).clicked() {
            self.reviews = Some(ReviewWindow::new(id, name, owned, false));
        }
    }

    fn review_filter_buttons(&mut self, ui: &mut Ui, t: &Theme, id: AppId, name: &str, owned: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.label(w::text(t!("Browse by:"), 12.5, t.text_dim));
            for (label, filter) in review_presets() {
                if w::chip(ui, t, label, false).clicked() {
                    self.reviews = Some(ReviewWindow::with_filter(id, name, owned, false, filter));
                }
            }
        });
    }
}

fn purchase_spacing(ui: &mut Ui, gap: f32) {
    if ui.available_size_before_wrap().x >= gap {
        ui.add_space(gap);
    }
}

fn purchase_heading(ui: &mut Ui, t: &Theme, details: &Details) {
    w::flow_group(ui, "purchase heading", |ui| {
        let title = if details.is_free { t!("Play {name}", name = details.name) } else { t!("Buy {name}", name = details.name) };
        ui.label(w::text_bold(title, 18.0, t.text));
        let (win, mac, lin) = details.platforms;
        let platforms = [(win, icons::WINDOWS), (mac, icons::APPLE), (lin, icons::LINUX)];
        let label = platforms.into_iter().filter_map(|(on, icon)| on.then_some(icon)).collect::<Vec<_>>().join("  ");
        ui.label(w::text(label, 15.0, t.text_dim));
    });
}

fn review_frame(t: &Theme, tint: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(w::mix(t.surface, tint, 0.10))
        .stroke(Stroke::new(1.0, w::mix(t.border, tint, 0.45)))
        .corner_radius(t.corner())
        .inner_margin(Margin::symmetric(20, 16))
}

fn review_summary(ui: &mut Ui, t: &Theme, name: &str, reviews: Option<&Reviews>, tint: Color32) {
    ui.label(w::text(icons::CHATS, 26.0, tint));
    ui.label(w::text_bold(t!("Player reviews"), 17.0, t.text));
    if let Some(reviews) = reviews {
        ui.label(w::text_semibold(i18n::tr_dyn(&reviews.label), 14.5, tint));
        let score = t!("({percent}% of {count})", percent = reviews.percent_positive, count = thousands(reviews.count));
        ui.label(w::text(score, 13.0, t.text_dim));
    } else {
        ui.label(w::text(t!("See what players think of {name}.", name = name), 13.0, t.text_dim));
    }
}

fn review_presets() -> [(&'static str, ReviewFilter); 5] {
    [
        (t!("Most helpful"), ReviewFilter::default()),
        (t!("Most recent"), ReviewFilter { order: ReviewOrder::Recent, ..Default::default() }),
        (t!("Funniest"), ReviewFilter { order: ReviewOrder::Funny, ..Default::default() }),
        (t!("Positive|review"), ReviewFilter { kind: ReviewKind::Positive, ..Default::default() }),
        (t!("Negative|review"), ReviewFilter { kind: ReviewKind::Negative, ..Default::default() }),
    ]
}

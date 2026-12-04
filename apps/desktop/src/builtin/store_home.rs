//! What the Store front page shows. It is chosen once the data it needs is
//! in and then kept: data that arrives later never moves a card that was
//! already shown, so a click lands on the game that was under the pointer.

use super::ratings::Rating;
use model::AppId;
use std::collections::HashSet;
use store::{Item, Section};

/// The personal shelves built from Steam's recommendations.
#[derive(Clone, Copy)]
pub(super) enum Picks<'a> {
    /// Asked for and still on the way.
    Pending,
    Ready(&'a [Section]),
    /// Not asked for (signed out or offline) or failed to load.
    Unavailable,
}

/// The front page as shown: a carousel, then shelves.
pub(super) struct HomeLayout {
    /// Heading over the carousel when it is a personal shelf.
    pub spotlight_title: Option<String>,
    pub spotlight: Vec<Item>,
    pub shelves: Vec<Section>,
    /// The personal shelves are in (they're added once, when they arrive).
    picks_in: bool,
    /// Games left out because their rating couldn't be fetched.
    pub failed: Vec<AppId>,
}

impl HomeLayout {
    /// Nothing to show: every game is hidden, or none could be rated.
    pub fn is_empty(&self) -> bool {
        self.spotlight.is_empty() && self.shelves.iter().all(|s| s.items.is_empty())
    }
}

/// What the front page knows about each game.
pub(super) struct Filter<'a> {
    pub rate: &'a mut dyn FnMut(AppId) -> Rating,
    pub owned: &'a HashSet<AppId>,
    /// Games left out because their rating couldn't be fetched.
    pub failed: Vec<AppId>,
}

/// The layout to show this frame. `None` = not ready yet (show a placeholder).
///
/// A layout that was shown is kept; personal shelves that arrive after it go
/// below what's there. Before anything is shown, it waits for the personal
/// shelves (until `waited_out`) so they can lead the page, and for every
/// game's content rating so no card disappears after being drawn.
pub(super) fn settle(shown: Option<HomeLayout>, front: &(Vec<Item>, Vec<Section>), picks: Picks, waited_out: bool, filter: &mut Filter) -> Option<HomeLayout> {
    if let Some(mut layout) = shown {
        if let (Picks::Ready(picks), false) = (picks, layout.picks_in)
            && let Some(mut personal) = personal_shelves(picks, filter)
        {
            let present: HashSet<String> = layout.shelves.iter().map(|s| s.id.clone()).collect();
            personal.retain(|s| !present.contains(&s.id));
            layout.shelves.extend(personal);
            layout.picks_in = true;
            for id in filter.failed.drain(..) {
                if !layout.failed.contains(&id) {
                    layout.failed.push(id);
                }
            }
        }
        return Some(layout);
    }
    // The featured games are asked about first, so their ratings go out first.
    let featured = featured(front, filter);
    let personal = match picks {
        Picks::Ready(picks) => personal_shelves(picks, filter),
        Picks::Pending | Picks::Unavailable => None,
    };
    // Missing or unrated picks are waited for, then go below the featured rows.
    let picks_missing = matches!(picks, Picks::Pending) || (matches!(picks, Picks::Ready(_)) && personal.is_none());
    if picks_missing && !waited_out {
        return None;
    }
    let (spotlight, sections) = featured?;
    Some(HomeLayout { failed: std::mem::take(&mut filter.failed), ..compose(personal, spotlight, sections) })
}

/// Personal shelves without owned or filtered games; short ones are dropped.
fn personal_shelves(picks: &[Section], filter: &mut Filter) -> Option<Vec<Section>> {
    let mut known = true;
    let mut out = Vec::new();
    for s in picks {
        let items = keep(&s.items, filter, &mut known, true);
        if items.len() >= 3 {
            out.push(Section { id: s.id.clone(), title: s.title.clone(), items });
        }
    }
    known.then_some(out)
}

/// The featured carousel and sections, without filtered games (and, in the
/// sections, without owned ones).
fn featured(front: &(Vec<Item>, Vec<Section>), filter: &mut Filter) -> Option<(Vec<Item>, Vec<Section>)> {
    let mut known = true;
    let spotlight = keep(&front.0, filter, &mut known, false);
    let sections = front.1.iter().map(|s| Section { id: s.id.clone(), title: s.title.clone(), items: keep(&s.items, filter, &mut known, true) }).collect();
    known.then_some((spotlight, sections))
}

/// Asks about every game (so all ratings get fetched), clearing `known` if
/// any isn't rated yet.
fn keep(items: &[Item], filter: &mut Filter, known: &mut bool, drop_owned: bool) -> Vec<Item> {
    let mut out = Vec::new();
    for i in items {
        match (filter.rate)(i.app_id) {
            Rating::Unknown => *known = false,
            Rating::Show if !(drop_owned && filter.owned.contains(&i.app_id)) => out.push(i.clone()),
            Rating::Show | Rating::Filtered => {}
            Rating::Failed if !filter.failed.contains(&i.app_id) => filter.failed.push(i.app_id),
            Rating::Failed => {}
        }
    }
    out
}

/// Your picks first (the first one in the carousel), the featured lists after.
fn compose(personal: Option<Vec<Section>>, spotlight: Vec<Item>, sections: Vec<Section>) -> HomeLayout {
    let picks_in = personal.is_some();
    let mut personal = personal.unwrap_or_default().into_iter();
    let (spotlight_title, spotlight) = match personal.next() {
        Some(first) => (Some(first.title), first.items.into_iter().take(10).collect()),
        None => (None, spotlight),
    };
    HomeLayout { spotlight_title, spotlight, shelves: personal.chain(sections).collect(), picks_in, failed: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: AppId) -> Item {
        Item { app_id: id, name: format!("game {id}"), header: String::new(), large: None, price: Default::default(), windows: true }
    }

    fn section(id: &str, ids: &[AppId]) -> Section {
        Section { id: id.into(), title: id.into(), items: ids.iter().copied().map(item).collect() }
    }

    fn front() -> (Vec<Item>, Vec<Section>) {
        (vec![item(1), item(2), item(3)], vec![section("specials", &[10, 11, 12]), section("top_sellers", &[20, 21, 22])])
    }

    fn picks() -> Vec<Section> {
        vec![section("you-ml", &[30, 31, 32]), section("you-friends", &[40, 41, 42])]
    }

    fn ids(items: &[Item]) -> Vec<AppId> {
        items.iter().map(|i| i.app_id).collect()
    }

    fn shelf_ids(l: &HomeLayout) -> Vec<&str> {
        l.shelves.iter().map(|s| s.id.as_str()).collect()
    }

    fn run(shown: Option<HomeLayout>, picks: Picks, waited_out: bool, owned: &HashSet<AppId>, rated: &dyn Fn(AppId) -> Rating) -> Option<HomeLayout> {
        let mut rate = |id| rated(id);
        settle(shown, &front(), picks, waited_out, &mut Filter { rate: &mut rate, owned, failed: Vec::new() })
    }

    fn all_safe(_: AppId) -> Rating {
        Rating::Show
    }

    /// Shown, except for `id`, which is rated `rating`.
    fn all_but(id: AppId, rating: Rating) -> impl Fn(AppId) -> Rating {
        move |i| if i == id { rating } else { Rating::Show }
    }

    #[test]
    fn picks_arriving_late_keep_the_shown_carousel_and_shelves() {
        let owned = HashSet::new();
        let shown = run(None, Picks::Pending, true, &owned, &all_safe).expect("featured page");
        assert_eq!(ids(&shown.spotlight), [1, 2, 3]);

        let picks = picks();
        let after = run(Some(shown), Picks::Ready(&picks), true, &owned, &all_safe).unwrap();
        assert_eq!(after.spotlight_title, None);
        assert_eq!(ids(&after.spotlight), [1, 2, 3]);
        assert_eq!(shelf_ids(&after), ["specials", "top_sellers", "you-ml", "you-friends"]);
    }

    #[test]
    fn picks_lead_the_page_when_they_arrive_in_time() {
        let owned = HashSet::new();
        assert!(run(None, Picks::Pending, false, &owned, &all_safe).is_none());
        let picks = picks();
        let l = run(None, Picks::Ready(&picks), false, &owned, &all_safe).unwrap();
        assert_eq!(l.spotlight_title.as_deref(), Some("you-ml"));
        assert_eq!(ids(&l.spotlight), [30, 31, 32]);
        assert_eq!(shelf_ids(&l), ["you-friends", "specials", "top_sellers"]);
    }

    #[test]
    fn games_bought_after_showing_stay_in_place() {
        let shown = run(None, Picks::Unavailable, false, &HashSet::new(), &all_safe).unwrap();
        let owned = HashSet::from([11]);
        let after = run(Some(shown), Picks::Unavailable, false, &owned, &all_safe).unwrap();
        assert_eq!(ids(&after.shelves[0].items), [10, 11, 12]);
    }

    #[test]
    fn waits_for_every_rating_then_leaves_out_filtered_games() {
        let owned = HashSet::new();
        assert!(run(None, Picks::Unavailable, false, &owned, &all_but(21, Rating::Unknown)).is_none());
        let l = run(None, Picks::Unavailable, false, &owned, &all_but(21, Rating::Filtered)).unwrap();
        assert_eq!(ids(&l.shelves[1].items), [20, 22]);
    }

    #[test]
    fn unrated_picks_dont_hold_back_the_featured_rows_after_the_wait() {
        let owned = HashSet::new();
        let picks = picks();
        let featured_rated = |id: AppId| if id < 30 { Rating::Show } else { Rating::Unknown };
        let shown = run(None, Picks::Ready(&picks), true, &owned, &featured_rated).expect("featured page");
        assert_eq!(ids(&shown.spotlight), [1, 2, 3]);
        let after = run(Some(shown), Picks::Ready(&picks), true, &owned, &all_safe).unwrap();
        assert_eq!(shelf_ids(&after), ["specials", "top_sellers", "you-ml", "you-friends"]);
    }

    #[test]
    fn featured_games_are_rated_first_even_while_picks_are_on_the_way() {
        let picks = picks();
        for p in [Picks::Pending, Picks::Ready(&picks)] {
            let asked = std::cell::RefCell::new(Vec::new());
            let mut rate = |id| {
                asked.borrow_mut().push(id);
                Rating::Unknown
            };
            assert!(settle(None, &front(), p, false, &mut Filter { rate: &mut rate, owned: &HashSet::new(), failed: Vec::new() }).is_none());
            let asked = asked.into_inner();
            assert_eq!(asked.iter().take(9).copied().collect::<Vec<_>>(), [1, 2, 3, 10, 11, 12, 20, 21, 22]);
        }
    }

    #[test]
    fn a_page_with_every_game_hidden_is_empty() {
        let l = run(None, Picks::Unavailable, false, &HashSet::new(), &|_| Rating::Filtered).unwrap();
        assert!(l.is_empty());
        assert!(!run(None, Picks::Unavailable, false, &HashSet::new(), &all_safe).unwrap().is_empty());
    }

    #[test]
    fn games_that_couldnt_be_rated_are_told_apart_from_filtered_ones() {
        let owned = HashSet::new();
        let filtered = run(None, Picks::Unavailable, false, &owned, &|_| Rating::Filtered).unwrap();
        assert!(filtered.is_empty() && filtered.failed.is_empty(), "a page the filter emptied looks like a failure");
        let some_failed = run(None, Picks::Unavailable, false, &owned, &all_but(21, Rating::Failed)).unwrap();
        assert!(!some_failed.is_empty(), "the rest of the page didn't show");
        assert_eq!(some_failed.failed, [21], "a failed rating went unnoticed");
        assert_eq!(ids(&some_failed.shelves[1].items), [20, 22]);
    }
}

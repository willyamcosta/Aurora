//! Bounded fetching of content ratings: the store waits for them before
//! showing games, so a request that keeps failing or stalls must end.

use model::AppId;
use std::collections::{BTreeSet, HashSet};
use std::fmt::Display;
use std::future::Future;
use std::time::Duration;

/// How hard to try before giving up.
#[derive(Clone, Copy)]
pub(super) struct Retry {
    pub attempts: u32,
    /// Limit for each attempt.
    pub timeout: Duration,
    /// Wait before the second attempt; doubles after each failure.
    pub backoff: Duration,
}

pub(super) const RATINGS_RETRY: Retry = Retry { attempts: 3, timeout: Duration::from_secs(10), backoff: Duration::from_secs(1) };

/// What the content filter says about a game.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Rating {
    /// Not fetched yet.
    Unknown,
    Show,
    /// Hidden by the user's content settings.
    Filtered,
    /// Its rating couldn't be fetched, so it isn't shown either.
    Failed,
}

impl Rating {
    /// For views that only show or hide: `None` = not known yet.
    pub fn shown(self) -> Option<bool> {
        match self {
            Rating::Unknown => None,
            Rating::Show => Some(true),
            Rating::Filtered | Rating::Failed => Some(false),
        }
    }
}

/// Whether a game's store page may be shown, art included.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum PageAccess {
    Allow,
    /// Behind the mature content notice.
    Gate,
    /// Not known yet: keep a placeholder.
    Wait,
    /// Neither the rating nor the page said: keep a placeholder and offer a retry.
    Unrated,
}

/// `descriptors`: `None` while the page loads, then what it says (`None` if
/// it gave none, which is not the same as a game with none).
pub(super) fn page_access(rating: Rating, descriptors: Option<Option<&[u32]>>, hidden: &BTreeSet<u32>) -> PageAccess {
    match (rating, descriptors) {
        (Rating::Show, _) => PageAccess::Allow,
        (Rating::Filtered, _) => PageAccess::Gate,
        (_, None) => PageAccess::Wait,
        (_, Some(Some(ids))) if ids.iter().any(|d| hidden.contains(d)) => PageAccess::Gate,
        (_, Some(Some(_))) => PageAccess::Allow,
        (Rating::Failed, Some(None)) => PageAccess::Unrated,
        (_, Some(None)) => PageAccess::Wait,
    }
}

/// Games in one ratings request.
const BATCH: usize = 100;

/// Games waiting for a content rating: asked for this frame, or already
/// in a request. Requests run side by side, so a stalled one holds up only
/// its own games.
#[derive(Default)]
pub(super) struct RatingQueue {
    asked: Vec<AppId>,
    in_flight: HashSet<AppId>,
}

impl RatingQueue {
    pub fn ask(&mut self, id: AppId) {
        if !self.in_flight.contains(&id) && !self.asked.contains(&id) {
            self.asked.push(id);
        }
    }

    /// Everything asked for, in asking order, as requests to send now.
    /// The games stay in flight until [`RatingQueue::done`].
    pub fn take_batches(&mut self) -> Vec<Vec<AppId>> {
        self.in_flight.extend(self.asked.iter().copied());
        std::mem::take(&mut self.asked).chunks(BATCH).map(<[AppId]>::to_vec).collect()
    }

    pub fn done(&mut self, ids: &[AppId]) {
        for id in ids {
            self.in_flight.remove(id);
        }
    }

    #[cfg(test)]
    pub fn in_flight(&self, id: AppId) -> bool {
        self.in_flight.contains(&id)
    }

    /// No rating asked for or on the way.
    pub fn is_idle(&self) -> bool {
        self.asked.is_empty() && self.in_flight.is_empty()
    }
}

/// Runs `attempt` until it succeeds or `retry` is used up; the last error is returned.
pub(super) async fn retried<T, E: Display, Fut: Future<Output = Result<T, E>>>(retry: Retry, mut attempt: impl FnMut() -> Fut) -> Result<T, String> {
    let mut wait = retry.backoff;
    let mut last = String::new();
    for n in 0..retry.attempts {
        if n > 0 {
            tokio::time::sleep(wait).await;
            wait *= 2;
        }
        last = match tokio::time::timeout(retry.timeout, attempt()).await {
            Ok(Ok(v)) => return Ok(v),
            Ok(Err(e)) => e.to_string(),
            Err(_) => format!("no answer in {:?}", retry.timeout),
        };
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_page_that_cant_be_checked_stays_gated() {
        let hidden = BTreeSet::from([3, 4]);
        let mature: &[u32] = &[4];
        let clean: &[u32] = &[];
        for rating in [Rating::Unknown, Rating::Failed] {
            assert_eq!(page_access(rating, None, &hidden), PageAccess::Wait);
            assert_eq!(page_access(rating, Some(Some(mature)), &hidden), PageAccess::Gate);
            assert_eq!(page_access(rating, Some(Some(clean)), &hidden), PageAccess::Allow);
        }
        assert_eq!(page_access(Rating::Unknown, Some(None), &hidden), PageAccess::Wait);
        assert_eq!(page_access(Rating::Failed, Some(None), &hidden), PageAccess::Unrated, "an unrated page was let through");
        assert_eq!(page_access(Rating::Show, Some(None), &hidden), PageAccess::Allow);
        assert_eq!(page_access(Rating::Filtered, Some(Some(clean)), &hidden), PageAccess::Gate);
    }

    #[test]
    fn games_in_flight_are_not_asked_for_again() {
        let mut q = RatingQueue::default();
        q.ask(1);
        q.ask(2);
        assert_eq!(q.take_batches(), [vec![1, 2]]);
        q.ask(1);
        q.ask(3);
        assert_eq!(q.take_batches(), [vec![3]], "a later frame sent 1 again, or 3 waited behind it");
        q.done(&[1, 2]);
        q.ask(1);
        assert_eq!(q.take_batches(), [vec![1]]);
    }

    #[test]
    fn many_games_go_out_in_batches_in_asking_order() {
        let mut q = RatingQueue::default();
        for id in (1..=250).rev() {
            q.ask(id);
        }
        let batches = q.take_batches();
        assert_eq!(batches.iter().map(Vec::len).collect::<Vec<_>>(), [100, 100, 50]);
        assert_eq!(batches[0][0], 250);
        assert!(!q.is_idle());
    }

    const QUICK: Retry = Retry { attempts: 3, timeout: Duration::from_millis(20), backoff: Duration::from_millis(1) };

    #[tokio::test]
    async fn a_stalled_request_gives_up() {
        let r = tokio::time::timeout(Duration::from_secs(5), retried(QUICK, std::future::pending::<Result<(), String>>)).await;
        assert!(matches!(r, Ok(Err(_))), "still waiting after 5 s");
    }

    #[tokio::test]
    async fn a_failing_request_is_retried_then_gives_up() {
        let tries = Cell::new(0);
        let r = retried(QUICK, || {
            tries.set(tries.get() + 1);
            async { Err::<(), _>("503") }
        })
        .await;
        assert_eq!(r, Err("503".to_string()));
        assert_eq!(tries.get(), 3);
    }

    #[tokio::test]
    async fn a_request_that_recovers_succeeds() {
        let tries = Cell::new(0);
        let r = retried(QUICK, || {
            tries.set(tries.get() + 1);
            let n = tries.get();
            async move { if n < 2 { Err("503") } else { Ok(n) } }
        })
        .await;
        assert_eq!(r, Ok(2));
    }
}

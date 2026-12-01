//! Bounded fetching of content ratings: the store waits for them before
//! showing games, so a request that keeps failing or stalls must end.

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

    const QUICK: Retry = Retry { attempts: 3, timeout: Duration::from_millis(20), backoff: Duration::from_millis(1) };

    #[tokio::test]
    async fn a_stalled_request_gives_up() {
        let r = tokio::time::timeout(Duration::from_secs(5), retried(QUICK, || std::future::pending::<Result<(), String>>())).await;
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

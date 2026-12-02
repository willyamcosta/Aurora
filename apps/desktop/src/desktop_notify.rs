//! Desktop notifications (freedesktop `org.freedesktop.Notifications`) for
//! chat messages that arrive while no Aurora window has focus: Aurora's own
//! pop-ups are drawn inside its window, where nobody sees them then.

/// Messages older than this when they reach us (unread ones Steam delivers
/// at sign-in) aren't news any more.
const FRESH_SECS: u64 = 60;

/// Where Aurora is when a message arrives.
#[derive(Clone, Copy)]
pub(crate) struct Away {
    /// No Aurora window has focus.
    pub unfocused: bool,
    /// A game's overlay shows Aurora's own pop-up instead.
    pub overlay_in_game: bool,
    /// Now, in Unix seconds.
    pub now: u64,
}

impl Away {
    /// Whether a message sent at `sent` (Unix seconds) also goes to the desktop.
    pub(crate) fn wants(&self, sent: u64) -> bool {
        self.unfocused && !self.overlay_in_game && self.now.saturating_sub(sent) < FRESH_SECS
    }
}

pub(crate) fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Show `summary`/`body` as a desktop notification, on `rt` (never blocks the UI).
#[cfg(target_os = "linux")]
pub(crate) fn show(rt: &tokio::runtime::Runtime, summary: String, body: String) {
    rt.spawn(async move {
        if let Err(e) = notify(&summary, &body).await {
            tracing::debug!("desktop notification not shown: {e}");
        }
    });
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn show(_rt: &tokio::runtime::Runtime, _summary: String, _body: String) {}

#[cfg(target_os = "linux")]
async fn notify(summary: &str, body: &str) -> zbus::Result<()> {
    use std::collections::HashMap;
    use zbus::zvariant::Value;
    static SESSION: tokio::sync::OnceCell<zbus::Connection> = tokio::sync::OnceCell::const_new();
    let conn = SESSION.get_or_try_init(zbus::Connection::session).await?;
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    let actions: &[&str] = &[];
    conn.call_method(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        Some("org.freedesktop.Notifications"),
        "Notify",
        &(i18n::BRAND, 0u32, "", summary, body, actions, hints, -1i32),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Away;

    const NOW: u64 = 1_800_000_000;

    fn away(unfocused: bool, overlay_in_game: bool) -> Away {
        Away { unfocused, overlay_in_game, now: NOW }
    }

    #[test]
    fn messages_reach_the_desktop_only_when_aurora_cant_show_them() {
        assert!(away(true, false).wants(NOW), "Aurora in the background");
        assert!(!away(false, false).wants(NOW), "Aurora's own pop-up is visible");
        assert!(!away(true, true).wants(NOW), "the game's overlay shows the pop-up");
    }

    #[test]
    fn unread_messages_from_before_sign_in_stay_quiet() {
        assert!(!away(true, false).wants(NOW - 3600));
        assert!(away(true, false).wants(NOW - 5));
    }
}

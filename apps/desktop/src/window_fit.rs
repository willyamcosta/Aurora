//! Getting a stage's window size (splash, sign-in, main) from the compositor.

/// What to ask the compositor on a frame while a window size is pending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SizeRetry {
    Unmaximize,
    Resize,
    Wait,
}

/// The request for the `tries`-th frame the window still lacks its size.
///
/// Hyprland reports every tiled window as maximized and answers an
/// unmaximize request by toggling a real maximize, so asking on every frame
/// made a freshly started window flip between tiled and maximized. Only a
/// window that may have been maximized (the main window, before signing out)
/// is asked to unmaximize, and like a resize only every tenth frame.
pub(crate) fn size_retry(tries: u32, maximized: bool, may_unmaximize: bool) -> SizeRetry {
    if tries % 10 != 9 {
        SizeRetry::Wait
    } else if maximized && may_unmaximize {
        SizeRetry::Unmaximize
    } else {
        SizeRetry::Resize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ATTEMPTS: u32 = 120;

    fn requests(maximized: bool, may_unmaximize: bool) -> Vec<SizeRetry> {
        (0..ATTEMPTS).map(|tries| size_retry(tries, maximized, may_unmaximize)).collect()
    }

    #[test]
    fn a_window_tiled_by_the_compositor_is_never_asked_to_unmaximize() {
        let asked = requests(true, false);
        assert!(!asked.contains(&SizeRetry::Unmaximize), "{asked:?}");
        assert!(asked.contains(&SizeRetry::Resize));
    }

    #[test]
    fn a_window_that_was_maximized_is_asked_again_now_and_then() {
        let unmaximize = requests(true, true).into_iter().filter(|r| *r == SizeRetry::Unmaximize).count();
        assert!((1..=ATTEMPTS as usize / 10).contains(&unmaximize), "asked {unmaximize} times");
    }

    #[test]
    fn a_window_that_isnt_maximized_is_only_resized() {
        let asked = requests(false, true);
        assert!(!asked.contains(&SizeRetry::Unmaximize));
        assert_eq!(asked.iter().filter(|r| **r == SizeRetry::Resize).count(), ATTEMPTS as usize / 10);
    }
}

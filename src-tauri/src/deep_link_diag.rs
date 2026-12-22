//! Diagnostics for the macOS open-URL path (98.5-17). A `gamelib://` link given to a closed GameLib is sometimes lost, and
//! from the code alone the cause is one of four: the OS never delivered the event to this process, it delivered it before the
//! deep-link listener existed (tao drops an event whose callback is not yet set, and the plugin emits once with no replay), it
//! delivered it with the listener up and the plugin did not call it, or another registered copy took the link.
//!
//! This module only observes. It keeps two flags (the listener is registered; `run_setup` has finished) and builds the two log
//! lines that tell those causes apart by counting. Delivery and handling are unchanged. The builders take counts and booleans
//! only: a URL is authored by whatever page sent it, so the type system keeps one out of the log (the rule `SAFE_LINES` in
//! `links_native.rs` states for the link crate).
//!
//! No thread, timer or spawn lives here: the flags are atomics and each line is one `shell_log` call made by the caller on the
//! thread the event arrives on, so the exit contract is untouched.

use std::sync::atomic::{AtomicBool, Ordering};

/// The two moments the shell passes while it boots, each recorded once.
pub(crate) struct Marks {
    listener_registered: AtomicBool,
    setup_done: AtomicBool,
}

impl Marks {
    pub(crate) const fn new() -> Self {
        Self {
            listener_registered: AtomicBool::new(false),
            setup_done: AtomicBool::new(false),
        }
    }

    /// The deep-link listener (`on_open_url`) is registered. Idempotent; says nothing about setup.
    pub(crate) fn mark_listener_registered(&self) {
        self.listener_registered.store(true, Ordering::SeqCst);
    }

    /// `run_setup` finished its success path. Idempotent; says nothing about the listener.
    pub(crate) fn mark_setup_done(&self) {
        self.setup_done.store(true, Ordering::SeqCst);
    }

    pub(crate) fn listener_registered(&self) -> bool {
        self.listener_registered.load(Ordering::SeqCst)
    }

    pub(crate) fn setup_done(&self) -> bool {
        self.setup_done.load(Ordering::SeqCst)
    }
}

/// The process-wide marks.
static MARKS: Marks = Marks::new();

/// See [`Marks::mark_listener_registered`].
pub(crate) fn mark_listener_registered() {
    MARKS.mark_listener_registered();
}

/// See [`Marks::mark_setup_done`].
pub(crate) fn mark_setup_done() {
    MARKS.mark_setup_done();
}

/// The line for an open-URL event: how many URLs it carried, whether the listener was registered and setup had finished at this
/// moment, and the process uptime in whole milliseconds. Never the URLs.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn opened_line(urls: usize, marks: &Marks, uptime_secs: f64) -> String {
    format!(
        "open-url event received: urls={urls} listener_registered={} setup_done={} uptime_ms={}",
        marks.listener_registered(),
        marks.setup_done(),
        uptime_ms(uptime_secs)
    )
}

/// [`opened_line`] against the process-wide marks.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn opened_line_now(urls: usize, uptime_secs: f64) -> String {
    opened_line(urls, &MARKS, uptime_secs)
}

/// The line for the plugin's stored current-URL read, taken once right after the listener is registered: a count, `none` for an
/// empty answer, `error` for a failed read. Never the URLs.
pub(crate) fn current_line(read: Result<Option<usize>, ()>) -> String {
    let current = match read {
        Ok(Some(n)) => n.to_string(),
        Ok(None) => "none".to_string(),
        Err(()) => "error".to_string(),
    };
    format!("deep-link plugin holds at listener registration: current={current}")
}

/// Whole milliseconds of an uptime in seconds (a negative or non-finite value reads as 0).
fn uptime_ms(secs: f64) -> u64 {
    if secs.is_finite() && secs > 0.0 {
        (secs * 1000.0) as u64
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opened_line_reports_flags_count_and_uptime() {
        let marks = Marks::new();
        let before = opened_line(2, &marks, 1.2345);
        assert_eq!(
            before,
            "open-url event received: urls=2 listener_registered=false setup_done=false uptime_ms=1234"
        );
        marks.mark_listener_registered();
        let mid = opened_line(1, &marks, 0.5);
        assert!(
            mid.contains("listener_registered=true setup_done=false"),
            "{mid}"
        );
        marks.mark_setup_done();
        let after = opened_line(1, &marks, 3.0);
        assert!(
            after.contains("listener_registered=true setup_done=true"),
            "{after}"
        );
        assert!(after.ends_with("uptime_ms=3000"), "{after}");
    }

    #[test]
    fn current_line_says_count_none_or_error() {
        assert_eq!(
            current_line(Ok(Some(3))),
            "deep-link plugin holds at listener registration: current=3"
        );
        assert!(current_line(Ok(None)).ends_with("current=none"));
        assert!(current_line(Err(())).ends_with("current=error"));
        // The signature takes `Result<Option<usize>, ()>`: a URL cannot be passed in.
    }

    #[test]
    fn marks_are_idempotent_and_independent() {
        let marks = Marks::new();
        marks.mark_setup_done();
        marks.mark_setup_done();
        assert!(marks.setup_done());
        assert!(
            !marks.listener_registered(),
            "setup done must not imply the listener"
        );
        marks.mark_listener_registered();
        marks.mark_listener_registered();
        assert!(marks.listener_registered());
    }

    #[test]
    fn uptime_never_goes_negative_or_wild() {
        assert_eq!(uptime_ms(-1.0), 0);
        assert_eq!(uptime_ms(f64::NAN), 0);
        assert_eq!(uptime_ms(0.0019), 1);
    }
}

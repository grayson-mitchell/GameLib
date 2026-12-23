//! The link macOS hands a new GameLib process (98.5-33, gap G-98.5-20).
//!
//! macOS gives a `gamelib:` link to a process as an Apple Event (`GURL`) after the process has
//! started; it is not in the process's arguments. A second GameLib process decides in `main()`,
//! before AppKit exists, whether another instance runs. Before this module it looked for a link
//! in its arguments, found none, sent the "come to the front" word over the socket and exited, so
//! the event was never read and the link was lost (98.5-UAT item 57: Safari's click raised the
//! running window and started no game).
//!
//! [`wait_for_launch_url`] is the bounded wait for that event. It starts no thread, timer or
//! child, never blocks past [`TOTAL_WAIT`], and every failure answers `None`, so the second copy
//! always goes on to hand off and exit.
//!
//! The decision (what ends the wait, which text is accepted) is the pure [`next_step`], so the
//! tests need no AppKit. The AppKit side is checked live by `gate-second-copy.sh`.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEventMask};
use objc2_foundation::{NSAppleEventDescriptor, NSDate, NSDefaultRunLoopMode, NSObjectProtocol};

use super::protocol_url_arg;

/// Longest the whole wait may take, from the first line of [`wait_for_launch_url`].
pub(crate) const TOTAL_WAIT: Duration = Duration::from_secs(2);

/// How long after AppKit finished launching a start with no link waits before it is called plain.
/// A link event is delivered around launch completion, so a plain start does not pay the full
/// [`TOTAL_WAIT`].
pub(crate) const PLAIN_START_GRACE: Duration = Duration::from_millis(500);

/// One slice of the event pump: short enough that the bounds above are met to within a few tens
/// of milliseconds.
const PUMP_SLICE: Duration = Duration::from_millis(25);

/// Apple Event class and id for "get URL" (`'GURL'`), and the direct-object keyword (`'----'`).
const EVENT_CLASS_GURL: u32 = u32::from_be_bytes(*b"GURL");
const EVENT_ID_GURL: u32 = u32::from_be_bytes(*b"GURL");
const KEYWORD_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

/// What the wait does next.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Keep pumping events.
    Continue,
    /// The wait is over; the link, if one was accepted.
    Done(Option<String>),
}

/// The pure decision. `elapsed` is the time since the wait began, `launched_at` the `elapsed`
/// value when AppKit finished launching (None before that), `event_text` the text of a get-URL
/// event if one has arrived.
///
/// - an event ends the wait at once: its text, when [`protocol_url_arg`] accepts it, else none (a
///   foreign scheme, a control character or an oversized link is not ours to forward);
/// - no event: the wait ends with none [`PLAIN_START_GRACE`] after launching finished, or
///   [`TOTAL_WAIT`] after it began, whichever is first.
pub(crate) fn next_step(
    elapsed: Duration,
    launched_at: Option<Duration>,
    event_text: Option<&str>,
) -> Step {
    if let Some(text) = event_text {
        return Step::Done(protocol_url_arg(&[text.to_string()]));
    }
    if elapsed >= TOTAL_WAIT {
        return Step::Done(None);
    }
    match launched_at {
        Some(at) if elapsed >= at + PLAIN_START_GRACE => Step::Done(None),
        _ => Step::Continue,
    }
}

/// The text of the one get-URL event this process received, filled by the handler below.
static EVENT_TEXT: Mutex<Option<String>> = Mutex::new(None);

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct LaunchUrlHandler;

    unsafe impl NSObjectProtocol for LaunchUrlHandler {}

    impl LaunchUrlHandler {
        #[unsafe(method(handleGetURLEvent:withReplyEvent:))]
        fn handle_get_url_event(
            &self,
            event: &NSAppleEventDescriptor,
            _reply: &NSAppleEventDescriptor,
        ) {
            let text = {
                let direct: Option<Retained<NSAppleEventDescriptor>> =
                    unsafe { msg_send![event, paramDescriptorForKeyword: KEYWORD_DIRECT_OBJECT] };
                direct
                    .and_then(|d| d.stringValue())
                    .map(|s| s.to_string())
                    // An event with no readable text still counts as the event: an empty string
                    // is not a link, so [`next_step`] answers none for it.
                    .unwrap_or_default()
            };
            if let Ok(mut slot) = EVENT_TEXT.lock() {
                *slot = Some(text);
            }
        }
    }
);

fn take_event_text() -> Option<String> {
    EVENT_TEXT.lock().ok().and_then(|slot| slot.clone())
}

/// Waits, on the main thread, for the get-URL event macOS gives a process started by a link.
/// Returns the link, or `None` for a plain start, a refused link or no event in the bound.
///
/// Called by a process that found another instance running and has no link in its arguments. It
/// makes the shared application without a Dock icon or a window, registers the handler, lets
/// AppKit finish launching and pumps events until [`next_step`] says it is done.
pub(crate) fn wait_for_launch_url() -> Option<String> {
    // `main()` runs on the process's main thread; anything else answers none instead of touching
    // AppKit off it.
    let mtm = MainThreadMarker::new()?;
    let began = Instant::now();

    let app = NSApplication::sharedApplication(mtm);
    // Accessory: no Dock icon and no menu bar, so a second copy never flashes into view.
    let _ = app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let handler: Retained<LaunchUrlHandler> =
        unsafe { msg_send![mtm.alloc::<LaunchUrlHandler>(), init] };
    let manager = objc2_foundation::NSAppleEventManager::sharedAppleEventManager();
    // SAFETY: `handler` implements `handleGetURLEvent:withReplyEvent:` with the signature AppKit
    // calls (two descriptors), the class and id are the four-character codes for "get URL", and
    // the manager does not retain the handler, which outlives the pump below.
    unsafe {
        let _: () = msg_send![
            &*manager,
            setEventHandler: &*handler,
            andSelector: sel!(handleGetURLEvent:withReplyEvent:),
            forEventClass: EVENT_CLASS_GURL,
            andEventID: EVENT_ID_GURL
        ];
    }

    app.finishLaunching();
    let launched_at = began.elapsed();

    let answer = loop {
        let elapsed = began.elapsed();
        match next_step(elapsed, Some(launched_at), take_event_text().as_deref()) {
            Step::Done(link) => break link,
            Step::Continue => {}
        }
        let until = NSDate::dateWithTimeIntervalSinceNow(PUMP_SLICE.as_secs_f64());
        // SAFETY: `NSDefaultRunLoopMode` is a valid AppKit constant; the call runs on the main
        // thread, the one `mtm` proves.
        let event = unsafe {
            app.nextEventMatchingMask_untilDate_inMode_dequeue(
                NSEventMask::Any,
                Some(&until),
                NSDefaultRunLoopMode,
                true,
            )
        };
        if let Some(event) = event {
            app.sendEvent(&event);
        }
    };

    manager_remove_handler(&manager);
    answer
}

fn manager_remove_handler(manager: &objc2_foundation::NSAppleEventManager) {
    // SAFETY: the same four-character codes as the registration.
    unsafe {
        let _: () = msg_send![
            manager,
            removeEventHandlerForEventClass: EVENT_CLASS_GURL,
            andEventID: EVENT_ID_GURL
        ];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);
    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn an_event_with_a_valid_link_gives_that_link() {
        let link = "gamelib://launch?appName=1207659037&runner=gog";
        assert_eq!(
            next_step(Duration::ZERO, None, Some(link)),
            Step::Done(Some(link.to_string()))
        );
    }

    #[test]
    fn an_event_with_a_foreign_scheme_gives_none() {
        for text in [
            "https://evil.example/x",
            "file:///etc/passwd",
            "heroic://x",
            "",
        ] {
            assert_eq!(
                next_step(10 * MS, Some(5 * MS), Some(text)),
                Step::Done(None),
                "{text:?}"
            );
        }
    }

    #[test]
    fn an_event_with_a_control_character_gives_none() {
        let text = "gamelib://launch?appName=1\n{\"id\":\"1\"}";
        assert_eq!(next_step(10 * MS, None, Some(text)), Step::Done(None));
        assert_eq!(
            next_step(10 * MS, None, Some("gamelib://x\u{0}y")),
            Step::Done(None)
        );
    }

    #[test]
    fn an_oversized_event_gives_none() {
        let text = format!("gamelib://launch?appName={}", "a".repeat(4096));
        assert_eq!(next_step(10 * MS, None, Some(&text)), Step::Done(None));
    }

    #[test]
    fn no_event_inside_the_bound_keeps_waiting_until_it_ends() {
        // Before launching finished: keep going, up to the total bound.
        assert_eq!(next_step(100 * MS, None, None), Step::Continue);
        assert_eq!(next_step(TOTAL_WAIT - MS, None, None), Step::Continue);
        assert_eq!(next_step(TOTAL_WAIT, None, None), Step::Done(None));
        assert_eq!(next_step(TOTAL_WAIT + S, None, None), Step::Done(None));
    }

    #[test]
    fn a_plain_start_ends_the_wait_early_and_gives_none() {
        let launched = 120 * MS;
        assert_eq!(
            next_step(launched + PLAIN_START_GRACE - MS, Some(launched), None),
            Step::Continue
        );
        assert_eq!(
            next_step(launched + PLAIN_START_GRACE, Some(launched), None),
            Step::Done(None)
        );
        // Well under the total bound: a plain start does not wait the two seconds.
        assert!(launched + PLAIN_START_GRACE < TOTAL_WAIT);
    }

    #[test]
    fn a_late_launch_never_outlasts_the_total_bound() {
        // Launching finishing at 1.9 s would put the grace past 2 s; the total bound wins.
        let launched = 1900 * MS;
        assert_eq!(
            next_step(TOTAL_WAIT, Some(launched), None),
            Step::Done(None)
        );
    }
}

use super::*;
#[cfg(target_os = "linux")]
use std::process::Child;

// ---- Wake lock (Phase 35 Plan 08, D-08, REQ-35-06) ----
//
// Replaces `platform/index.ts`'s `powerSaveBlocker` logged no-op, which returned `-1` and held
// nothing. Its real cost, now paid off: the machine idle-slept mid depot download, and
// `launcher.ts`'s `prevent-display-sleep` let the screen blank while a game was running.
//
// 33-RESEARCH's "no viable maintained Tauri v2 wake-lock plugin" verdict was RE-CHECKED at this
// plan's Task 1 (see 35-08-SUMMARY.md for versions and dates) and HELD, so this is a first-party
// binding rather than a plugin. It adds no new crate: the macOS arm calls IOKit through a
// `#[link]` block and builds its CFStrings with `objc2-core-foundation`, already resolved in
// Cargo.lock as a transitive dependency of `tao`/`objc2-core-graphics` and promoted to a direct
// macOS dependency at its identical pinned version -- the same discipline the `objc2-web-kit`
// and `dispatch2` comments in Cargo.toml already established.
//
// The two assertion KINDS stay distinct on every arm. Collapsing them is the T-35-32 threat:
// one shared assertion would either blank the display during play or hold the display awake
// through an eight-hour download.

/// Electron's own `powerSaveBlocker.start()` vocabulary, kept verbatim so the JS side needs no
/// translation table -- `launcher.ts` and `appShellFlowRegistration.ts` pass these strings
/// through unchanged.
pub(crate) const WAKE_LOCK_KIND_DISPLAY: &str = "prevent-display-sleep";
pub(crate) const WAKE_LOCK_KIND_SYSTEM: &str = "prevent-app-suspension";

/// Which OS power assertion a `wake_lock_start_shared` request asked for.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) enum WakeLockKind {
    /// Keep the DISPLAY awake (a game is running).
    Display,
    /// Keep the SYSTEM awake (a depot download is in progress). Deliberately does NOT keep the
    /// display awake -- see the T-35-32 note above.
    System,
}

/// Pure kind validation, extracted from the effectful acquire for the same reason
/// `deep_link_decision` is extracted from `on_open_url`: the decision is testable without an
/// OS, and the syscall arm is left with nothing to decide.
///
/// Rejects anything that is not one of the two literals. There is deliberately NO default arm:
/// a silent fallback to one kind IS threat T-35-32, and it would be invisible in every test
/// that exercised only the kind that happened to be hardcoded.
///
/// The error does NOT echo `candidate`. Same discipline as `DeepLinkDecision::Reject`, which
/// carries only a byte count (T-34.5-G6-25 / T-35-26): a rejected value is by definition one
/// this process did not expect, and rejected values do not belong in a log file users attach
/// to bug reports.
pub(crate) fn wake_lock_kind(candidate: &str) -> Result<WakeLockKind, String> {
    match candidate {
        WAKE_LOCK_KIND_DISPLAY => Ok(WakeLockKind::Display),
        WAKE_LOCK_KIND_SYSTEM => Ok(WakeLockKind::System),
        _ => Err("wake_lock_start:unknown-kind".to_string()),
    }
}

/// The one owner of the OS power assertions: it counts who holds each kind, and the OS holds one assertion of a kind from
/// the first holder to the last. The launch funnel and the renderer's `lock` must both hold one, since each is the only
/// holder in some cases: a Steam game or a second game is the renderer's alone, and a reloaded page has let go while the
/// funnel still holds.
///
/// `held` is the PURE bookkeeping half (one entry for each holder, id -> kind). The platform handles beside it are
/// `#[cfg]`-selected and kept by kind, since there is at most one assertion of a kind. Both halves live under one `Mutex`
/// so they cannot diverge.
///
/// Windows has no handle map on purpose: `SetThreadExecutionState` is a thread-global flag word, not a handle, so its arm
/// recomputes the flags from `held`.
#[derive(Default)]
pub(crate) struct WakeLockRegistry {
    next_id: u32,
    held: HashMap<u32, WakeLockKind>,
    /// macOS: the `IOPMAssertionID` returned by `IOPMAssertionCreateWithName`.
    #[cfg(target_os = "macos")]
    assertions: HashMap<WakeLockKind, u32>,
    /// Linux: the held `systemd-inhibit` child. The inhibitor lasts exactly as long as this
    /// process does, which is why it is stored rather than spawned-and-forgotten.
    #[cfg(target_os = "linux")]
    inhibitors: HashMap<WakeLockKind, Child>,
}

impl WakeLockRegistry {
    /// PURE: allocate an unused id and record its kind. Performs no OS call.
    ///
    /// Never returns 0. `launcher.ts`'s re-entry guard is `if (!powerDisplayId)`, which treats
    /// 0 as "no lock held" -- handing out 0 would make it start a second display assertion on
    /// every launch and leak the first.
    pub(crate) fn allocate(&mut self, kind: WakeLockKind) -> u32 {
        loop {
            self.next_id = self.next_id.wrapping_add(1);
            if self.next_id != 0 && !self.held.contains_key(&self.next_id) {
                break;
            }
        }
        let id = self.next_id;
        self.held.insert(id, kind);
        id
    }

    /// PURE: forget `id`. Returns `Err` -- never panics -- for an id that was never held or
    /// has already been released, so a double `stop` is a reported no-op rather than a crash.
    pub(crate) fn forget(&mut self, id: u32) -> Result<WakeLockKind, String> {
        self.held
            .remove(&id)
            .ok_or_else(|| "wake_lock_stop:unknown-id".to_string())
    }

    /// PURE: does at least one holder of `kind` remain?
    pub(crate) fn holds(&self, kind: WakeLockKind) -> bool {
        self.held.values().any(|held| *held == kind)
    }

    /// Records one more holder of `kind` and answers its id. `start` takes the OS assertion: it runs for the first holder
    /// of the kind only, with that holder already recorded. A failed `start` records nothing.
    pub(crate) fn hold_with<S>(&mut self, kind: WakeLockKind, start: S) -> Result<u32, String>
    where
        S: FnOnce(&mut WakeLockRegistry) -> Result<(), String>,
    {
        let first = !self.holds(kind);
        let id = self.allocate(kind);
        if first {
            if let Err(error) = start(self) {
                self.held.remove(&id);
                return Err(error);
            }
        }
        Ok(id)
    }

    /// Forgets the holder `id`. `stop` ends the OS assertion of its kind: it runs only when no other holder of that kind is
    /// left, with this holder already gone.
    pub(crate) fn release_with<S>(&mut self, id: u32, stop: S) -> Result<(), String>
    where
        S: FnOnce(&mut WakeLockRegistry, WakeLockKind),
    {
        let kind = self.forget(id)?;
        if !self.holds(kind) {
            stop(self, kind);
        }
        Ok(())
    }
}

static WAKE_LOCKS: OnceLock<Mutex<WakeLockRegistry>> = OnceLock::new();

fn wake_locks() -> &'static Mutex<WakeLockRegistry> {
    WAKE_LOCKS.get_or_init(|| Mutex::new(WakeLockRegistry::default()))
}

/// macOS power assertions via IOKit.
///
/// Constant names and their string VALUES were read out of this machine's own SDK header
/// (`IOKit.framework/Headers/pwr_mgt/IOPMLib.h`) rather than taken from 35-RESEARCH.md, which
/// marked its pairing `[ASSUMED]` and declined to vouch for it. From that header:
///   `#define kIOPMAssertionTypePreventUserIdleDisplaySleep kIOPMAssertPreventUserIdleDisplaySleep`
///   `#define kIOPMAssertPreventUserIdleDisplaySleep        CFSTR("PreventUserIdleDisplaySleep")`
///   `#define kIOPMAssertionTypePreventUserIdleSystemSleep  kIOPMAssertPreventUserIdleSystemSleep`
///   `#define kIOPMAssertPreventUserIdleSystemSleep         CFSTR("PreventUserIdleSystemSleep")`
///   `kIOPMAssertionLevelOn = 255`, `typedef uint32_t IOPMAssertionID`
/// They are `CFSTR` macros, not exported symbols, so the string values are built here rather
/// than linked. These are also the exact names `pmset -g assertions` prints, which is what
/// makes this plan's Task 3 able to tell the two kinds apart by eye.
#[cfg(target_os = "macos")]
#[path = "wake_lock/macos.rs"]
mod macos_wake_lock;

/// Windows power assertions via `SetThreadExecutionState`.
///
/// THREAT T-35-33, and the reason this arm is a whole module rather than two calls:
/// `SetThreadExecutionState` sets a flag word on the CALLING THREAD, and the assertion lives
/// exactly as long as that thread does. A caller may run on a short-lived worker thread, so
/// calling it there would set flags on a thread that exits
/// moments later -- a silent no-op that no unit test can see and that `powercfg /requests`
/// would show as simply absent.
///
/// So the flags are owned by ONE dedicated thread that is created on first use and then lives
/// for the rest of the process. Every start/stop recomputes the whole flag word from the
/// registry and posts it to that thread. The kinds stay distinct: `ES_DISPLAY_REQUIRED` is set
/// only while a Display lock is held, so a download never keeps the screen lit.
#[cfg(target_os = "windows")]
#[path = "wake_lock/windows.rs"]
mod windows_wake_lock;

/// Linux power assertions via logind, held through `systemd-inhibit`.
///
/// The inhibitor lasts exactly as long as the command `systemd-inhibit` wraps, so the child is
/// STORED in the registry rather than spawned and forgotten -- a `systemd-inhibit` that exits
/// immediately takes its lock away with it. `cat` with a piped stdin we never write to is the
/// block: dropping our stdin handle ends `cat`, which ends `systemd-inhibit`, which releases
/// the lock without needing a signal (and logind releases it anyway if we are killed).
///
/// HONEST LIMITATION, not an oversight: logind has no display-specific inhibitor. `idle` is the
/// closest true equivalent, and the display kind uses it alone while the system kind adds
/// `sleep`. The two remain distinct -- a download does not take the display's lock and a game
/// does not block suspend -- but a desktop whose blanking is driven by its screensaver rather
/// than by logind's idle timeout may still blank during play. Task 3 marks Linux NOT ATTEMPTED.
#[cfg(target_os = "linux")]
#[path = "wake_lock/linux.rs"]
mod linux_wake_lock;

/// A human-readable label for the assertion, shown by `pmset -g assertions` (macOS) and
/// `systemd-inhibit --list` (Linux). Carries no user data -- just which of the two things
/// GameLib does is holding the machine awake.
fn wake_lock_reason(kind: WakeLockKind) -> &'static str {
    match kind {
        WakeLockKind::Display => "GameLib: a game is running",
        WakeLockKind::System => "GameLib: a download is in progress",
    }
}

/// Recompute and apply the Windows thread-global flag word from the whole registry.
/// No-op everywhere else, where assertions are per-id handles instead of a shared flag word.
#[cfg(target_os = "windows")]
fn wake_lock_sync_platform(registry: &WakeLockRegistry) -> Result<(), String> {
    let mut flags = windows_wake_lock::ES_CONTINUOUS;
    if registry.holds(WakeLockKind::System) || registry.holds(WakeLockKind::Display) {
        flags |= windows_wake_lock::ES_SYSTEM_REQUIRED;
    }
    if registry.holds(WakeLockKind::Display) {
        flags |= windows_wake_lock::ES_DISPLAY_REQUIRED;
    }
    windows_wake_lock::apply(flags)
}

#[cfg(not(target_os = "windows"))]
fn wake_lock_sync_platform(_registry: &WakeLockRegistry) -> Result<(), String> {
    Ok(())
}

/// Takes the OS assertion of `kind` and keeps its handle. Called only for the first holder of a kind.
fn wake_lock_acquire_platform(
    registry: &mut WakeLockRegistry,
    kind: WakeLockKind,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let assertion_id = macos_wake_lock::acquire(kind, wake_lock_reason(kind))?;
        registry.assertions.insert(kind, assertion_id);
    }

    #[cfg(target_os = "linux")]
    {
        let child = linux_wake_lock::acquire(kind, wake_lock_reason(kind))?;
        registry.inhibitors.insert(kind, child);
    }

    // Windows works its flag word out from the registry alone.
    #[cfg(target_os = "windows")]
    let _ = kind;

    wake_lock_sync_platform(registry)
}

/// Ends the OS assertion of `kind`. Called only when its last holder has gone. `when` is added to the failure line.
fn wake_lock_release_platform(registry: &mut WakeLockRegistry, kind: WakeLockKind, when: &str) {
    #[cfg(target_os = "macos")]
    if let Some(assertion_id) = registry.assertions.remove(&kind) {
        if let Err(e) = macos_wake_lock::release(assertion_id) {
            shell_eprintln!(
                "[shell] WARN: wake lock could not be released{when} ({e}) -- continuing"
            );
        }
    }

    #[cfg(target_os = "linux")]
    if let Some(child) = registry.inhibitors.remove(&kind) {
        if let Err(e) = linux_wake_lock::release(child) {
            shell_eprintln!(
                "[shell] WARN: wake lock could not be released{when} ({e}) -- continuing"
            );
        }
    }

    #[cfg(target_os = "windows")]
    let _ = kind;

    if let Err(e) = wake_lock_sync_platform(registry) {
        shell_eprintln!("[shell] WARN: wake lock could not be released{when} ({e}) -- continuing");
    }
}

/// Holds the OS power assertion of `kind_str` for one more owner and returns the id that lets go of it.
///
/// The OS assertion is taken only for the first holder of a kind (`hold_with`), under one registry lock, so two owners
/// cannot both take it (98.5-UAT #10). On a platform failure no id is handed out and nothing is recorded, so the next
/// asker tries again.
pub(crate) fn wake_lock_start_shared(kind_str: &str) -> Result<u32, String> {
    let kind = wake_lock_kind(kind_str)?;
    let mut registry = wake_locks()
        .lock()
        .map_err(|_| "wake_lock_start:registry-poisoned".to_string())?;
    registry
        .hold_with(kind, |registry| wake_lock_acquire_platform(registry, kind))
        .inspect_err(|e| {
            shell_eprintln!("[shell] WARN: wake lock could not be taken ({e}) -- continuing");
        })
}

/// Lets go of the hold `id` names; the OS assertion ends with the last holder of its kind. An unknown or already-released
/// id is reported, never panicked on.
pub(crate) fn wake_lock_stop(id: u32) -> Result<(), String> {
    let mut registry = wake_locks()
        .lock()
        .map_err(|_| "wake_lock_stop:registry-poisoned".to_string())?;
    registry.release_with(id, |registry, kind| {
        wake_lock_release_platform(registry, kind, "")
    })
}

/// Release every assertion still held, on the way out of the process.
///
/// THREAT T-35-31: an assertion that outlives the process keeps the machine awake with no UI
/// left to release it -- a worse failure than the sleeping-mid-download one this plan fixes.
/// macOS releases IOKit assertions when their owning process dies, but Linux's `systemd-inhibit`
/// children would be orphaned and Windows' flag thread never re-run, so this is not redundant.
/// Recovers a poisoned lock via `into_inner` rather than propagating: refusing to release on
/// the exit path is the one outcome worse than releasing from a poisoned registry.
pub(crate) fn wake_lock_release_all() {
    let Some(lock) = WAKE_LOCKS.get() else {
        return;
    };
    let mut registry = match lock.lock() {
        Ok(registry) => registry,
        Err(poisoned) => poisoned.into_inner(),
    };
    let ids: Vec<u32> = registry.held.keys().copied().collect();
    for id in ids {
        // The id was just read under this lock, so it is known. Each kind ends once, with its last holder.
        let _ = registry.release_with(id, |registry, kind| {
            wake_lock_release_platform(registry, kind, " at exit")
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- Wake lock (Phase 35 Plan 08, D-08, REQ-35-06) ----
    //
    // These cover the platform-INDEPENDENT half only: kind validation and the id registry.
    // The syscalls themselves are deliberately not unit-tested -- `IOPMAssertionCreateWithName`
    // and `SetThreadExecutionState` need a real OS power API that a `#[test]` cannot stand up,
    // and a mock of them would assert only that the mock was called. They are verified live at
    // this plan's Task 3 against `pmset -g assertions`.
    //
    // Every test below builds its OWN `WakeLockRegistry` rather than touching the process-global
    // `WAKE_LOCKS`: cargo runs tests in parallel threads within one process, so a shared global
    // registry would make id assertions order-dependent and flaky.

    #[test]
    fn wake_lock_kind_accepts_both_electron_kind_strings() {
        assert_eq!(
            wake_lock_kind("prevent-display-sleep"),
            Ok(WakeLockKind::Display)
        );
        assert_eq!(
            wake_lock_kind("prevent-app-suspension"),
            Ok(WakeLockKind::System)
        );
    }

    #[test]
    fn wake_lock_kind_maps_the_two_kinds_to_different_assertions() {
        // THREAT T-35-32, and the reason this assertion exists separately from the one above:
        // an implementation that returned `WakeLockKind::Display` for BOTH strings would pass
        // `wake_lock_kind_accepts_both_electron_kind_strings`'s Ok-ness but fail here. Collapsing
        // the kinds is the specific defect that would let the screen blank during play or hold
        // the display awake through an eight-hour download.
        assert_ne!(
            wake_lock_kind(WAKE_LOCK_KIND_DISPLAY),
            wake_lock_kind(WAKE_LOCK_KIND_SYSTEM)
        );
    }

    #[test]
    fn wake_lock_kind_rejects_anything_else_rather_than_defaulting() {
        // RED direction: a `_ => Ok(WakeLockKind::System)` default arm -- the silent collapse
        // T-35-32 describes -- would pass every other test in this module.
        for candidate in [
            "",
            "prevent-display-sleep ",
            "PREVENT-DISPLAY-SLEEP",
            "prevent-app-suspension-really",
            "prevent-sleep",
            "true",
        ] {
            assert!(
                wake_lock_kind(candidate).is_err(),
                "expected {candidate:?} to be rejected, not defaulted"
            );
        }
    }

    #[test]
    fn wake_lock_kind_error_does_not_echo_the_rejected_value() {
        // Same discipline as `deep_link_decision_reject_carries_a_byte_count_and_nothing_else`
        // (T-35-26): a rejected value is one this process did not expect, and it must not reach
        // a log file through the error string.
        let candidate = "would-be-logged-verbatim";
        match wake_lock_kind(candidate) {
            Err(e) => assert!(
                !e.contains(candidate),
                "error {e:?} echoed the rejected kind back"
            ),
            Ok(kind) => panic!("expected {candidate:?} to be rejected, got {kind:?}"),
        }
    }

    #[test]
    fn wake_lock_registry_allocates_unique_ids() {
        // T-35-31: two locks sharing an id would make one `stop` release the other's assertion
        // and strand the survivor forever.
        let mut registry = WakeLockRegistry::default();
        let first = registry.allocate(WakeLockKind::Display);
        let second = registry.allocate(WakeLockKind::System);
        let third = registry.allocate(WakeLockKind::Display);
        assert_ne!(first, second);
        assert_ne!(second, third);
        assert_ne!(first, third);
    }

    #[test]
    fn wake_lock_registry_never_allocates_zero() {
        // `launcher.ts`'s re-entry guard is `if (!powerDisplayId)`, which treats 0 as "no lock
        // held". Handing out 0 would make it take a SECOND display assertion on every launch
        // and leak the first -- a real T-35-31 leak reachable from ordinary use.
        let mut registry = WakeLockRegistry::default();
        for _ in 0..8 {
            assert_ne!(registry.allocate(WakeLockKind::Display), 0);
        }
    }

    #[test]
    fn wake_lock_registry_forget_returns_the_kind_its_id_names() {
        // The pairing assertion: `stop(id)` must resolve to the SAME lock `start` created, not
        // merely to some live lock.
        let mut registry = WakeLockRegistry::default();
        let display = registry.allocate(WakeLockKind::Display);
        let system = registry.allocate(WakeLockKind::System);
        assert_eq!(registry.forget(system), Ok(WakeLockKind::System));
        assert_eq!(registry.forget(display), Ok(WakeLockKind::Display));
    }

    #[test]
    fn wake_lock_registry_forget_on_an_unknown_id_errors_rather_than_panicking() {
        let mut registry = WakeLockRegistry::default();
        assert!(registry.forget(4242).is_err());
        // A double stop is the common real case: `launcher.ts` never clears `powerDisplayId`
        // after stopping it, so the same id can arrive twice. It must be a reported no-op.
        let id = registry.allocate(WakeLockKind::Display);
        assert!(registry.forget(id).is_ok());
        assert!(registry.forget(id).is_err());
    }

    #[test]
    fn wake_lock_registry_holds_tracks_each_kind_independently() {
        // The Windows arm recomputes its thread-global flag word from `holds`, so a `holds`
        // that answered for "any lock" rather than per-kind would set ES_DISPLAY_REQUIRED
        // during a download -- exactly the collapse T-35-32 forbids.
        let mut registry = WakeLockRegistry::default();
        assert!(!registry.holds(WakeLockKind::Display));
        assert!(!registry.holds(WakeLockKind::System));

        let system = registry.allocate(WakeLockKind::System);
        assert!(registry.holds(WakeLockKind::System));
        assert!(
            !registry.holds(WakeLockKind::Display),
            "a system lock must not imply a display lock"
        );

        let display = registry.allocate(WakeLockKind::Display);
        assert!(registry.holds(WakeLockKind::Display));

        assert!(registry.forget(display).is_ok());
        assert!(!registry.holds(WakeLockKind::Display));
        assert!(
            registry.holds(WakeLockKind::System),
            "releasing the display lock must not release the system lock"
        );

        assert!(registry.forget(system).is_ok());
        assert!(!registry.holds(WakeLockKind::System));
    }

    /// A registry of the test's own, with counts in place of the OS calls.
    #[derive(Default)]
    struct Counted {
        registry: WakeLockRegistry,
        started: Vec<WakeLockKind>,
        stopped: Vec<WakeLockKind>,
    }

    impl Counted {
        fn hold(&mut self, kind: WakeLockKind) -> u32 {
            let started = &mut self.started;
            self.registry
                .hold_with(kind, |_| {
                    started.push(kind);
                    Ok(())
                })
                .expect("the start succeeds")
        }

        fn release(&mut self, id: u32) -> Result<(), String> {
            let stopped = &mut self.stopped;
            self.registry.release_with(id, |_, kind| stopped.push(kind))
        }
    }

    #[test]
    fn two_owners_share_one_assertion_and_it_ends_with_the_last() {
        for first_goes_first in [true, false] {
            let mut counted = Counted::default();
            let first = counted.hold(WakeLockKind::Display);
            let second = counted.hold(WakeLockKind::Display);
            assert_ne!(first, second);
            assert_eq!(counted.started, [WakeLockKind::Display]);

            let (early, late) = if first_goes_first {
                (first, second)
            } else {
                (second, first)
            };
            counted.release(early).unwrap();
            assert_eq!(counted.stopped, [], "the other owner still holds it");
            counted.release(late).unwrap();
            assert_eq!(counted.stopped, [WakeLockKind::Display]);
        }
    }

    #[test]
    fn a_hold_of_one_kind_starts_and_ends_apart_from_the_other() {
        let mut counted = Counted::default();
        let display = counted.hold(WakeLockKind::Display);
        let system = counted.hold(WakeLockKind::System);
        assert_eq!(
            counted.started,
            [WakeLockKind::Display, WakeLockKind::System]
        );
        counted.release(display).unwrap();
        assert_eq!(counted.stopped, [WakeLockKind::Display]);
        assert!(counted.registry.holds(WakeLockKind::System));
        counted.release(system).unwrap();
        assert_eq!(
            counted.stopped,
            [WakeLockKind::Display, WakeLockKind::System]
        );
    }

    #[test]
    fn a_failed_start_leaves_no_hold_and_the_next_asker_starts_again() {
        let mut counted = Counted::default();
        let failed = counted
            .registry
            .hold_with(WakeLockKind::Display, |_| Err("no".to_string()));
        assert_eq!(failed, Err("no".to_string()));
        assert!(!counted.registry.holds(WakeLockKind::Display));
        counted.hold(WakeLockKind::Display);
        assert_eq!(counted.started, [WakeLockKind::Display]);
    }

    #[test]
    fn a_hold_released_twice_is_an_error_and_ends_nothing_more() {
        let mut counted = Counted::default();
        let first = counted.hold(WakeLockKind::Display);
        counted.hold(WakeLockKind::Display);
        counted.release(first).unwrap();
        assert!(counted.release(first).is_err());
        assert_eq!(counted.stopped, []);
        assert!(counted.registry.holds(WakeLockKind::Display));
    }

    #[test]
    fn a_hold_after_the_last_release_starts_a_fresh_assertion() {
        let mut counted = Counted::default();
        let first = counted.hold(WakeLockKind::Display);
        counted.release(first).unwrap();
        counted.hold(WakeLockKind::Display);
        assert_eq!(
            counted.started,
            [WakeLockKind::Display, WakeLockKind::Display]
        );
    }

    #[test]
    fn wake_lock_start_shared_rejects_an_unknown_kind_before_touching_the_os() {
        // Drives the real `wake_lock_start_shared` (not just the pure helper) to prove the rejection
        // survives the wrapper. Safe against the process-global registry precisely because it
        // must never allocate: a kind this invalid may not reach the platform arm at all.
        assert!(wake_lock_start_shared("prevent-everything").is_err());
    }

    #[test]
    fn wake_lock_stop_on_an_unknown_id_errors_rather_than_panicking() {
        // u32::MAX is never allocated first, so this exercises the global registry's
        // unknown-id path without depending on what other tests have put in it.
        assert!(wake_lock_stop(u32::MAX).is_err());
    }

    #[test]
    fn wake_lock_release_all_is_safe_to_call_with_nothing_held() {
        // The shutdown hook runs on every exit, including exits where no game ever ran and the
        // `OnceLock` was never initialised. It must not panic there.
        wake_lock_release_all();
    }
}

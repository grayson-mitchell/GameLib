---
phase: 94-humble-bundle-and-shortcuts
plan: 27
subsystem: backend
tags: [rust, humble, login-watch, sign-in, disconnect, probe, health, verdict, golden-replay, paused-clock, d-03, d-18, d-21, d-24, t-94-52, t-94-53, t-94-54]
status: complete

requires:
  - phase: 94-humble-bundle-and-shortcuts
    provides: 94-09 the user goldens and recordings (70 cases); 94-21/22 the secret owner (HumbleSecrets, read_secret, the invalidate-before-write order); 94-19 the typed stores and clear_on_disconnect; 94-23 session_status_of; 94-26 the shell's ShellActionTransport (the wiring pattern); login_window/humble_*.rs (the existing login webview ops)
provides:
  - "gamelib-humble::user::{login, disconnect, probe, sign_in}: start_login, reconnect, stop_login, notify_login_navigated, disconnect, probe_session, check_health_and_flag_expiry, get_user_details, is_logged_in, HumbleSignIn (the epoch), note_signed_in, note_signed_out, apply_verdict, sign_in_probe -> SignInProbeAnswer{outcome, applied}"
  - "ctx.rs: trait LoginWindow (open, cookies, cookies_for_domain, take_events, close, clear_cookies, clear_storage), HumbleCtx.login / login_watch / sign_in / user_agent_fallback, with_login, login_user_agent(); LoginWindowError, LoginCookie, CookieRead, NavEvent, StorageCount, StorageClearReport"
  - "src-tauri/src/humble_login.rs: ShellLoginWindow over the existing humble_login_* ops on the blocking pool, with pure parsers and a fixed-word error map; humble_dispatch::install wires it with with_login"
  - "ops humble_start_login, humble_reconnect, humble_stop_login, humble_login_navigated, humble_disconnect, humble_get_user_info, humble_check_health, humble_sign_in_probe, humble_is_logged_in (OPS stays sorted; none is wired to a channel until 94-29)"
  - "the humbleSignInChanged frame {isLoggedIn, note: signedIn|signedOut|null} through HumbleUi::send_to_sidecar, one per epoch bump"
  - "stores::clear_config_flag; user_agent::user_agent_fallback; tests/golden_user.rs replaying all 70 user goldens"
affects: [94-28, 94-29, 94-32]

requirements-completed: [SVC-04]

actuals:
  tokens: 33703
  tasks: 3
  commits: 5

plan_head_before: f64303fe93696b5e476ca4b50fe20ce1d8a36f5b
plan_head_after: 419dd05c245cdb0dabb58670af0b32805337162a

coverage:
  - id: C1
    description: "A successful Humble sign-in runs in the crate over the LoginWindow seam: the window opens with the plain Chrome user agent, the jar is polled every 1500 ms, a liveness proof precedes any decision on zero cookies, the candidate is validated by session-status before it is stored, both secrets are stored (invalidate before write), the signed-in flag is set and the expired flag cleared, one humbleSignInChanged frame is sent, the CSRF cookie is read and stored, one cookie-free humbleAuthState push goes out, and the window is closed"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "cd src-tauri && cargo test -p gamelib-humble --test golden_user (the_tracer_sign_in_replays_through_the_login_watch_the_secrets_and_the_frame: login-ory-session-authenticated, 7 seam calls, 3 keyring calls, 1 frame, 1 push, on a paused tokio clock with the recorded atMs of every call)"
        status: pass
    human_judgment: false
  - id: C2
    description: "Every login golden replays: the legacy cookie, ory over legacy, no CSRF cookie, a CSRF read failure, encryption unavailable, a stale expired flag cleared, reconnect keeping the seven user-state files, the throttle (3000 ms) and forced re-validation, the rejection-log collapse and 30 s heartbeat, a finished navigation event forcing validation and re-arming the deadline, the 10 minute deadline for a live jar and for a window that never opens, the dead cookie API aborting on the first tick, a live-then-empty jar polling on, a cookie read failure, a window open failure, a user-closed window, a drain failure, a transient validation failure retried at once, stop during validation writing nothing, stop while watching, stop before open resolves closing the orphan, stop and the navigation relay with no watch, and a second start tearing down the first"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_user: every_user_golden_in_the_manifest_replays (the 27 login goldens; each recorded seam call is matched on op, arguments and time, the keyring on op, slot, value and cache-cold, the wire through Replay, plus result, pushes, frames, fence, warning count and the bytes of every state file)"
        status: pass
    human_judgment: false
  - id: C3
    description: "A cancelled shutdown token ends a running watch and closes its window, as a stop does; the watch holds a humble-login registrant and a late-opening window is closed by an orphan closer"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_user: a_cancelled_shutdown_token_ends_a_running_watch_and_closes_its_window (login-stop-while-watching and login-live-then-empty-jar-keeps-polling, ended by the token)"
        status: pass
    human_judgment: false
  - id: C4
    description: "Disconnect never fails to the caller, fences the sync, clears config, library and sync, bumps the epoch and sends the signed-out frame, clears the keyring (cache invalidated before each delete), then wipes storage first and cookies last with the paired census, and leaves the seven user-state files and the Steam app-id cache byte-identical; each failing wipe step is one warning and the rest still run"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_user: the 13 disconnect goldens (stateAfter compared byte for byte over every file the golden holds, including the seven user-state files); disconnect-without-an-account"
        status: pass
    human_judgment: false
  - id: C5
    description: "The three-state probe, the health check with its CSRF backfill, getUserDetails and isLoggedIn replay; an absent or unreadable secret is unknown with no request; a 403, a 5xx and an unrecognised status are unknown; only anonymous or ended is expired"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_user: the 9 probe, 9 health and 2 user-details goldens"
        status: pass
    human_judgment: false
  - id: C6
    description: "D-24: Rust is the sole writer of the expired flag, userData and the sign-in epoch; the ten Humble verdict goldens replay (healthy clears, expired latches, unknown never writes, a moved epoch answers stale/applied false and writes and pushes nothing)"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_user: every_user_golden_in_the_manifest_replays asserts 10 verdicts and coverage.cases + verdicts == the manifest's 70; cargo test -p gamelib-humble --lib (the_sign_in_probe_takes_one_of_the_two_triggers, the user ops refuse stray arguments)"
        status: pass
    human_judgment: false
  - id: C7
    description: "T-94-52/53: no script-side cookie read and no per-URL cookie read in the Humble code, no cookie, value or label in any log line, the frame or the events; every shell error text collapses to a fixed word"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "grep -rc of the two forbidden reads over gamelib-humble/src and src/humble_login.rs == 0; golden_user asserts no log line carries a recorded cookie; cargo test --bin gamelib-shell humble (166 pass, including humble_login::tests)"
        status: pass
    human_judgment: false
  - id: C8
    description: "A real sign-in through the real login webview on each platform, a real disconnect leaving the jar empty, and the action transport reading as signed out afterwards"
    requirement: SVC-04
    verification:
      - kind: other
        ref: "owed to 94-29 (nothing is wired to a renderer channel yet) and 94-32 (live gate)"
        status: pending
    human_judgment: true
    rationale: "What the real WKWebView/WebView2 cookie store returns, and the sign-in provider's own behaviour, can only be observed live; the goldens replay the TypeScript's recorded answers"

tech-stack:
  added: []
  patterns:
    - "a login watch as a spawned task holding a shutdown registrant: a biased select over the token, the stop notify, the open resolution, the poll interval, the deadline and the navigation notify, with each seam call raced against all of them and recorded at call time"
    - "a non-cancellable commit (secret, flags, epoch, frame, CSRF, push) so a stop or a deadline can never leave a half-stored sign-in"
    - "an orphan closer for an open that resolves after the watch ended"
    - "a recorded-call-checking fake window: each call must be the next recorded seamCall (op, arguments, time) and answers what the recording answered or threw"
    - "a paused tokio clock with a settle that yields until nothing has called anything for three cycles (blocking-pool keyring calls inhibit auto-advance)"

key-files:
  created:
    - src-tauri/crates/gamelib-humble/src/user/mod.rs
    - src-tauri/crates/gamelib-humble/src/user/login.rs
    - src-tauri/crates/gamelib-humble/src/user/sign_in.rs
    - src-tauri/crates/gamelib-humble/src/user/probe.rs
    - src-tauri/crates/gamelib-humble/src/user/disconnect.rs
    - src-tauri/crates/gamelib-humble/tests/golden_user.rs
    - src-tauri/src/humble_login.rs
  modified:
    - src-tauri/crates/gamelib-humble/src/lib.rs
    - src-tauri/crates/gamelib-humble/src/ctx.rs
    - src-tauri/crates/gamelib-humble/src/stores.rs
    - src-tauri/crates/gamelib-humble/src/user_agent.rs
    - src-tauri/src/humble_dispatch.rs
    - src-tauri/src/main.rs

key-decisions:
  - "The LoginWindow trait mirrors the existing humble_login_* ops, not the plan's sketch: open(url, visible, user_agent), cookies(label, host, names) and cookies_for_domain(label, domain, names) (the two census directions the ops already have), take_events, close, clear_cookies(label, domain) and clear_storage(origin, user_agent). The futures are 'static so a seam call can be raced and abandoned without borrowing the watch."
  - "A shell error text never reaches the crate: LoginWindowError carries a fixed word (no-window, bad-args, timeout, failed, malformed), so a window label or an engine message cannot land in a log line (T-94-53)."
  - "The sign-in epoch is bumped by note_signed_in and note_signed_out, each sending one humbleSignInChanged frame, so the TypeScript pass hears every change the TS outcome owner would have noted. The harness maps the golden's noteSignInSucceeded and noteSignedOut notes to those two frames."
  - "stop and the app's shutdown token end a watch the same way (waiting, silent, window closed); a second start stops the first watch and waits for its task to finish before opening, so two windows are never open."
  - "The orphan closer gives up at shutdown rather than closing a late-opening window: the process is exiting and the window dies with it."
  - "humble_sign_in_probe takes {trigger} with exactly the two labels (boot-probe, humble-health-check) and refuses anything else with a fixed bad-args word."
  - "A clear that changes nothing (a store already empty) still persists the version envelope, because the TypeScript's clear() always rewrites the file; the golden for a never-signed-in profile holds those three files."

patterns-established:
  - "A scenario per golden id restates the TypeScript script beside the replay; nothing the TS recorded is typed in Rust, so a case with no scenario panics loudly"

duration: 46min
completed: 2026-12-07
---

# Phase 94 Plan 27: The Humble user and Rust-owned sign-in state Summary

**The Humble login watch, reconnect, stop, disconnect, session probe, health check, user details and the sign-in verdict run in the gamelib-humble crate over a new LoginWindow seam, with Rust as the one writer of the expired flag, userData and the sign-in epoch (one humbleSignInChanged frame per bump), and all 70 user goldens replay on a paused tokio clock.**

## Performance

- **Duration:** about 46 min wall clock, across one context reset
- **Tasks:** 3 of 3
- **Files:** 7 created, 6 modified

## Accomplishments

- **Login watch (tracer).** `start_login` and `reconnect` run the TypeScript's loop in a spawned task: the plain Chrome user agent, a 1500 ms poll, the liveness proof (`classify_cookie_read`: a jar that was never live is a dead API and aborts with `error`), the `ory_session_*` candidate (stored as `name=value`) ahead of the legacy `_simpleauth_sess` (stored bare), validation by session-status before anything is stored, a 3000 ms re-validation throttle that a finished navigation event or `humble_login_navigated` bypasses, the rejection and not-found log collapsing with a 30 s heartbeat, and the 10 minute deadline that a finished navigation re-arms. The commit is not cancellable, so a stop can never leave half a sign-in.
- **Shell seam.** `ShellLoginWindow` is the existing `humble_login_*` ops on the blocking pool, with pure parsers for the answers and a fixed-word error map. It adds no logging and never reads a cookie by any route but the ops' own.
- **Sign-in owner.** `HumbleSignIn` holds the epoch; a completed sign-in and a disconnect bump it and send the frame; `apply_verdict` is `applySignInVerdict`'s Humble arm (stale, unchanged, latched, cleared) and `sign_in_probe` answers `{outcome, applied}`.
- **Disconnect.** Fence first, then config/library/sync, the sign-out epoch and frame, the keyring, storage, and cookies last with the paired census. Every step is guarded: it never errors, and the seven user-state files and the Steam app-id cache are untouched.
- **Probe, health, details.** `probe_session` reads through `read_secret` under the trigger label (an absent or unreadable secret is unknown with no request), `check_health_and_flag_expiry` latches `expired` and pushes the cookie-free state or backfills the CSRF token through a hidden window, and `get_user_details` and `is_logged_in` read the store.
- **Replay.** `golden_user` replays all 70 goldens: 60 flows through a fake window, a golden-scripted keyring and the recorded wire on a paused clock, and the 10 verdicts. Each comparison covers the result, the seam calls (op, arguments, time), the keyring calls (including the cache being cold after an invalidate), pushes, frames, fence bumps, the warning count and the bytes of every state file. A deliberate change to the throttle constant broke 20 comparisons, so the harness does bite.

## Task Commits

1. **Task 1 (tracer): the watch, the seam, the sign-in owner, the shell window and the tracer golden** - `ac5c300e3` (feat)
2. **Task 2 red** - `cec4220ec` (test); **green** - `c76490932` (feat)
3. **Task 3** - `ee553373c` (test: the probe, health, details and verdict goldens, all 70), `419dd05c2` (test: the op argument handling)

Tracer feedback gate: the tracer's `<verify>` ran end to end (the golden, the shell humble tests, clippy and fmt for the crate) before the expansion. The shell clippy line cannot be green on this tree (see Deviations).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A clear that changes nothing left no file**
- **Found during:** Task 2 (`disconnect-without-an-account`)
- **Issue:** the host skips the write when a clear changes nothing, so a never-signed-in profile ended with no config, library or sync file; the TypeScript's `clear()` always rewrites them, and the golden holds the three envelope-only files.
- **Fix:** `clear_on_disconnect` sets and removes a throwaway key when the clear changed nothing, persisting the envelope.
- **Files modified:** `src-tauri/crates/gamelib-humble/src/stores.rs`
- **Commit:** `c76490932` (the failing test is `cec4220ec`)

**2. [Plan vs existing ops] The LoginWindow trait is not the plan's sketch**
- The plan listed `open(url, user_agent)`, `cookies(label)` returning a liveness count, `clear_cookies(origin)` and `clear_storage(origin)`. The existing ops take `open(url, visible, user_agent)`, `cookies(label, host, names)`, a second census-direction read `cookies_for_domain(label, domain, names)`, `clear_cookies(label, domain)` and `clear_storage(origin, user_agent)`, and the goldens record those arguments. The trait follows the ops (key-decisions).

**3. [Rule 3 - Blocking] HumbleCtx carries the runtime's user agent fallback**
- The plan says the user agent comes from `user_agent::standard_browser_user_agent`, which needs the runtime's own string. `HumbleCtx.user_agent_fallback` (derived from the platform until the shell sets one) and `login_user_agent()` supply it; `user_agent::user_agent_fallback(platform)` mirrors `appInfo.ts`. The goldens' `open` arguments pin the Mac string.

**4. [Harness] Secret-owner warnings in the warning count**
- The TypeScript oracle's log list does not capture the slot store's per-call failure lines (a failed keyring delete or read) but does capture its "memoized" line. The replay therefore leaves out Rust `secret ... failed` warnings from the count and counts the memoized ones. The keyring calls themselves are compared exactly.

**5. [Harness] The shutdown variant**
- A watch ended by the shutdown token writes one more line than a stop ("stopped by shutdown", a warning) and the op then answers its shutdown refusal in place of the outcome; the test accounts for both and compares everything else with the stop goldens. A late-opening window is not closed during shutdown (the orphan closer gives up), so the shutdown variant is run on the two goldens whose window is open at the time.

### Process deviations

- **TDD red/green.** Task 2 has a genuine red commit (the envelope case failed before `c76490932`). Task 3 has none: `probe.rs`, `sign_in.rs` and `disconnect.rs` compile together with the ctx and the ops, so they landed in Task 1's commit and the Task 3 commits are tests that already pass. They were still run against a broken constant to confirm they fail when the behaviour moves (the 20 failures above).
- **Worktree precondition.** The plan's precondition names the phase-94 worktree; this run was a sequential executor on `main`, as the dispatch said.
- **Verify commands.** `cargo clippy --bin gamelib-shell -- -D warnings` fails on 12 findings in files this plan did not touch (`store_embed/state.rs`, `native_gamepad_shape.rs`, `login_window/humble_open.rs`, `humble_helpers.rs`, `devtools.rs`, `shell_state.rs`), none in `humble_login.rs` or `humble_dispatch.rs`; `cargo clippy -p gamelib-humble --all-targets -- -D warnings` and `cargo fmt -p gamelib-humble --check` are clean. `cargo fmt -p gamelib-shell --check` was not run, because the shell carries someone else's uncommitted rustfmt diff in `ipc_contract.rs` that must not be touched; rustfmt was run on the exact files written instead. `npx prettier --check` does not apply: prettier has no parser for `.rs` (`--file-info` reports `inferredParser: null`).
- **Out of scope, deferred** (in `deferred-items.md`): `golden_app_id_resolver::the_real_capture_check_runs_once_it_is_recorded` fails now that `recorded/real` exists (94-10's capture); and the shell clippy findings above.

## Authentication Gates

None. The goldens use fake cookies and a fake keyring; nothing reached the OS Keychain or the network.

## Known Stubs

None. Nothing is wired to a renderer channel yet by design (94-29); the ops exist and are replayed.

## Threat Flags

None beyond the plan's threat model. T-94-52 (a wrong-domain cookie accepted): the candidate is read with the page host and the suffix match, validated by session-status before any store, and the Humble code holds no per-URL or script-side cookie read (grep count 0). T-94-53: the frame carries only `isLoggedIn` and a note, `humbleAuthState` keeps the display-safe shape, logs are fixed text, and `LoginCookie` has no `Debug`. T-94-54: 10 minute deadline, the liveness proof, per-watch stop and the `humble-login` registrant.

## Carry-forward

- 94-28 applies `humbleSignInChanged` on the TypeScript side; 94-29 wires the nine ops to channels. `humble_login_navigated` is the relay for the shell's navigation events and has no caller yet.
- The shell's `ShellLoginWindow` is untested against a real webview here (C8).

## Self-Check: PASSED

Verified after writing: every created file exists, and the five commits are ancestors of HEAD.

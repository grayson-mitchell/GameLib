---
phase: 94-humble-bundle-and-shortcuts
plan: 33
subsystem: humble
tags: [rust, humble, session-expiry, sign-in-probe, tauri-shell, gap-closure]

requires:
  - phase: 94-humble-bundle-and-shortcuts
    provides: "the Rust Humble sync, reveal, sign-in verdict path (apply_verdict, push_auth_state) and the hidden action transport"
provides:
  - "user::probe::flag_expired_and_push, the one epoch-fenced helper that latches `expired` and pushes humbleAuthState"
  - "the sync (both SessionExpired arms), the reveal's session-expired arm and the health check all report expiry through it"
  - "probe_session measures the action path the sync uses, so a vault-only session reads Expired"
  - "host-only redirect log line in the shell (IN-07)"
affects: [94-35 Keys screen re-sign-in prompt, 94-36 signed build, 94-37 live re-run of UAT item 1]

actuals:
  tokens: 9000
  tasks: 3
  commits: 6

plan_head_before: 65f5b857a250c89e7f106e5789790a78c0fa6022
plan_head_after: 6d6bf136b8638af685e5ba922b0131b8f7af0e24

tech-stack:
  added: []
  patterns:
    - "one epoch-fenced verdict helper shared by every path that finds a session unusable"
    - "probe a path by opening the same session the operation opens, mapping only signed-out errors to Expired"

key-files:
  created:
    - src-tauri/crates/gamelib-humble/tests/session_expiry.rs
  modified:
    - src-tauri/crates/gamelib-humble/src/user/probe.rs
    - src-tauri/crates/gamelib-humble/src/library/sync.rs
    - src-tauri/crates/gamelib-humble/src/library/reveal.rs
    - src-tauri/src/login_window/humble_action.rs
    - src-tauri/crates/gamelib-humble/tests/golden_library.rs

key-decisions:
  - "The helper answers Unchanged (writes and pushes nothing) for a config that is not signed in: push_auth_state would claim isLoggedIn true for an account that has no session to expire"
  - "The probe's action stage treats ActionError::Unavailable as Healthy (no webview in the context), so headless runs and every golden_user case keep the vault verdict"
  - "Any transient action-path error reads Unknown, which apply_verdict never latches or clears (prohibition: only a signed-out open flags expired)"
  - "No recorded fixture was edited: the new cases seed config through the crate's stores functions over the existing recordings"

requirements-completed: [SVC-04]

coverage:
  - id: D1
    description: "A signed-in sync answered session-expired latches the expired flag and pushes humbleAuthState once, through flag_expired_and_push"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-humble/tests/golden_library.rs#a_signed_in_sync_redirected_off_origin_flags_the_session_expired_and_pushes_it"
        status: pass
    human_judgment: false
  - id: D2
    description: "A reveal answered session-expired rolls back as before and latches and pushes through the same helper"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-humble/tests/golden_library.rs#a_signed_in_reveal_answered_401_rolls_back_flags_expired_and_pushes"
        status: pass
    human_judgment: false
  - id: D3
    description: "The helper applies nothing when a sign-in landed meanwhile (stale) or when expired is already latched"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-humble/tests/golden_library.rs#a_sign_in_that_lands_during_the_sync_leaves_the_fresh_session_unflagged"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-humble/tests/golden_library.rs#an_already_latched_session_is_not_written_or_pushed_again"
        status: pass
    human_judgment: false
  - id: D4
    description: "The sign-in probe opens one action session after a healthy vault verdict: signed-out reads Expired, opened reads Healthy and closes, unmeasurable reads Unknown, no transport keeps the vault verdict, an anonymous vault opens nothing"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-humble/tests/session_expiry.rs (5 tests)"
        status: pass
    human_judgment: false
  - id: D5
    description: "The shell redirect log line names the landed host only (IN-07)"
    verification:
      - kind: unit
        ref: "src-tauri/src/login_window/humble_action.rs#the_redirect_log_line_names_only_the_landed_host"
        status: pass
    human_judgment: false
  - id: D6
    description: "On a real v0.13.0 to Phase 94 upgrade the renderer's expiry surfaces fire for a vault-only session"
    requirement: SVC-04
    verification: []
    human_judgment: true
    rationale: "Needs the signed over-signed build and the live Humble site; planned as 94-36 (build) and 94-37 (re-run of 94-HUMAN-UAT.md item 1)"

duration: 66min
completed: 2026-12-07
status: complete
---

# Phase 94 Plan 33: Humble session-expiry gap (CR-01) Summary

**One epoch-fenced `flag_expired_and_push` helper now latches `expired` and pushes `humbleAuthState` from the sync, the reveal and the health check, the sign-in probe measures the hidden-webview path the sync really uses, and the shell's redirect line names only the landed host.**

## Performance

- **Duration:** 66 min
- **Tasks:** 3 (one tracer, two auto, all TDD)
- **Files:** 6 (1 created, 5 modified)

## Accomplishments

- `user::probe::flag_expired_and_push(ctx, epoch_at_start, ExpiryOrigin)` returns a `VerdictResult`. Order of guards: epoch moved (Stale), unreadable config (Unchanged), not signed in or already latched (Unchanged), then `set_config_flag(Expired)` and `push_auth_state(ctx, true)` (Latched). One info line per call, fixed words only. It touches no other store.
- Call sites: `run_sync`'s `Fetched::SessionExpired` arm and its post-pool `OrderOutcome::SessionExpired` arm (epoch captured in `sync_with`), `do_reveal_key`'s `session_expired` status (epoch captured at the top, after the rollback and audit), and `check_health_and_flag_expiry` (epoch captured before its probe; its body no longer calls `set_config_flag`).
- `probe_session`: after a healthy vault verdict it opens one session on `/home/library` through `open_session` (the sync's own open). Signed-out open: Expired. Opened: Healthy, guard dropped at once. `Unavailable`: Healthy silently. Anything else: Unknown plus a warning naming `action_error_word`.
- Shell: `landed_host_of` and `redirect_log_line` (host via `host_str()` only); `check_landed_origin` reuses `landed_host_of`; the log line keeps the literal prefix the UAT grep matches.
- Tests: four new in `golden_library.rs`, five in new `session_expiry.rs`, one in the shell. Every recorded golden replays unchanged (fixtures untouched).

## Task Commits

TDD red then green per task:

1. Task 1 (tracer): `bcc60e905` test (RED), `dbce44c90` feat (GREEN)
2. Task 2: `126d22a2d` test (RED for the reveal arm), `b7af3b7be` feat
3. Task 3: `65243c5b0` test (RED), `6d6bf136b` feat

## Verification

- `cargo test -p gamelib-humble --no-fail-fast`: every result line ok, no failures. The `the_real_capture_check_runs_once_it_is_recorded` failure the plan expected as pre-existing did not fail in this run.
- `cargo test --bin gamelib-shell humble`: 159 passed.
- `rustfmt --edition 2021 --check` over every touched `.rs` file: clean (`.rs` is not prettier-managed).
- `cargo +1.99.1 clippy -p gamelib-humble --all-targets`: no warnings. The workspace-wide clippy run did not finish: another working-tree process had a transient `crates/gamelib-steamlaunch/tests/zz_scratch_decl.rs` target that vanished mid-build (`could not compile gamelib-steamlaunch (test "zz_scratch_decl")`), so `meta/clippyRatchet.cjs` reported `build-finished success:false`. None of the diagnostics it listed are in the files this plan touched. The ratchet should be re-run in CI.
- All task acceptance greps passed (helper defined, called from sync x2, reveal, health check; health check body holds no `set_config_flag`; three new golden_library tests listed; five `#[tokio::test` in session_expiry.rs; fixtures diff clean).
- `graphify update .` run after the code commits.

## Deviations from Plan

### Auto-fixed Issues

None. Two small process notes, neither a code deviation:

- Task 1's shell test and implementation were written in one step, so the shell test was never seen failing; the golden_library tracer was (RED commit `bcc60e905`).
- Task 2's epoch-fence and latched-flag tests passed on first run, because Task 1 had already wired the sync arm through the helper; only the reveal test was RED (`126d22a2d`).

**Total deviations:** 0. **Impact:** none.

## Review findings this plan fixes (for the review workflow to reconcile; 94-REVIEW-DISPOSITION.md not edited)

- **CR-01** (blocks SVC-04): session-expired sync and reveal now surface as signed out; the probe no longer reads a vault-only session as Healthy.
- **IN-07**: the redirect log line names the landed host and nothing else.
- Partial WR-02: only the health check's latch is now epoch-fenced (the part the helper needed); no other WR-02 path is touched.

## Known Stubs

None.

## Threat Flags

None. T-94-77 to T-94-80 are mitigated as planned and tested (host-only line, epoch fence, Unknown-never-latches, display-safe push and fixed-word log lines).

## Issues Encountered

Workspace clippy ratchet could not complete for the unrelated transient scratch target above. The 94-VALIDATION.md "pre-existing failure" did not reproduce.

## Next

94-35 (Keys screen re-sign-in prompt, renderer) and 94-36/94-37 (signed build and the live re-run of UAT item 1) consume the state this plan now sends.

## Self-Check: PASSED

- Created file `src-tauri/crates/gamelib-humble/tests/session_expiry.rs` exists; all six task commits are ancestors of HEAD (`bcc60e905`, `dbce44c90`, `126d22a2d`, `b7af3b7be`, `65243c5b0`, `6d6bf136b`).

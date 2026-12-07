---
phase: 94
fixed_at: 2026-12-08T00:00:00Z
review_path: .planning/phases/94-humble-bundle-and-shortcuts/94-REVIEW.md
iteration: 1
findings_in_scope: 2
fixed: 2
skipped: 0
status: all_fixed
---

# Phase 94: Code Review Fix Report

**Fixed at:** 2026-12-08T00:00:00Z
**Source review:** .planning/phases/94-humble-bundle-and-shortcuts/94-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 2
- Fixed: 2
- Skipped: 0

Verification ran in the main checkout (`workflow.use_worktrees` is false), not an isolated worktree: `cargo clippy -p gamelib-humble --all-targets` is clean and `cargo test -p gamelib-humble` passes in full (349 unit tests, every integration test, including the golden verdict vectors).

## Fixed Issues

### WR-07: The per-order session-expired arm in the sync is unreachable, and the new `flag_expired_and_push` call in it is untested dead code

**Files modified:** `src-tauri/crates/gamelib-humble/src/library/sync.rs`, `src-tauri/crates/gamelib-humble/src/user/probe.rs`
**Commit:** da6046010
**Applied fix:** Took the review's first option. The speculative `flag_expired_and_push(ctx, epoch_at_start, ExpiryOrigin::Sync)` call is gone from the `OrderOutcome::SessionExpired` arm; the arm now returns `failed` and a comment says the variant has no producer and that a producer must add the call together with a test that drives it. `epoch_at_start` stays: the sync's discovery arm still uses it, so no parameter was dropped and the variant was not removed (the abort rule and summary count still read it). The `flag_expired_and_push` doc comment now says "the sync's discovery arm" instead of "two session-expired arms". Status: fixed, requires human verification (a necessity finding: it removes a call).

### IN-08: `latch_expired` duplicates the Expired branch of `decide`, with a different signed-in guard

**Files modified:** `src-tauri/crates/gamelib-humble/src/user/probe.rs`, `src-tauri/crates/gamelib-humble/src/user/sign_in.rs`, `src-tauri/crates/gamelib-humble/tests/session_expiry.rs`
**Commit:** bed073f0e
**Applied fix:** `decide`'s `ProbeOutcome::Expired` arm now calls `latch_expired` (made `pub(super)`), so there is one latch routine. The `is_logged_in` guard was kept for both paths: a config that is not signed in has no session to expire, and `push_auth_state` would report `isLoggedIn: true` for it. The Healthy arm now loads its own config (the shared load moved out of the common prefix) and the unused `set_config_flag` import was dropped. A new test, `an_expired_verdict_against_a_not_signed_in_config_does_not_latch_and_pushes_nothing`, drives `sign_in_probe` with an expired verdict against a not-signed-in config and asserts no flag and no push. Behaviour change to note: the sign-in probe's Expired verdict no longer latches or pushes for a not-signed-in config (previously it did); no golden vector depended on that. Status: fixed, requires human verification (a logic change to which guard applies).

---

_Fixed: 2026-12-08T00:00:00Z_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_

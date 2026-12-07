---
phase: 94-humble-bundle-and-shortcuts
reviewed: 2026-12-08T00:00:00Z
depth: standard
files_reviewed: 17
files_reviewed_list:
  - src-tauri/crates/gamelib-humble/src/library/reveal.rs
  - src-tauri/crates/gamelib-humble/src/library/sync.rs
  - src-tauri/crates/gamelib-humble/src/user/probe.rs
  - src-tauri/crates/gamelib-humble/tests/golden_library.rs
  - src-tauri/crates/gamelib-humble/tests/session_expiry.rs
  - src-tauri/crates/gamelib-shortcuts/src/icons.rs
  - src-tauri/crates/gamelib-shortcuts/src/linux.rs
  - src-tauri/crates/gamelib-shortcuts/src/mac.rs
  - src-tauri/crates/gamelib-shortcuts/tests/common/mod.rs
  - src-tauri/crates/gamelib-shortcuts/tests/desktop_exec_quoting.rs
  - src-tauri/crates/gamelib-shortcuts/tests/golden_add.rs
  - src-tauri/crates/gamelib-shortcuts/tests/golden_text.rs
  - src-tauri/crates/gamelib-shortcuts/tests/run_sh_quoting.rs
  - src-tauri/src/login_window/humble_action.rs
  - src/frontend/screens/Humble/Keys/__tests__/index.test.tsx
  - src/frontend/screens/Humble/Keys/index.css
  - src/frontend/screens/Humble/Keys/index.tsx
findings:
  critical: 0
  warning: 1
  info: 1
  total: 2
  necessity: 1
status: issues_found
---

# Phase 94: Code Review Report (round 2)

**Reviewed:** 2026-12-08T00:00:00Z
**Depth:** standard
**Files Reviewed:** 17
**Status:** issues_found

## Summary

Round 2 re-review of the gap-closure plans 94-33 (Humble session expiry), 94-34 (`run.sh` single-quoting, control characters in icon names and `Icon=`) and 94-35 (Keys screen expired-session warning). I read `git diff 1929dc172 HEAD` for every listed file and the surrounding code: `sign_in.rs` (`HumbleSignIn`, `apply_verdict`, `decide`, `push_auth_state`), `library_action.rs` (`open_session`, `is_signed_out`, `get_library_orders`), `redeem.rs`, `disconnect.rs`, `proof.rs`, `signInProbe/pass.ts` and `WarningMessage`. I also ran `cargo test -p gamelib-humble --test session_expiry --test golden_library`: 23 passed, 0 failed. No Humble key, cookie or token value was read or copied.

**Round-1 items closed by these plans (no heading, by design):**

- CR-01 is fixed. The sync's discovery arm, the per-order arm and the reveal's `session_expired` arm now all end in `flag_expired_and_push`, which is fenced by the epoch captured at the start of the operation. `probe_session` confirms a healthy vault verdict on the action path (`open_session` on `/home/library`, the sync's own open), so a vault-only session reads `expired`. An unmeasurable open (`PageTimeout`, `Busy`, `Shutdown`) reads `unknown` and never clears a latch. The worst-case probe (20 s page timeout plus 4 s settle) fits inside the 45 s `SIGN_IN_PROBE_BOUND_MS`. The new tests cover each path, including the stale-epoch case and the already-latched case.
- IN-07 is fixed. `redirect_log_line` names only the landed host (no port, userinfo, path, query or fragment), and a unit test pins that.
- WR-02 (health-check epoch fence) is fixed. `check_health_and_flag_expiry` captures the epoch before the probe and applies its verdict through the fenced helper.
- WR-04 is fixed in both layers. `is_plain_file_name` rejects every `char::is_control` character, and `desktop_entry` drops an `Icon=` line whose path holds one. A test pins that a newline carrying `Exec=touch pwned` adds no key.
- WR-05 is fixed. `run.sh` single-quotes the executable through `sh_single_quote`, and `run_sh_quoting.rs` runs a script whose install path holds `$HOME`, backticks, `\`, `"`, `'` and `$(touch pwned)` and checks that nothing runs. `proof.rs` does not depend on the executable's quoting, so `remove` still proves bundles written in either form.
- 94-35 is sound. `humble.expired` flows from `applyHumbleAuthState`, the key `gamelib:library.signIn.expired` exists, the Reconnect button navigates to the fixed in-app route only, the banner has no account name, and the sync-error banner yields to it.

**Round-1 items not re-reported:** WR-01 (adapter pre-post failure keeps the REVEALED stamp), WR-03 (sign-in commit ignores a secret write failure), WR-06 (dev vault creation) and IN-01 to IN-06 live in files outside this scope. IN-04's comment in `reveal.rs` no longer matches the round-1 description.

Two new findings follow.

## Warnings

### WR-07: The per-order session-expired arm in the sync is unreachable, and the new `flag_expired_and_push` call in it is untested dead code

**File:** `src-tauri/crates/gamelib-humble/src/library/sync.rs:325-335`
**Category:** necessity
**Issue:** 94-33 added `flag_expired_and_push(ctx, epoch_at_start, ExpiryOrigin::Sync)` to the `results.iter().any(|r| r.outcome == OrderOutcome::SessionExpired)` arm. The code comment admits that no producer of that outcome exists. The repo bears this out: `OrderResult` is built only at `sync.rs:534` (`Transient`) and `sync.rs:673` (`Ok`), and the other `OrderOutcome::SessionExpired` mentions are the `.any` read, the abort rule at `:411`, the summary count at `:433` and the pool test at `:824`. The state the call guards against cannot occur in this stack, yet the call adds an `epoch_at_start` parameter, a second `flag_expired_and_push` call site and an expiry latch that no test drives. A future change that starts producing the outcome would also have no test showing it flags and pushes. The speculative call looks like coverage of "both arms" while only the first arm is exercised (`a_signed_in_sync_redirected_off_origin_...`).
**Fix:** Either remove the helper call from this arm and leave a one-line comment that the variant has no producer, or drop the variant and its arm until a producer exists. If the arm is kept as a deliberate seam, add a unit test that drives `run_sync` with a stub order result of `SessionExpired` and asserts the flag latches and one `humbleAuthState` is pushed.

## Info

### IN-08: `latch_expired` duplicates the Expired branch of `decide`, with a different signed-in guard

**File:** `src-tauri/crates/gamelib-humble/src/user/probe.rs:177-193` (compare `src-tauri/crates/gamelib-humble/src/user/sign_in.rs:~159-170`)
**Issue:** `latch_expired` re-implements `decide`'s `ProbeOutcome::Expired` arm: epoch check, config read, already-latched skip, `set_config_flag(Expired)`, `push_auth_state(true)`. The two copies have already drifted. `latch_expired` refuses a config whose `is_logged_in` is false (`VerdictResult::Unchanged`), while `decide` latches and pushes `isLoggedIn: true` for such a config. The same expired verdict therefore yields different state depending on whether it came from the sign-in probe (`apply_verdict`) or from a sync, reveal or health-check path. One of the two guards is wrong, or both are right for different reasons, and a reader cannot tell which. Because `check_health_and_flag_expiry` previously flagged unconditionally, the guard also changes that function's behaviour for a not-signed-in config, and no test covers it.
**Fix:** Have `decide`'s Expired arm call `latch_expired` so there is one latch routine, and decide once whether the `is_logged_in` guard applies to both. Add a test for an Expired verdict against a not-signed-in config.

---

_Reviewed: 2026-12-08T00:00:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

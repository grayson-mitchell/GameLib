---
phase: 94-humble-bundle-and-shortcuts
plan: 26
subsystem: backend
tags: [rust, humble, reveal, action-transport, webview, claim, overrides, gift-link, golden-replay, d-08, d-26, c2, c4]
status: complete

requires:
  - phase: 94-humble-bundle-and-shortcuts
    provides: 94-23 the action seam, the redeem adapter and ActionReplay; 94-25 the library sync, the fence and the key reads; 94-19 the typed stores; 94-08 the library goldens and recordings; login_window/humble_action.rs (the hidden-webview op)
provides:
  - "gamelib-humble::library::{reveal, redeemed, annotations, overrides, gift}: reveal_key (C2 block, cooldown, write-ahead, bound), get_revealed_key_value, mark_redeemed, undo_redeemed, get_claim_annotations, set/clear_ownership_override, record_gift_link_opened; RevealOutcome, RevealFlight"
  - "ops humble_reveal_key, humble_get_revealed_key_value, humble_mark_redeemed, humble_undo_redeemed, humble_get_claim_annotations, humble_set_ownership_override, humble_clear_ownership_override, humble_record_gift_link_opened (OPS stays sorted)"
  - "src-tauri/src/humble_action_transport.rs: ShellActionTransport (HumbleActionTransport over open/post/close_action_session on the blocking pool), ACTION_USER_AGENT, map_action_error, map_reply; humble_dispatch::install wires it with with_action"
  - "the four gate lines in login_window/humble_action.rs reach gamelib.log through shell_log; the two failure lines through shell_log_detail"
  - "adapter::redeem::key_page_path builds the real order-page address /home/library/content/<id>"
  - "stores::{delete_stamp, delete_local_redeemed}; HumbleCtx.reveal_flight; golden_library runs all 51 library goldens"
affects: [94-27, 94-28, 94-29, 94-32]

requirements-completed: [SVC-04]

actuals:
  tokens: 21352
  tasks: 3
  commits: 5

plan_head_before: f6eb7a0a5259ed3fbe009793988c6da7f9023ce2
plan_head_after: 725dff17249e2aab41a7824fc1e371b06354e158

coverage:
  - id: C1
    description: "The reveal runs in the crate and replays every library reveal golden: the server-side re-validation (unknown key, already revealed, unresolved keyindex: ineligible), the cooldown, no credentials failing before the write-ahead, the three errorKind rejections rolling the flag back, 401, an unrecognised body, the Cloudflare-style HTML 403 and the 403 cooldown, the 5xx ambiguous keep, success with the value stored and carried through a re-sync, an override then reveal, and the concurrent duplicate posting once"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "cd src-tauri && cargo test -p gamelib-humble --test golden_library (every_runnable_golden_replays: 51 goldens, 17 reveal cases; a_reveal_opens_one_session_on_the_orders_page_and_posts_once_through_the_action_transport)"
        status: pass
    human_judgment: false
  - id: C2
    description: "C2: an owned-elsewhere key (exact or fuzzy) answers owned_blocked and writes a c2_block audit line, with zero action sessions opened and zero requests made on either seam"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_library: reveal-owned-elsewhere-is-blocked-without-a-redeem-request; an_owned_elsewhere_key_opens_no_session_and_makes_no_request"
        status: pass
    human_judgment: false
  - id: C3
    description: "The reveal has one route: the redeem goes through ctx.action (open count one, post count one per reveal, closed on every path) and no next-action request reaches Http"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_library: a_reveal_opens_one_session_on_the_orders_page_and_posts_once_through_the_action_transport (both replays finish clean); replay_case asserts opens == recorded POST count and opens == closes for every golden"
        status: pass
    human_judgment: false
  - id: C4
    description: "C4: with a distinctive key value substituted into the recording, the value appears only in the reveal result, in humble_get_revealed_key_value and in the library cache's internal field; in no log line, no pushed event, no other op result and no other Humble file"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_library: a_revealed_key_value_reaches_no_log_line_event_or_other_result; assert_no_secret_in after every replayed case"
        status: pass
    human_judgment: false
  - id: C5
    description: "Mark and undo redeemed, the settle-declined record (written only when undoing an ownership-exact settle, and a recompute then does not re-settle), the claim annotations and the audit trail replay their goldens with identical state bytes"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_library: mark-redeemed-*, undo-redeemed-*, claim-annotations-cover-every-cached-key, steam-exact-owned-revealed-key-auto-settles-to-redeemed"
        status: pass
    human_judgment: false
  - id: C6
    description: "ASVS V4: the override op refuses anything but a fuzzy match, the gift-link op refuses anything but an owned-elsewhere UNREVEALED key, each inside the op and writing nothing when refused; clear and the override map replay"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_library: override-*, gift-link-*, reveal-after-an-override-is-allowed; the_reveal_ops_refuse_a_bad_argument_with_a_fixed_word"
        status: pass
    human_judgment: false
  - id: C7
    description: "The shell's transport: every crate request passes action_open_args and action_post_args (disallowed header, cross-origin referrer and path, non-Humble page all refused), every humble_action_* error string maps to a fixed ActionError keeping only a redirect's host, the reply maps its six fields and drops the url; installed into the one HumbleCtx; the gate lines reach gamelib.log"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "cd src-tauri && cargo test --bin gamelib-shell humble_action (70 pass: the op's 61 and the transport's 9); pnpm exec jest shellLogCategoryOnly.test.ts tauriShellSource.test.ts (356 pass)"
        status: pass
    human_judgment: false
  - id: C8
    description: "A real reveal posted from the hidden webview through Cloudflare against Humble, on the real order-page address, and the gate lines read from gamelib.log"
    requirement: SVC-04
    verification:
      - kind: other
        ref: "owed to 94-29 (dev smoke of the library POST) and 94-32 item 2 (the reveal); nothing here is wired to a renderer channel"
        status: pending
    human_judgment: true
    rationale: "Cloudflare's decision about a real WKWebView post, and whether the order-page id is the row's id, can only be observed live"

tech-stack:
  added: []
  patterns:
    - "an in-flight set keyed gamekey:machineName, claimed synchronously before the first await and released by a Drop slot, so a duplicate irreversible post cannot start and a dropped future frees the key"
    - "write-ahead before the one irreversible post, and a write-ahead that cannot be written sends nothing"
    - "the shell's transport re-validates through the op's own argument parsers rather than trusting the crate, and maps every error string to a fixed category"
    - "a recorded-address map in split_recorded: the goldens keep pinning everything but the one address the plan deliberately changed"

key-files:
  created:
    - src-tauri/crates/gamelib-humble/src/library/reveal.rs
    - src-tauri/crates/gamelib-humble/src/library/redeemed.rs
    - src-tauri/crates/gamelib-humble/src/library/annotations.rs
    - src-tauri/crates/gamelib-humble/src/library/overrides.rs
    - src-tauri/crates/gamelib-humble/src/library/gift.rs
    - src-tauri/src/humble_action_transport.rs
  modified:
    - src-tauri/crates/gamelib-humble/src/lib.rs
    - src-tauri/crates/gamelib-humble/src/ctx.rs
    - src-tauri/crates/gamelib-humble/src/stores.rs
    - src-tauri/crates/gamelib-humble/src/library/mod.rs
    - src-tauri/crates/gamelib-humble/src/adapter/redeem.rs
    - src-tauri/crates/gamelib-humble/src/action/replay.rs
    - src-tauri/crates/gamelib-humble/tests/golden_library.rs
    - src-tauri/src/humble_dispatch.rs
    - src-tauri/src/login_window/humble_action.rs
    - src-tauri/src/main.rs

key-decisions:
  - "The reveal's one route is the 94-23 redeem_entitlement through ctx.action; the shell implements it over the hidden webview. No second route and no fallback is built (reqwest cannot carry the redeem, and the old hidden-window arm cannot send Next-Action). That arm stays untouched until 94-32 deletes it."
  - "A write-ahead that cannot be written (audit or revealed stamp) answers failed and sends nothing: a key consumed with no record is the outcome the write-ahead exists to prevent."
  - "After a successful post, a cache or audit write that fails does not lose the key: the caller still gets revealed with the value and a fixed warning is logged. The TypeScript would have caught the throw as ambiguous and dropped a key Humble had already consumed."
  - "humble_reveal_key returns the key in its result (status revealed), exactly as the goldens record, because the guided claim flow shows it from that result. The plan's 'only op that returns a key value' is therefore read as: no log, event or OTHER op result carries one, and humble_get_revealed_key_value is the only op that reads one back from storage."
  - "Override, clear and gift-link ops take { machineName } (strict, deny_unknown_fields), not the TypeScript handlers' bare string; the 94-29 switch wraps it."
  - "The reveal page address is /home/library/content/<id> (the real address in the 94-10 HAR), the carry-forward from 94-23 resolved by changing key_page_path, the single place. <id> is taken to be the library row's id; a wrong one fails safe (no redeem action on the page, so no post)."

patterns-established:
  - "Rust-only tests that restate an unrecorded harness step per case (the clock advance, the signed-out session), as 94-25 did for the clock"

duration: 150min
completed: 2026-12-07
---

# Phase 94 Plan 26: Key actions and the shell's action transport Summary

**The Humble reveal runs in Rust with the TypeScript's rules (C2 block, cooldown, write-ahead, single flight, no key in any log or event), posted from the hidden webview through a new shell transport that re-validates every request through the op's own parsers; mark, undo, annotations, overrides and the gift link replay all 51 library goldens.**

## Performance

- **Duration:** about 150 min
- **Tasks:** 3 of 3 (the tracer, then two TDD tasks with red commits)
- **Files:** 6 created, 10 modified

## Accomplishments

- **Reveal (tracer).** `reveal_key` follows the TypeScript's step order exactly: eligibility, C2, the shared cooldown, keyindex, session, write-ahead, the single redeem, reconciliation. It holds a `humble-reveal` registrant for the whole reveal and a per-key `RevealFlight` slot. All 17 reveal goldens replay, including the concurrent duplicate that posts once (the test transport yields at the open so the two calls interleave, as a real webview does).
- **Shell transport.** `ShellActionTransport` runs the op's open, post and close on the blocking pool (`tauri::async_runtime::spawn_blocking`, which needs no ambient runtime), passes every crate request through `action_open_args` / `action_post_args`, opens with no user-agent override (`ACTION_USER_AGENT = None`), and maps every `humble_action_*` string to a fixed `ActionError`, keeping only a redirect's host. `humble_dispatch::install` adds it with `with_action`; `build_ctx` keeps the crate default so no shell test opens a window.
- **Log routing.** The open-success, redirect, post-status and idle-close lines now go through `shell_log` with their text unchanged, so a bundled app writes them to gamelib.log; the window-build and script-injection failures go through `shell_log_detail`.
- **Mark, undo, annotations.** Undo of an `ownership-exact` settle writes the settle-declined record and a later recompute does not re-settle; `revealRefusedAt` is derived from the audit trail, never stored.
- **Overrides and gift link.** The fuzzy-only and owned-elsewhere-and-UNREVEALED checks live in the ops; refusals write nothing.
- **Carry-forward from 94-23 resolved.** `key_page_path` now builds `/home/library/content/<id>`, and `split_recorded` maps the goldens' recorded `/home/library/REDACTED` to the real shape (path and `Referer`) so everything else a golden pins is still pinned.

## Task Commits

1. **Task 1 (tracer): reveal, shell transport, log routing** - `19aa90557` (feat)
2. **Task 2 red** - `4e2c6138a` (test); **green** - `61d529e2d` (feat)
3. **Task 3 red** - `a1daa9ac8` (test); **green** - `725dff172` (feat)

Tracer feedback gate: the tracer's whole `<verify>` ran end to end (reveal goldens, shell humble_action tests, the two jest source gates, fmt, and clippy for the crate) before Task 2 started. Shell clippy cannot be green for a reason outside this plan (Deferred Issues).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Audit record field order**
- **Found during:** Task 1 (the first reveal golden failed on `humble_audit.json` bytes)
- **Issue:** 94-19's `AuditRecord::to_entry` wrote `outcome` before `title`; `appendAudit` builds `event, at, title, platform, outcome`, and the reveal goldens' bytes carry that order. 94-25's only audit writer had no outcome, so nothing caught it.
- **Fix:** `outcome` goes last.
- **Files modified:** `src-tauri/crates/gamelib-humble/src/stores.rs`
- **Commit:** `19aa90557`

**2. [Rule 3 - Blocking / carry-forward] The reveal's order-page address**
- **Found during:** Task 1 (94-23's carry-forward)
- **Issue:** the TypeScript, the goldens and `key_page_path` use `/home/library/<gamekey>`; the operator's HAR shows the real address has a `content` segment.
- **Fix:** `key_page_path` builds `/home/library/content/<id>`; `split_recorded` maps the recorded address (request path and `Referer`) to it so the goldens still replay. Whether `<id>` is the row's id cannot be settled offline (`recorded/real/NOTES.md` item 21): recorded in `deferred-items.md` for 94-32 item 2 with the fallback fields named. A wrong id fails safe.
- **Files modified:** `adapter/redeem.rs`, `action/replay.rs`
- **Commit:** `19aa90557`

**3. [Plan text vs golden] The gift link writes no audit line**
- The plan's wording ("writes `humble_gifted_at` and the audit") disagrees with the golden, whose `stateAfter` for the gift case has no `humble_audit.json`, and with the TypeScript. The golden wins: only `humble_gifted_at` is written.

**4. [Plan text vs golden] `humble_reveal_key` returns the key**
- See key-decisions: the golden's result is `{status: revealed, key}`; the claim flow reads it. The C4 assertion is over everything else.

**5. [Rule 2 - Missing critical] Write-ahead failure and post-success persistence failure**
- A write-ahead that cannot be written sends nothing (the TypeScript would have thrown before the post anyway, as an uncaught store error). A post that succeeded but whose cache write failed still returns the key. Both pinned (`a_reveal_that_cannot_write_its_write_ahead_record_sends_nothing`).

### Harness restatements (as 94-25 did for the clock)

- `reveal-then-resync-carries-the-value-forward`: the second sync is 60 s later (the TypeScript harness's unrecorded `advance`).
- `reveal-without-credentials-fails-before-the-write-ahead`: the TypeScript harness took the session away between the sync and the reveal, unrecorded; the harness signs out before that reveal.
- `revealKey x2`: a transport that yields once at the open, because the recorded transport answers at once and would finish the first reveal before the second is polled.

## Authentication Gates

None.

## Deferred Issues

- `cargo clippy --bin gamelib-shell -- -D warnings` fails with 12 errors in files this plan did not touch (toolchain 1.99 against the 1.77.2 MSRV; `store_embed/state.rs`, `native_gamepad_shape.rs`, `login_window/humble_open.rs`, `devtools.rs`, `humble_helpers.rs`, `shell_state.rs`). None is in a file 94-26 changed. Logged in `deferred-items.md`.
- `gamelib-humble` `golden_app_id_resolver::the_real_capture_check_runs_once_it_is_recorded` still fails (the known 94-10 tripwire, not 94-26's).
- **Working-tree residue (not committed):** `src-tauri/src/ipc_contract.rs` carries a rustfmt-only diff (about 1,400 lines) from one `cargo fmt -p gamelib-shell` run made by mistake. Reverting it with `git checkout -- src-tauri/src/ipc_contract.rs` was denied by the permission classifier, so it was left alone and is not staged anywhere. `git checkout -- src-tauri/src/ipc_contract.rs` clears it.

## Known Stubs

None. The transport is complete; nothing is wired to a renderer channel yet, by design (94-29's one-commit switch).

## Threat Flags

None beyond the plan's threat model. T-94-72 (crate values reaching the in-page script) is mitigated and tested (the op's parsers refuse a cookie or origin header, a cross-origin referrer or path, and a non-Humble or userinfo page URL); T-94-73 (gamelib.log) is mitigated by `shellLogCategoryOnly.test.ts` passing with the moved lines.

## Next Phase Readiness

- 94-27 onward can call the eight new ops; 94-29 wraps the override and gift-link bare string into `{ machineName }` and wires the channels.
- 94-32 item 2 owns the live proof of the reveal and of the `content/<id>` page address. If the gate post shows Cloudflare's block page, the lever is `ACTION_USER_AGENT` (one line).

## Self-Check: PASSED

All created files exist (`reveal.rs`, `redeemed.rs`, `annotations.rs`, `overrides.rs`, `gift.rs`, `humble_action_transport.rs`) and commits `19aa90557`, `4e2c6138a`, `61d529e2d`, `a1daa9ac8`, `725dff172` are ancestors of HEAD.

---
phase: 94-humble-bundle-and-shortcuts
plan: 32
subsystem: live-gate
tags: [live-gate, macos, signed-build, humble, cloudflare, d-08, d-09, d-10, d-26]
status: complete

requires:
  - phase: 94-humble-bundle-and-shortcuts
    provides: 94-31 the signed base v0.13.0 and the signed Phase 94 v0.15.2 builds and their identity table
provides:
  - 94-HUMAN-UAT.md amended against the built code, then scored (status complete; 4 passed, 1 issue)
  - 94-VALIDATION.md "## Live gate (94-32)" with the debug record's unverified items discharged or withdrawn
  - the old hidden-window reveal post deleted (D-26), the exfil host constant and humble_login_clear_storage kept
  - four todos (one escalated, three new)
affects: [94-verify, 99]

requirements-completed: []

actuals:
  # chars/4 over `git diff plan_head_before..plan_head_after` (135733 chars; .planning included)
  tokens: 33900
  tasks: 3
  commits: 4

plan_head_before: c443841d0c401bb331e1a4dcb620c776c9fb6309
plan_head_after: d4845da7acf0a854a7747aafaacb3bfb255d1ce8

key-decisions:
  - "Item 2 is scored pass on the action transport although the Mark and Undo half was not exercised: a Steam key with Steam signed in takes the one-click Activate path, which reveals and redeems"
  - "The deletion of the reveal post went ahead on the strength of the 200 post on a signed build (D-26 as re-decided in 94-26)"
  - "Item 1 is an issue, not a block: no Keychain prompt, but the first Sync after the upgrade redirected off origin"

duration: one session of Task 1, the operator's gate run (17:08 to 18:35 local), and Task 3
completed: 2026-12-07
---

# Phase 94 Plan 32: the live macOS gate Summary

**The signed v0.15.2 build installed over the signed v0.13.0 shows no Keychain prompt and posts both Humble server actions through the hidden webview at status 200 (reveal 104 bytes, ten library pages 2550 to 7302 bytes), but the first Sync after the upgrade redirects off origin until the user re-signs in (item 1 issue); items 2 to 5 pass and the old hidden-window reveal post is deleted.**

## What was done

- **Task 1 (`7e79f60a4`, `214041d90`).** Re-checked every Required literals row against the shipped Rust and amended the contract: the sync-complete, reveal, iconless, disconnect, store-write and `humble_action_*` literals are confirmed or amended with their `file:line`; the macOS `.app` written line and the shortcuts.vdf apply line have no Rust emitter (the evidence moves to disk and the toast); the debug record's `live_gate_recipe` and `unverified` list were imported as amended rows; P5, item 1, Test 1, Test 6, the golden-invisible and withdrawn rows were amended for the base build's blocked Sync. Task 1 found the 15-minute denial cooldown the base build's expected `access_denied` leaves in `humble_sync`; the run waited it out (base Sync 17:15:03, 94 launch 17:31:33, cooldown-skips 0).
- **Task 2 (operator).** One launch of the signed 94 build over the signed base, evidence in `/tmp/gamelib-gate-94-2026-12-07T04:24:55Z` (never committed).
- **Task 3 (`f1f906535`, `d4845da7a`).** Scored the five items into 94-HUMAN-UAT.md, recorded the gate in 94-VALIDATION.md and the debug record, deleted the reveal-post half and filed the todos.

## Gate result

| Item | Result | One line |
|---|---|---|
| 1 Humble account on the upgraded build | issue | No Keychain prompt (0 SecurityAgent events by the `log show` substitute; `humble-session` only). The first Sync after the upgrade redirected off origin twice (0 posts, no keys) until a disconnect and re-sign-in through the login window, then 10 posts all 200 and 47 items. |
| 2 Reveal on the named key | pass (action transport) | One `humble_action_post: status=200 bytes=104`, `reveal succeeded keyPresent=true`, 0 failure lines. Took the Steam Activate path: Mark and Undo not exercised, Steam redeem exercised. |
| 3 Applications and Desktop `.app` | pass | Bundle, symlink, icon, launch, removal. |
| 4 Add to Steam | pass (adapted) | Remove and add with Steam closed, 3 entries before and after. |
| 5 Iconless fallback | pass | `CFBundleIconFile` 0, no `shortcut.icns`. |

Tally: 5 items, 4 passed, 1 issue, 0 blocked, 0 pending.

## Deletion (D-26)

The precondition held (item 2 pass, the launch log shows `humble_action_post: status=200`). Deleted: the reveal-post half of `login_window/humble_reveal.rs` (the args struct and parser, the script builder, the post timeout, the rustInvoke arm and their tests), the `HumbleRevealPost` dispatch arm and generated channel, `RUST_HUMBLE_REVEAL_POST` and its schema, `LoginWindowSeam.revealPost` with its implementation and every fake of it (nine files). Kept: `REVEAL_EXFIL_HOST` (read by `humble_action.rs`, 2 uses) and `humble_login_clear_storage` (1 dispatch arm). Pins lowered by exactly one: dispatch arms 255 to 254 and channels 255 to 254. Verification: `check:ipc-contract` in sync, nine jest suites 795 of 795 after the two repairs below, `pnpm codecheck` clean, `pnpm planning-gates` 12 of 12, scoped prettier clean over the thirteen TS paths, `cargo test --bin gamelib-shell -- humble login_window` 170 passed, `cargo test -p gamelib-humble --no-fail-fast` all green except the pre-existing tripwire below.

## Debug record humble-library-cloudflare-403

The authenticated reveal POST is observed passing on a signed build (status 200, 104 bytes), the library POSTs are re-observed (10 of 10 at 200), and the Tauri hidden-window plumbing is proven live. The record meets its own archive criterion ("after the live gate confirms an authenticated library POST returns real pages, archive this session"), so the orchestrator can archive it. Still open and withdrawn to Phase 99 (D-11): WebKitGTK, WebView2, the 2 MB URL cap, `init.referrer` per engine, and a Cloudflare interactive challenge (not provoked). The upgrade-path redirect is tracked in the todo below, not as a reopening.

## Todos

- Escalated to `severity: major`: `2026-12-07-humble-vault-only-session-redirects-sync-off-origin-silently.md` (the upgrade-path evidence from item 1).
- New: `2026-12-07-humble-steam-key-activate-label-unclear.md` (minor, code), `2026-12-07-humble-activate-modal-needs-a-spinner.md` (minor, code), `2026-12-07-humble-single-activate-needs-manual-refresh-to-show-the-game.md` (medium, macos, live-gate).

## Decisions Made

- Item 2 passes on its transport purpose (a 200 reveal post through the hidden webview), with the unexercised Mark and Undo half and the exercised Steam redeem written into its result. The goldens still pin Mark and Undo.
- The runbook's "bytes in the thousands" for the reveal post was wrong (a key reply is about 100 bytes); amended in the Required literals row, not filed as a todo.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The seam-parity-sweep gate pinned the smoke guard at `loginSeamRegistration.ts:331`**
- **Found during:** Task 3 (`pnpm planning-gates` failed after `revealPost` left the file)
- **Fix:** moved the pin to 301 in `seam-parity-sweep-gate.py` and regenerated `34.4.1-SEAM-PARITY-SWEEP.md`; the diff of the report was the line number alone
- **Commit:** `f1f906535`

**2. [Rule 1 - Bug] `tauriShellSource.test.ts` counted two hidden WebviewWindowBuilder chains**
- **Found during:** Task 3 (one jest failure after the deletion)
- **Fix:** the hidden-window body test now reads the one remaining handler and expects one `.visible(false)`; the comment naming the call sites was corrected
- **Commit:** `f1f906535`

**3. [Rule 1 - Bug] Task 1's reveal-outcome amendment said the Rust reveal logs no success line**
- **Found during:** scoring item 2 (the log has `Humble adapter: redeemEntitlementAction reveal succeeded keyPresent=true`, `adapter/redeem.rs:270`)
- **Fix:** the Required literals row now names it
- **Commit:** `d4845da7a`

### Plan deviations recorded in 94-HUMAN-UAT.md "## Gate run record"

The Keychain capture was a `log show --info` over the same predicate (the live stream never started, no screen recording); the base `humble-csrf` slot was absent; the builds were installed by `ditto` and no profile backup was taken; item 2 took the Activate path; item 3's first attempt was invalid and was redone; item 4 ran as remove then add because Balrum was already in `shortcuts.vdf`.

## Auth gates

None.

## Known Stubs

None.

## Threat Flags

None. The deletion removes a hidden-window POST surface; no new endpoint or auth path.

## Deferred issues

- `cargo test -p gamelib-humble` fails `the_real_capture_check_runs_once_it_is_recorded` (`tests/golden_app_id_resolver.rs:671`): it is a tripwire that fires because the untracked `recorded/real/` capture directory exists from the Cloudflare debug session, and it told the next reader to remove an `#[ignore]`. Not caused by this plan (the crate is untouched); owned by whoever adopts the capture.
- `wake_lock.rs:375` and `main.rs:3913` carry snake-case-name warnings from before this plan.

## Merge procedure (D-02), for after `/gsd-verify-work`

1. Merge the Phase 94 branch into `main`.
2. Keep main's `STATE.md` Current Position (87 or later) and fold in only Phase 94's completion row and decisions.
3. Regenerate with `pnpm gen:ipc-contract` after the merge (the channel set changed here: 255 to 254) and commit the result.
4. Re-run three-OS CI on `main`.

Note: this plan's commits were made directly on `main` (the branch the 94 work already lives on in this checkout), so step 1 may already be satisfied when `/gsd-verify-work` runs.

## Self-Check: PASSED

- `94-HUMAN-UAT.md`, `94-VALIDATION.md` and the debug record carry the results; commits `7e79f60a4`, `214041d90`, `f1f906535`, `d4845da7a` are ancestors of HEAD.
- Acceptance greps after the deletion: `HumbleRevealPost` in `rust_dispatch.rs` 0, `HumbleLoginClearStorage` 1, `REVEAL_EXFIL_HOST` in `humble_action.rs` 2, `revealPost` files under `src/backend` and `src/common` 0.

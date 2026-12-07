---
phase: 94-humble-bundle-and-shortcuts
plan: 37
subsystem: humble-live-gate
tags: [humble, live-gate, uat, gap-closure, macos, upgrade-path]

requires:
  - phase: 94-humble-bundle-and-shortcuts
    provides: 94-33 (probe measures the sync's own path, latches an unusable session as expired, redirect line names its host), 94-35 (Keys screen expired warning with Reconnect), 94-36 (signed 0.15.3 re-run build, item 6 contract)
provides:
  - "94-HUMAN-UAT.md item 6 scored pass, branch (a), jar premise met, with the run's captures and counts"
  - "94-VALIDATION.md gate line: Re-run gate run by 94-37 on 2026-12-08, item 6 pass"
  - "the vault-only redirect todo closed (moved to completed/)"
  - "a pending todo for the operator's decision to drop the global session-expired toast"
  - "the Truth hand-off bullet for /gsd-verify-work 94"
affects: [94-verification, gsd-verify-work 94, humble-ui]

actuals:
  tokens: 4000
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns: []

key-files:
  created:
    - .planning/todos/pending/2026-12-08-remove-the-humble-session-expired-toast-rely-on-the-per-screen-banners.md
  modified:
    - .planning/phases/94-humble-bundle-and-shortcuts/94-HUMAN-UAT.md
    - .planning/phases/94-humble-bundle-and-shortcuts/94-VALIDATION.md
    - .planning/todos/completed/2026-12-07-humble-vault-only-session-redirects-sync-off-origin-silently.md

key-decisions:
  - "Item 6 scores pass on branch (a): the plan's own criteria were met in full, nothing fell short"
  - "The operator dropped the global Humble Bundle session-expired toast (duplicates the Keys and Library banners); filed as a todo, no code changed in this plan"

requirements-completed: [SVC-04]

duration: 1 session (run 05:39 to 06:17 local, record afterwards)
completed: 2026-12-08
status: complete
plan_head_before: 79ee2a32d5441a0cbcf0bcd26cf3c4114e98bed1
plan_head_after: b6e98143371a5bdef9f2f798eaa42b64d6362ac8
---

# Phase 94 Plan 37: Item 6 live re-run Summary

**Item 6 passes on branch (a) on the signed 0.15.3 build installed over signed v0.13.0: the vault-only Humble session redirected the hidden webview to `auth.humblebundle.com`, was latched and surfaced as expired with the Keys screen's Reconnect warning, and Reconnect plus one Refresh brought 47 library items and 38 cached keys back with `denied=0 expired=0`.**

## Accomplishments

- Task 1 (tracer): the recorded build head `69fa1db29b94` was shown to contain the 94-33, 94-34 and 94-35 commits and all five emitters before anything was installed (commit d70ff80e4, all eight checks yes).
- Task 2 (live run, operator and orchestrator): R1 to R8 run on 2026-12-08 from `/tmp/gamelib-gate-94-2026-12-07T16:39:25Z` (never committed). Item 6 scored `pass`, `branch (a)`, `jar premise: met` (R1 jar-file count 23, R3 count 8).
  - R2 census on 0.15.2: before(total=62, matched=21) after(total=41, matched=0), cleared 21, no discrepancy or incomplete warning, jar count 0 afterwards.
  - R3: v0.13.0 installed (tar hash and codesign OK); its Sync at 05:45:26 local logged `library fetch access_denied`; P8 `humble-session` found, `humble-csrf` absent; the base login window wrote Humble cookies into the shared jar (count 8), recorded, and the launch log decided the branch.
  - R5: 0.15.3 (tar sha256 matches 94-VALIDATION.md, CDHash c23abdf2ef47..., TeamIdentifier S7U223QWXJ, spctl accepted as Notarized Developer ID, `codesign --verify --deep --strict` OK). R4's 15-minute cooldown wait was met (launch 06:02, cooldown ended 06:01:26).
  - R6 (launch 1, one instance): 2 redirect lines each ending `(landed host: auth.humblebundle.com)` with nothing after the host, `[signInProbe] humble verdict=latched`, `outcome=expired`, `Humble session expired (sync): unchanged`, opens 0; the operator saw the expired notice with Reconnect, the Keys screen's `Your Humble Bundle sign-in expired` with Reconnect, no keys and no silent empty list, and no Keychain or password dialog.
  - R7: after Reconnect, sign-in and one Refresh: `Humble sync finished: libraryItems=47 committed=47/47 ok=47 schema_error=0 denied=0 expired=0 transient=0 zeroKeyOrders=9 keysCached=38`, 10 posts all status 200 (bytes 2550 to 7302, `403 bytes=4550` absent), keys listed, warning gone. Disconnect: the 7 user-state `humble_*` files byte-identical, `humble_library` wiped to 0, then re-signed in.
  - R8: 0 SecurityAgent events naming GameLib in `keychain-1.log` (22332 lines); redaction hits all benign, machine-name hits 0; listings before and after hold the same entries.
- Task 3: item 6 scored, Summary recomputed (6 total, 5 passed, 1 issue, 0 pending; frontmatter `status: complete`), VALIDATION gate line written, the vault-only redirect todo closed (branch (a) pass), the toast-removal todo filed (commits 933a858da, b6e981433).

## Deviations from Plan

### Auto-fixed Issues

None - the plan executed as written. Run-level deviations (recorded in `### Re-run record (94-37)`, not defects):

- The command-side steps were run by the orchestrator and the operator drove the app and reported the screens.
- The Keychain capture was live this time (unlike item 1's `log show` substitute); no screen recording was made.
- R3's jar-file count was 8 (above R2's 0): the base login window wrote Humble cookies into the shared jar. The branch was decided by the launch log, and branch (a) followed.
- The seven-file comparison also showed a `humble_store/config.json` diff: only the session keys `isLoggedIn`, `expired` and `encryptionDegraded` removed, which is the disconnect.
- Operator UX decision made during R6 and R7, outside item 6's scoring: drop the global `Humble Bundle session expired` toast. Filed as todo `2026-12-08-remove-the-humble-session-expired-toast-rely-on-the-per-screen-banners.md` (severity minor, platform any, ready code). No code changed.
- Git hygiene: the plan's `gsd-tools commit` skipped the staged deletion of the moved todo's old `pending/` path, so it went in as a second commit (b6e981433). Commits interleaved with other phases' work on main, so `commits: 3` counts the `(94-37)`-subject commits (d70ff80e4, 933a858da, b6e981433); the final docs commit comes after.

## Gap status

The `## Gaps` entry for test 1 in 94-HUMAN-UAT.md is left as written; it awaits `/gsd-verify-work 94`, which reconciles it against this result. This plan edited none of REQUIREMENTS.md, 94-VERIFICATION.md or 94-REVIEW-DISPOSITION.md.

- Truth hand-off (for /gsd-verify-work 94): the 94-VERIFICATION.md gap truth's clause `sees their keys sync without re-signing in` is superseded by the behaviour the user scoped for CR-01 and this run measured (a Humble session the sync cannot use is surfaced as signed out with a Reconnect prompt on the Keys screen; keys return after reconnect); the verify-work or verifier pass must reword that truth before it judges the gap. Live evidence from item 6, `branch (a)` with `jar premise: met`: the reworded truth in full, on launch 1 of the 0.15.3 re-run build over v0.13.0 (2 redirect lines each ending `(landed host: auth.humblebundle.com)`, `[signInProbe] humble verdict=latched`, the expired notice and the Keys screen's Reconnect warning, no silent empty list, then after Reconnect and one Refresh `denied=0 expired=0`, 10 posts all status 200 and the keys listed). The `## Gaps` entry for test 1 is left as it is for `/gsd-verify-work 94` to reconcile.

## Known Stubs

None.

## Threat Flags

None. Nothing under `src/` or `src-tauri/` changed; no key was revealed, redeemed or marked, and the record carries counts, hashes and status words only (no key value, token, cookie or account name).

## Self-Check: PASSED

- 94-HUMAN-UAT.md parses with `headingsSeen: 0` and 2 items (the expected parser behaviour for this file's shape); item 6's `result:` opens `pass`, names `branch (a)` and `jar premise: met`; one `Re-run gate: run by 94-37` line; one `Truth hand-off` bullet; the todo is in `completed/` only; `pnpm planning-gates` 12/12 PASS; REQUIREMENTS.md, 94-VERIFICATION.md and 94-REVIEW-DISPOSITION.md untouched.
- Commits d70ff80e4, 933a858da, b6e981433 exist on main.

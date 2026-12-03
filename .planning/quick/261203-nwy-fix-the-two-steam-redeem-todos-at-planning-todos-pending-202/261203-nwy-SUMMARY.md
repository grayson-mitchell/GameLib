---
phase: quick-261203-nwy
plan: 01
subsystem: steam-redeem
status: complete
tags: [steam, redeem, gamelib-steamsvc, i18n, humble]
requires: []
provides:
  - "refusal_message: a refused redeem lease answers not-connected, sign-in-expired or session-unavailable"
  - "RedeemErrorMessage (src/common/types/steam.ts) and the message-aware redeemOutcomeCopy"
  - "redeem/deltas.json: the four handler-only recordings replayed as documented deltas"
affects:
  - RedeemSteamKeyDialog
  - HumbleClaimWizard key hand-off banner
tech-stack:
  added: []
  patterns:
    - "documented golden deltas derived from the case's own recording (house pattern of 261203-chw / 261203-7fy)"
key-files:
  created:
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/redeem/deltas.json
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/redeem.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs
    - src/common/types/steam.ts
    - src/frontend/components/UI/RedeemSteamKeyDialog/copy.ts
    - src/frontend/components/UI/RedeemSteamKeyDialog/__tests__/copy.test.ts
    - src/frontend/components/UI/RedeemSteamKeyDialog/index.tsx
    - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx
    - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
    - .planning/todos/completed/2026-12-02-steam-redeem-handler-repeats-the-schema-check.md
    - .planning/todos/completed/2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause.md
decisions:
  - "D-01: NotSignedIn keeps not-connected; TokenAbsent and LogonRejected answer sign-in-expired; ShuttingDown, TokenUnreadable and ClientNotReady answer session-unavailable. One exhaustive match, no wildcard."
  - "D-02: the renderer shows a not-signed-in prompt for not-connected, an expired sign-in prompt for sign-in-expired, and the existing retry copy for everything else; both new bodies say the key was not redeemed."
  - "D-03: verify_ambiguous keeps redeem-failed for its refused second lease (the request had already gone out)."
  - "D-04: from_untrusted and redeem_untrusted deleted; the four handler-only recordings are documented deltas whose expectation comes from their own validateInbound step."
metrics:
  duration: "~45 min"
  completed: 2026-12-03
commits: 5
plan_head_before: c6f888923
plan_head_after: 1efb5b6021a952f2befc3eebf0555e81d38838ec
actuals:
  tokens: 34000
  tasks: 3
  commits: 5
---

# Quick 261203-nwy: Steam redeem refusal cause and single payload check Summary

When Steam refuses the redeem session, the answer now names one of three causes (`not-connected`, `sign-in-expired`,
`session-unavailable`). The redeem dialog and the Humble key hand-off turn the first two into sign-in prompts and keep the
retry copy for the rest. The crate also loses its dead second payload check: the four recordings that captured it now
replay as documented deltas.

## Tasks and commits

| Task | Name | Commits | Key files |
| ---- | ---- | ------- | --------- |
| 1 | A refused redeem lease answers its cause; copy picks sign-in or retry | `c0ebf42b0` (RED), `49ca95c90` (GREEN) | redeem.rs, golden_redeem.rs, steam.ts, copy.ts, copy.test.ts |
| 2 | Dialog and Humble wizard show the cause; en catalogue; presence baseline | `6163d98f4` | RedeemSteamKeyDialog/index.tsx, HumbleClaimWizard/index.tsx + test, en/gamelib.json, i18nCatalogPresenceBaseline.json |
| 3 | One payload check; four handler-only recordings as deltas; todos closed | `09ccb31b1` (refactor), `1efb5b602` (todos) | redeem.rs, golden_redeem.rs, redeem/deltas.json, two todos |

## Decisions Made

All four (D-01 to D-04) were applied as the plan set them out; see the `decisions` frontmatter. One detail of D-01:
`logon-rejected` maps to `sign-in-expired` without reading `logon_failure()`, because `gamelib-steamcm` emits
`logon-rejected` only for a credential refusal.

## Evidence (Windows, `-j 2`)

Step 0 baselines (before any edit): `golden_redeem` 5 passed; `redeem::` unit tests 1 passed; copy suite 21 passed;
wizard, copy and dialog-stylesheet suites 62 passed; `lintTranslations` and `i18nParserConfig` 38 passed; eslint on the
three paths had 0 errors and 2 warnings. None of these suites was red at baseline.

- Task 1 RED: `a_refused_lease_answers_the_cause_and_never_the_key` failed on all four recordings with an answer of
  `{"message":"not-connected",...}` and "no log line names `session refused (<word>)`". The unit test did not compile
  (`cannot find type AcquireRefusal`). Four copy tests failed. GREEN: `golden_redeem` 6 passed, `redeem::` 2 passed,
  copy 27 passed, `pnpm codecheck` exit 0, `cargo fmt --check` clean, and prettier clean on the three TS paths.
- Task 2 RED: the wizard suite had 2 failed of 24 (the sign-in-expired and not-connected banners). GREEN: the three
  suites had 65 passed (62 + 3), the meta i18n pair 38 passed, `pnpm i18n --fail-on-update` exit 0 with no
  `public/locales` diff, `codecheck` and `find-deadcode` exit 0, eslint still 0 errors and 2 warnings, and prettier clean
  on the four paths. The baseline was written by the direct `node meta/runTs.cjs` writer on the tree that already held
  nwx's keys. `totalPairs` went from 23040 to 23136 (+96 = 2 keys x 48 locales), and the only new `missing` entries are
  `redeemKey.notSignedIn` and `redeemKey.signInExpired`.
- Task 3: step 0 had the whole crate at 170 passed. RED: before `deltas.json` existed, the guard test failed with
  `redeem/deltas.json exists: Os { code: 2, kind: NotFound, ... }`. After: 171 passed, 0 failed, with all 23 `redeem`
  cases replayed. Shell `steamsvc_dispatch` had 49 passed before and 49 after, including
  `the_redeem_boundary_and_a_refused_session_answer_the_recorded_payloads`. Clippy 1.99.1 showed no warning in
  `gamelib-steamsvc`. `steamSvcRedeem.oracle.test.ts` had 3 passed. The `_untrusted` grep found nothing. The only
  golden-path check passed: `deltas.json` is the only fixture these commits touch. `planning-gates` passed 12/12.
- `graphify update .` rebuilt the code graph (49109 nodes, 138636 edges, 1350 communities). `graphify-out/` is
  gitignored.
- Across the plan, the crate gained 3 tests: the unit test, the refused-lease test and the guard test.

## Deviations from Plan

None that change behaviour. Minor notes:

- In `copy.ts`, the local binding in the `error` branch is named `body`, not `message`, because the new parameter is
  `message`. The idiom (assign, call `t`, catch) is unchanged, and so is the retry text.
- The refused-lease test's `with_arg_map` rewrites `reason: redeem` to `user-install` on any argument object that carries
  `refreshToken`. Only `steamcm_session_acquire` carries one, so it is the channel-scoped rewrite the plan describes.

## Known Stubs

None.

## Threat Flags

None. The new log line carries only `AcquireRefusal::as_str` words. The capture check in `golden_redeem.rs` covers the
refused-lease path for both the key and the token mark.

## Owed, not run

A real lapsed Steam sign-in or empty token slot in the running app (any OS), and how the two new bodies look in the
redeem dialog and the Humble banner.

## Self-Check: PASSED

- Files: `redeem/deltas.json` and both `completed/` todos exist, and neither `pending/` todo exists.
- Commits: `c0ebf42b0`, `49ca95c90`, `6163d98f4`, `09ccb31b1` and `1efb5b602` are all in `git log`.
- The three pre-existing modified files are still unstaged and untouched.

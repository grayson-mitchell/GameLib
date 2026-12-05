---
phase: quick-261204-vzf
plan: 01
subsystem: steam
status: complete
tags: [steam, client-setup, golden, ipc-contract, rust, typescript]
requires: []
provides:
  - "invalid-app-id status from ClientSetup::ensure_steam_client_ready through to every reader"
  - "a third documented golden delta kind in client_setup/deltas.json"
affects:
  - src-tauri/crates/gamelib-steamsvc (client_setup, golden replay)
  - src/common/types/ipc (steamClientSetupRecheck contract)
  - src/backend/storeManagers/steam/clientReadyReply.ts
  - src/frontend/screens/Game/GamePage/components/SteamClientSetup.tsx
tech-stack:
  added: []
  patterns:
    - "documented golden delta derived from the recording by one rule (third kind, after 261203-7fy and 261203-qas)"
key-files:
  created:
    - src/backend/storeManagers/steam/__tests__/clientReadyReply.test.ts
    - .planning/todos/completed/2026-12-02-steam-client-setup-invalid-app-id-answers-needs-install.md
  modified:
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json
    - src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs
    - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs
    - src-tauri/src/steamsvc_dispatch.rs
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src/common/types/ipc/native.ts
    - src/frontend/screens/Game/GamePage/components/SteamClientSetup.tsx
    - src/frontend/screens/Game/GamePage/components/__tests__/SteamClientSetup.waitingDialog.test.tsx
    - src/backend/storeManagers/steam/clientReadyReply.ts
    - src/backend/storeManagers/steam/__tests__/games.test.ts
    - src/frontend/state/__tests__/InstallGameModal.test.ts
    - src/frontend/screens/ConsoleMode/InstallOverlay/__tests__/consoleSteamTarget.test.ts
decisions:
  - "A non-numeric appId answers its own status, invalid-app-id; ready false and the Invalid appId error text are kept; no emit, no probe (D-01)"
  - "The golden changes as a recorded delta (rule invalid_app_id_has_its_own_status), committed alone and RED; the case file is untouched (D-02)"
  - "readClientReady's UNUSABLE fallback still answers needs-install with an error; left as a residual because both callers check error first and the module goes in Phase 90.1 (D-04)"
metrics:
  duration: "~11 min"
  completed: 2026-12-04
  tasks: 3
  files: 16
estimate:
  tokens: 120000
actuals:
  tokens: 10200
  tasks: 3
  commits: 5
plan_head_before: 9a5a31b07b9ac68d4ce2121e4bab8d4ce124dd40
plan_head_after: a0b2866dcf4adcc8becb72baf43283edfbf16b30
---

# Quick 261204-vzf Plan 01: invalid-app-id for a non-numeric Steam appId Summary

A non-numeric appId now answers `{status: 'invalid-app-id', ready: false, error: 'Invalid appId: "<id>"'}` from the
Rust `ClientSetup` guard. The status reaches every reader: the native `steamClientSetupRecheck` contract and type, the
`readClientReady` normalizer, both install paths, `steamClientSetupCause`/Console Mode and the waiting dialog. None
of them raises a guided-install or launch-once prompt for a bad id. The golden change is a separately committed,
documented delta.

## Commits

| Task | Commit | Subject |
| ---- | ------ | ------- |
| 1 (RED) | `a4b31cab9` | test(quick-261204-vzf): the non-numeric appId golden expects invalid-app-id, a recorded delta |
| 1 (GREEN) | `739b1c06b` | fix(quick-261204-vzf): a non-numeric appId answers invalid-app-id, not needs-install |
| 2 | `5bc3fdeac` | fix(quick-261204-vzf): the steamClientSetupRecheck contract names invalid-app-id; the waiting dialog ignores it |
| 3 | `e27dccce2` | fix(quick-261204-vzf): readClientReady keeps invalid-app-id; status-only readers are pinned for it |
| 3 | `a0b2866dc` | docs(quick-261204-vzf): close the invalid appId todo |

## Step 0 baselines (HEAD 9a5a31b07, Windows)

- `cargo test -p gamelib-steamsvc --test golden_client_setup`: 3 passed (`golden client_setup: compared 23 floor 23`).
- `cargo test -p gamelib-steamsvc --no-fail-fast`: 173 passed, 0 failed.
- `cargo test -p gamelib-shell steamsvc_dispatch::tests::the_client_setup_channels_answer_the_recorded_payloads`: 1 passed.
- `rustfmt --edition 2021 --check src/steamsvc_dispatch.rs`: exit 0.
- D-03 grep over `src/` (excluding `__tests__`): the production readers are exactly `gameInstall.ts`,
  `gameInstallDepot.ts`, `InstallGameModal.ts` (reused by `consoleSteamTarget.ts`) and `SteamClientSetup.tsx`.
  `preload/api/steam.ts` is a passthrough invoker and `steamAuthFlowRegistration.ts` holds comments only.

## Verification

- RED commit `a4b31cab9`: the replay ran 2 passed, 1 failed. The failure listed exactly five problem lines, each
  `client_setup--non-numeric-appid step N: the reply was {...,"status":"needs-install"}, the recording says
  {...,"status":"invalid-app-id"}` for steps 0-4. The deltas test and the URL test passed.
- After GREEN: replay 3 passed, 23 cases compared. Whole crate 173 passed, the same as the baseline. Shell handler test 1
  passed. `cargo fmt -p gamelib-steamsvc --check` and scoped rustfmt exit 0. `cargo +1.99.1 clippy -p gamelib-steamsvc
  --all-targets` printed no warning that names gamelib-steamsvc.
- deltas.json node check exit 0 (4 keys, the new one last, 1016 characters, names 261204-vzf). The recorded
  `client_setup--non-numeric-appid.json` is byte-identical to 9a5a31b07. `git log -2` on deltas.json shows the RED
  commit newest, and that commit's stat lists only deltas.json and golden_client_setup.rs.
- `pnpm check:ipc-contract` exit 0. `git status` on `src-tauri/src/ipc_contract.rs` is clean (the generator rewrote it
  with identical content). `grep -c invalid-app-id`: nativeChannels.json 1, ipcSchemaSnapshot.json 1, native.ts 2.
- Jest: waiting dialog 15 passed (14 + L6). clientReadyReply 7 passed (cases 1 and 2 failed first, as RED).
  InstallGameModal 55, consoleSteamTarget 99 and oracle 3 make 164 across 4 suites. games.test.ts filtered: 10 passed,
  767 skipped.
- `pnpm -s codecheck` exit 0, after Task 2 and again after Task 3.
- `npx prettier --check` exit 0 over every non-ignored path written in Tasks 2 and 3. deltas.json,
  ipcSchemaSnapshot.json and `.planning/` are prettier-ignored, so they were not checked.
- `pnpm planning-gates`: 12/12 passed. The todo is gone from pending/; completed/ has 1 Resolution heading, and its
  original 26 lines are byte-identical to the pending file at 9a5a31b07.
- The user's uncommitted `boot_bounds.rs` and `steamLoginPollLifecycle.test.tsx` edits are still unstaged and
  uncommitted.

## Deviations from Plan

1. **L6 has one extra assertion.** It advances a second 3000 ms tick and expects the call count to be plus two. This
   proves the interval is still armed ("keeps polling") beyond the one tick the plan's L3 model checks.
2. **Ordering.** Tasks 2 and 3's TypeScript edits were drafted while the Rust baseline compiled. Nothing was
   committed out of order: RED golden, then GREEN producer, then Task 2, then Task 3, then the todo. The Rust test-side
   edits waited until the whole-crate baseline had finished, so they could not leak into it.

Otherwise the plan was executed as written. No auto-fixes were needed.

## Known Stubs

None.

## Self-Check: PASSED

- Files exist: clientReadyReply.test.ts, the completed todo, this SUMMARY. The pending todo is absent.
- Commits found in `git log`: a4b31cab9, 739b1c06b, 5bc3fdeac, e27dccce2, a0b2866dc. `rev-list --count
  9a5a31b07..HEAD` = 5.

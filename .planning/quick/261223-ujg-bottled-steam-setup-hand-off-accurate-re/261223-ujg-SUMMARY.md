---
phase: quick-261223-ujg
plan: 01
subsystem: steam-bottle-setup
tags: [steam, bottle, notice-stack, install-resume, i18n]
requires: []
provides:
  - "steamBottleSetupRequired install frame carries resumeInstall { forceWindowsViaBottle, optInDlc }"
  - "store-owned bottle setup phase, error and pending install (SteamBottleSetup store)"
  - "handleSteamBottleProvisioned: one-shot ready mark and deferred install resume"
  - "SteamBottleSetupNotice: stacked provisioning / ready / error notice"
affects:
  - src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx
  - src/frontend/components/UI/NoticeStack/index.tsx
tech-stack:
  added: []
  patterns:
    - "setup phase lives in the zustand store, module-scope wrappers keep effect deps unchanged"
    - "golden delta recorded in deltas.json with a derive function shared by two replay harnesses"
key-files:
  created:
    - src/frontend/state/steamBottleResume.ts
    - src/frontend/state/__tests__/steamBottleResume.test.ts
    - src/frontend/components/UI/SteamBottleSetupNotice/index.tsx
    - src/frontend/components/UI/SteamBottleSetupNotice/index.scss
    - src/frontend/components/UI/SteamBottleSetupNotice/__tests__/SteamBottleSetupNotice.test.tsx
  modified:
    - src-tauri/crates/gamelib-steamlaunch/src/install_route.rs
    - src-tauri/crates/gamelib-steamlaunch/src/route.rs
    - src/common/types/steam.ts
    - src/common/types/ipc/steam.ts
    - src/frontend/state/SteamBottleSetup.ts
    - src/frontend/state/__tests__/SteamBottleSetup.test.ts
    - src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx
    - src/frontend/screens/Game/GamePage/components/SteamBottleSetup.scss
    - src/frontend/components/UI/NoticeStack/index.tsx
    - public/locales/en/gamelib.json
    - .planning/todos/pending/2026-12-12-bottled-steam-setup-does-not-hand-off-after-the-installer.md
decisions:
  - "Only an install-triggered Setup resumes anything; Play and uninstall frames carry no resumeInstall"
  - "Closing before ready drops the pending install (C-17); the provisioning button says so"
  - "The page button counts as setting up only in consent and provisioning"
metrics:
  duration: "about 75 minutes"
  completed: 2026-12-23
status: complete
commits: 3
plan_head_before: 7b98621a5da79b455a74fbf4636e3cd35a1114aa
plan_head_after: 7f47d1d94b937bd7aae716915529dd4b4ea3c581
actuals:
  tokens: 11900
  tasks: 3
  commits: 3
---

# Quick 261223-ujg: bottled Steam Setup hand-off (accurate ready state, page clears, deferred install resumes)

The Setup toast now stacks with the other bottom-right notices and reads "Steam is ready" with a body that agrees. The game page button leaves "Setting up Steam…" by itself. The install that triggered Setup resumes once when the bottle becomes ready.

**The live behaviour was NOT re-run.** 96.3 UAT tests 8 and 9 (forced bottled route, for example Grim Dawn, with a fresh `pnpm tauri:dev`) are still owed. Everything below is proven by unit, source-gate and golden tests only. The app was not launched and `~/Library/Application Support/CrossOver` was not touched.

## What changed

- **Rust (item 3's carrier).** `install_route.rs` `setup_request_frame` builds the `steamBottleSetupRequired` frame of an install: `{ appName, resumeInstall: { forceWindowsViaBottle, optInDlc } }`. `forceWindowsViaBottle` is the route's already-gated verdict, never the raw request (T-ujg-02). `optInDlc` keeps only string entries of `steamOptInDlc`. Play and uninstall frames still carry `{ appName }` only.
- **Store.** `SteamBottleSetup` now owns `phase` (`consent | provisioning | ready | error`), `error` and `resumeInstall`. `markReady()` moves `provisioning` to `ready` once and returns the session, or null (closed, or any other phase), which is what makes a late poll tick a no-op. `close()` resets phase, error and the pending install. `isSteamBottleSetupActiveFor` is true only in `consent` and `provisioning`.
- **Resume.** `steamBottleResume.ts` `handleSteamBottleProvisioned()` marks ready and, when an install was waiting, re-dispatches it through `installSteamGame(appName, info, '', force, optInDlc)` with `.catch(logSteamInstallDispatchFailure(appName))`. Logs name the appId only.
- **Component.** `SteamBottleSetup.tsx` renders only the consent Dialog. Its status poll calls `handleSteamBottleProvisioned()` on provisioned. Every source-gate identifier is kept (poll guard, deps, `setPhase('error')` and `setProvisionError(` in the attempt-limit branch, `[isOpen, appName]` reset effect). C-19 `void window.api` census is still 5 across both setup surfaces.
- **Notice.** `SteamBottleSetupNotice` is a `renderNoticeSlot` notice mounted in `AppNoticeStack` right after `SteamEngineLaunchNotice`. No auto-hide, no countdown hairline. The old self-positioned banner, its SCSS rules and `handleDone` are gone.
- **Catalog.** New `gamelib` keys `steam.bottle.setupNotice.*` (12). `gamepage` untouched; the retired `bottle.setup.*` banner keys stay (upstream catalog, `keepRemoved`).
- **Todo.** `2026-12-12-bottled-steam-setup-does-not-hand-off-after-the-installer.md` stays in `pending/` (severity, platform, ready unchanged) with a Progress section.

## Wording and behaviour choices for the operator to confirm or change

- Provisioning notice: title "Setting up Steam"; body 'Finish the Steam installer that opened. On its last screen, untick "Run Steam", then click Finish.'; when an install is waiting, a second line "GameLib continues your install once Steam is in place."
- The untick-Run-Steam instruction is KEPT (c41c8441cd, GAP-17-STEAMWEBHELPER-HANG: letting the installer auto-run Steam hangs steamwebhelper's self-update). Only the false promise that GameLib starts Steam itself is dropped.
- Ready notice: title "Steam is ready"; body "Steam is installed in its bottle. GameLib has started your install." when an install was resumed, else "Steam is installed in its bottle. Windows Steam games can now install and play."; plus the first-play line "The first time you play, Steam updates itself and asks you to sign in. That can take a few minutes. Use the same Steam account as in GameLib." The login, same-account and "Updating Steam" lines were folded into that one line.
- Error notice: title "Steam setup stopped" (true for both a failed provision and the poll timeout, which may still be running); body is the error text; actions "Try again" and the X.
- Provisioning has one labelled button and no X: "Cancel install" when an install is waiting, "Close" otherwise. Closing stops the watch and drops the pending install (C-17; D-UAT-18 found a lone X read as an acknowledgement while it abandoned the install).
- No auto-hide on any phase.
- The page button counts as "setting up" only in consent and provisioning; in error it returns to normal and the notice carries the retry.
- Only an install-triggered Setup resumes anything. A Play- or uninstall-triggered Setup ends at the ready notice; the user presses Play again.

## Out of scope (untouched, todo items 4 and 5 stay open)

A silent SteamSetup.exe install, GameLib starting bottled Steam after the installer, and progress for Steam's first-run self-update (needs a spike first: is the bootstrap log under the bottle's `Steam/logs` readable?).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Install golden pinned the old one-member setup frame**
- **Found during:** Task 1 (`golden_install_route`, which the plan expected to stay green)
- **Issue:** `route--install-bottle-not-ready-setup` records the TypeScript frame `{ appName }`; the new frame legitimately has one more member.
- **Fix:** Followed the repo's documented-delta mechanism. Added `derive_install_setup_frame_resume` (`tests/common/mod.rs`), registered `route--install-bottle-not-ready-setup` in both `DELTAS` tables, and wrote its reason into `route/deltas.json`. The recording is untouched and the derivation asserts the recorded shape first. `golden_route.rs` has its own install stand-in that emitted `{ appName }`; it now calls `install_route::setup_request_frame` (made `pub`) so it stays a faithful stand-in.
- **Files modified:** `tests/common/mod.rs`, `tests/golden_install_route.rs`, `tests/golden_route.rs`, `tests/fixtures/golden/route/deltas.json`, `src/install_route.rs`
- **Commit:** b735851d34

**2. [Rule 3 - Blocking] `lint-translations:gamelib` reported 576 hard failures for the 12 new keys**
- **Found during:** Task 2
- **Issue:** new gamelib keys are unlocalised in 48 locales and absent from the presence baseline (the plan's verify requires 0 hard failures).
- **Fix:** regenerated `meta/i18nCatalogPresenceBaseline.json` with `LINT_TRANSLATIONS_WRITE_BASELINE=1 pnpm lint-translations:gamelib`, as `f44adef146` (99-03) did. Now 0 hard failures. The new keys are English-only in every other locale, like any new gamelib key.
- **Files modified:** `meta/i18nCatalogPresenceBaseline.json`
- **Commit:** 835debf829

**3. [Rule 1 - Bug] Unused `provisionError` after the banner was removed**
- **Found during:** Task 3 (`pnpm lint` production ceiling FAIL, one `no-unused-vars` error)
- **Fix:** dropped it from the store destructure in `SteamBottleSetup.tsx`. Lint back to PASS/PASS.
- **Commit:** 7f47d1d94b

**4. [Source-gate retarget beyond the plan's wording]** `steamBottleSetupSeeding.test.ts` also had `D-15: the guided consent surface is NOT bypassed` asserting `phase === 'consent'`; retargeted to `phase !== 'consent'` (the new render guard). Intent kept.

### Process notes

- Task 2's notice test was written alongside the component and passed on its first run, so no RED run was observed for it. The behaviour bullets are each covered by an assertion.
- Task 2 touched files outside the plan's `files_modified` list (the baseline above, and the Rust test files and `deltas.json` in Task 1).
- Another actor committed unrelated depot work (`8c18dcd4d7`, `c0c1bf4c38`) between my commits on `main`; `commits: 3` counts only mine. `git rev-list --count` over the range reads 5 for that reason.
- `actuals.tokens` is chars/4 over the added lines of my three commits, excluding the regenerated presence baseline.

## Verification run (filtered output)

- Rust: `cargo test -p gamelib-steamlaunch` (private `CARGO_TARGET_DIR` under the scratchpad), all suites ok including `install_route_setup_frame_carries_the_install_to_resume`, `golden_install_route` and `golden_route`. `cargo fmt --check` clean.
- Jest: state, resume, notice, notice-stack, GamePage components and UI suites green. `pnpm codecheck` exit 0. `pnpm lint` production PASS, tests PASS. `pnpm planning-gates` 12/12. `pnpm i18n-churn-guard` clean. `lint-translations:gamelib` 0 hard failures.
- Prettier `--check` clean over every TS/SCSS path written and over `meta/i18nCatalogPresenceBaseline.json` (not ignored). `public/locales/` and `.planning/` are prettier-ignored, so no formatter check covers them.
- `graphify update .` run.

## Known Stubs

None.

## Threat Flags

None. The new frame member is renderer-bound data replayed through the normal install route, which re-runs every gate (T-ujg-01 to T-ujg-04 mitigations are in the code and tested: once-only `markReady`, `close()` drops the pending install, Rust sends the gated `force`, logs name the appId only).

## Self-Check: PASSED

Created files found, commits `b735851d34`, `835debf829`, `7f47d1d94b` are ancestors of HEAD.

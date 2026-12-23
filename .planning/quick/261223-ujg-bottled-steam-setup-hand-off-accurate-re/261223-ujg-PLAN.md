---
phase: quick-261223-ujg
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamlaunch/src/install_route.rs
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs
  - src/common/types/steam.ts
  - src/common/types/ipc/steam.ts
  - src/frontend/state/SteamBottleSetup.ts
  - src/frontend/state/steamBottleResume.ts
  - src/frontend/state/__tests__/SteamBottleSetup.test.ts
  - src/frontend/state/__tests__/steamBottleResume.test.ts
  - src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx
  - src/frontend/screens/Game/GamePage/components/SteamBottleSetup.scss
  - src/frontend/components/UI/SteamBottleSetupNotice/index.tsx
  - src/frontend/components/UI/SteamBottleSetupNotice/index.scss
  - src/frontend/components/UI/SteamBottleSetupNotice/__tests__/SteamBottleSetupNotice.test.tsx
  - src/frontend/components/UI/NoticeStack/index.tsx
  - src/frontend/components/UI/NoticeStack/__tests__/NoticeStack.test.tsx
  - src/frontend/components/UI/NoticeStack/__tests__/noticeStackStylesheetGate.test.ts
  - src/frontend/screens/Game/GamePage/components/__tests__/steamBottleSetupSeeding.test.ts
  - src/frontend/screens/Game/GamePage/components/__tests__/SteamBottleSetup.styles.test.ts
  - public/locales/en/gamelib.json
  - .planning/todos/pending/2026-12-12-bottled-steam-setup-does-not-hand-off-after-the-installer.md
autonomous: true
requirements:
  - TODO-2026-12-12-bottled-steam-setup-hand-off-items-1-3

estimate:
  tokens: 130000
  raw_tokens: 130000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "When steamBottleStatus reports provisioned, the setup notice shows a ready state whose title and body agree: no installer instructions under the ready title"
    - "The bottle setup notice renders inside the one bottom-right .noticeStack region and stacks with the other notices; nothing in SteamBottleSetup positions its own banner"
    - "The game page button leaves 'Setting up Steam…' by itself once the bottle is provisioned (isSteamBottleSetupActiveFor is false in the ready and error phases), with no Done click"
    - "An install that was deferred to bottle setup resumes exactly once when the bottle becomes ready, replaying its Windows-via-bottle override and opt-in DLC list"
    - "Dismissing the notice before the bottle is ready drops the pending install (the C-17 rule: a walked-away session never dispatches an install), and the button that does so says so"
  artifacts:
    - path: src-tauri/crates/gamelib-steamlaunch/src/install_route.rs
      provides: "setup_request_frame: the steamBottleSetupRequired frame carries { appName, resumeInstall: { forceWindowsViaBottle, optInDlc } }"
    - path: src/frontend/state/SteamBottleSetup.ts
      provides: "store phase/error/resumeInstall, markReady, close resets phase, predicate excludes ready/error"
    - path: src/frontend/state/steamBottleResume.ts
      provides: "handleSteamBottleProvisioned: mark ready once, re-dispatch the deferred install"
    - path: src/frontend/components/UI/SteamBottleSetupNotice/index.tsx
      provides: "the stacked provisioning / ready / error notice"
  key_links:
    - from: src-tauri/crates/gamelib-steamlaunch/src/install_route.rs
      to: src/frontend/state/SteamBottleSetup.ts
      via: "steamBottleSetupRequired frame -> handleSteamBottleSetupRequiredSignal -> open(appName, resumeInstall)"
    - from: src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx
      to: src/frontend/state/steamBottleResume.ts
      via: "the status poll's provisioned branch calls handleSteamBottleProvisioned()"
    - from: src/frontend/state/steamBottleResume.ts
      to: src/frontend/state/InstallGameModal.ts
      via: "installSteamGame(appName, gameInfo, '', forceWindowsViaBottle, optInDlc)"
    - from: src/frontend/components/UI/NoticeStack/index.tsx
      to: src/frontend/components/UI/SteamBottleSetupNotice/index.tsx
      via: "AppNoticeStack child, right after SteamEngineLaunchNotice"
---

# Quick 261223-ujg: bottled Steam Setup hand-off (accurate ready state, page clears, deferred install resumes)

<objective>
Close items 1-3 of todo `.planning/todos/pending/2026-12-12-bottled-steam-setup-does-not-hand-off-after-the-installer.md`
(96.3 UAT tests 8 and 9, reproduced live 2026-12-23 on Grim Dawn via the forced bottled route):

1. When `steamBottleStatus` reports provisioned, the setup toast shows an accurate ready state (title and body agree,
   no install instructions under "Steam is installed in the bottle"), and it stacks with the other bottom-right notices
   (sketch 006, `NoticeStack`).
2. The game page button leaves "Setting up Steam…" by itself, with no Done click.
3. The deferred install that triggered Setup resumes once the bottle is ready.

Purpose: after the user clicks through SteamSetup.exe, GameLib currently strands them: a contradictory toast, a page
spinner that only Done clears, and a dropped install ("Installation of <appId> deferred to setup — nothing was
installed"). Readiness detection already works (files on disk); everything after it is what this plan fixes.

Output: a Rust frame that names the install to resume; a store that owns the setup phase and the pending install; a
one-shot resume on provisioned; a stacked notice with accurate copy; the old self-positioned banner removed.

**What is there today (verified 2026-12-23, so the executor does not re-discover it):**
- `install_route.rs` `install()` `InstallRoute::SetupRequired` emits `steamBottleSetupRequired` with `{ appName }` only and
  answers `{ status: 'done', deferredToSetup: true }`. The downloads actor then logs "deferred to setup — nothing was
  installed" and drops the queue entry. Nothing in the frontend records or replays that install: there is no existing
  resume hook (`deferredToSetup` is read only in Rust). `play.rs` and `uninstall_route.rs` emit the same frame with
  `{ appName }`; those stay unchanged.
- `SteamBottleSetup.tsx` keeps `phase` / `provisionError` / `provisioned` in local `useState`, polls
  `steamBottleStatus` every 3 s while `phase === 'provisioning'`, and on provisioned only flips `provisioned` (the
  banner's first line) while the install instructions stay. Its banner is a self-positioned
  `position: fixed` div (`SteamBottleSetup.scss`), not a `NoticeStack` slot, so it overlaps the stack.
- `isSteamBottleSetupActiveFor` (`src/frontend/state/SteamBottleSetup.ts`) is `isOpen && appName match && usesBottleRuntime`,
  so the page button (`MainButton.tsx` via `GamePage/index.tsx` -> `is.settingUpBottle`) spins until Done calls `close()`.
- `SteamClientSetup.tsx` (the native client flow) is the in-repo precedent for "poll, then `installSteamGame` on ready,
  then close", and `SteamBridgeRouteNotice.tsx` is the precedent for replaying `forceWindowsViaBottle` through
  `installSteamGame(appName, info, '', forceWindowsViaBottle)`.
- Structural source gates pin `SteamBottleSetup.tsx` (`steamBottleSetupSeeding.test.ts`, `permanentlyMountedPolls.test.ts`):
  the poll effect must read `if (!isOpen || phase !== 'provisioning')`, keep deps `[isOpen, phase, t]`, keep
  `setPhase('error')` and `setProvisionError(` in the attempt-limit branch, keep the session-reset effect keyed
  `[isOpen, appName]` starting at `setPhase('consent')`, and the file must hold exactly the current count of
  `void window.api` chains (C-19 census = 5 across both setup surfaces). This plan keeps those identifiers by moving
  `phase` and the error into the store and exposing module-scope `setPhase` / `setProvisionError` wrappers.
- jsdom IS available per file (`@jest-environment jsdom` + `frontend/testUtils/jsdomNoticeEnv`), as every notice test
  uses; the component file itself stays covered by source-text gates as today.

**Wording and behaviour choices made here (plainest accurate; flag them to the operator in the SUMMARY):**
- Provisioning notice: title "Setting up Steam"; body 'Finish the Steam installer that opened. On its last screen, untick
  "Run Steam", then click Finish.'; when an install is waiting, a second line "GameLib continues your install once Steam
  is in place." The untick instruction is KEPT (commit c41c8441cd, GAP-17-STEAMWEBHELPER-HANG: letting the installer
  auto-run Steam hangs steamwebhelper's self-update); only the false promise that GameLib starts Steam once the bottle is
  ready is dropped. The login, same-account and "Updating Steam" lines move to the ready state as one first-play line,
  because no Steam window opens during setup once Run Steam is unticked.
- Ready notice: title "Steam is ready"; body "Steam is installed in its bottle. GameLib has started your install." when
  an install was resumed, otherwise "Steam is installed in its bottle. Windows Steam games can now install and play.";
  plus "The first time you play, Steam updates itself and asks you to sign in. That can take a few minutes. Use the same
  Steam account as in GameLib."
- Error notice: title "Steam setup stopped" (accurate for both a failed provision and the poll timeout, which may still
  be running); body = the error text; actions "Try again" and the dismiss X.
- Dismissal before ready: the provisioning notice has one labelled button, "Cancel install" when an install is waiting,
  "Close" otherwise (no unlabeled X there: D-UAT-18 found a lone dismiss button read as an acknowledgement while it
  silently abandoned the install). Closing stops the watch and drops the pending install, as `SteamClientSetup` does (C-17).
- No auto-hide on any phase (like `ThemeSaveFailedNotice` / `HumbleRefreshFailedNotice`): provisioning is long-running,
  ready and error are acknowledged by hand.
- The page button counts as "setting up" only in the consent and provisioning phases; in error it returns to normal and
  the notice carries the retry.
- Only an install-triggered Setup resumes anything. A Play- or uninstall-triggered Setup ends at the ready notice (its
  frame carries no `resumeInstall`); the user presses Play again.

**OUT OF SCOPE (say so in the SUMMARY; todo items 4 and 5 stay open):** a silent SteamSetup.exe install, GameLib starting
bottled Steam after the installer, and progress for Steam's first-run self-update (that one needs a spike first: whether
the bootstrap log under the bottle's `Steam/logs` is readable). Do not add any of them.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@.planning/todos/pending/2026-12-12-bottled-steam-setup-does-not-hand-off-after-the-installer.md
@CLAUDE.md

Read before editing (each once, only the parts named):
- src-tauri/crates/gamelib-steamlaunch/src/install_route.rs (module doc table lines 1-35; `install()` lines 352-422; tests module from line 425)
- src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx (whole file, 513 lines)
- src/frontend/state/SteamBottleSetup.ts (56 lines)
- src/frontend/screens/Game/GamePage/components/SteamClientSetup.tsx lines 113-184 (the poll -> installSteamGame -> close precedent)
- src/frontend/state/InstallGameModal.ts lines 97-169 (`installSteamGame` signature and `logSteamInstallDispatchFailure`)
- src/frontend/components/UI/ThemeSaveFailedNotice/index.tsx (the notice-slot pattern) and
  src/frontend/components/UI/HumbleRefreshFailedNotice/__tests__/HumbleRefreshFailedNotice.test.tsx (the jsdom notice test pattern)
- .claude/skills/sketch-findings-gamelib/references/notices-and-toasts.md (stack rules: one region, shared classes, dismiss never hover-only)

Token economy (CLAUDE.md): filter every test, build and lint run to failures plus the summary line; re-run unfiltered
only on the one failing file. Read no SUMMARY files: this plan depends on none.
</context>

<tasks>

<task type="tracer">
  <name>Task 1 (tracer): the deferred install travels with the setup frame and resumes once on provisioned; the page button clears itself</name>
  <files>src-tauri/crates/gamelib-steamlaunch/src/install_route.rs, src-tauri/crates/gamelib-steamlaunch/src/route.rs, src/common/types/steam.ts, src/common/types/ipc/steam.ts, src/frontend/state/SteamBottleSetup.ts, src/frontend/state/steamBottleResume.ts, src/frontend/state/__tests__/SteamBottleSetup.test.ts, src/frontend/state/__tests__/steamBottleResume.test.ts, src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx</files>
  <behavior>
    - Rust: setup_request_frame("200510", true, args with steamOptInDlc ["71","72"]) == { appName: "200510", resumeInstall: { forceWindowsViaBottle: true, optInDlc: ["71","72"] } }
    - Rust: absent / null / non-array steamOptInDlc gives optInDlc []; non-string entries are dropped; force false is carried as false
    - Store: handleSteamBottleSetupRequiredSignal with that exact payload opens the store with resumeInstall normalised; a payload with only { appName } leaves resumeInstall undefined
    - Store: open(sameApp) without resumeInstall while open keeps the pending resume; open(otherApp) resets phase to 'consent', clears error and resume
    - Store: close() sets isOpen false, phase 'consent', error undefined, resumeInstall undefined
    - Store: markReady() moves 'provisioning' -> 'ready' and returns { appName, resumeInstall }; from any other phase or when closed it returns null and changes nothing
    - Predicate: isSteamBottleSetupActiveFor is true in 'consent' and 'provisioning', false in 'ready' and 'error' (same appName, steam runner)
    - Resume: open with resumeInstall, setPhase('provisioning'), handleSteamBottleProvisioned() -> getGameInfo(appName, 'steam') then installSteamGame(appName, info, '', true, ['71','72']); a second call dispatches nothing more
    - Resume: no resumeInstall -> phase 'ready', installSteamGame never called; store closed before the call -> nothing dispatched, phase unchanged
    - Resume: getGameInfo resolving null or installSteamGame rejecting reaches logSteamInstallDispatchFailure's handler, never an unhandled rejection
  </behavior>
  <action>
Rust half (item 3's carrier). In `src-tauri/crates/gamelib-steamlaunch/src/install_route.rs` add a private `fn setup_request_frame(app_id: &str, force: bool, args: &Value) -> Value` that returns `{ "appName": app_id, "resumeInstall": { "forceWindowsViaBottle": force, "optInDlc": [...] } }`, where `optInDlc` is `args["steamOptInDlc"]` kept only when it is an array, keeping only its string entries, else an empty array. `force` is the already-gated `answer.force_windows_via_bottle` (the `force` local in `install()`), never the raw request. Use it at the `InstallRoute::SetupRequired` arm's `ctx.frontend.emit(route::SETUP_CHANNEL, ...)`; the answer `{ status: 'done', deferredToSetup: true }` is unchanged. Update the module doc table's "setup required" row and the `InstallRoute::SetupRequired` doc comment in `route.rs` (doc only) to say the install frame carries the install to resume. Do not touch `play.rs` or `uninstall_route.rs`: their `{ appName }` frames are correct (the uninstall golden test pins its one-member frame). Add a unit test in the existing tests module, `install_route_setup_frame_carries_the_install_to_resume`, covering the behaviour bullets. Nothing here spawns, sleeps or logs a payload (T-28-04 hygiene holds).

Types. In `src/common/types/steam.ts` export `interface SteamBottleResumeInstall { forceWindowsViaBottle: boolean; optInDlc: string[] }` with a one-line comment naming the frame. In `src/common/types/ipc/steam.ts` import it alongside the other `../steam` types and widen `steamBottleSetupRequired`'s carrier to `{ appName: string; resumeInstall?: SteamBottleResumeInstall }`.

Store (`src/frontend/state/SteamBottleSetup.ts`). Export `type SteamBottleSetupPhase = 'consent' | 'provisioning' | 'ready' | 'error'`. Add state `phase` (initial 'consent'), `error?: string`, `resumeInstall?: SteamBottleResumeInstall`, and actions `setPhase(phase)`, `setError(error?)`, `markReady()` per the behaviour bullets (it does NOT clear `resumeInstall`, so the notice can word the ready state; the phase guard is what makes it once-only). `open(appName, resumeInstall?)` follows the keep/reset rule in the bullets. `close()` resets per the bullets: the "phase never describes an unobserved operation" invariant (C-20) now lives in the store. `handleSteamBottleSetupRequiredSignal` reads `{ appName, resumeInstall }` and normalises the resume defensively (`forceWindowsViaBottle === true`, `optInDlc` filtered to strings, absent when the frame has none). `isSteamBottleSetupActiveFor` takes `{ isOpen; appName?; phase }` and is true only for 'consent' and 'provisioning' (item 2). Keep this module dependency-light: it must NOT import `InstallGameModal` (that pulls `frontend/helpers/stores`, which calls `window.api.storeNew`, into every importer's test).

Resume (`src/frontend/state/steamBottleResume.ts`, new). Export `handleSteamBottleProvisioned(): void`: call `useSteamBottleSetup.getState().markReady()`; on null return; if it carries a `resumeInstall`, call `window.api.logInfo` with a line naming only the appId (that the deferred install is resuming), then run an internal async function that awaits `window.api.getGameInfo(appName, 'steam')`, throws if it is null, and awaits `installSteamGame(appName, info, '', resumeInstall.forceWindowsViaBottle, resumeInstall.optInDlc)`; attach `.catch(logSteamInstallDispatchFailure(appName))` (the B-WR-01 rule: never a bare `void`). `path` stays '' because the bottle route always targets the bottle's own steamapps.

Component wiring (`SteamBottleSetup.tsx`), keeping every identifier the source gates pin. Delete the local `phase`, `provisionError` and `provisioned` state and the local `Phase` type. Read `phase` and `error` from the store hook (destructure them in the existing `useSteamBottleSetup()` line). Add module-scope wrappers named `setPhase` and `setProvisionError` that call the store's `setPhase` / `setError` through `useSteamBottleSetup.getState()`: module scope keeps them out of every effect's dependency array, so the deps stay `[isOpen, phase, t]` / `[isOpen, appName]` and no new `react-hooks/exhaustive-deps` warning appears (lint runs at exact warning ceilings). Drop `setProvisioned(false)` from the session-reset effect. In the poll's `.then`, the provisioned branch clears the interval as today and calls `handleSteamBottleProvisioned()` (imported from `frontend/state/steamBottleResume`) instead of flipping local state: the phase leaving 'provisioning' also tears the poll effect down. A late tick after close is a no-op because `markReady` requires an open session in 'provisioning'. Add no `void window.api` chain (C-19 census stays 5). Until Task 3 the old banner still renders: make it compile against the store (ready line when `phase === 'ready'`, error text from the store `error`) and leave its copy alone; Task 2 builds the replacement and Task 3 removes it.

Tests. Extend `src/frontend/state/__tests__/SteamBottleSetup.test.ts` with the store and predicate bullets (reset `phase`, `error` and `resumeInstall` in its `afterEach` setState calls). Create `src/frontend/state/__tests__/steamBottleResume.test.ts`: `jest.mock('frontend/state/InstallGameModal', ...)` exactly as `SteamClientSetup.waitingDialog.test.tsx` lines 84-87 do (with a jest.fn for `logSteamInstallDispatchFailure`'s returned handler so the failure bullets can assert it ran), stub `globalThis.window = { api: { getGameInfo, logInfo, logError } }` per test and delete it after, and feed the store the literal payload the Rust test asserts (`{ appName: '200510', resumeInstall: { forceWindowsViaBottle: true, optInDlc: ['71', '72'] } }`) through `handleSteamBottleSetupRequiredSignal`, so the two halves are proven against one shape.
  </action>
  <verify>
    <automated>bash -c 'set -o pipefail; CARGO_TARGET_DIR=GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --lib install_route 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40'</automated>
    <automated>bash -c 'set -o pipefail; CARGO_TARGET_DIR=GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --test golden_install_route 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40'</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch -- --check</automated>
    <automated>grep -v '^\s*//' src-tauri/crates/gamelib-steamlaunch/src/install_route.rs | grep -c 'resumeInstall'  # [HEAD=0 EXPECT>=2]</automated>
    <automated>grep -v '^\s*//' src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx | grep -c 'handleSteamBottleProvisioned('  # [HEAD=0 EXPECT==1]</automated>
    <automated>grep -v '^\s*//' src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx | grep -c 'useState<Phase>'  # [HEAD=1 EXPECT==0]</automated>
    <automated>bash -c 'set -o pipefail; pnpm test src/frontend/state/__tests__/SteamBottleSetup.test.ts src/frontend/state/__tests__/steamBottleResume.test.ts src/frontend/screens/Game/GamePage/components/__tests__/steamBottleSetupSeeding.test.ts src/frontend/screens/Game/GamePage/components/__tests__/permanentlyMountedPolls.test.ts src/frontend/state/__tests__/initStateSubscriptions.test.ts src/frontend/hooks/__tests__/hasStatus.reconcile.test.ts 2>&1 | tail -40'</automated>
    <automated>bash -c 'set -o pipefail; pnpm codecheck 2>&1 | tail -20'</automated>
    <automated>npx prettier --check src/common/types/steam.ts src/common/types/ipc/steam.ts src/frontend/state/SteamBottleSetup.ts src/frontend/state/steamBottleResume.ts src/frontend/state/__tests__/SteamBottleSetup.test.ts src/frontend/state/__tests__/steamBottleResume.test.ts src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx</automated>
  </verify>
  <done>The Rust unit test proves the install frame carries `{ appName, resumeInstall: { forceWindowsViaBottle, optInDlc } }` and the install goldens stay green; the jest tests prove that payload opens the store, that provisioned marks ready exactly once and re-dispatches `installSteamGame` with the override and DLC list, that close/late ticks dispatch nothing, and that the page predicate is false in ready and error; the existing SteamBottleSetup source gates (C-02, C-05, C-06, C-18, C-19, C-20) pass unchanged; codecheck and prettier are clean.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: the setup notice joins the bottom-right stack with accurate provisioning / ready / error copy</name>
  <files>src/frontend/components/UI/SteamBottleSetupNotice/index.tsx, src/frontend/components/UI/SteamBottleSetupNotice/index.scss, src/frontend/components/UI/SteamBottleSetupNotice/__tests__/SteamBottleSetupNotice.test.tsx, src/frontend/components/UI/NoticeStack/index.tsx, src/frontend/components/UI/NoticeStack/__tests__/NoticeStack.test.tsx, src/frontend/components/UI/NoticeStack/__tests__/noticeStackStylesheetGate.test.ts, public/locales/en/gamelib.json</files>
  <behavior>
    - Nothing renders when the store is closed or in 'consent' (the consent step stays the modal Dialog in SteamBottleSetup.tsx)
    - provisioning with resumeInstall: title "Setting up Steam", the untick-Run-Steam body, the "GameLib continues your install once Steam is in place." line, one button "Cancel install"; clicking it closes the store and drops resumeInstall
    - provisioning without resumeInstall: no continue line, the button reads "Close"
    - ready with resumeInstall: title "Steam is ready", "Steam is installed in its bottle. GameLib has started your install.", the first-play line, and NO installer instruction text (no "untick", no "Run Steam") under it: the exact UAT defect
    - ready without resumeInstall: the idle ready body; the X dismiss closes the store
    - error: title "Steam setup stopped", body is the store error text; "Try again" sets phase 'consent' with the store still open; the X closes
    - The toast is inside the .noticeStack region (container.querySelector('.noticeStack .steamBottleSetupNotice') is not null), and no rendered text says GameLib will start Steam itself
  </behavior>
  <action>
Create `src/frontend/components/UI/SteamBottleSetupNotice/index.tsx` as a notice in the sketch-006 stack, modelled on `ThemeSaveFailedNotice/index.tsx`: `renderNoticeSlot` with slotKey 'steamBottleSetup' and toastClassName 'steamBottleSetupNotice', `useNoticePhaseFallback`, `useSuppressStoreEmbedWhile(slot !== null)`, the shared `.noticeStackIcon` / `.noticeStackText` / `.noticeStackTitle` / `.noticeStackBody` / `.noticeStackAction` / `.noticeStackDismiss` classes plus `steamBottleSetupNotice*` hook classes. Name its local slot state `slot` so it never reads as the store's `phase`. It reads `isOpen`, `phase`, `error`, `resumeInstall`, `setPhase` and `close` from `useSteamBottleSetup` (store only: do not import `steamBottleResume`). Visible = `isOpen && phase !== 'consent'`: when it turns true the slot goes 'in' and a show counter increments (the toastKey); when it turns false while 'in' the slot goes 'leaving'; a phase change between provisioning, ready and error re-renders the same toast with no exit animation. Content per phase and the button rules are the "Wording and behaviour choices" in the objective (provisioning: one labelled `.noticeStackAction` button, no X; ready: X dismiss; error: "Try again" action plus X). Icons: `faSpinner` with `spin` for provisioning, `faCircleCheck` for ready, `faTriangleExclamation` for error. No countdown hairline on any phase. All copy is `useTranslation('gamelib')` with inline English defaults under `steam.bottle.setupNotice.*` (the `gamelib` namespace is fork-owned; the upstream `gamepage` catalog must not change, per the i18n churn guard). The X uses aria-label "Dismiss".

Create `index.scss` with only the hook rules a slot needs (match `HumbleRefreshFailedNotice/index.scss`: position, surface, stripe, icon, text and dismiss all come from `NoticeStack/index.scss`; give the root base `.steamBottleSetupNotice` and space the two body lines). Mount it in `AppNoticeStack` (`NoticeStack/index.tsx`) right after `SteamEngineLaunchNotice` (Steam notices first) and update the order comment. Update `NoticeStack.test.tsx` (six children, the new one at index 1, the `it` title naming it) and add a `SLOTS` row to `noticeStackStylesheetGate.test.ts` (name 'SteamBottleSetupNotice', its tsx and scss, rootBase 'steamBottleSetupNotice').

Write `__tests__/SteamBottleSetupNotice.test.tsx` first (RED), as a jsdom test copying `HumbleRefreshFailedNotice.test.tsx`'s harness (jsdom docblock, `jsdomNoticeEnv`, i18next init with empty resources so the inline defaults render, `MemoryRouter` + `StoreEmbedSuppressionProvider` + `AppNoticeStack`), driving the store with `setState` and covering every behaviour bullet; then implement to GREEN.

Catalog: run `pnpm i18n`, then `pnpm i18n-churn-guard` (it must report no upstream churn), and keep the resulting `public/locales/**/gamelib.json` changes. `public/locales/` is prettier-ignored (checked with `--file-info`), so no formatter check covers the catalog; match the surrounding key order and indentation by hand.

Until Task 3 lands, the old banner in SteamBottleSetup.tsx also renders during setup; Task 3 removes it. Do not edit SteamBottleSetup.tsx in this task.
  </action>
  <verify>
    <automated>bash -c 'set -o pipefail; pnpm test src/frontend/components/UI/SteamBottleSetupNotice src/frontend/components/UI/NoticeStack 2>&1 | tail -40'</automated>
    <automated>grep -c 'SteamBottleSetupNotice' src/frontend/components/UI/NoticeStack/index.tsx  # [HEAD=0 EXPECT>=2]</automated>
    <automated>bash -c 'set -o pipefail; pnpm i18n 2>&1 | tail -5 && pnpm i18n-churn-guard 2>&1 | tail -5'</automated>
    <automated>bash -c 'set -o pipefail; pnpm lint-translations:gamelib 2>&1 | tail -3 | grep ", 0 hard failures"'</automated>
    <automated>grep -c '"setupNotice"' public/locales/en/gamelib.json  # [HEAD=0 EXPECT==1]</automated>
    <automated>npx prettier --check src/frontend/components/UI/SteamBottleSetupNotice/index.tsx src/frontend/components/UI/SteamBottleSetupNotice/index.scss src/frontend/components/UI/SteamBottleSetupNotice/__tests__/SteamBottleSetupNotice.test.tsx src/frontend/components/UI/NoticeStack/index.tsx src/frontend/components/UI/NoticeStack/__tests__/NoticeStack.test.tsx src/frontend/components/UI/NoticeStack/__tests__/noticeStackStylesheetGate.test.ts</automated>
  </verify>
  <done>The new notice test passes every behaviour bullet (including "no installer instructions under the ready title"), the stack order and stylesheet gates include it, the gamelib catalog carries the new keys with no upstream catalog change, and prettier is clean over every TS/SCSS path written.</done>
</task>

<task type="auto">
  <name>Task 3: retire the self-positioned banner, retarget its source gates, record progress on the todo</name>
  <files>src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx, src/frontend/screens/Game/GamePage/components/SteamBottleSetup.scss, src/frontend/screens/Game/GamePage/components/__tests__/steamBottleSetupSeeding.test.ts, src/frontend/screens/Game/GamePage/components/__tests__/SteamBottleSetup.styles.test.ts, .planning/todos/pending/2026-12-12-bottled-steam-setup-does-not-hand-off-after-the-installer.md</files>
  <!-- planner-discipline-allow: steamBottleSetupToast -->
  <!-- planner-discipline-allow: handleDone -->
  <!-- planner-discipline-allow: readyForLogin -->
  <!-- planner-discipline-allow: uncheckRunSteam -->
  <action>
`SteamBottleSetup.tsx`: it now renders only the consent Dialog. After the `if (!isOpen) return null` guard, return null whenever `phase !== 'consent'` (the stacked notice owns provisioning, ready and error). Delete the whole banner JSX (the `steamBottleSetupToast` div and its `bottle.setup.*` banner lines, including the `readyForLogin` and `uncheckRunSteam` lookups) and delete `handleDone` (the notice's buttons call the store's `close()`, which now resets the phase). Keep `handleCancel`, `handleConfirm`, the poll, the seeding effects and every gate-pinned identifier from Task 1 exactly. Rewrite the header comment and the poll comment that still say "the user still closes the surface manually" so they describe the store-owned phase, the stacked notice and the one-shot resume (cite quick 261223-ujg). Do not delete the retired `bottle.setup.*` keys from any catalog: `gamepage` is upstream and `keepRemoved` keeps them by design.

`SteamBottleSetup.scss`: delete every banner rule (the fixed-position block and its message, action and dismiss rules) and their header comment; keep only `.steamBottleSetupEngineLabel` (the consent Dialog still uses it). Per sketch 006: no notice positions itself.

Retarget the source gates the removal breaks, keeping each gate's intent and its RED companion meaningful:
- `steamBottleSetupSeeding.test.ts`, `sliceHandleConfirm`: its end marker was `const handleDone`; bound it instead by the statement that now follows `handleConfirm` (the consent-phase render guard), and update its docstring. The C-02 tests and their REDs must still locate and judge `handleConfirm`'s body.
- `steamBottleSetupSeeding.test.ts`, the C-20 `it` asserting the Done handler resets phase before `close()`: replace it with (a) a source assertion that `SteamBottleSetup.tsx` renders nothing outside the consent phase and has no dismissal path other than the store's `close()`, and (b) a comment pointing at the Task 1 store test that proves `close()` resets the phase.
- `SteamBottleSetup.styles.test.ts`: the old assertions demanded the banner rules and the fixed toast. Rewrite it to assert the opposite regression: `SteamBottleSetup.tsx` still imports its stylesheet, `SteamBottleSetup.scss` declares no fixed positioning and no banner rules, and `SteamBottleSetupNotice/index.tsx` renders through `renderNoticeSlot(`.

Todo (`.planning/todos/pending/2026-12-12-bottled-steam-setup-does-not-hand-off-after-the-installer.md`): keep the file in `pending/` and keep `severity`, `platform`, `ready` exactly as they are. Append a "## Progress" section: items 1-3 (weak ready signal, no stacking, stuck page button) and the deferred-install resume half of item 4 are done in quick 261223-ujg, owed a live re-run of 96.3 UAT tests 8 and 9 on the forced bottled route; still open: starting bottled Steam after the installer, the first-run update progress (spike first) and item 5 (silent installer).

Then run `graphify update .` (AST-only, no API cost) so the graph sees the new module and notice.
  </action>
  <verify>
    <automated>grep -v '^\s*//' src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx | grep -c 'steamBottleSetupToast'  # [HEAD=1 EXPECT==0]</automated>
    <automated>grep -v '^\s*//' src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx | grep -c 'handleDone'  # [HEAD=2 EXPECT==0]</automated>
    <automated>grep -v '^\s*//' src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx | grep -cE 'readyForLogin|uncheckRunSteam'  # [HEAD=2 EXPECT==0]</automated>
    <automated>grep -v '^\s*//' src/frontend/screens/Game/GamePage/components/SteamBottleSetup.scss | grep -c 'position: fixed'  # [HEAD=1 EXPECT==0]</automated>
    <automated>bash -c 'set -o pipefail; pnpm test src/frontend/screens/Game/GamePage/components/__tests__ src/frontend/state/__tests__/SteamBottleSetup.test.ts src/frontend/state/__tests__/steamBottleResume.test.ts src/frontend/components/UI/SteamBottleSetupNotice src/frontend/components/UI/NoticeStack src/frontend/state/__tests__/initStateSubscriptions.test.ts src/frontend/hooks/__tests__/hasStatus.reconcile.test.ts 2>&1 | tail -40'</automated>
    <automated>bash -c 'set -o pipefail; pnpm codecheck 2>&1 | tail -20'</automated>
    <automated>bash -c 'set -o pipefail; pnpm lint 2>&1 | tail -15'</automated>
    <automated>bash -c 'set -o pipefail; pnpm planning-gates 2>&1 | tail -10'</automated>
    <automated>npx prettier --check src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx src/frontend/screens/Game/GamePage/components/SteamBottleSetup.scss src/frontend/screens/Game/GamePage/components/__tests__/steamBottleSetupSeeding.test.ts src/frontend/screens/Game/GamePage/components/__tests__/SteamBottleSetup.styles.test.ts</automated>
  </verify>
  <done>SteamBottleSetup.tsx renders only the consent Dialog and positions nothing; the retargeted C-02/C-20 and styles gates pass with their RED companions intact; the full set of bottle-setup, notice-stack and state tests, codecheck, lint (both ceilings PASS, no new warnings) and planning-gates are green; prettier is clean over every TS/SCSS path written (the todo is under prettier-ignored `.planning`, so it carries no formatter check); the todo records what is done and what stays open.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Rust shell -> renderer (steamBottleSetupRequired frame) | The frame now names an install to replay; the renderer acts on it once the bottle is ready |
| renderer -> Rust install route (re-dispatched install) | The resume re-enters the normal `window.api.install` path, which re-runs every route gate (Windows-via-bottle triple gate, CrossOver, sign-in prescreen) |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-ujg-01 | Elevation of privilege | steamBottleResume.ts handleSteamBottleProvisioned | medium | mitigate | Dispatch only on the store's 'provisioning' -> 'ready' transition of an open session the user consented to; `close()` drops `resumeInstall`, so a walked-away session never installs (C-17); `markReady` is once-only, proven by the Task 1 double-call test |
| T-ujg-02 | Tampering | resumeInstall.forceWindowsViaBottle | low | mitigate | Rust sends the already-gated `force`, never the raw request; the replayed install goes back through `install_route`'s own triple gate (isMac, is_windows_native, request) |
| T-ujg-03 | Denial of service | repeated status-poll ticks | low | mitigate | The phase guard makes later provisioned ticks no-ops; the poll effect tears down when the phase leaves 'provisioning' |
| T-ujg-04 | Information disclosure | logInfo / logSteamInstallDispatchFailure lines | low | mitigate | Log lines name the appId only, never gameInfo, path or the DLC list (T-34.13-08-05 discipline) |
| T-ujg-SC | Tampering | npm/pip/cargo installs | high | accept | This plan installs no package and adds no dependency; nothing to vet |
</threat_model>

<verification>
- Rust: `install_route` unit tests and `golden_install_route` green; `cargo fmt --check` clean for gamelib-steamlaunch.
- Frontend: state, resume, notice, notice-stack and SteamBottleSetup source-gate tests green; `pnpm codecheck` and `pnpm lint` (exact warning ceilings) green.
- i18n: no upstream catalog churn; `lint-translations:gamelib` reports 0 hard failures.
- Prettier clean over every TS/SCSS path written (catalogs and `.planning` are prettier-ignored, so no check claims to cover them).
- Live proof is owed and NOT run by this plan: re-run 96.3 UAT tests 8 and 9 (forced bottled route, e.g. Grim Dawn) with a fresh `pnpm tauri:dev`. Expected: one stacked notice; ready title with the ready body only; the page button leaves "Setting up Steam…" without Done; the deferred install appears in Downloads on its own. Say this in the SUMMARY.
</verification>

<success_criteria>
- Item 1: on provisioned the notice reads "Steam is ready" with a body that agrees with it and no installer instructions, inside the shared bottom-right stack.
- Item 2: `isSteamBottleSetupActiveFor` is false once the bottle is ready, so the page button leaves "Setting up Steam…" with no Done click.
- Item 3: the install that triggered Setup re-dispatches exactly once, with its Windows-via-bottle override and opt-in DLC list.
- Out of scope, untouched: a silent SteamSetup.exe, starting bottled Steam, first-run update progress. The todo stays in `pending/` with that remainder.
- The SUMMARY lists the wording and behaviour choices from the objective for the operator to confirm or change.
</success_criteria>

<output>
Create `.planning/quick/261223-ujg-bottled-steam-setup-hand-off-accurate-re/261223-ujg-SUMMARY.md` when done
</output>

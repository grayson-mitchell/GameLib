---
phase: quick-261203-qar
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/frontend/helpers/signInInputs.ts
  - src/frontend/state/authState.ts
  - src/frontend/state/initStateSubscriptions.ts
  - src/frontend/state/__tests__/signInFlagFollower.test.ts
  - src/frontend/screens/Library/index.tsx
  - src/frontend/screens/Library/__tests__/librarySyncNoticeSource.test.ts
  - .planning/todos/pending/2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md
  - .planning/todos/completed/2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md
files_deleted:
  - .planning/todos/pending/2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md
autonomous: true
requirements: ["quick:261203-qar"]

estimate:
  tokens: 85000
  raw_tokens: 85000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "When an `expired` outcome reaches the renderer before its expiry flag, the sign-in surfaces (Library sign-in row, Login tiles, Steam install dialog, the store WebView) show `expired` as soon as the flag lands in the renderer's store snapshot, with no Refresh or other redraw, for Epic, GOG, Amazon and Steam (per D-01, D-02)"
    - "When a `healthy` outcome reaches the renderer while the flag is still set, the surfaces leave `expired` as soon as the cleared flag lands (per D-02)"
    - "A write to the Epic, GOG, Amazon or Steam config store that leaves its expiry flag unchanged publishes nothing: the outcome map keeps its identity, so no surface redraws for it (per D-03)"
    - "A flag that lands re-arms a dismissed sign-in notice for that store, as the outcome push already does (per D-02)"
    - "The Library's Steam sync notice reads the credential verdict through `collectSignInInputs` with the outcome map it subscribes to, so it hides on the same redraw that shows the expired row, and `signInInputs.ts` is the only renderer reader of the four flag keys (per D-04)"
    - "The module doc of `signInInputs.ts` and the comment over the outcome push listener in `initStateSubscriptions.ts` no longer say the flag reaches the renderer before the outcome push (per D-05)"
    - "The todo is in `.planning/todos/completed/` with a `## Resolution (2026-12-03)` section naming what was run and the live run still owed"
  artifacts:
    - path: "src/frontend/helpers/signInInputs.ts"
      provides: "`followSignInExpiryFlags`, the one watcher of the four flag keys, and the corrected module doc"
      contains: "followSignInExpiryFlags"
    - path: "src/frontend/state/authState.ts"
      provides: "the `applySignInFlagChange` action and `registerSignInFlagFollower`"
      contains: "registerSignInFlagFollower"
    - path: "src/frontend/state/initStateSubscriptions.ts"
      provides: "the boot registration, after the snapshot is hydrated"
      contains: "registerSignInFlagFollower()"
    - path: "src/frontend/state/__tests__/signInFlagFollower.test.ts"
      provides: "the race driven through the real transport, stores and auth state"
      contains: "261203-qar"
    - path: "src/frontend/screens/Library/index.tsx"
      provides: "the Steam sync notice's verdict read through `collectSignInInputs`"
      contains: "collectSignInInputs("
    - path: ".planning/todos/completed/2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md"
      provides: "the closed todo"
      contains: "## Resolution (2026-12-03)"
  key_links:
    - from: "STORE_CHANGED_CHANNEL push (preload/tauriTransport.ts notifyStoreListeners)"
      to: "followSignInExpiryFlags (signInInputs.ts)"
      via: "`onChange` on legendaryConfigStore, gogConfigStore, nileConfigStore and steamConfigStore"
      pattern: "ConfigStore\\.onChange\\("
    - from: "followSignInExpiryFlags callback"
      to: "useAuthState signInProbeOutcomes (a fresh object, same entries)"
      via: "registerSignInFlagFollower -> applySignInFlagChange"
      pattern: "applySignInFlagChange"
    - from: "signInProbeOutcomes subscribers (LibrarySignInNotice, Login, SteamDialog, WebView, Library)"
      to: "collectSignInInputs"
      via: "a redraw that re-reads the flags at render"
      pattern: "collectSignInInputs\\("
    - from: "initStateSubscriptions"
      to: "registerSignInFlagFollower"
      via: "the boot call next to registerLibraryStoreFollowers"
      pattern: "registerSignInFlagFollower\\(\\)"
---

<objective>
Close the todo `2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push` (severity medium, ready code).

The sign-in probe owner in the sidecar writes an expiry flag and then publishes the outcome map. Since 85-17 the two reach
the renderer by different routes: the shell re-emits the outcome map as soon as it reads the line, and it announces the flag
only after the `store-frames` worker has persisted it. So the outcome push normally lands first. Every sign-in surface
redraws on the outcome map and reads the flag at that moment, through `collectSignInInputs`. That read gets the old flag, and
nothing redraws the surface when the new flag lands:

- an `expired` outcome with no flag yet resolves `unknown`, so no row shows;
- a `healthy` outcome while the flag is still set keeps the expired row.

The Library's "Steam sync failed" notice has the same gap, because it reads `credentialsMissing` straight from the store on
each render and redraws on neither.

**Checked against `bf5727991`.** The todo describes the code as it is. Several of the files it names are not edited:

| named file | state | why no edit |
|---|---|---|
| `src/backend/storeManagers/steam/session/signInFrames.ts` | writes the flag, then records and publishes | Correct on the sidecar's side. The gap is in the renderer, and D-01 closes it there whatever order the frames arrive in |
| `src-tauri/src/sidecar.rs`, `src-tauri/src/store_dispatch.rs`, `src-tauri/src/store_native.rs`, `src-tauri/src/engine_dispatch.rs` | the two routes and the `AFTER_STORE_CHANGES` pattern | Fix 2 is not chosen (D-01) |
| `src/frontend/state/libraryState.ts` | `registerLibraryStoreFollowers` | The pattern this plan copies. Not changed |
| `src/frontend/screens/Library/librarySyncIndicator.ts` | `steamCredentialsMissing: boolean`, required | Its doc names the meaning of the field, not where the value is read from. Its one call site is the one changed |
| `Login/index.tsx`, `LibrarySignInNotice/index.tsx`, `InstallModal/SteamDialog/index.tsx`, `WebView/index.tsx` | all subscribe to `signInProbeOutcomes` and read the flags through `collectSignInInputs` | D-02 makes them redraw with no change, and the parity gate (`signInStateParity.test.ts`) pins `signInProbeOutcomes` as the selector's outcome argument |

**Decisions (Claude's discretion; record them in the SUMMARY).**

- D-01: fix 1 from the todo. The renderer follows the four flags (Epic `legendaryConfigStore.expired`, GOG
  `gogConfigStore.expired`, Amazon `nileConfigStore.expired`, Steam `steamConfigStore.credentialsMissing`), as
  `registerLibraryStoreFollowers` follows the library stores. Fix 2, which queues the outcome push behind store changes in
  the shell's relay, is not used, for three reasons:
  - The follower works whatever order the frames arrive in. It also covers a flag that changes with no outcome push at all,
    such as a credential latched during a Refresh or an `invalidated` re-fetch.
  - Fix 2 would change the Rust stdout reader for one frame kind, and the sign-in probe owner leaves the sidecar in Phase 94.
  - Fix 1 is the one the todo lists first.
  Humble is not followed: its flag arrives on `source` from auth state, in its own push.
- D-02, how the redraw happens: when a flag changes, the auth store re-publishes the outcome map as a fresh object with the
  same entries (`applySignInFlagChange`), then calls `rearmFromCurrentState`. Every surface already redraws on that map and
  reads the flags at render, so none of them changes its subscription, and future surfaces that follow the same contract get
  the fix too. The re-arm keeps D-10 of Phase 49: a flag that lands re-arms a dismissed notice, as the outcome push already
  does. A new auth-state field is not used. Every surface would have to subscribe to it, and the parity gate pins the
  selector's arguments.
- D-03: the watcher lives in `signInInputs.ts` (`followSignInExpiryFlags`), so that module stays the only renderer code that
  names the four keys (Phase 49 D-06). It compares the four values as booleans against the last values seen and calls back
  only when one differs. Other writes to the same stores (tokens, `userData`) and the second push of a write do nothing. An
  absent key and `false` are the same. `authState.ts` exports `registerSignInFlagFollower`, and `initStateSubscriptions`
  registers it once at boot, after the snapshot is hydrated, next to `registerLibraryStoreFollowers`. It is never disposed
  (Phase 69 D-07). The disposer it returns is for tests.
- D-04: the Library's Steam sync notice gets the verdict from
  `collectSignInInputs({ steamUsername: steam?.username }, signInProbeOutcomes).steam.expiredFlag`, with
  `signInProbeOutcomes` from `useAuthState`. It is the same boolean as before (`expiredFlag` is the `credentialsMissing`
  value, whatever the login state). The Library now redraws on the outcome map, which D-02 re-publishes when the flag lands.
  This also removes the last renderer read of a flag key outside `signInInputs.ts`. A source gate pins it, because the
  Frontend jest project has no jsdom and `Library/index.tsx` cannot be mounted.
- D-05: correct the three statements that rely on the old order: the module doc of `signInInputs.ts` (the todo asks for
  this), the comment over `handleSignInProbeOutcomes` in `registerAuthListeners`, and the Library comment that D-04 replaces.

Purpose: a user whose Epic, GOG, Amazon or Steam sign-in lapses sees the Library row and the Reconnect tile when the verdict
lands, not after the next Refresh. The Library also stops showing a general "sync failed" notice next to the sign-in row.
Output: the follower and its test, the Library read and its gate, the corrected docs, and the todo closed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/STATE.md
@.planning/todos/pending/2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md
@src/frontend/helpers/signInInputs.ts
@src/frontend/state/authState.ts
@src/frontend/state/__tests__/libraryStoreFollowers.test.ts

Conventions: load `Skill("gamelib-conventions")` before writing a `<verify>`-relevant file or the todo. Prettier was measured
for every source path of this plan on 2026-12-03 (prettier 3.7.4). All six `.ts`/`.tsx` paths, including the new
`src/frontend/state/__tests__/signInFlagFollower.test.ts`, are `"ignored": false` with parser typescript. Everything under
`.planning/` is `"ignored": true`, so a prettier check over the todo would prove nothing and is left out on purpose.

Nothing here is a sidecar or Rust change. The follower is a renderer store listener, so neither exit contract applies, and no
child process is spawned.

Working tree: three unrelated files are already modified and must stay unstaged and untouched:
`src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs`, `src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs`,
and `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx` (line endings only). The
untracked `.planning/debug/*`, `.planning/quick-batches/261203-qao/` and the `261114-2gg` quick dir also stay out. Sibling
batch items may have committed or left changes before this one runs. Stage every commit by explicit path
(`git add <path> ...`), never `git add -A` or `git add .`, and check `git diff --cached --name-only` before each commit.

Windows: jest suites can be red locally at baseline (CI is ubuntu-only). Record each suite's step 0 result. If a suite is red
before any edit, say so in the SUMMARY and judge it by "no new failure", not by green.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: An expiry flag that lands after its outcome redraws the sign-in surfaces</name>
  <files>src/frontend/helpers/signInInputs.ts, src/frontend/state/authState.ts, src/frontend/state/initStateSubscriptions.ts, src/frontend/state/__tests__/signInFlagFollower.test.ts</files>
  <read_first>
    - `src/frontend/helpers/signInInputs.ts` (whole file, 85 lines): the module doc (lines 12-36) and `collectSignInInputs`.
    - `src/frontend/state/authState.ts`: the `AuthState` interface (lines 62-107), `rearmFromCurrentState` (lines 199-217), `applySignInProbeOutcomes` (lines 289-293), `registerStoreForReset` and the `bindStoreHooks` export at the end.
    - `src/frontend/state/libraryState.ts` lines 929-1002: `LIBRARY_FOLLOWERS` and `registerLibraryStoreFollowers`, the pattern to copy (subscribe through `onChange`, compare with the last values seen, one commit per real change, return a disposer).
    - `src/frontend/state/initStateSubscriptions.ts`: the tail of `initStateSubscriptions` (lines 262-274, where `registerLibraryStoreFollowers()` is called) and `registerAuthListeners` (from line 389; the comment over `handleSignInProbeOutcomes` at lines 397-399).
    - `src/frontend/state/__tests__/libraryStoreFollowers.test.ts` (whole file): the harness to copy (`tauriRoute`, `emitTauriEvent`, `hydrateStoreSnapshot`, `STORE_REV_KEY`, the strictly increasing `nextRev`, `pushFromShell`, `resetAllStores` in `afterEach`, the control test that reproduces the race).
    - `src/frontend/helpers/stores.ts` lines 23-87: `TypeCheckedStoreFrontend.onChange`; and `src/preload/tauriTransport.ts` lines 196-300: a `STORE_CHANGED_CHANNEL` field patch notifies the store's listeners after the snapshot changes, and so does a re-hydrate after an `invalidated` push.
    - `src/common/signInState.ts` lines 64-95: `resolveSignInState` (the flag is branch 1; a logged-in store with an `expired` outcome and no flag is `unknown`).
  </read_first>
  <behavior>
    New file `src/frontend/state/__tests__/signInFlagFollower.test.ts`. Its header names quick 261203-qar and the race: the outcome push is relayed at once, and the flag is announced only after the store-frames worker persisted it (85-17). It drives the real transport, the real stores and the real auth state, as `libraryStoreFollowers.test.ts` does. The boot snapshot carries `legendaryConfigStore`, `gogConfigStore`, `nileConfigStore`, `steamConfigStore` and `configStore` with revs in `STORE_REV_KEY`. Before each case the auth state is signed in to all four stores (`epicUsername`, `gogUsername`, `amazonUserId`, `steamUsername` set). A helper resolves the four states from `resolveSignInStates(collectSignInInputs(source, useAuthState.getState().signInProbeOutcomes))`, and each case counts the commits of `signInProbeOutcomes` with `useAuthState.subscribe((s) => s.signInProbeOutcomes, ...)`. The outcome push is applied with `useAuthState.getState().applySignInProbeOutcomes(map)`, which is all the outcome listener does. The flag lands as a `STORE_CHANGED_CHANNEL` field push. Cases:
    - Control (no follower registered): apply `{steam: 'expired'}` and Steam resolves `unknown`. Then push `steamConfigStore.credentialsMissing = true`. The snapshot holds the flag (`window.api.storeGet('steamConfigStore', 'credentialsMissing')` is true), but no further commit of the outcome map happens. This is the race reproduced.
    - `it.each` over `[legendary, legendaryConfigStore, expired]`, `[gog, gogConfigStore, expired]`, `[nile, nileConfigStore, expired]` and `[steam, steamConfigStore, credentialsMissing]`, with `registerSignInFlagFollower()` registered. The outcome `expired` resolves `unknown`. The flag push then commits a fresh outcome map exactly once (a new object, `toEqual` the old one), and the store resolves `expired` at that commit.
    - Healthy outcome while the flag is still set: the boot snapshot has `credentialsMissing: true`, and the follower is registered after hydrate. `{steam: 'healthy'}` resolves `expired`. A push of `credentialsMissing = false` commits once, and Steam resolves `connected`.
    - A push of an unrelated key to a followed store (`steamConfigStore.userData`, and a `gogConfigStore` key other than `expired`) commits nothing. A second push of the same flag value commits nothing.
    - Re-arm: with `dismissedSignInNotices: ['steam']` and an `expired` outcome applied, the flag push leaves `dismissedSignInNotices` without `steam`.
    - Dispose: after the disposer returned by `registerSignInFlagFollower()` runs, a flag push commits nothing.
  </behavior>
  <action>
**Step 0 (before any edit):** from the repo root, run the two jest commands of `<verify>` and record the passed and failed counts of each suite for the SUMMARY. The new suite does not exist yet.

**RED:** write `signInFlagFollower.test.ts` as `<behavior>` describes, and import `registerSignInFlagFollower` from `../authState`. Run it. Expected: the control case passes, and every follower case fails, because `registerSignInFlagFollower` is not exported yet. Record the failing lines. Commit the test file alone: `test(quick-261203-qar): pin the sign-in redraw when an expiry flag lands after its outcome`.

**GREEN, `signInInputs.ts` (per D-03, D-05):**
- Add a private reader that returns the four flags as booleans (`legendary`, `gog`, `nile`, `steam`) from the same four keys `collectSignInInputs` reads today. Make `collectSignInInputs` use it, so each key is named once. Humble stays on `source.humbleExpired`, unchanged. Keep the existing comment on Steam's read-at-call-time.
- Export `followSignInExpiryFlags(onFlagChange: () => void): () => void`. It records the four flags at call time as the last values seen. It subscribes `onChange` on `legendaryConfigStore`, `gogConfigStore`, `nileConfigStore` and `steamConfigStore` with one handler. The handler re-reads the four flags, returns if all four equal the last values seen, and otherwise stores them and calls `onFlagChange` once. The function returns a disposer that runs the four unsubscribe functions. Its doc comment states the four keys, the boolean comparison, and that Humble is not followed and why.
- Rewrite the end of the module doc, from "Each is read inside" to the end of that paragraph. The flags are read on every call, never cached. They and the outcome map reach the renderer by different routes since 85-17: the shell relays the outcome push at once and announces a flag only after it has persisted it. So the outcome push normally lands first, and a redraw it causes reads the old flag. `followSignInExpiryFlags` closes that gap (quick 261203-qar): the auth store re-publishes the outcome map when a flag changes, so every surface that redraws on that map reads the new flag. Do not keep the old claim that the sidecar writes the flags BEFORE it publishes, so a re-render after the push reads the fresh flag. That is true in the sidecar and not in the renderer.

**GREEN, `authState.ts` (per D-02, D-03):**
- Add the action `applySignInFlagChange: () => void` to `AuthState`, with a doc comment. A persisted expiry flag changed in the renderer's snapshot, so the action re-publishes the outcome map as a fresh object with the same entries, which makes every surface that redraws on it read the flags again, and then re-arms. Implement it after `applySignInProbeOutcomes`, at the same 6-space member indent: set `signInProbeOutcomes` to a shallow copy of the current map, then call `get().rearmFromCurrentState()`. Do not re-sanitise, because the map in state is already sanitised.
- Export `registerSignInFlagFollower(): () => void`, placed after `registerStoreForReset(useAuthStateRaw)`. It returns `followSignInExpiryFlags(() => useAuthStateRaw.getState().applySignInFlagChange())`. Its doc comment says the app registers it once at boot after the snapshot is hydrated and never disposes it (Phase 69 D-07), and that the disposer is for tests. Import `followSignInExpiryFlags` next to the existing `collectSignInInputs` import.

**GREEN, `initStateSubscriptions.ts` (per D-03, D-05):**
- Import `registerSignInFlagFollower` with the `useAuthState, { readInitialAuth }` import, and call `registerSignInFlagFollower()` on its own line right after `registerLibraryStoreFollowers()`. Add a one-line comment saying it seeds from the hydrated snapshot and redraws the sign-in surfaces when an expiry flag lands after its outcome (quick 261203-qar).
- Replace the comment over `window.api.handleSignInProbeOutcomes` in `registerAuthListeners`. The push can arrive before the flags it goes with, and `registerSignInFlagFollower` redraws when they land. Keep the 49-07 (D-08) and T-49-20 references.

Run the commands of `<verify>` again (GREEN). Commit the three source files: `fix(quick-261203-qar): the sign-in surfaces redraw when an expiry flag lands after its outcome`.
  </action>
  <verify>
    <automated>pnpm exec jest --testTimeout=60000 --runTestsByPath src/frontend/state/__tests__/signInFlagFollower.test.ts src/frontend/state/__tests__/libraryStoreFollowers.test.ts src/frontend/state/__tests__/authState.test.ts src/frontend/helpers/__tests__/signInInputs.test.ts src/frontend/helpers/__tests__/signInIdentityResync.test.ts src/frontend/helpers/__tests__/steamInstallSignIn.test.ts   # EXPECT 0 failed in signInFlagFollower (9 cases: control, 4 stores, healthy, unrelated, re-arm, dispose) and no suite with more failures than at step 0</automated>
    <automated>pnpm exec jest --testTimeout=60000 --runTestsByPath src/frontend/state/__tests__/GlobalStateSignInMount.test.ts src/frontend/state/__tests__/initStateSubscriptions.test.ts src/frontend/state/__tests__/steamSyncStatusWiring.test.ts src/frontend/state/__tests__/GlobalStateFocusRowHydration.test.ts src/frontend/state/__tests__/GlobalStateSavedZoomWiring.test.ts src/frontend/state/__tests__/GlobalStateRefreshLibraryOrigin.test.ts   # EXPECT the same counts as step 0: these boot initStateSubscriptions on a fake window.api, which now also gets four onChange subscriptions</automated>
    <automated>grep -qE '^\s*registerSignInFlagFollower\(\)' src/frontend/state/initStateSubscriptions.ts   # EXPECT exit 0: the app registers the follower at boot (a code line, not a comment)</automated>
    <automated>pnpm -s codecheck && pnpm -s find-deadcode   # EXPECT both exit 0: followSignInExpiryFlags and registerSignInFlagFollower each have a consumer outside their module</automated>
    <automated>pnpm exec eslint --ext .ts,.tsx src/frontend/helpers/signInInputs.ts src/frontend/state/authState.ts src/frontend/state/initStateSubscriptions.ts src/frontend/state/__tests__/signInFlagFollower.test.ts   # EXPECT 0 errors, and no more warnings than at step 0</automated>
    <automated>npx prettier --check src/frontend/helpers/signInInputs.ts src/frontend/state/authState.ts src/frontend/state/initStateSubscriptions.ts src/frontend/state/__tests__/signInFlagFollower.test.ts   # EXPECT "All matched files use Prettier code style!"; all four are "ignored": false (measured)</automated>
  </verify>
  <done>The four flags are followed in the renderer through `signInInputs.ts`. A flag that lands after its outcome re-publishes the outcome map once and re-arms. The new suite proves it for each store against the real transport and reproduces the race without the follower. The boot registers the follower. The module doc and the listener comment describe the order as it is. Two commits: the RED test, then the fix.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The Library's Steam sync notice redraws with the sign-in row</name>
  <files>src/frontend/screens/Library/index.tsx, src/frontend/screens/Library/__tests__/librarySyncNoticeSource.test.ts</files>
  <read_first>
    - `src/frontend/screens/Library/index.tsx`: the imports (lines 20-65; `configStore, steamConfigStore` from `frontend/helpers/stores` at line 62), the hooks at the top of `Library` (lines 107-135), and the `resolveSteamSyncIndicator({...})` call with its comment (lines 1150-1167).
    - `src/frontend/screens/Library/__tests__/librarySyncNoticeSource.test.ts` (whole file): the header list of gates, `gateSource`/`readGated` (comment stripping), the `assert*` functions, `runAllGates`, and the RED proofs, each derived from the real source by string manipulation.
    - `src/frontend/screens/Library/components/InstallModal/SteamDialog/index.tsx` lines 232-244: the house form of `useAuthState((s) => s.signInProbeOutcomes)`.
  </read_first>
  <behavior>
    - G6 in `librarySyncNoticeSource.test.ts` (an `assertCredentialVerdictFollowsSignInInputs` function, added to `runAllGates` and given its own `it`). The comment-stripped source passes `steamCredentialsMissing` from a `collectSignInInputs(` call whose second argument is `signInProbeOutcomes`, and reads `.steam.expiredFlag`. `signInProbeOutcomes` comes from a `useAuthState(` call. The stripped source holds no `get_nodefault` call for `credentialsMissing` (a whitespace- and quote-tolerant regex).
    - RED 5. Before editing `Library/index.tsx`, copy the pre-fix argument expression verbatim from `git show HEAD:src/frontend/screens/Library/index.tsx` into a constant in the test. After the edit, the specimen is the real gated source with the new expression replaced by that constant, and G6 must throw on it. Also assert that the specimen differs from the real source, so the proof is not vacuous.
  </behavior>
  <action>
**Step 0:** run the jest command of `<verify>` and record the counts.

**RED:** add G6 and RED 5 as `<behavior>` describes, and add G6 to the header's "What this file proves" list: the Steam credential verdict is read through `collectSignInInputs` with the subscribed outcome map (quick 261203-qar). Run the suite before editing the Library. G6 must fail against the real file, because the direct read is still there. Record the line.

**GREEN, `Library/index.tsx` (per D-04, D-05):**
- Add `const signInProbeOutcomes = useAuthState((s) => s.signInProbeOutcomes)` with the other hooks at the top of `Library`, right after `const steam = useSteamAccount()`, so it runs before any early return.
- In the `resolveSteamSyncIndicator({...})` argument, set `steamCredentialsMissing` to `collectSignInInputs({ steamUsername: steam?.username }, signInProbeOutcomes).steam.expiredFlag`.
- Replace the comment above it, which says the value is read straight from the store, with this: the verdict is read through `collectSignInInputs`, the only renderer reader of the flag keys, at render time. The Library redraws when the flag lands because the auth store re-publishes the outcome map it subscribes to (quick 261203-qar). So the general sync-failed notice hides on the same redraw that shows the expired sign-in row.
- Imports: add `import useAuthState from 'frontend/state/authState'` and `import { collectSignInInputs } from 'frontend/helpers/signInInputs'`. Narrow the stores import to `configStore` alone, because the file no longer uses `steamConfigStore`. Check with grep before removing it.

Run the suite again (GREEN). G6, RED 5 and G1-G5 must pass. Commit both files: `fix(quick-261203-qar): the Library's Steam sync notice redraws when the credential flag lands`.
  </action>
  <verify>
    <automated>pnpm exec jest --testTimeout=60000 src/frontend/screens/Library/__tests__   # EXPECT librarySyncNoticeSource has two more passed than at step 0 (G6 and RED 5) and 0 failed; no Library suite has more failures than at step 0 (several of them read index.tsx as source text)</automated>
    <automated>pnpm -s codecheck   # EXPECT exit 0</automated>
    <automated>pnpm exec eslint --ext .ts,.tsx src/frontend/screens/Library/index.tsx src/frontend/screens/Library/__tests__/librarySyncNoticeSource.test.ts   # EXPECT 0 errors (no unused import left), and no more warnings than at step 0</automated>
    <automated>npx prettier --check src/frontend/screens/Library/index.tsx src/frontend/screens/Library/__tests__/librarySyncNoticeSource.test.ts   # EXPECT "All matched files use Prettier code style!"; both are "ignored": false (measured)</automated>
  </verify>
  <done>The Library's Steam sync notice takes the credential verdict from `collectSignInInputs` with the outcome map it subscribes to, so it redraws with the sign-in row when the flag lands. `signInInputs.ts` is the only renderer reader of the four keys. G6 pins it, with a RED proof derived from the real source. One commit.</done>
</task>

<task type="auto">
  <name>Task 3: Close the todo</name>
  <files>.planning/todos/pending/2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md, .planning/todos/completed/2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md</files>
  <read_first>
    - `.planning/todos/completed/2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause.md`: the form of a `## Resolution (2026-12-03)` section (fix commits, what changed and why, evidence with the RED lines and the counts after, and what is owed and not run).
    - The todo itself (its `## Owed` section names the live run).
  </read_first>
  <action>
`git mv` the todo from `.planning/todos/pending/` to `.planning/todos/completed/` with the same file name, and leave its frontmatter and body unchanged. Append a `## Resolution (2026-12-03)` section in plain sentences that says only what was run:
- Fixed in quick 261203-qar, giving the test and fix commit hashes of Tasks 1 and 2.
- Fix 1 was chosen and fix 2 was not, and why (D-01). The redraw re-publishes the outcome map and re-arms (D-02). The watcher compares booleans in `signInInputs.ts` (D-03). The Library's Steam sync notice now reads the verdict through `collectSignInInputs` (D-04). The module doc and the listener comment were corrected (D-05).
- Humble is not followed, because its flag travels in its own push.
- Evidence: the RED lines of Task 1 (the follower cases failing while the control passed) and of Task 2 (G6 failing on the direct read), and the suite counts after.
- Owed, not run: the todo's live check, on any OS. Let a Steam credential expire (or empty its Keychain slot on a signed-in account) and watch the Library sign-in row appear at once. An Epic, GOG or Amazon expiry is the same check.

Commit the move alone: `docs(quick-261203-qar): close the sign-in redraw todo`. Then run `graphify update .` (CLAUDE.md, after code changes) and report its result. Do not push, and do not write STATE.md, ROADMAP.md or BATCH.json.
  </action>
  <verify>
    <automated>t=2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push; test ! -e ".planning/todos/pending/$t.md" && grep -q '^## Resolution (2026-12-03)' ".planning/todos/completed/$t.md" && grep -q '^ready: code' ".planning/todos/completed/$t.md"   # EXPECT exit 0: moved, resolved, frontmatter unchanged</automated>
    <automated>pnpm -s planning-gates   # EXPECT every planning gate passed (run with a 300000 ms timeout). This task writes only .planning/ paths, which are prettier-ignored (measured), so it carries no prettier check</automated>
  </verify>
  <done>The todo is in `completed/` with a Resolution that names the commits, the decisions, the evidence and the live run still owed. One docs commit, and `graphify update .` run.</done>
</task>

</tasks>

<threat_model>
ASVS level 1, block on high. No threat here is high.

## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| shell -> renderer `STORE_CHANGED_CHANNEL` push | already filtered by the store allow-list on the way out; the four flag keys are allow-listed non-secret booleans (`storePolicy.ts`) |
| renderer auth store -> sign-in surfaces | a re-published outcome map with the same, already sanitised entries |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-qar-01 | Denial of service | `followSignInExpiryFlags` on busy config stores (token refreshes, `userData` writes, the two pushes of one write) | low | mitigate | The handler compares the four flags as booleans with the last values seen and calls back only on a real change, so an unrelated write or a repeated value redraws nothing. The `unrelated key` and `same value` cases of `signInFlagFollower.test.ts` pin this |
| T-qar-02 | Tampering | `applySignInFlagChange` re-publishing the outcome map | low | mitigate | It copies the map already in state, which `sanitizeSignInProbeOutcomeMap` cleaned when it arrived (T-49-20). No new input enters the map, and the re-arm writes `dismissedSignInNotices` only when the set changes (existing `handleRearmSignInDismissals`) |
| T-qar-03 | Information disclosure | the follower and the Library read | low | accept | Only the four booleans the renderer already holds are read. Nothing is logged and no new value crosses a boundary |
| T-qar-SC | Tampering | package installs | low | accept | Nothing is installed: no manifest and no lockfile change |
</threat_model>

<verification>
- `signInFlagFollower.test.ts` passes: for each of Epic, GOG, Amazon and Steam, a flag that lands after its outcome re-publishes the outcome map once, and the store resolves its new state at that commit. The control case still reproduces the race without the follower.
- The boot-wiring suites and the Library suites have no more failures than at step 0.
- `pnpm -s codecheck`, `pnpm -s find-deadcode` and `pnpm -s planning-gates` exit 0. Prettier passes over the six source paths.
- `git log --format= --name-only --grep='quick-261203-qar'` lists only the eight paths in `files_modified`.
</verification>

<success_criteria>
- The sign-in surfaces redraw when an expiry flag lands, whichever push reaches the renderer first, with no change to the Rust relay.
- The Library's Steam sync notice and the sign-in row agree on the same redraw.
- `signInInputs.ts` is the only renderer reader of the four flag keys, and its module doc states the order as it is.
- The todo is closed, and the live run is recorded as owed.
- Four commits: the RED test, the follower fix, the Library fix, and the todo close.
</success_criteria>

<output>
Create `.planning/quick/261203-qar-sign-in-rows-make-the-sign-in-surfaces-redraw-when-the-expir/261203-qar-SUMMARY.md` when done. It
records the step 0 and final counts per suite, the RED lines, D-01 to D-05, the commit hashes, the `graphify update .` result,
and the live run still owed.
</output>

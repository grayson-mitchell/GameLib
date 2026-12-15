---
status: resolved
trigger: "Signing in to a store does not refresh that store's library, so its games stay missing and its filter stays greyed out"
source_todo: .planning/todos/pending/2026-11-22-store-login-does-not-refresh-that-stores-library.md
created: 2026-12-12
updated: 2026-12-12
---

## Symptoms

- expected: Completing a sign-in to a store (Epic, GOG, Amazon, Steam) refreshes that store's library straight away, so its games appear and its store filter enables without a manual Refresh.
- actual: After signing in to Epic (operator had no Epic games listed, Epic filter greyed out), the library did not pick up Epic games on its own; a manual Refresh was needed.
- errors: None reported.
- timeline: Seen during Phase 100 UAT test 7 (2026-11-22). Not a Phase 100 defect (game page unaffected). Unknown whether it ever worked.
- reproduction: Start signed out of a store (e.g. Epic) so it has no games and its filter is greyed out; sign in to that store; observe the library and the filter without pressing Refresh.

## Current Focus

reasoning_checkpoint:
  hypothesis: "A store's games and its Store filter row show only while the account name is set AND the library array holds the games. Sign-in leaves one or the other missing because the sidecar's writes (identity, then library) reach the renderer snapshot as post-persist storeChanged pushes that have no order against the RPC replies (85-17 Pitfall 8), and (a) the library half was fixed by c4dc3df273 but (b) the identity half never was, and (c) the sign-in's own refresh request is dropped when any refresh is already running."
  confirming_evidence:
    - "Real-transport repro (storeLoginRefresh.test.ts) on unmodified code: after completeOAuthLogin for legendary/gog/nile and steamLogin, with the shell's pushes delivered after the replies, the account name is still empty (accountSet false / steamUsername undefined) even after the identity push lands, for all four stores; the library arrays do fill (followers work)."
    - "Same repro with a mount-style global refresh held open: the sign-in's scoped refreshLibrary RPC for legendary/gog/nile is never issued after the in-flight one ends (refreshRpcs() is [undefined], expected [undefined, runner]); steam is queued only because it passes checkForUpdates:true."
    - "Mutation: removing rerunIfBusy from handleSuccessfulLogin turns exactly the 3 in-flight tests red; neutering the identity follower turns the 7 account tests red (plus the 3 in-flight ones, which also check the name)."
    - "Code read: handleSuccessfulLogin/steamLogin call resyncSignInIdentityFromStores() right after set({username}); resyncSignInIdentity makes state EQUAL the config snapshot (diffText), so an identity push that has not landed wipes the name just set. Nothing re-read it on the push; only the end of a COMPLETED refreshLibrary did (libraryState.ts:486), which a dropped refresh never reaches."
  falsification_test: "If the account name were not wiped, or the follower did not restore it, the account tests would pass with the follower neutered (mutation 2 showed they fail). If the in-flight drop were not real, the in-flight tests would pass on unmodified code (they failed with refreshRpcs() === [undefined])."
  fix_rationale: "Make the renderer's identity follow the snapshot exactly as the library arrays already do (registerSignInIdentityFollower, a sibling of registerSignInFlagFollower), instead of trusting one read at login time; and let a sign-in's refresh opt out of the in-flight drop (rerunIfBusy) so it is queued behind the running refresh, which began before the sign-in and cannot have loaded the store. Both address the cause (ordering/lifetime of a read), not the symptom (a manual Refresh)."
  blind_spots: "Not reproduced live: the original UAT session's logs are gone, and the 2026-11-22 18:06 sign-in predates the library follower fix (c4dc3df273, 20:47) so the exact original symptom is most plausibly the library race that fix already closed. The live timing of the identity push vs the login reply was not measured, only the documented 85-17 ordering. The transient name wipe between the login reply and the identity push still exists (resync at login is pinned by a source-text gate and left in place); the follower repairs it when the push lands."
  candidate_causes:
    - "code: sign-in refresh dropped by refreshLibrary's in-flight guard (confirmed, fixed)"
    - "code: identity resync at login reads the snapshot before the identity push lands, nothing re-reads it (confirmed, fixed)"
    - "code: library array committed from a stale snapshot, store push lands after the RPC reply (confirmed by the 2026-11-22 debug session, fixed earlier by c4dc3df273; re-confirmed covered for sign-in by the new tests)"
    - "environment/data: backend refresh skipping a just-signed-in store (eliminated: isLoggedIn gate only)"
  and_gate: "yes. The reported symptom (no games, store row absent or count 0) needs the name set AND the array filled; three independent conditions each break one half, so each had to be fixed. The library half was already fixed; the identity half and the dropped-refresh half are fixed here."

- next_action: none. Human checkpoint answered 2026-12-12 (live check passed); session resolved and archived.

## Evidence

- timestamp: 2026-12-12
  checked: src/frontend/state/authState.ts epicLogin/gogLogin/amazonLogin/steamLogin/completeOAuthLogin and the OAuth hook src/frontend/screens/WebView/useTauriOAuthLogin.ts
  found: every sign-in path (Epic/GOG/Amazon via the OAuth overlay -> completeOAuthLogin, and the SID path epicLogin; Steam via steamLogin) does resetRunnerLibrary(runner), sets the username, then calls useLibraryState.refreshLibrary({library: runner, origin: 'login-success' | 'steam-login'}). The success path DOES call a scoped refresh for every store.
  implication: the todo's "check what the login flow's success path calls" has a clear answer: it does call it. The defect is downstream of the call.

- timestamp: 2026-12-12
  checked: src/frontend/state/libraryState.ts refreshLibrary and recordUpdateCheckRerun (before the fix)
  found: `if (libraryAtStart.refreshing) { recordUpdateCheckRerun(checkForUpdates, library); return }` and the same for refreshingByRunner[scopedRunner]. recordUpdateCheckRerun returned at once when `!checkForUpdates`. handleSuccessfulLogin passed no checkForUpdates; steamLogin passed checkForUpdates:true. The early return logs nothing.
  implication: a sign-in finishing while any global refresh runs (mount refresh runs whenever any store is signed in; also the Header Refresh and Login's "Library" button) is dropped without a trace, and the in-flight backend fan-out already ran that store's refresh while signed out. Real logs show a global refresh holds the flag 3-6 s on this machine, longer on a big GOG/Steam account, so the window is narrow but real.

- timestamp: 2026-12-12
  checked: git log, the debug/scoped-refresh-stale-library resolved session, epic-move-no-folder-picker.md
  found: UAT Epic sign-in at 18:06:40-18:07:27 (NZ) on 2026-11-22; todo committed 18:10:02 (2c56caceaa); library followers fix c4dc3df273 committed 20:47:01 the same day, whose doc comment already names "a store-exit or sign-in refresh". The race (RPC reply beats the post-persist storeChanged push) produces exactly "Epic row present but zero games" for a sign-in: resetRunnerLibrary empties the list, refresh() commits the stale snapshot.
  implication: the originally observed symptom very probably predates, and is covered by, c4dc3df273; no test drove a SIGN-IN through the real transport, so the todo was never re-checked against it.

- timestamp: 2026-12-12
  checked: Store filter: FilterStoreFacet, FilterFacetGroup, Library/index.tsx connectedStores + makeLibrary, engineWiring.buildGridPipeline
  found: a Store row exists when the account is connected (epic.username etc.); "greyed out" is the FilterFacetRow--zero style (count === 0 && !checked). countForStore = filterEngine.countFor over libraryUnion, built from epic.library / gog.library / amazon.library / steamVisibility.games (each gated on the account name) read from useLibraryState through useEpicAccount etc. inside useMemo/useCallback with those arrays as deps.
  implication: the filter's enabled state re-derives whenever the library array or the account name changes; it has no cache of its own. No filter code change is needed; the two inputs it depends on are what the fix and the new tests pin.

- timestamp: 2026-12-12
  checked: backend per-store refresh (steamFlowRegistration.handleRefreshLibrary, gog/library.ts, nile/library.ts, Rust gamelib-legendary library.rs refresh_bounded)
  found: all four are gated on the store being signed in and otherwise unconditional; no time-based skip. GOG's refresh() joins an in-flight pass.
  implication: no backend early-out swallows a refresh asked for right after sign-in.

- timestamp: 2026-12-12
  checked: exploration test with the real tauriTransport (tauriIpcRoute harness), signed-out snapshot, replies at once and pushes after
  found: library lands for legendary/gog/nile after the push (followers work) BUT `epicUsername`/`gogUsername`/`amazonUserId` are undefined immediately after completeOAuthLogin and STILL undefined after the identity push, even though the login reply carried the name.
  implication: resyncSignInIdentityFromStores() at login wipes the name it just set (snapshot lacks the identity), and nothing restores it when the identity push lands. makeLibrary hides the store's games and connectedStores drops its row while the name is empty.

- timestamp: 2026-12-12
  checked: new regression suite src/frontend/state/__tests__/storeLoginRefresh.test.ts against unmodified code (follower export absent, no rerunIfBusy)
  found: 10 of 12 failed: account name missing for legendary/gog/nile (both push orders) and steam; scoped RPC missing after a global refresh ends for legendary/gog/nile. The two controls passed (name kept when the identity push comes first; an ordinary mid-flight request is still dropped).
  implication: both defects reproduce on current code for all four stores; the controls pin the behavior the fix must not change.

- timestamp: 2026-12-12
  checked: same suite after the fix; two mutations; the Frontend jest project; tsc; eslint; prettier
  found: 13/13 pass. Mutation 1 (drop rerunIfBusy from handleSuccessfulLogin): exactly the 3 in-flight tests fail. Mutation 2 (identity follower never fires): the account tests (7) and the in-flight tests' name check fail. Full Frontend project: 407 suites / 7001 tests pass. tsc --noEmit clean. eslint: 0 errors on all changed files (pre-existing require-await warnings only). prettier --check clean on every changed path.
  implication: both fixes are individually load-bearing and nothing in the Frontend project regressed. Existing exact-argument assertions for the three login refresh calls were updated to carry rerunIfBusy:true.

## Eliminated

- hypothesis: the login success path never calls a library refresh for the signed-in store
  evidence: authState.ts handleSuccessfulLogin / steamLogin both call refreshLibrary scoped to the runner; completeOAuthLogin routes through handleSuccessfulLogin.
  timestamp: 2026-12-12

- hypothesis: the store filter's enabled state is cached and does not re-derive when the library lands
  evidence: FilterStoreFacet reads connectedStores/countForStore from LibraryContext, both derived by useMemo from the account hooks whose `.library` is useLibraryState's array; no separate cache exists.
  timestamp: 2026-12-12

- hypothesis: the backend refresh skips a just-signed-in store
  evidence: see backend Evidence entry above (isLoggedIn gate only).
  timestamp: 2026-12-12

- hypothesis: the library array is still committed stale after a sign-in (the c4dc3df273 race)
  evidence: in the real-transport repro the library fills for legendary/gog/nile and steam once the push lands, with the followers registered; this half is already fixed and is now pinned for the sign-in sequence.
  timestamp: 2026-12-12

## Resolution

root_cause: "Two defects in the sign-in path, on top of the library race already fixed by c4dc3df273 (20:47 on 2026-11-22, after the 18:06 UAT sign-in that raised the todo). (1) Identity: handleSuccessfulLogin and steamLogin set the account name from the login reply and then call resyncSignInIdentityFromStores(), which makes state equal the config snapshot; the sidecar's identity write reaches the snapshot as a post-persist storeChanged push that the login reply routinely outruns (85-17, Pitfall 8), so the name just set was written back to empty and nothing re-read it when the push landed. A store's games (makeLibrary) and Store filter row (connectedStores) are shown only while its name is set, so the store stayed hidden until a refresh that completed after the push happened to re-resync. (2) Dropped refresh: refreshLibrary returns early while any refresh is in flight and queued only checkForUpdates requests, so an Epic/GOG/Amazon sign-in that finished during a global refresh (the mount refresh, Header Refresh, Login 'Library' button) was dropped silently and never refreshed that store; the in-flight refresh began before the sign-in and had asked the store's backend while it was still signed out."
fix: "(1) New followSignInIdentity (src/frontend/helpers/signInInputs.ts) + registerSignInIdentityFollower (authState.ts), registered at boot next to registerSignInFlagFollower (initStateSubscriptions.ts): re-runs resyncSignInIdentityFromStores whenever one of the five identity snapshot values (Epic userInfo.displayName, GOG userData.username, Amazon userData.user_id/name, Steam userData.username) changes. (2) New refreshLibrary option rerunIfBusy (libraryState.ts): a request that sets it is remembered by the generalized single-slot rerun (pendingRerun, was the update-check-only slot) and runs once the running refresh ends, with its own origin 'busy-rerun' (checkForUpdates is kept only if some queued request asked for it). handleSuccessfulLogin (Epic, GOG, Amazon, and so the OAuth completion) and steamLogin pass it; every other caller keeps the drop. The resync calls at login stay (pinned by signInIdentityResync.test.ts); the follower repairs the transient. No filter code changed: its count and row derive from the two inputs fixed above."
verification: "storeLoginRefresh.test.ts (13 tests, real tauriTransport/stores/states, pushes after replies): red on unmodified code (10/12 failing), green after; mutation checks per fix; Frontend jest project 407 suites / 7001 tests pass; tsc --noEmit clean; eslint 0 errors; prettier --check clean. Live check PASSED (human, 2026-12-12, pnpm tauri:dev on fix commit 1118e64e9e): signed out of Epic and all Epic games disappeared; signed back in to Epic and, without pressing Refresh, 11 Epic games were visible. GOG tested with the same behaviour and the same result. Amazon and Steam were covered by the real-transport tests only, not live."
files_changed:
  - src/frontend/state/libraryState.ts
  - src/frontend/state/authState.ts
  - src/frontend/state/initStateSubscriptions.ts
  - src/frontend/helpers/signInInputs.ts
  - src/frontend/state/__tests__/storeLoginRefresh.test.ts
  - src/frontend/state/__tests__/authState.test.ts
  - src/frontend/screens/WebView/__tests__/useTauriOAuthLogin.test.tsx
  - .planning/todos/completed/2026-11-22-store-login-does-not-refresh-that-stores-library.md (moved from pending)
commit: 1118e64e9e (fix and todo move; this debug file is archived and committed separately, after the live check)

out_of_scope_observed: "During the live check the operator reported a separate issue: installed games of a signed-out store vanish and that store's filter cannot be selected. Not a sign-in refresh defect; filed by the orchestrator as its own todo and deliberately not touched here."

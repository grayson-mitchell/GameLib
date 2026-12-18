---
status: investigating
trigger: "library-empty-after-sign-in: After signing in to GOG or Amazon again, the library should load on screen without restarting GameLib. It does not."
created: 2026-12-18T00:00:00Z
updated: 2026-12-18T12:00:00Z
---

## Current Focus

hypothesis: (unconfirmed, leading candidate) after the sign-out and second sign-in, the Rust storeChanged pushes do not take effect in the main webview, so the renderer's snapshot stays at its signed-out state. The mechanism is not identified.
bug_class: unknown (seen once per store in one gate run; never reproduced outside the signed build)
test: one reproduction with two renderer log lines (see Resolution, next diagnostic)
expecting: the lines tell apart "push never arrived", "push dropped as stale", "identity never restored" and "data correct, screen wrong"
next_action: add the two renderer diagnostics (or collect the four tester observations), reproduce GOG sign-out then sign-in, read the log

## Symptoms
<!-- DATA_START: user-supplied evidence -->
expected: After a sign-out then sign-in, the store's games appear in the Library.
actual: "cant see amazon games" (shown after a restart); "gog games at 0 count, quit gamelib and reopened and they were back"
errors: None in the log. Amazon "Authentication successful", "nile library sync", "Game list updated, got 3 games". GOG "Login Successful", "[refreshLibrary] runner=gog origin=login-success", "Saved games data", "refreshLibrary complete runner=gog managers=1". No "library mirror: full frame sent" after sign-in; that line appears only at boot.
reproduction: Tests 5 and 6 in .planning/phases/92.2-amazon-and-sideloaded-runners/92.2-HUMAN-UAT.md (gaps G-92.2-5 and G-92.2-6b)
started: UAT on signed build 0.15.6 (commit 6482115cf2); HEAD has Phase 93 changes on top
<!-- DATA_END -->

## Eliminated

- hypothesis: The sign-in refresh never ran, or was dropped because another refresh was busy (the earlier debug store-login-no-library-refresh)
  evidence: both logs show `[refreshLibrary] runner=<store> origin=login-success` and the backend completion; the earlier fix 1118e64e9e is an ancestor of 6482115cf2
  timestamp: 2026-12-18
- hypothesis: The Rust side did not persist the new library
  evidence: launch 5 boot mirror frames, sent before that launch's own refresh, read `gog ... games=10` and `nile ... entries=3`
  timestamp: 2026-12-18
- hypothesis: The "mirror full frame" line missing after sign-in is the fault
  evidence: that is the sidecar mirror, sent once per boot by design; the renderer is fed by `storeChanged` pushes from store_native::install_renderer_push
  timestamp: 2026-12-18
- hypothesis: GOG/Amazon write through a different StoreHost or path than the one the renderer reads and listens on
  evidence: engine_dispatch.rs uses store_boot::host(); crate paths and resolve_renderer_store paths match; StoreHost keys stores by path; main.rs registers the renderer push on the same host (also at 6482115cf2)
  timestamp: 2026-12-18
- hypothesis: The renderer allow-list filters out userData, games, library or __timestamp pushes
  evidence: storeChannels.json lists userData for gogConfigStore and nileConfigStore; recognised cache stores allow every key
  timestamp: 2026-12-18
- hypothesis: A store is evicted at sign-out, its rev restarts at 0 and later pushes are dropped as stale
  evidence: the only production caller of evict_path is safety_dispatch.rs (file removals), not a sign-out
  timestamp: 2026-12-18
- hypothesis: The store-events dispatcher thread is stuck after sign-out
  evidence: the GOG refresh's settle barrier (2 s bound, refresh.rs) must answer or the pass restarts; there was one "Getting GOG library" and then "Saved games data", so the dispatcher had drained its queue at 21:16:57
  timestamp: 2026-12-18
- hypothesis: An ordering race in the renderer between pushes, store re-fetch replies and RPC replies loses the data
  evidence: scratch jest run of the real tauriTransport, followers and auth store over a model of StoreHost, 600 GOG and Amazon sign-out/sign-in cycles with random interleaving, 0 failures (interleave.test.ts)
  timestamp: 2026-12-18
- hypothesis: Games hidden by the nonAvailableGames localStorage list
  evidence: the list is removed at every boot and written only for installed games
  timestamp: 2026-12-18
- hypothesis: The filter panel holds stale counts
  evidence: the Library memos include libraryUnion and the identity fields; the LibraryContext value is not memoised
  timestamp: 2026-12-18

## Evidence

- timestamp: 2026-12-18
  checked: gamelib-launch-4.log (GOG) and launch-3.log (Amazon) around sign-in
  found: no "GOG cache is empty after the library refresh" and no "Amazon cache is empty ..." line, including after the manual Refresh at 21:04:59 (launch 1 does print the GOG one)
  implication: when refresh() ran, either the renderer had no account identity for that store, or its cache snapshot was not empty. The log cannot say which.
- timestamp: 2026-12-18
  checked: launch-3.log 21:02:41 to 21:03:24 with authState.amazonLogout
  found: logoutAmazon rejected, so amazonLogout never set the identity to null itself; yet sign-in was offered next
  implication: inference, not observed directly - the userData delete push reached the renderer at sign-out, so delivery worked then
- timestamp: 2026-12-18
  checked: both failures side by side
  found: GOG sign-out succeeded and Amazon's failed on cookies, with the same symptom. Both sign-ins used the embedded login overlay.
  implication: the cookie failure (G-92.2-6) is not a necessary condition; no evidence the two causes differ, none proving they are the same
- timestamp: 2026-12-18
  checked: storeLibraryVisibility.ts against the tester's words "gog games at 0 count"
  found: the GOG row renders for a signed-in store, or for a signed-out store with installed games; a signed-out store with none has no row
  implication: a literal "GOG 0" row means identity present and library empty, which conflicts with the missing "cache is empty" line unless the identity was restored after refresh() ran. Ask the tester what exactly showed.

## Resolution

root_cause: not confirmed
fix:
verification:
files_changed: []

candidate_causes:
  - environment: storeChanged events from the Rust shell not reaching, or not applied by, the main webview after the login overlay (untested; no contrary proof except that the same overlay worked on 2026-12-12 with the older push route)
  - code: a renderer or UI path not covered by the harness (the harness assumes the shell emits exactly what the Rust source says)
  - data: persisted filter state (unlikely, would survive the restart)

and_gate: unknown

next_diagnostic: |
  Log, names and numbers only (no values):
  1. tauriTransport.ts storeChanged listener, for gogConfigStore, nileConfigStore, gog_library, nile_library: store, rev, invalidated, dropped-as-stale.
  2. libraryState.ts refresh(), for gog and nile: identity present (bool), cached entry count.
  Reading: no line 1 after sign-in = delivery; stale=true = rev guard; applied but identity=false for good = identity follower; applied, identity=true, count>0 and screen empty = Library UI.
  Without a new build, ask the tester after reproducing: does the store's Manage Accounts tile show signed in? is there a "GOG 0" row or no row? does Refresh fix it? does changing tabs fix it?

## Operator follow-up (2026-12-18, same 0.15.6 build)

A second GOG sign-out and sign-in worked: account shown signed in and the games appeared without a restart. On the failing run the Refresh button did not bring them back. So the fault is intermittent. Log of the good run: /tmp/gamelib-gate-92.2-2026-12-18T07:10:17Z/gamelib-launch-5-intermittent-ok.log

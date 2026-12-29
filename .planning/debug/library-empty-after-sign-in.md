---
status: closed
trigger: "library-empty-after-sign-in: After signing in to GOG or Amazon again, the library should load on screen without restarting GameLib. It does not."
created: 2026-12-18T00:00:00Z
updated: 2026-12-19T00:00:00Z
---

## Current Focus

hypothesis: (unconfirmed, leading candidate) after the sign-out and second sign-in, the Rust storeChanged pushes do not take effect in the main webview, so the renderer's snapshot stays at its signed-out state. The mechanism is not identified.
bug_class: unknown (seen once per store in one gate run; never reproduced outside the signed build)
test: one reproduction with two renderer log lines (see Resolution, next diagnostic)
expecting: the lines tell apart "push never arrived", "push dropped as stale", "identity never restored" and "data correct, screen wrong"
next_action: none. Closed 2026-12-30 by operator decision (not reproduced on the dev build or the signed 0.16.0 draft); the trace is removed (`7dad769349`). Reopen if seen again.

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
  Reproduce on a build with 92.2-26, then read the log with the guide in "Instrumentation (92.2-26)" below.
  The four tester observations still help: does the store's Manage Accounts tile show signed in? is there a
  "GOG 0" row or no row? does Refresh fix it? does changing tabs fix it?

## Operator follow-up (2026-12-18, same 0.15.6 build)

A second GOG sign-out and sign-in worked: account shown signed in and the games appeared without a restart. On the failing run the Refresh button did not bring them back. So the fault is intermittent. Log of the good run: /tmp/gamelib-gate-92.2-2026-12-18T07:10:17Z/gamelib-launch-5-intermittent-ok.log

## Instrumentation (92.2-26)

Log lines only; no behaviour changed, and G-92.2-5 and G-92.2-6b stay open. They ship in the next build cut
after commit `a58c3299e7` (branch wt/92.2-26; the transport lines are `ffd114d5f2`). No line carries a value:
names, numbers and booleans only.

| Line | Written by | Fields |
|------|------------|--------|
| `[storeChanged]` | tauriTransport.ts, each push for gogConfigStore, nileConfigStore, gog_library, nile_library | `store`, `key` (first segment of the field name, or `other`), `rev` (or `none`), `invalidated`, `deleted`, `stale` |
| `[storeRefetch]` | tauriTransport.ts, each re-fetch (or lazy first fetch) of those four stores | `store`, `rev` read (or `none`), `keys` (top-level key count of the reply), `outcome` = applied, discarded or failed |
| `[refreshLibrary:read]` | libraryState.ts `refresh()`, once per runner it includes | `runner` = gog or nile, `origin`, `signedIn`, `cached` (game count) |
| `[libraryFollow]` | libraryState.ts, each GOG or Amazon library follower commit | `runner`, `count` |
| `[identityFollow]` | authState.ts `resyncSignInIdentityFromStores`, only when GOG or Amazon signed-in changes | `gogSignedIn`, `amazonSignedIn` |

Expected shapes, so they are not read as faults:

- An `invalidated=true` push names no field, so it shows `key=other`.
- A cache write is two pushes, `key=games` (or `library`) then `key=__timestamp`.
- The boot snapshot writes no line.
- When the login reply arrives before the identity push, `[identityFollow]` shows the store `false` at sign-in
  and `true` once the push lands. Only a `false` that is never followed by `true` is a fault. A login reply that
  sets the name itself writes no line, so read the last `[identityFollow]` line together with the `signedIn`
  value of the next `[refreshLibrary:read]`.

How to read a failing run, in this order:

1. No `[storeChanged]` line for gogConfigStore / nileConfigStore after the sign-in: the shell's push never
   reached the main webview (delivery).
2. `stale=true` on the identity or library push: the rev guard dropped it.
3. `[storeRefetch] ... outcome=discarded` with no later `applied`, or `outcome=failed`: the re-fetch lost it.
4. Pushes applied but no `[identityFollow] gogSignedIn=true` (or `amazonSignedIn=true`): the identity follower.
5. `[refreshLibrary:read] ... signedIn=true cached=0`, with a `[storeChanged] store=gog_library` (or
   nile_library) push later and no `[libraryFollow]`: the library follower.
6. `signedIn=true` and `cached` or `count` above 0 while the screen shows none: the Library screen or its filters.
7. On the "Refresh did not bring them back" run, compare the Refresh's `[refreshLibrary:read]` line against the
   above.

## Reproduction attempt (92.2-35)

- Commit under test: 19248192b9
- Build: dev, `pnpm tauri:dev`
- Log: `~/Library/Logs/GameLib/gamelib.log`, read from byte offset 0 (the file was started by this run)
- Instrument proof (boot, line 124): `[refreshLibrary:read] runner=gog origin=mount signedIn=true cached=10`

### Operator's reply

GOG round 1: games present (the UI showed "GOG 9"). Amazon round 1: games present ("Amazon 3"). Then: "did gog an
extra time, not missing, going to stop here". Neither store lost its games, so the observations a to d were not
needed.

Rounds run: GOG 2, Amazon 1. The plan allowed up to five per store; the operator chose to stop.

### Check against the log

The sign-in lines match the rounds: GOG `Login Successful` at 15:22:55 and 15:28:59, Amazon
`Authentication successful` at 15:26:11, each followed by a `[refreshLibrary] runner=<store> origin=login-success`
line, store pushes and a `[refreshLibrary:read]` line.

### Trace excerpt (tag lines and fixed store lines only; local time)

```text
(15:22:11) [storeChanged] store=gog_library key=other rev=2 invalidated=true deleted=false stale=false
(15:22:11) [storeChanged] store=gog_library key=games rev=3 invalidated=false deleted=false stale=false
(15:22:11) [libraryFollow] runner=gog count=4
(15:22:11) [storeChanged] store=gog_library key=__timestamp rev=4 invalidated=false deleted=false stale=false
(15:22:11) [storeRefetch] store=gog_library rev=4 keys=2 outcome=applied
(15:22:11) [libraryFollow] runner=gog count=4
(15:22:11) [storeChanged] store=gogConfigStore key=other rev=1 invalidated=true deleted=false stale=false
(15:22:11) [storeRefetch] store=gogConfigStore rev=1 keys=0 outcome=applied
(15:22:55) [Gog]: Login Successful
(15:22:55) [storeChanged] store=gogConfigStore key=isLoggedIn rev=2 invalidated=false deleted=false stale=false
(15:22:55) [storeChanged] store=gogConfigStore key=userData rev=3 invalidated=false deleted=false stale=false
(15:22:55) [identityFollow] gogSignedIn=true amazonSignedIn=true
(15:22:55) [refreshLibrary] runner=gog origin=login-success
(15:23:01) [storeChanged] store=gog_library key=games rev=5 invalidated=false deleted=false stale=false
(15:23:01) [libraryFollow] runner=gog count=10
(15:23:01) [storeChanged] store=gog_library key=__timestamp rev=6 invalidated=false deleted=false stale=false
(15:23:01) [refreshLibrary:read] runner=gog origin=login-success signedIn=true cached=10
(15:23:01) [Gog]: refreshLibrary complete runner=gog managers=1
(15:25:26) [storeChanged] store=nileConfigStore key=userData rev=1 invalidated=false deleted=true stale=false
(15:25:26) [identityFollow] gogSignedIn=true amazonSignedIn=false
(15:25:26) [storeChanged] store=nile_library key=other rev=3 invalidated=true deleted=false stale=false
(15:25:26) [storeRefetch] store=nile_library rev=3 keys=0 outcome=applied
(15:25:26) [libraryFollow] runner=nile count=0
(15:26:11) [Nile]: Authentication successful
(15:26:11) [storeChanged] store=nileConfigStore key=userData rev=2 invalidated=false deleted=false stale=false
(15:26:11) [identityFollow] gogSignedIn=true amazonSignedIn=true
(15:26:11) [refreshLibrary] runner=nile origin=login-success
(15:26:12) [storeChanged] store=nile_library key=library rev=4 invalidated=false deleted=false stale=false
(15:26:12) [storeChanged] store=nile_library key=__timestamp rev=5 invalidated=false deleted=false stale=false
(15:26:12) [libraryFollow] runner=nile count=3
(15:26:12) [refreshLibrary:read] runner=nile origin=login-success signedIn=true cached=3
(15:26:12) [Nile]: refreshLibrary complete runner=nile managers=1
(15:27:45) [storeChanged] store=gog_library key=other rev=8 invalidated=true deleted=false stale=false
(15:27:45) [storeChanged] store=gog_library key=games rev=9 invalidated=false deleted=false stale=false
(15:27:45) [libraryFollow] runner=gog count=4
(15:27:45) [storeChanged] store=gog_library key=__timestamp rev=10 invalidated=false deleted=false stale=false
(15:27:45) [storeRefetch] store=gog_library rev=10 keys=2 outcome=applied
(15:27:45) [libraryFollow] runner=gog count=4
(15:27:45) [storeChanged] store=gogConfigStore key=other rev=4 invalidated=true deleted=false stale=false
(15:27:45) [storeRefetch] store=gogConfigStore rev=4 keys=0 outcome=applied
(15:28:59) [Gog]: Login Successful
(15:28:59) [storeChanged] store=gogConfigStore key=isLoggedIn rev=5 invalidated=false deleted=false stale=false
(15:28:59) [storeChanged] store=gogConfigStore key=userData rev=6 invalidated=false deleted=false stale=false
(15:28:59) [identityFollow] gogSignedIn=true amazonSignedIn=true
(15:28:59) [refreshLibrary] runner=gog origin=login-success
(15:29:02) [storeChanged] store=nile_library key=__timestamp rev=6 invalidated=false deleted=false stale=false
(15:29:02) [storeChanged] store=gog_library key=games rev=11 invalidated=false deleted=false stale=false
(15:29:02) [libraryFollow] runner=gog count=10
(15:29:02) [Gog]: refreshLibrary complete runner=gog managers=1
(15:29:02) [storeChanged] store=gog_library key=__timestamp rev=12 invalidated=false deleted=false stale=false
(15:29:02) [refreshLibrary:read] runner=gog origin=login-success signedIn=true cached=10
```

### Reading by the guide

No round failed, so none of the seven steps matches a fault. In the lines of these rounds:

- Steps 1 to 3: the `[storeChanged]` pushes arrived after each sign-in, every one reads `stale=false`, and every
  `[storeRefetch]` reads `outcome=applied`.
- Step 4: `[identityFollow]` shows the store `true` at each of the three sign-ins.
- Step 5: each sign-in has a `[libraryFollow]` commit with the full count (GOG 10, Amazon 3) and a
  `[refreshLibrary:read]` with `signedIn=true` and `cached` above 0.
- Steps 6 and 7: not applicable, the operator saw the games and Refresh was not needed.

### Unexplained, not recorded as faults

- The log's GOG count is 10 (`cached=10` at boot, after each sign-in and at the last `nav-tabs-games-tab` read;
  `[libraryFollow] count=10` after each sign-in). The operator reported "GOG 9". The log does not say why.
- Right after each GOG sign-out the GOG library follower committed `count=4` (15:22:11 and 15:27:45, twice each),
  with the re-fetch reading `keys=2`. The Amazon follower committed `count=0` after its sign-out. The log does not
  say what the four entries are.
- No `[identityFollow]` line with `gogSignedIn=false` was written at either GOG sign-out. The Amazon sign-out wrote
  `amazonSignedIn=false`.

### Result

The dev build did not reproduce the fault in 2 GOG rounds and 1 Amazon round. This does not close G-92.2-5 or
G-92.2-6b: the fault is intermittent, the failures were seen on the signed build, and the sample is small. The trace
stays in the source. The 92.3 signed-build gate's items 5 and 6 run the same flow with it. The obligation is tracked
in `.planning/todos/pending/2026-12-19-library-empty-after-sign-in-reproduce-on-signed-build.md`.

Outcome: not-reproduced

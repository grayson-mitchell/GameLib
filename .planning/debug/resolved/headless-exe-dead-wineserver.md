---
status: resolved
trigger: "A bridged game's exe keeps running headless after its bottle's wineserver dies, so the session and Steam's playing claim last until the operator presses Stop"
created: 2026-12-06
updated: 2026-12-06
source_todo: .planning/todos/pending/2026-12-06-bridged-game-keeps-running-headless-after-its-wineserver-dies.md
---

## Current Focus

hypothesis: CONFIRMED. The bridged session's process monitor only watched the game's matched processes; nothing noticed that the bottle's wineserver was gone while the game exe survived headless (a client of a dead server keeps running: nothing makes it exit, and nothing in GameLib asked).
test: the watch was built and proven (unit, mutation, real-process end-to-end on an APFS clone of the real bottle), then run on the real app (operator live gate 2026-12-06).
expecting: met. The bottle's wineserver killed mid-game, nothing pressed: GameLib ended the session on its own (INFO line, reap, game stopped, Mac Steam "Remove 1297900 from running list").
next_action: none. Live gate passed 2026-12-06; fix committed as c8ae50810; session archived to resolved/ with a knowledge-base entry; source todo moved to completed/.
reasoning_checkpoint:
  hypothesis: "The monitor's tick lists processes and matches only the game's own; the session's wineserver is never looked at, so a server that dies under a living game exe (SIGKILL, crash, a CrossOver bottle-manager kill that the exe outlives) leaves a session that looks alive to GameLib and to Mac Steam until Stop."
  confirming_evidence:
    - "Code: bottleProcessMonitor.ts matched only the install-path prefix; no read of any server; gameBridgeWineLaunch.ts onStopped is the only teardown and needs the match to empty (observed)"
    - "2026-12-06 live gate of orphan-winedevice-stale-claim: after `pkill -9 -f bin/wineserver` the game exe and every bottle process stayed in state R for minutes, no exit detected, no log line, until Stop (observed, previous session's last Evidence entry)"
    - "Real Wine on an APFS clone of the real bottle (CrossOver 26.3): SIGKILL of the wineserver leaves services, 2 winedevice, plugplay, svchost, conhost and a live client (cmd/ping) running; the server pid is absent from `ps` at once (observed)"
  falsification_test: "End-to-end with real processes: if the watch ends a session whose server is alive, or leaves one whose server was killed, the design is wrong. Unit: a pid that was never learned, a failed ps, a failed lookup, a tick whose game match is empty, or a pid that reappears must never end a session."
  fix_rationale: "Detect the one fact that is definitive and free: a pid GameLib positively learned as the bottle's wineserver is missing from the full `ps` listing the monitor already fetches every tick, on 4 consecutive ticks that each still matched a game process. Then reap the bottle with scope all through the existing op; the monitor sees the game go on its next tick and runs the normal exit."
  blind_spots: "Whether the real app (sidecar + shell, DRM-mode and overlay launches, Gothic's launcher chain) learns the server pid exactly as the harness does is only the live gate's to say. A server that dies as a zombie (state Z, still listed) would not be noticed; a SIGKILLed server was reparented to launchd and vanished at once in every run."
  candidate_causes:
    - "code: no liveness check of the session's wineserver while a game process is matched (confirmed)"
    - "environment: Wine clients do not exit when their server dies (macOS msync/esync shared memory keeps them spinning in state R); not ours to change"
  and_gate: "yes: the stuck session needs (the server dies under a living client) AND (GameLib never looks at the server). The fix removes the second."

## Symptoms

expected: When a bridged game's bottle wineserver dies mid-session, GameLib ends the session on its own (reaps the bottle, scope all), the game shows as stopped, and Mac Steam logs "Remove <appid> from running list" without the operator pressing Stop.
actual: 2026-12-06, Gothic 1 Remake (1297900), `pkill -9 -f bin/wineserver` mid-game: game exe pid 37083 stayed in state R with every bottle process (services, 2 winedevice, plugplay, svchost, explorer, rpcss, G1R launcher, bridge helper). No exit detected, idle-only settle never ran, GameLib showed the game running, Mac Steam kept the playing claim until Stop (Stop reaped 10 processes; Remove logged 2 s later).
errors: none logged; gamelib.log silent between the kill and Stop apart from periodic lines.
timeline: Found 2026-12-06 in the live gate of orphan-winedevice-stale-claim (fix a4348dad2). Never handled.
reproduction: Launch a bridged Windows game (Gothic 1 Remake 1297900) from GameLib; while it runs, `pkill -9 -f bin/wineserver`; wait 15 s; the game stays "running" and the bottle processes survive.

## Constraints

- Do NOT modify, revert or commit src/backend/storeManagers/steam/bridge/overlay/launchOverlay.ts, its __tests__/launchOverlay.stockStop.test.ts, or src-tauri/crates/gamelib-steamlib/tests/persist_window.rs (uncommitted work from another session), nor other pre-existing dirty files. (Other sessions' dirty files seen during this session and left alone: src-tauri/crates/gamelib-engine/tests/crossover_launch_shape.rs, src-tauri/crates/gamelib-steaminstall/src/update.rs.)
- Reuse the existing `engine_bottle_reap_survivors` op (scope all) and the process monitor's existing tick; no new timer unless unavoidable, and anything new in the sidecar is unref()'d with no in-flight boot work (gamelib-conventions).
- Must never false-positive during legitimate short windows with no wineserver (probe/stop/relaunch ~3 s; see knowledge-base entries gothic-remake-relaunch-after-qu and steam-drm-relaunch-same-boot). Prefer requiring the server to be absent across more than one tick.
- Prior session context: .planning/debug/resolved/orphan-winedevice-stale-claim.md (read its Resolution and Evidence only).
- Live gate needs the operator: repeat the forced variant and expect the session to end without Stop.
- Orchestrator decision: end the session automatically, reap with scope all, log one clear INFO line, no confirmation prompt.

## Eliminated

- hypothesis: a per-tick Rust probe (ps x2 + lsof every 1.5 s) is needed to see the server
  evidence: not needed. One `observe` call learns the server's pid when the game first matches; from then on the monitor reads "is that pid still listed" off the `ps` listing it already fetches every tick, which also cannot misname a server (it only ever declares gone a pid it positively learned).
  timestamp: 2026-12-06

- hypothesis: "no wineserver anywhere in the ps listing" is a sufficient trigger
  evidence: rejected before building. Another bottle's live server (a second bridged game, a non-Steam game) would mask the dead one, and naming the server by process name alone cannot say whose it is; the Rust membership proof (session dir `server-<dev>-<ino>`) can.
  timestamp: 2026-12-06

## Evidence

- timestamp: 2026-12-06
  checked: bottleProcessMonitor.ts, bridgeBottleSettle.ts, gameBridgeWineLaunch.ts, bridgeStopProbe.ts, gameBridgeLaunchGate.ts, reap.rs
  found: the monitor tick runs `ps -axo pid=,command=` and keeps only lines starting with the game's install path; the launch's teardown is `onStopped`, reached only when that match empties; Stop clears the launch record FIRST (bridgeStopProbe.ts) then runs `wineserver -k` + reap, and only then stops the monitor; the launch's own pre-flight (probe, `wineserver -k`) runs before the monitor starts, and the in-flight launch map is cleared as soon as the wine child is handed off; the Rust op already reports every member of a bottle by name, including the `wineserver`.
  implication: the only thing missing is a check of the session's server; every legitimate no-server window (probe, stop, relaunch) is either before the first match, or after the launch record was cleared, or inside an in-flight launch, so a guard on those three plus 4 consecutive ticks needs no new timer.

- timestamp: 2026-12-06
  checked: real-binary run of the new `observe` scope (gamelib-engine-cli, CrossOver 26.3, APFS clone of GameLibSteamBridge-1297900, scratchpad exp/verify_observe.sh)
  found: live session (10 Wine processes): `found` holds exactly one `wineserver` and its pid is the one `ps` prints as wineserver; 10 -> 10 processes (nothing signalled). After SIGKILL of that pid only: the pid is absent from the full `ps` listing, `found` holds the 9 survivors and no `wineserver`, 9 -> 9 (still nothing signalled); then scope all ended all 9 (1 SIGKILL, 8 SIGTERM) and 0 Wine processes remained. (The script's own "A: FAIL" line was a trailing-space bug in its string compare; the data above is what it printed.)
  implication: the server's pid is learnable from the existing membership proof, a dead server is exactly "absent from ps", and `observe` is side-effect free.

- timestamp: 2026-12-06
  checked: implementation and unit tests
  found: Rust: `Scope::Observe` (reap.rs; wire word `observe` in lib.rs; the report is `found` only; no log line, no signal; `cargo test -p gamelib-engine --test bottle_reap` 14/14 incl. observe-reports-members-signals-and-logs-nothing-even-for-plumbing-only, observe-with-a-failed-probe, and the strict-argument test now also answers the `observe` shape; lib test `the_reap_scopes_on_the_wire_map_to_their_own_scope`). TS: `SessionServerWatch` in bottleProcessMonitor.ts (learn the pid once on the first matched tick, retry every 3 ticks up to 12 times while no single wineserver is named, then count consecutive ticks the pid is missing from the listing, `SERVER_GONE_CONFIRM_TICKS = 4` = at least 4.5 s at the default cadence, fire `onServerGone` once; counts only ticks that still matched a game process; a failed ps/lookup is "nothing known"; every listed pid counts as present even when its command column is unparseable), `bridgeServerWatch.ts` (pid from `observe`, exactly one server or nothing; refuses any bottle that is not the appId's own per-game bottle; on gone: skips when the launch record is no longer this launch's or a launch of the same appId is in flight, otherwise one INFO line and one reap scope all), wired in gameBridgeWineLaunch.ts. jest: bottleProcessMonitor.serverWatch 16, bridgeServerWatch 18, bottleProcessMonitor 57, bridgeBottleSettle/Reap, bottlesShim (new observe row), bridgeBottleLifecycle, gameBridgeLaunchGate.settle, moduleStateCensus, engineWinePortComplete, engineWineShimSchedule, steamLibShimSchedule, steamLibPortComplete, tauriShellSource, diPhaseGates, fakeHomeIsolation all green (33 suites, 1331 tests in the batch); tsc main + meta clean; eslint 0 errors (2 pre-existing i18next warnings in gameBridgeWineLaunch.ts, not on a line I wrote); prettier clean on the 8 TS paths (none ignored); rustfmt clean on my Rust files (cargo fmt --check also lists launch/step.rs and tests/crossover_launch_shape.rs, which are another session's); check:ipc-contract up to date.
  implication: the mechanism and its guards are pinned; the one thing no harness drives is a whole bridged launch to the monitor, so the call site in gameBridgeWineLaunch.ts is pinned by source shape (as the settle's `onStopped` call already is) and the rest is the live gate.

- timestamp: 2026-12-06
  checked: manual mutation (Stryker is not configured)
  found: TS killed 18/18 after one fix: confirm ticks 4 -> 1, watch before first match, absent count never reset, fires more than once, lookups not single-flight, lookup every tick, unbounded lookups, pid collected only from parsed lines, reap scope all -> idle-only, lookup scope observe -> idle-only, drop the current-session guard, drop the in-flight guard, any bottle may be watched, two servers accepted, no INFO line, launch drops the watch, launch watches the wrong bottle, launch always current. One survivor on the first pass (ignore a late lookup answer after the monitor stopped) was an equivalent mutant: a stopped monitor is never polled again, so its state is never read; the dead condition was removed rather than kept as decoration. Rust: dropping `|| scope == Scope::Observe` fails 1 test (the plumbing-only observe test); the wire mapping mutants (observe -> IdleOnly / All) first SURVIVED because only an empty-profile dispatch exercised the word, so the lib test `the_reap_scopes_on_the_wire_map_to_their_own_scope` was added; after it both wire mutants are killed (`cargo test -p gamelib-engine --lib the_reap_scopes`: 1 failed each). Final: `cargo test -p gamelib-engine --lib` 218 passed, `--test bottle_reap` 14 passed; every mutated file restored byte for byte (md5 compared).
  implication: the tests assert the mechanism, and the one gap the mutants found is closed.

- timestamp: 2026-12-06
  checked: real-process end-to-end of the whole chain (temporary jest file, since deleted; real `ps`, the real monitor, the real `createBridgeServerWatch`, the real gamelib-engine-cli, CrossOver 26.3 on the APFS clone renamed GameLibSteamBridge-999999; the matched "game" processes were the session's own `C:\windows\system32` services, which outlive a SIGKILLed server as a headless exe does; poll 400 ms)
  found: 8 Wine processes up; the log line `watching the bottle's wineserver (pid 94064) while the game runs` appeared; 4 s with the server alive: nothing happened, 8 -> 8; SIGKILL of exactly pid 94064; the monitor reported `game-gone` 3.8 s after the kill; exactly one `ending the session` INFO line; 0 Wine processes left.
  implication: the watch works through the real monitor, real ps, real Rust op and real Wine, not just against scripted doubles. At the production cadence (1500 ms) the same chain takes about 6 s to confirm plus the reap (SIGTERM, up to 2 s grace, SIGKILL).

- timestamp: 2026-12-06
  checked: operator live gate on the real app (Gothic 1 Remake, AppID 1297900, rebuilt shell + sidecar via `pnpm tauri:dev`), forced kill, in-game quit, immediate replay and Stop mid-game (evidence collected by the orchestrator from gamelib.log and Mac Steam's gameprocess_log)
  found: FORCED KILL: 15:59:46 `watching the bottle's wineserver (pid 11917)`; 16:00:35 `...is gone while the game's processes still run; ... ending the session`; 16:00:36 `matched process(es) gone after 50s of play — game stopped`; 16:00:37 reapBottleSurvivors ended 10 Wine processes; 16:00:39 Steam `Remove 1297900 from running list`; the operator pressed nothing, GameLib showed the game stopped, no wineserver/winedevice/services/G1R process remained. IN-GAME QUIT: launch 16:01:56, watch armed (pid 14496) 16:02:03, `matched process(es) gone after 34s` 16:02:38, Remove 16:02:41, no `is gone while` line. IMMEDIATE REPLAY: launch 16:02:38 (the same second as the quit), watch armed with a new pid 15516 at 16:02:47. STOP MID-GAME: Stop at 16:02:48, 1 s after the watch armed, `wineserver -k` ran, Remove 16:02:50, no `is gone while` line. No `is gone while` line appears after 16:00:35.
  implication: the fix works on the real app, and none of the three windows the guards exist for (quit, same-boot relaunch, Stop) triggered it.

## Resolution

root_cause: A Wine client does not exit when its wineserver dies; the bridged game exe (and every service of the bottle) keeps running headless. GameLib's bottle process monitor only watched the game's own processes (an install-path match on `ps`), and its only teardown (`onStopped`, then the exit settle) needed that match to empty, so nothing ever noticed the dead server: GameLib kept showing the game as running and Mac Steam kept announcing "playing" until the operator pressed Stop.
fix: (1) Rust: a third scope `observe` on the existing `engine_bottle_reap_survivors` op (reap.rs `Scope::Observe`, lib.rs wire word `observe`): reports the bottle's members, signals and logs nothing. (2) TS: the bottle process monitor takes an optional `serverWatch`; while a game process is matched it learns the bottle's wineserver pid once (`observe`, exactly one `wineserver` member), then reads that pid off the `ps` listing each tick already fetches, and after 4 consecutive ticks (at least 4.5 s at the default cadence) with the pid absent and a game process still matched calls `onServerGone` once. No new timer, no per-tick RPC. (3) `bridgeServerWatch.ts` + wiring in `fireBridgeWineLaunch`: only the appId's own per-game bottle is watched; on gone, unless Stop/a superseding launch/the deadline already cleared this launch's record or a launch of the same appId is in flight, it logs one INFO line and reaps the bottle with scope all; the monitor then sees the game gone and runs the normal exit (helper stopped, record and selection cleared, ledger, status done, settle), after which Mac Steam logs "Remove ... from running list".
verification:
  target_test: { result: pass, detail: "cargo test -p gamelib-engine lib 218 + tests/bottle_reap.rs 14 (observe reports members and signals and logs nothing even for plumbing-only; a failed probe knows nothing; the wire words map to their own scope); jest bottleProcessMonitor.serverWatch 16 (learn once, 4 consecutive ticks, reset on a reappearing pid, never on an empty game match / failed ps / failed or empty lookup / unparseable listed pid, single-flight and bounded lookups, throwing callback, no timer of its own) + bridgeServerWatch 18 (one server or nothing, per-game bottle only, observe vs all scopes, current-session and in-flight guards, call-site shape pin); the neighbouring suites (33 suites, 1331 tests) green; tsc main + meta, eslint 0 errors, prettier, check:ipc-contract clean" }
  mutation_check: { result: pass, reason_if_skipped: "Stryker is not configured; manual mutants instead", mutant_killed: "TS 18/18 (one equivalent mutant removed as dead code), Rust: observe falling through to the reap and both wire-mapping mutants (observe -> IdleOnly, observe -> All) killed after adding the wire-mapping lib test" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: false, detail: "the change only adds behaviour; one dead condition (a late-lookup cancelled check) was removed from code written in this session, nothing pre-existing was removed" }
  adjacent_tests: { result: pass, suites_run: [bottleProcessMonitor, bridgeBottleSettle, bridgeBottleReap, bottlesShim, bridgeBottleLifecycle, gameBridgeLaunchGate.settle, bridgeExitedBeforeStart, bridgeUserGameEnv, moduleStateCensus, engineWinePortComplete, engineWineShimSchedule, steamLibShimSchedule, steamLibPortComplete, tauriShellSource, diPhaseGates, fakeHomeIsolation, gamelib-engine lib + bottle_reap] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, detail: "real CrossOver 26.3 on an APFS clone of the real bottle: a SIGKILLed wineserver leaves every client and service running with no one to end the session (the previous session's live gate showed the same on the real app, until Stop); with the watch, the real monitor + real ps + real gamelib-engine-cli ended the session 3.8 s after the kill at a 400 ms poll and 0 Wine processes remained. Mutants that drop the watch (launch drops serverWatch, the watch never fires, absent count never reaches the threshold) fail the suite" }
  guardrail_verdict: accepted
  live_gate: { result: pass, date: 2026-12-06, detail: "forced server kill: watch armed 15:59:46, `is gone while` 16:00:35, game stopped 16:00:36, reap 10 processes 16:00:37, Steam Remove 16:00:39, operator pressed nothing; in-game quit, same-second replay and Stop mid-game: no `is gone while` line" }
commit: c8ae50810
oracle_type: derived (a pid positively learned as the bottle's wineserver is missing from the full ps listing on 4 consecutive ticks that each still matched a game process; the reap's contract is that nothing of the prefix remains), checked on real Wine processes and on the real app
files_changed:
  - src-tauri/crates/gamelib-engine/src/bottles/reap.rs
  - src-tauri/crates/gamelib-engine/src/lib.rs
  - src-tauri/crates/gamelib-engine/tests/bottle_reap.rs
  - src/backend/enginewine/bottles.ts
  - src/backend/enginewine/__tests__/bottlesShim.test.ts
  - src/backend/storeManagers/steam/bottleProcessMonitor.ts
  - src/backend/storeManagers/steam/bridgeBottleReap.ts
  - src/backend/storeManagers/steam/gameBridgeWineLaunch.ts
  - src/backend/storeManagers/steam/bridgeServerWatch.ts (new)
  - src/backend/storeManagers/steam/__tests__/bridgeServerWatch.test.ts (new)
  - src/backend/storeManagers/steam/__tests__/bottleProcessMonitor.serverWatch.test.ts (new)

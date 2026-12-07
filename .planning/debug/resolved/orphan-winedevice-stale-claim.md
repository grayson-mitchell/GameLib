---
status: resolved
trigger: "A bridged Windows game leaves orphaned winedevice.exe processes that Mac Steam tracks as the game, holding a stale playing claim that makes another device's launch disconnect the Mac"
created: 2026-12-06
updated: 2026-12-06
source_todo: .planning/todos/pending/2026-11-30-bridged-windows-game-leaves-orphan-winedevice-processes-holding-a-stale-steam-claim.md
---

## Current Focus

bug_class: Bohrbug for the persistence (deterministic: a dead wineserver orphans its clients and nothing in GameLib reaps them); the Wine-side trigger that wedged the HID host on 2026-11-28 is a Mandelbug not reproduced here
hypothesis: CONFIRMED (see reasoning_checkpoint). GameLib never verifies or ends a bottle's Wine processes after a bridged game exits, and its only teardown (`wineserver -k`) signals the SERVER, so it reaches nothing once the server is gone.
test: Rust op reaps bottle members (cwd under the prefix or a mapped file in the prefix's wineserver session dir), exit hook in TS runs it ~6 s after the game is gone (idle-only), `-k` choke points run it after the kill (all)
expecting: operator live gate: play Gothic 1 Remake (1297900) to a normal quit, then the forced variant (SIGKILL the bottle's wineserver while it runs); no winedevice.exe / services.exe / wineserver left, Mac Steam logs "Remove 1297900 from running list"
next_action: none. Live gate passed 2026-12-06 (see the last Evidence entry); fix committed as a4348dad2; session archived to resolved/ with a knowledge-base entry. Follow-up filed as a pending todo (game exe keeps running headless after its wineserver dies).
reasoning_checkpoint:
  hypothesis: "Bridged-game teardown ends at the process monitor's onStopped (record cleared, helper stopped) and never checks the bottle's Wine processes; the only `wineserver -k` calls are pre-launch / Stop / redist / provision, and `-k` only signals the server. When the bottle's wineserver ends without an orderly client shutdown (or the HID-hosting winedevice, the one that loads winebus/winehid/hidclass/winebth, wedges at shutdown), the survivors are orphans of launchd that ignore SIGTERM, hold Mac Steam's per-game tracker open (no 'Remove <appid> from running list') and keep the Mac announcing 'playing'. A later `-k` finds no server (rc 1) and cannot reach them."
  confirming_evidence:
    - "gameprocess_log: only the two 2026-11-28 sessions lack their exit, and the missing PIDs 93841 / 99968 are each the second winedevice (the one started right after svchost); every session since 12-01 ends with Remove (observed)"
    - "Hand experiment, clone of the real bottle, real CrossOver 26.3: SIGKILL of wineserver leaves services, 2 winedevice, plugplay, svchost, conhost alive for 90 s+, winedevice B at ~0.9 % CPU (incident: ~1 %); `wineserver -k` with no server exits 1 and leaves them; a fresh server's `-k` leaves the old ones (observed)"
    - "lsof on the second winedevice shows winebus.sys, winehid.sys, hidclass.sys, winebth.sys loaded; sample shows its main thread in CFRunLoopRun (observed)"
    - "Code: onStopped (gameBridgeWineLaunch.ts) never ends the bottle; nothing sweeps (observed)"
  falsification_test: "Real harness: SIGKILL the clone's wineserver with a live msync client, then run the new op against that bottle: if any bottle process survives, or any process of another prefix is signalled, the hypothesis or the identification is wrong. Unit: the op must not signal a process whose cwd and session dir are outside the bottle, nor (idle-only mode) any bottle process while a non-infrastructure member exists."
  fix_rationale: "Addresses the cause we own (no teardown that reaches processes once the server is gone), not the Wine-side wedge: a bounded, stamp-checked SIGTERM then SIGKILL of exactly the bottle's own Wine processes, in Rust through gamelib-proc, run (a) after every `wineserver -k` GameLib issues and (b) ~6 s after a bridged game's last process is gone (idle-only: nothing is touched while a non-infrastructure process such as a user's winecfg or an unmatched game is still in the bottle)."
  blind_spots: "The Wine-side trigger of 2026-11-28 (orderly shutdown with a wedged HID host) is not reproduced; GameLib's own log of those runs is gone. Whether a SIGTERM'd wineserver is as registry-safe as `-k` is assumed (the exit hook only runs 6 s after the last process, past wineserver's own idle save). lsof output for a process whose server dir was unlinked was not observed (the server dir persisted in every experiment)."
  candidate_causes:
    - "code: no post-exit teardown / sweep of the bottle's processes (confirmed)"
    - "environment: CrossOver 26.3 / winebus HID host fails to exit when its wineserver goes away (macOS IOHID + CFRunLoop; not reproduced as an orderly-shutdown wedge)"
    - "data/config: none found (msync on or off orphans the same way; not a stale-record problem)"
  and_gate: "yes: the stale claim needs (a wineserver that ends without its clients, or a wedged HID host) AND (no GameLib sweep). The fix removes the second; the first is Wine's."

## Symptoms

expected: When a bridged Windows game exits, every process of its bottle session ends; Mac Steam's gameprocess_log shows "Remove <appid> from running list"; no "playing" claim remains with the CM.
actual: winedevice.exe processes from bottle GameLibSteamBridge-1297900 (Gothic 1 Remake) survive the game for days, parent launchd, ~32 CPU-min each. Mac Steam tracks them as the game's PIDs, so the Mac keeps announcing "playing Gothic 1 Remake"; a launch on another device then disconnects the Mac ("Logged In Elsewhere").
errors: Steam prompt on PC "you are logged in on another computer already playing gothic 1 remake…"; Mac RecvMsgClientLoggedOff('Logged In Elsewhere'). gameprocess_log "AppID 1297900 adding PID 93841/99968" (winedevice.exe) never removed. Orphans ignore SIGTERM; SIGKILL removes them.
timeline: Observed 2026-11-30, from runs 2026-11-28/29. "SSGL: logged on while running" first seen 2026-11-03. Never verified working.
reproduction: Play a bridged Windows game (e.g. Gothic 1 Remake, 1297900) to exit on Mac; check `pgrep -lf winedevice` and Mac Steam gameprocess_log. Full evidence and leads in the source todo.

## Constraints

- Do NOT modify, revert or commit src/backend/storeManagers/steam/bridge/overlay/launchOverlay.ts or its __tests__/launchOverlay.stockStop.test.ts (uncommitted work from another session).
- Rust spawns/kills go through gamelib-proc; exit work fits ExitBudget::DEFAULT (see Skill gamelib-conventions). No hand-rolled kill in Rust.
- Spawns from src/ use createFakeHomeProfile() in tests.
- Live gate needs the operator (play a bridged game to exit); no winedevice.exe is running now (checked 2026-12-06).

## Eliminated

- hypothesis: a normal wineserver shutdown (natural game exit, or `wineserver -k`) leaves winedevice.exe behind
  evidence: hand experiment on an APFS clone of the real bottle GameLibSteamBridge-1297900 (CrossOver 26.3 stock bin, WINEESYNC+WINEMSYNC as the game launch sets): natural client exit -> wineserver + services + 2 winedevice + plugplay + svchost all gone ~4 s later; `wineserver -k` at 0/0.5/1/1.5 s after the probe, and mid-session with a live msync client -> 0 survivors within 1 s. So the teardown that exists works when the wineserver itself shuts down in an orderly way.
  timestamp: 2026-12-06

## Evidence

- timestamp: 2026-12-06
  checked: Mac Steam gameprocess_log.txt for AppID 1297900, 2026-11-21 .. 2026-12-06
  found: every session ends with "Remove 1297900 from running list" EXCEPT the two on 2026-11-28 (16:09:44-16:10:31 for 47 s, 16:35:42-17:39:31 for 64 min). In both, the tracker's "no longer tracking" list omits exactly the SECOND winedevice.exe of the session (93841, 99968: the winedevice started right after svchost.exe; the first winedevice and services/plugplay/svchost did exit). Since 2026-12-01 (incl. 2026-12-05 and 2026-12-06 09:53-10:11 runs, after a947febd2 on 12-03) all sessions end with "Remove ... from running list".
  implication: the orphan is not every session; it needs an abnormal shutdown. The same second winedevice (per session: wineloader, wineserver, wineboot, services, winedevice A, plugplay, svchost, winedevice B) is the one that outlives its wineserver.

- timestamp: 2026-12-06
  checked: code path of a bridged game's exit: gameBridgeWineLaunch.ts onStopped (bottleProcessMonitor 'game-gone'), and every caller of endPerGameBridgeBottleSession*/killBridgeBottleWineServer/stopPerGameBridgeBottle
  found: no call on the game's exit. onStopped only clears the launch record, stops the bridge helper, clears the engine selection, marks the ledger, relogs. `wineserver -k` runs only (a) before the NEXT launch (prepareTcpOverlay, drmLaunchSetup, bridgeLaunchNotices.ts:552), (b) the Stop button (bridgeStopProbe -> stopPerGameBridgeBottle), (c) redist install/uninstall/provision. After a natural exit the bottle relies on wineserver's own ~3 s idle shutdown, with nothing checking that every process of the bottle really went away.
  implication: if the wineserver dies abnormally (or a winedevice wedges in shutdown) nothing in GameLib notices or cleans; the orphan then holds Steam's game tracker open forever.

- timestamp: 2026-12-06
  checked: hand experiment, same clone, msync client running `ping -n 100`, then `pkill -9 wineserver` (an abrupt wineserver death), watch 90 s
  found: services, winedevice A, plugplay, svchost, winedevice B and conhost ALL survive as orphans (PPID 1, each its own process group leader, PGID=PID), SIGTERM/orderly exit never happens; winedevice B's CPU time grows 0.23 s -> 1.01 s over 90 s (~0.9 % of a core; the incident's 32 CPU-min over ~50 h is ~1 %). `sample` shows its main thread in CFRunLoopRun (wine's macOS main thread) and a second thread in a deep ntdll.so loop. Identification handle that works without env: `lsof -p <pid>` shows cwd = `<bottle>/drive_c/windows` for every bottle service process (`ps eww` shows no env for these hardened binaries).
  implication: REPRODUCED the orphan signature (second winedevice, ~1 % CPU, survives indefinitely, parent launchd). A wineserver that dies without running its orderly shutdown (SIGKILL, crash, killed with its process group / Job on a dev restart) leaves the whole bottle service tree behind, and nothing in GameLib reaps it. In the incident the others exited and only winedevice B stuck, but the mechanism class (server gone, clients not) is the same.

- timestamp: 2026-12-06
  checked: implementation + unit/integration tests of the fix
  found: gamelib-engine `bottles/reap.rs` + op `engine_bottle_reap_survivors` (`cargo test -p gamelib-engine --test bottle_reap` 10/10 incl. a real SIGTERM-ignoring /bin/sh ended by SIGKILL after the grace and a pid whose stamp moved left alone; `--lib` 214/214). Channel plumbed (ipc_contract.rs regenerated by `pnpm gen:ipc-contract`, rust_dispatch.rs arm, engine_dispatch.rs `rpc_bottle_reap_survivors` + its bad-args test row). TS: `requestBottleReap` shim (enginewine/bottles.ts, schedule row), `bridgeBottleReap.ts` (never-rejecting caller), `bridgeBottleSettle.ts` (6 s idle-only settle keyed per boot session, unref'd, per-game bottle only), reap after every `wineserver -k` in `killBottleWineServer` and `killWith`, settle scheduled from onStopped via `settleBottleAfterExit` on a self-exit only, cancel/await in the launch gate. jest: bridgeBottleLifecycle 89, bridgeBottleReap + bridgeBottleSettle + gameBridgeLaunchGate.settle 24, bottlesShim, engineWineShimSchedule, tauriShellSource (arm count 251 -> 252) all green; tsc main + meta clean; eslint 0 errors (no warning on a line I wrote); prettier clean on 17 paths, none ignored.
  implication: the fix exists and its units are proven; the real-binary run and the operator live gate remain.

- timestamp: 2026-12-06
  checked: manual mutation of every TS fix site (Stryker is not configured)
  found: killed 10/10 -- drop reap in killBottleWineServer (5 failed), drop reap in killWith (2), scope all->idle-only (2), drop gate cancel (2), drop the onStopped call (1), settle on any stop (1), no per-game bottle guard (6), settle scope all (1), settle delay 1 s (1), cancel not awaiting the running reap (2).
  implication: the tests assert the mechanism, not the symptom.

- timestamp: 2026-12-06
  checked: first real-binary run of the op (gamelib-engine-cli against the APFS clone under CrossOver 26.3) after the unit tests were green
  found: 12 stray orphans of earlier SIGKILLed servers SURVIVED the op. Wine rewrites the visible command line to the Windows command line, so candidates identified by the argv[0] shape missed a bare `cmd /c ping` (ucomm cmd.exe), `ping`, and a unix path to a PE (`.../winewrapper.exe --run -- ...`, ucomm wineloader). Idle-only safety was blind to the same processes (a live user program would not have counted as a member).
  implication: the scripted-ps tests had encoded my assumption about the command-line shape, not Wine's behaviour. Fixed: a second probe (`ps -axo pid=,ucomm=`) names Wine programs (`wine_process_name`), quoted program paths with spaces are handled, tests added for bare-name and unix-path members. Re-run on the real binary: 0 strays left.

- timestamp: 2026-12-06
  checked: real-binary verification of the final code (tools: scratchpad exp/verify_real.sh; cargo build of gamelib-engine-cli at 13:06 NZDT, after the last parser change)
  found: phase 0 strays -> 0; A live session + idle-only: nothing touched; plumbing-only orphans (client exited, server SIGKILLed; the incident's shape) + idle-only: 5 orphans -> 0 (the HID winedevice needed SIGKILL, the rest ended on SIGTERM); user program alive among 9 orphans + idle-only: nothing touched; same orphans + all: 0 left; no Wine process remains on the machine afterwards.
  implication: the op does what the contract says against the real Wine process tree, including the safety half (never signal a live session).

- timestamp: 2026-12-06
  checked: repo gate suites that pin source shape, run after the fix landed
  found: three pins I did not know about failed and were updated deliberately, not loosened: engineWinePortComplete.test.ts EXPECTED_SURVIVORS (a new shim row `requestBottleReap`, 66 -> 67), steamLibShimSchedule.test.ts + steamLibPortComplete.test.ts (the new per-boot session member `bottleSettles`, session rows 3 -> 4), and moduleStateCensus.test.ts, which rejected my module-level WeakMap for the pending settles. The settle state was moved to a per-boot instance (`createBottleSettles()` as `gameSession.bottleSettles`, made in `createSteamGameSessionState`), which also removes the need for the WeakMap.
  implication: the fix follows the repo's no-module-state rule; every gate that pins the shim/session surface names the new members.

- timestamp: 2026-12-06
  checked: manual mutation of the restructured settle code (the strings changed with the API) plus a boot-isolation test
  found: killed -- drop gate cancel (2 failed), drop the onStopped call (1), settle on any stop (1), no per-game bottle guard (6), settle scope all (1), settle delay 1 s (1), cancel not awaiting the running reap (2). A new test pins that two boots never share a pending settle. Rust mutants R1-R6 on reap.rs were re-run on the final file: all killed (R1 only by the integration tests, which the lib-only name filter had hidden in a first reading; R2-R6 by lib unit tests).
  implication: the tests assert the mechanism, not the symptom, on the final code shape.

- timestamp: 2026-12-06
  checked: operator live gate on the real app (Gothic 1 Remake, AppID 1297900, rebuilt sidecar + `pnpm tauri:dev`), normal quit and the forced variant (evidence collected by the orchestrator from the operator's run)
  found: NORMAL QUIT: gameprocess_log ended the session with "Remove 1297900 from running list" at 15:10:50; `pgrep` for winedevice/wineserver/services.exe empty; no reap line in gamelib.log, as expected (nothing outlived the session). FORCED (`pkill -9 -f bin/wineserver` mid-game): the game exe 37083 kept running (state R) and so did every bottle process (services, 2 winedevice, plugplay, svchost, explorer, rpcss, the G1R launcher 37081, the bridge helper); the idle-only settle correctly did nothing because no game exit was detected; the operator pressed Stop at 15:14:51; gamelib.log 15:14:53 `reapBottleSurvivors: bottle "GameLibSteamBridge-1297900": ended 10 Wine process(es)` (all SIGTERM except winedevice.exe pid 37078, the HID host, which needed SIGKILL); gameprocess_log "Remove 1297900 from running list" at 15:14:55; no .exe, wineserver or helper process remained.
  implication: the fix works on the real app in both shapes, and the live run reproduced the incident's signature (the HID winedevice is the one that ignores SIGTERM). It also showed a gap the fix does not cover: when the wineserver dies mid-session the game exe keeps running headless, so no exit is detected, the settle never fires, and the playing claim lasts until the operator presses Stop. Filed as `.planning/todos/pending/2026-12-06-bridged-game-keeps-running-headless-after-its-wineserver-dies.md`.

## Resolution

root_cause: GameLib never checks or ends a bridged game's bottle processes once the game is gone. Its only teardown, `wineserver -k`, signals the bottle's wineserver, so when that server has ended without an orderly client shutdown (or a client wedges in shutdown) it reaches nothing, and the survivors (services.exe, both winedevice.exe, plugplay.exe, svchost.exe, conhost.exe, and any client of the dead server) stay as orphans of launchd. The second winedevice.exe (the HID host, winebus/winehid/hidclass/winebth on a CFRunLoop main thread) ignores SIGTERM and burns ~1 % CPU; Mac Steam tracks it as one of the game's PIDs, never logs "Remove <appid> from running list", and the account keeps announcing "playing", so a launch on another device disconnects the Mac ("Logged In Elsewhere"). The Wine-side trigger of the two 2026-11-28 sessions (an abnormal server end or a wedged HID host) is not reproduced; the persistence is, deterministically (SIGKILL wineserver on an APFS clone of the real bottle under CrossOver 26.3).
fix: (1) New Rust op `engine_bottle_reap_survivors` (gamelib-engine `bottles/reap.rs`): finds a bottle's own Wine processes (ps command + ps ucomm to name Wine programs whatever shape Wine shows; lsof to prove membership by cwd under the prefix or a file in the prefix's wineserver session dir `server-<dev>-<ino>`), then SIGTERM, a bounded grace, SIGKILL through gamelib-proc `terminate_stamped_pids` (pid + start stamp). `scope: all` ends every member; `scope: idle-only` ends them only while every member is Wine plumbing and signals nothing while any other program runs. Mac only, unsafe bottle name refused, probe failure = nothing known = nothing signalled. (2) TS: every `wineserver -k` GameLib issues (`killBottleWineServer`, `killWith`: Stop, session end, pre-launch, redist, provision, removal) is followed by a reap with scope `all`. (3) TS: a bridged game's self-exit schedules a 6 s idle-only settle of its own per-game bottle (`bridgeBottleSettle.ts`, from `onStopped` via `settleBottleAfterExit`); a relaunch of the same appId cancels a pending settle and awaits one in flight (launch gate). Channel plumbed through ipc_contract.rs (regenerated), rust_dispatch.rs, engine_dispatch.rs, sidecarTransport.ts, rustInvoke.ts, fakeBottleRust.ts.
verification:
  target_test: { result: pass, detail: "cargo test -p gamelib-engine (whole crate, final code): lib 216 passed, tests/bottle_reap.rs 12/12 (incl. a real SIGTERM-ignoring /bin/sh ended by SIGKILL after the grace; a pid whose stamp moved left alone; bare-name and unix-path wrapper programs found), every other suite green; jest bridgeBottleLifecycle 89 (reap after every kill, ordered after it, never changes the kill answer), bridgeBottleReap + bridgeBottleSettle (incl. per-boot isolation) + gameBridgeLaunchGate.settle, bottlesShim, engineWineShimSchedule, engineWinePortComplete, steamLibShimSchedule, steamLibPortComplete, moduleStateCensus, tauriShellSource; tsc main + meta, eslint, prettier (21 paths, none ignored), check:ipc-contract clean; gamelib-shell engine_dispatch 34/34" }
  mutation_check: { result: pass, reason_if_skipped: "Stryker is not configured; manual mutants instead", mutant_killed: "TS 10/10 (drop reap in killBottleWineServer, in killWith, scope all->idle-only, drop gate cancel, drop onStopped call, settle on any stop, no per-game guard, settle scope all, delay 1 s, cancel not awaiting), re-run on the restructured settle code; Rust 6/6 on the final reap.rs (R1 idle-only keep-guard removed: 2 integration tests fail; R2 membership ignores the session dir, R3 membership accepts everything, R4 ucomm name fallback removed, R5 first-token .exe rule removed, R6 plumbing list drops winedevice: each fails a reap.rs unit test)" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: false, detail: "the change only adds behaviour; no branch, assertion or check removed" }
  adjacent_tests: { result: pass, suites_run: [moduleStateCensus, engineWinePortComplete, steamLibShimSchedule, steamLibPortComplete, diPhaseGates, fakeHomeIsolation, bridgeBottleLifecycle, provisionBottle, bridgeExitedBeforeStart, bridgeUserGameEnv, bottlesShim, engineWineShimSchedule, tauriShellSource, utilsRunner, steamLaunchShimSchedule, gameBridgeLaunchGate.settle, bridgeBottleReap, bridgeBottleSettle, gamelib-engine lib + bottle_reap, gamelib-shell engine_dispatch] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, detail: "real CrossOver 26.3 on an APFS clone of GameLibSteamBridge-1297900, scratchpad exp/verify_real.sh with target/debug/gamelib-engine-cli: WITHOUT the op (no teardown in GameLib) SIGKILL of the wineserver leaves 6 orphans (services, 2 winedevice, plugplay, svchost, conhost) for 90 s+; WITH the op: plumbing-only orphans (the incident's shape) + idle-only -> 0 left (1 needed SIGKILL, the HID winedevice, 5 left on SIGTERM); user program alive among orphans + idle-only -> nothing touched; same + all -> 0; live session + idle-only -> nothing touched; 12 stray bare-name cmd/ping orphans from earlier runs -> 0" }
  guardrail_verdict: accepted
  live_gate: { result: pass, date: 2026-12-06, detail: "normal quit: Remove line 15:10:50, pgrep empty; forced wineserver SIGKILL then Stop: reapBottleSurvivors ended 10 Wine processes (HID winedevice needed SIGKILL), Remove line 15:14:55, nothing left" }
commit: a4348dad2
oracle_type: derived (the op's contract: after a reap of scope all nothing of the bottle's prefix remains; idle-only never signals while a non-plumbing member exists), checked against the real Wine process tree, not only scripted ps/lsof
files_changed:
  - src-tauri/crates/gamelib-engine/src/bottles/reap.rs (new)
  - src-tauri/crates/gamelib-engine/src/bottles/mod.rs
  - src-tauri/crates/gamelib-engine/src/lib.rs
  - src-tauri/crates/gamelib-engine/tests/bottle_reap.rs (new)
  - src-tauri/src/ipc_contract.rs (generated)
  - src-tauri/src/rust_dispatch.rs
  - src-tauri/src/engine_dispatch.rs
  - src/common/types/sidecarTransport.ts
  - src/common/types/ipc/rustInvoke.ts
  - src/backend/enginewine/bottles.ts
  - src/backend/storeManagers/steam/bridgeBottleReap.ts (new)
  - src/backend/storeManagers/steam/bridgeBottleSettle.ts (new)
  - src/backend/storeManagers/steam/provisionBottle.ts
  - src/backend/storeManagers/steam/bridgeBottleLifecycle.ts
  - src/backend/storeManagers/steam/gameBridgeWineLaunch.ts
  - src/backend/storeManagers/steam/gameBridgeLaunchGate.ts
  - src/backend/storeManagers/steam/gameSessionState.ts
  - src/backend/testUtils/fakeBottleRust.ts
  - src/backend/__tests__/engineWineShimSchedule.test.ts
  - src/backend/__tests__/engineWinePortComplete.test.ts
  - src/backend/__tests__/steamLibShimSchedule.test.ts
  - src/backend/__tests__/steamLibPortComplete.test.ts
  - src/backend/__tests__/tauriShellSource.test.ts
  - src/backend/enginewine/__tests__/bottlesShim.test.ts
  - src/backend/storeManagers/steam/__tests__/bridgeBottleLifecycle.test.ts
  - src/backend/storeManagers/steam/__tests__/bridgeBottleReap.test.ts (new)
  - src/backend/storeManagers/steam/__tests__/bridgeBottleSettle.test.ts (new)
  - src/backend/storeManagers/steam/__tests__/gameBridgeLaunchGate.settle.test.ts (new)

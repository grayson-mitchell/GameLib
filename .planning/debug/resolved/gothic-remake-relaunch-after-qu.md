---
status: resolved
trigger: "gothic remake after quit cant launch from gamelib again... havee to restart gamelib to launch"
created: 2026-12-03
updated: 2026-12-03
---

# Debug: Gothic Remake can't relaunch after quit until GameLib restarts

## Symptoms

- **Expected:** After quitting Gothic Remake from its in-game menu, pressing Play in GameLib launches it again.
- **Actual:** Play changes to "Launching" for a few seconds, then reverts to "Play"; the game never starts. Restarting GameLib makes launching work again.
- **Error messages:** None visible to the user (check GameLib/sidecar/bridge logs).
- **Timeline:** Broken for a while. Unknown whether it ever worked.
- **Reproduction:** macOS. Gothic Remake is a Windows Steam game run through the CrossOver/Wine Steam bridge. Launch from GameLib, quit with the in-game Quit, then press Play again.
- **Platform:** macOS, Steam via bridge (CrossOver/Wine bottle).

## Current Focus

- bug_class: Bohrbug (deterministic per process lifetime; state carried from launch N to launch N+1 in one boot)
- known_pattern_candidate: "rf1-crossover-launches-exit-within-two-seconds (wineserver warmed by the --demo-status probe, then the launch's wine child exits) + engine-override-ignored-bridge (overlay runner registry entry outlives the game for the rest of the boot)" -- CONFIRMED as the mechanism, on the Steam bridge path
- reasoning_checkpoint:
    hypothesis: "On the Steam bridge path the engine pre-flight (`decideLaunchEngine` -> `wine --demo-status`, stock CrossOver, no sync env) boots the game's bottle wineserver on every launch and it lingers ~3 s. The only stop before the game's wine client spawns is `endPerGameBridgeBottleSessionWith` in `prepareTcpOverlay`, gated on `nextRunnerDir !== previousRunner?.runner.runnerDir`. Launch 1 of a boot has no previousRunner so it kills; the overlay registry entry is never cleared on game stop, so launch 2+ has an unchanged runner, skips the kill, and the game's client (WINEMSYNC=1, the macOS default) meets the non-msync probe server and exits 1 silently in <1 s."
    confirming_evidence:
      - "gamelib.log(.old): kill line present on 3 of 3 working launches, absent on 2 of 2 fast-exit relaunches (20:58:18, 20:58:31), same appId, same boot; the 20:58:56 launch after restart has it and runs 6744 s."
      - "overlay wine logs: working launches show 'msync: bootstrapped mach port ... up and running'; the failed relaunches show only the 4 shim lines (the client never started a server of its own)."
      - "Hand experiment on the real bottle (CrossOver 26.3 stock bin): probe leaves wineserver+2 winedevice up for ~2.5 s after it exits; a client with WINEMSYNC=1 right after the probe exits 1 with no output and no msync lines; the same client after `wineserver -k` prints CLIENT_RAN with msync bootstrapped; client with no sync env or only WINEESYNC against the warm server works (discriminator is WINEMSYNC)."
      - "Code: prepareTcpOverlay kill is conditional on runner change (gameLaunchOverlay.ts ~376); previousRunner is captured in gameBridgeLaunch before drmLaunchSetup clears the registry, so it is the stale launch-1 entry; Rust RF1 kill (select_engine_for_launch) is not on the Steam path (Steam uses decideLaunchEngine only)."
    falsification_test: "With the fix, a second same-boot launch must call endPerGameBridgeBottleSessionWith with the stock bin dir before registering the runner / spawning wine; the unit test is red at HEAD. Live: relaunch after quit in one boot shows the `endPerGameBridgeBottleSessionWith: wineserver -k` line and a `matched process(es) -- game started` line."
    fix_rationale: "Stops the probe's server on every CrossOver TCP bridge launch, not only when the runner changes. Same remedy RF1 applied to the non-Steam path (kill the probe's server before the launch spawns). Does not touch the registry lifetime or the monitor."
    blind_spots: "Not reproduced live end to end through GameLib (only the wineserver mechanism by hand, with stock wine client; the clone client was not driven by hand). DRM-mode relaunch has the same runner-change gate in drmLaunchSetup (`endBottleSession`) and is untested. Fallback (Wine-Staging) selections after a probe are untouched. Overlay-off CrossOver launches had no kill at all before, so this changes them too (same defect by the experiment)."
    candidate_causes:
      - "code: kill gated on runner change (confirmed)"
      - "config/environment: enableMsync=true default on Mac makes a non-msync server fatal for the client (contributing condition; with msync off the client works against the warm server by experiment)"
      - "data: stale launch records / ledger entry (ruled out: onStopped clears record, ledger line logged each launch and game-running lookups are not on the Steam path)"
    and_gate: "yes: failure needs (probe-warmed non-msync server) AND (kill skipped) AND (client msync on). The fix removes the middle condition, the only one that differs between launch 1 and launch 2."
- next_action: none (resolved 2026-12-03; fix committed as a947febd2, confirmed live by the operator).

## Evidence

- timestamp: 2026-12-03
  checked: ~/Library/Logs/GameLib/gamelib.log.old (previous boot) and gamelib.log (current boot), appId 1297900 only
  found: Boot A, launch 1 at 16:29:56 logs `endPerGameBridgeBottleSessionWith: wineserver -k for bottle ...` before `ensureHelperSpawned`; game ran 16:29:58 to 18:33:33 (matched process, then "gone ... game stopped", helper stopped). Launch 2 at 20:58:18 (same boot, ~2.5 h later): NO `endPerGameBridgeBottleSessionWith` line, then "Running Wine command: G1R-Win64-Shipping.exe", then within 1 s "launcher exited before any game process matched -- stopping". Launch 3 at 20:58:31: same, no kill line, same fast exit. After GameLib restart (current boot) launch at 20:58:56: kill line present, game starts at 20:58:58 and runs 6744 s.
  implication: The presence of the end-session kill line correlates 3 of 3 with success, its absence 2 of 2 with the fast exit. Matches the user's report exactly (fails after quit, restart fixes).

- timestamp: 2026-12-03
  checked: ~/Library/Application Support/GameLib/steam-bridge/overlay/trace/1297900-*.overlay.wine.log
  found: Successful launches' wine log contains `msync: bootstrapped mach port on wine-...-msync` / `msync: up and running` (a fresh wineserver started under the launch env). The two failed relaunches (1796198299369, 1796198312418) hold only 4 lines (wineloader shim load x2), no msync lines. Older pair 1796095294457 / 1796095343487 (Dec 1 16:21/16:22, 272 bytes) has the same shape.
  implication: In the failed launches the wine client never started a server of its own, i.e. it met an existing server and left; the same failure happened on at least one earlier day.

- timestamp: 2026-12-03
  checked: src/backend/storeManagers/steam/gameLaunchOverlay.ts prepareTcpOverlay (lines ~376-385), gameBridgeLaunch.ts (lines ~190-340), bridgeBottle.ts createDrmBridgeRunners
  found: `endPerGameBridgeBottleSessionWith` runs only `if (nextRunnerDir !== previousRunner?.runner.runnerDir)`. `previousRunner` comes from `drmRunners.getDrmBridgeRunner(appId)`. `setOverlayBridgeRunner` writes the entry; the only deletions are `clearDrmBridgeRunner` (drmLaunchSetup for non-DRM titles is said to clear it, but see next) and the catch path. The bridge `onStopped` (gameBridgeWineLaunch.ts ~566) clears the launch record, stops the helper, clears the engine selection, marks the ledger stopped; it does not clear the overlay runner and does not stop the wineserver.
  implication: Need to confirm whether the registry entry really survives to launch 2 (the comment in prepareTcpOverlay says drmLaunchSetup clears it for every non-DRM title, but `previousRunner` is captured in gameBridgeLaunch BEFORE drmLaunchSetup runs, so it still sees the entry).

- timestamp: 2026-12-03
  checked: src-tauri/crates/gamelib-engine/src/launch/step.rs (prepare_left_server_warm, line ~816) and .planning/debug/rf1-crossover-launches-exit-within-two-seconds.md
  found: RF1 root cause = the `--demo-status` probe warms the bottle's wineserver without WINEESYNC/WINEMSYNC and a launch spawned against that warm server exits. RF1's fix (kill the probe's server) lives in Rust `select_engine_for_launch`, used by launcher.ts for non-Steam games. The Steam bridge calls `selectLaunchEngine` -> `decideLaunchEngine` only (gameLaunch.ts ~432-520), which has no such kill.
  implication: The Steam bridge path depends entirely on `endPerGameBridgeBottleSessionWith` to clean the probe's server, and that call is conditional.

- timestamp: 2026-12-03
  checked: hand experiment against the real bottle GameLibSteamBridge-1297900 with the stock CrossOver 26.3 bin dir, app idle, no wine processes before (scratchpad outputs only)
  found: (1) `CX_BOTTLE=<bottle> wine --demo-status` exits in ~0.9 s but leaves wineserver + 2 winedevice up until ~3.5 s (idle timeout). (2) Client `wine --bottle <b> cmd /c echo CLIENT_RAN` right after the probe: no sync env -> prints CLIENT_RAN (exit 0); WINEESYNC=1 only -> exit 0; WINEMSYNC=1 (alone or with ESYNC) -> exit 1, no output, no msync lines (the same silent shape as the failed relaunch wine logs). (3) Cold bottle with WINEMSYNC=1+WINEESYNC=1 -> `msync: bootstrapped mach port` / `up and running` / CLIENT_RAN. (4) Probe, then `WINEPREFIX=<bottle> CX_ROOT=<cx> wineserver -k`, then the WINEMSYNC client -> works.
  implication: Root mechanism reproduced outside GameLib with the exact discriminator (WINEMSYNC client vs non-msync probe server) and the exact remedy (stop the server before the client spawns). enableMsync defaults to true on Mac (config.ts:290).

- timestamp: 2026-12-03
  checked: games.test.ts 'Phase 60 overlay (TCP route)' at HEAD vs with the fix; existing test 'same overlay runner as before: no session end'
  found: HEAD had a test that pinned the buggy behaviour (same runner -> no session end) and one that pinned 'overlay off -> no session end'. With HEAD source and the updated tests: 3 failed (overlay off, overlay turned off after an overlay launch, same overlay runner relaunch), 36 passed. With the fix: 39 passed.
  implication: The gap was an encoded assumption (registry entry survives the game => nothing to stop), not an untested path.

## Eliminated

- hypothesis: stale Wine process surviving the quit for hours
  evidence: At the time of this investigation (8 h after the last quit) no wineserver/wineloader process exists, and the failing relaunches came 2.5 h after the quit. A lingering server from the game itself is not the discriminator; the probe at relaunch time is.
  timestamp: 2026-12-03

## Resolution

- root_cause: "On the Steam bridge path every launch's engine pre-flight runs the stock `wine --demo-status` probe, which boots the game's bottle wineserver without the launch's sync env and leaves it up ~3 s after the probe ends. A game client started with WINEMSYNC=1 (macOS default, enableMsync) that meets that server exits 1 silently within a second (monitor: 'launcher exited before any game process matched'; the Play button flips Launching -> Play). The only thing that stopped the probe's server before the game's wine client spawned was `endPerGameBridgeBottleSessionWith` in `prepareTcpOverlay` (gameLaunchOverlay.ts), gated on `nextRunnerDir !== previousRunner?.runner.runnerDir`. That is true for the first launch of a boot (no previousRunner) and false for every later one, because the overlay runner registry entry is never cleared when the game stops and the clone dir is identical. So launch 1 per boot works and every relaunch fails until GameLib restarts (empty registry). Contributing condition (AND-gate): WINEMSYNC on in the client (with msync off the client works against the warm server)."
- fix: "prepareTcpOverlay now stops the bottle's stock wineserver on every CrossOver launch (`if (!fallbackEngine)`, bin dir undefined = stock CrossOver, same call and timeout the first-launch path used), in addition to the previous clone's wineserver when the runner changed (`runnerChanged && previousRunner`, clone bin dir, unchanged behaviour). Built-in-engine (fallback) launches are unchanged. The stale-registry behaviour itself is untouched on purpose (engine-override-ignored-bridge depends on its precedence rules)."
- verification: "Unit (revert-and-reconfirm): at HEAD 3 tests red (overlay off, overlay turned off after an overlay launch, same overlay runner relaunch), with the fix 39/39 in 'Phase 60 overlay (TCP route)'; 3 hand mutants at the fix site (invert !fallbackEngine, stock kill with the clone bin dir, drop the previous-runner kill) each killed (5/4/4 failures). Adjacent: games.test.ts, bridgeBottle.test.ts, gamesModuleSurface.test.ts, diPhaseGates.test.ts, engineWineShimSchedule.test.ts all green (979 tests). tsc --noEmit clean, prettier --check clean (files not ignored), eslint 0 errors and warning count unchanged (34 before, 34 after). Mechanism reproduced by hand on the real bottle (see Evidence). NOT yet verified live through GameLib: needs a dev build with a rebuilt sidecar (pnpm build:sidecar, then pnpm tauri:dev) and launch / quit / Play again in one boot. UPDATE 2026-12-03: verified live by the operator (human_verification below)."
- human_verification: "confirmed fixed (operator, live on macOS through GameLib, 2026-12-03): launch, in-game Quit, Play again, twice in one boot; both relaunches started the game ('ok, tested twice, fixed'). The falsification test (relaunch after quit in one boot fails at HEAD, starts with the fix) held. Not live-checked, and not claimed: the DRM-mode relaunch, a built-in-engine (Wine-Staging) relaunch, and overlay-off CrossOver launches (unit-level only)."
- files_changed: [src/backend/storeManagers/steam/gameLaunchOverlay.ts, src/backend/storeManagers/steam/__tests__/games.test.ts]
- fix_commit: a947febd2
- why_not_caught: "RF1 (2026-11-27) found the probe-warmed-server defect and fixed it in the Rust select_engine_for_launch, which only the non-Steam path uses; the Steam bridge path has its own selection (decideLaunchEngine) and relied on a conditional kill whose condition (runner changed) is true only for launch 1 of a boot. The unit tests encoded the assumption 'registry entry survives the game, so nothing to stop' ('same overlay runner as before: no session end' and 'overlay off: no session end'), so they were green while the relaunch failed. Every test and every manual check was a first launch of a boot or a restart-then-launch, which always has an empty registry; the defect needs two launches in one process lifetime plus a real wineserver with WINEMSYNC, which no headless gate drives."
- recurrence_guard: "games.test.ts 'Phase 60 overlay (TCP route)': 'same overlay runner as before (a relaunch in one boot): still ends the probe-started stock wineserver, before the runner is registered and wine is spawned' (asserts the stock bin dir, undefined, and the order against setOverlayBridgeRunner and runWineCommand), plus the reworked overlay-off and overlay-turned-off cases and the fallback-engine case (red at HEAD for the first three). Structural pin only: the behaviour (probe server vs WINEMSYNC client) needs a real bottle. Pattern: any engine pre-flight that boots a wineserver must be paired with an unconditional stop before the game's client spawns, and a 'state from launch N survives to launch N+1' test must run two launches in one process. Related gaps are filed as todos (DRM-mode runner-change gate, built-in-engine fallback, silent failure UX)."
- oracle_type: derived (the contract: the bottle's stock wineserver is stopped before the game's wine client spawns on every CrossOver bridge launch; asserts call args and order against setOverlayBridgeRunner and runWineCommand)
- guardrail: {target_test: pass, mutation_check: "pass (hand mutants, no Stryker run)", no_op_deletion: "pass (diff adds a call, deletes nothing)", adjacent_tests: pass, revert_and_reconfirm: "pass at unit level; live revert not run", guardrail_verdict: accepted}

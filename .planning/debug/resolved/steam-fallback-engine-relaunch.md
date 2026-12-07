---
status: resolved
trigger: "then do the built-in engine check" (item 2 of the todo 2026-12-03-steam-drm-relaunch-same-boot-runner-change-gate-skips-the-bottle-session-end.md)
created: 2026-12-06
updated: 2026-12-06
---

# Debug: does a Steam bridge launch on the built-in (Wine-Staging) engine survive the probe's leftover CrossOver wineserver?

## Symptoms

- **Expected:** A Steam bridge title on the built-in fallback engine (pinned Wine-Staging + DXVK) launches, and relaunches in the same GameLib boot after an in-game Quit.
- **Actual:** Unknown. The engine pre-flight still runs the stock CrossOver `wine --demo-status` probe, which leaves the bottle's CrossOver wineserver up for about 3 s. Fix a947febd2 deliberately skips the stock stop when the selection is a fallback engine (`if (!fallbackEngine)` in `prepareTcpOverlay`), and a unit test pins "no CrossOver session end" there. Not checked: whether a Staging client is hurt by a CrossOver wineserver still running in the same prefix. A different wine build normally refuses a foreign server, but a refusal could also exit the client fast.
- **Error messages:** On failure, expect `launcher exited before any game process matched` in `~/Library/Logs/GameLib/gamelib.log`, and now (quick 261206-cqj) a "Game didn't start" dialog.
- **Timeline:** Gap identified 2026-12-03 during gothic-remake-relaunch-after-qu. Never tested live.
- **Reproduction:** macOS. Put a Steam bridge title on the built-in engine (engine override, or a CrossOver-unavailable state such as `cx-expired`). Launch it, quit in-game, then relaunch in the same boot.
- **Related:** resolved sessions gothic-remake-relaunch-after-qu (a947febd2) and steam-drm-relaunch-same-boot (b0f4e08ee).

## Caller Brief (from the orchestrator; read before investigating)

This is a live check of todo item 2 (`.planning/todos/pending/2026-12-03-steam-drm-relaunch-same-boot-runner-change-gate-skips-the-bottle-session-end.md`).

1. Read the two resolved sibling sessions `.planning/debug/resolved/gothic-remake-relaunch-after-qu.md` and `.planning/debug/resolved/steam-drm-relaunch-same-boot.md`, and run `git show a947febd2`.
2. FIRST, from code and on-disk state, work out and record in Evidence:
   - (a) the exact user steps to put ONE installed Steam bridge title on the built-in Wine-Staging engine: name a specific game from the GameLib config under `~/Library/Application Support/GameLib` and the exact settings UI path.
   - (b) whether the demo-status probe still runs when the fallback is selected, and against which bottle/prefix.
   - (c) whether the Staging launch shares that prefix.
   If (b) or (c) shows the probe's server cannot meet the Staging client (different prefix, or the probe is skipped), the item may be closeable from code alone. Record why, and still offer the live check as confirmation.
3. Optional safe hand experiment (like the parent session): run the stock CrossOver probe against a bottle, then start the pinned Staging wine client within about 3 s and observe. Use a throwaway bottle or the game's own bridge bottle. Do not damage user data. Do not delete or rewrite any prefix.
4. If a fix is needed, follow the a947febd2 shape and add a unit test that is RED at HEAD.
5. AskUserQuestion is not available. When you need the human (the live check), return `## CHECKPOINT REACHED` labelled "Human required" with a precise live recipe: switch the engine, launch, quit in-game, relaunch twice in the same boot, then grep the log. Include pass/fail log lines and how to switch the game back to CrossOver afterwards.
6. Do NOT commit anything. The worktree has many unrelated dirty files; the live confirmation comes first, and any later commit stages explicit paths only.
7. Project rules: run `graphify query "<question>"` before grepping code. Never read `graphify-out/GRAPH_REPORT.md` or `graphify-out/graph.json`. Read `.claude/skills/gamelib-conventions/SKILL.md` before any process/exit work. Memory notes: the Steam engine is CrossOver first with a pinned Wine-Staging+DXVK auto-fallback; the override is advanced and unsupported unless CrossOver; dev launch is `pnpm tauri:dev` (never `tauri:dev:run`); the sidecar is already built at HEAD. Use the scratchpad dir for temp files, not `/tmp`.

## Current Focus

- bug_class: Bohrbug (deterministic: reproduced by hand with the real binaries)
- hypothesis: ON AN AUTOMATIC FALLBACK (CrossOver expired/broken/inconclusive, NOT an engine override) the pre-flight probe boots the bottle's CrossOver wineserver on every launch. Launch 1 of the fallback is protected by the engine switch's `kill_previous` (marker crossover -> pinned), but every later launch has marker == pinned, so the switch is a no-op, and prepareTcpOverlay skips the stop (`!fallbackEngine`), so the Staging client meets the probe's CrossOver server in the same prefix and exits 1 at once ("wine client error:0: version mismatch 1809/965"). CONFIRMED by hand (see Evidence).
- reasoning_checkpoint:
    hypothesis: "A Staging client started while the CrossOver `--demo-status` probe's wineserver is still up in the same prefix exits 1 within 0.05 s with 'version mismatch 1809/965' (CrossOver server protocol 965 vs Staging 1809). The probe returns to GameLib ~2 s after the wrapper exits (POST_EXIT_DRAIN) while the server lives ~3.2 s, so the server is up ~1.2 s after the probe returns; the Staging spawn follows within that window. prepareTcpOverlay stops the stock server only for a CrossOver selection, and the switch's kill only runs on a real engine change, so a built-in-engine relaunch whose probe ran has no stop."
    confirming_evidence:
      - "Hand experiment, APFS clone of a real CrossOver bottle, real CrossOver 26.3 probe (output to a file) then the pinned wine-staging-11.20 client with WINEESYNC/WINEMSYNC as the game launch sets: delay 0/1/2/3.5 s -> rc 1 in 0.04-0.06 s with 'version mismatch 1809/965'; delay 5 s and 7 s (server gone) -> rc 0 STAGING_RAN; no sync env at all (sync=none) -> rc 1 as well, so it is not a sync-env effect."
      - "Remedy by hand: probe, then the stock `CX_ROOT=<cx> WINEPREFIX=<prefix> <cx>/bin/wineserver -k` (0.19 s, rc 0), then the Staging client at once -> rc 0 STAGING_RAN, twice."
      - "Code: switch.rs L566-578 same-engine returns prepared(false) with no kill; launchOverlay.ts `if (!fallbackEngine)` skips the stock stop; decision/launch.rs runs the probe for every non-override selection."
    falsification_test: "With the fix, a fallback selection with reason cx-expired/cx-broken/cx-inconclusive must call endPerGameBridgeBottleSessionWith(deps, appId, bottle, undefined, 15000) in prepareTcpOverlay (RED at HEAD: 0 calls), while reason override / cx-missing must not."
    fix_rationale: "Stop the probe's CrossOver server whenever the pre-flight probe ran on this launch and the launch does not run on CrossOver (the same call, bin dir undefined = stock CrossOver, as a947febd2). Not for an override-selected built-in engine (no probe, no CrossOver server, and a stop would only add a Spotlight lookup per launch for CrossOver-less users) and not for cx-missing (no CrossOver to ask)."
    blind_spots: "Not live-reproduced through GameLib (an automatic fallback needs CrossOver expired or broken, which cannot be arranged safely); the hand experiment uses a clone and the real binaries. The gap between probe return and Staging spawn in the real flow is not measured for the fallback path (Grim Dawn CrossOver shows probe end, stop line and wine spawn within one wall-clock second). cx-expired was tested with the spike 060 sandbox only for the probe's linger (server up at exit), not end to end. The Rust non-Steam path (select_engine_for_launch/prepare_left_server_warm) has the same gap for a built-in-engine relaunch and is NOT touched here."
    candidate_causes:
      - "code: no stock stop on a same-engine built-in-engine launch whose probe ran (confirmed)"
      - "environment: the probe's CrossOver server lingers ~3.2 s after the wrapper exits and ~1.2 s after GameLib's runner returns (POST_EXIT_DRAIN 2 s); a different wine build's client refuses it (confirmed by hand)"
      - "config: not a sync-env effect (sync=none fails too); not the override path (no probe there)"
    and_gate: "yes: failure needs (probe ran, i.e. automatic fallback with CrossOver expired/broken/inconclusive) AND (marker already pinned, so the switch does not kill) AND (Staging spawned inside the server's remaining life). The fix removes the middle condition's consequence by stopping unconditionally after the probe."
- next_action: none. Resolved 2026-12-06: fix committed as 7806116fd; the operator's live no-regression run (override path) passed; the automatic-fallback (probe) path is not live-verified, see Resolution.verification.

## Evidence

- timestamp: 2026-12-06
  checked: src/backend/storeManagers/steam/bridge/bridgeLaunchNotices.ts selectLaunchEngine, src-tauri/crates/gamelib-engine/src/decision/launch.rs decide_launch_engine
  found: (b) The decision returns BEFORE `preflight_crossover` when the stored override is `pinned:<id>` or `wine-manager:<v>` (launch.rs L248-281; header comment: "a pin or a Wine Manager build is never pre-flighted"). So with an engine OVERRIDE (the user path in the item's Reproduction) NO `wine --demo-status` probe runs for a bridge launch and no CrossOver wineserver is started by the pre-flight. The probe runs only for `automatic` and `crossover` overrides. It lands on a fallback engine only for `automatic` when the probe says Expired / Broken / Missing (reason cx-expired / cx-broken / cx-missing; Missing has no probe at all because there is no CrossOver), or Broken-inconclusive with a pinned marker (keeps the built-in engine). DRM mode is CrossOver-only (gameBridgeLaunch.ts L244) and never uses the fallback.
  implication: The item's premise ("the probe still runs first, so its CrossOver wineserver lingers while a Staging client starts") is FALSE for an override-selected fallback and true only for an automatic fallback with CrossOver expired/broken.

- timestamp: 2026-12-06
  checked: src/backend/storeManagers/steam/bridgeBottle.ts getBridgeBottleSettings/fallbackBridgeBottleSettings, src/backend/enginewine/twin.ts buildFallbackGameSettings
  found: (c) A fallback launch uses `winePrefix = getBottleDir(paths, resolveBridgeBottleName(appId))`, i.e. `~/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-<appId>`: the same directory the probe's `CX_BOTTLE=<bottle>` names. Same prefix, so a live CrossOver wineserver started by the probe is in the Staging client's prefix.
  implication: When the probe does run on an automatic fallback, the Staging client and the probe's server share the prefix.

- timestamp: 2026-12-06
  checked: src-tauri/crates/gamelib-engine/src/bottles/switch.rs prepare_body (L495-647), launch/step.rs prepare_left_server_warm (L485-500, L819-835)
  found: A real engine change (marker crossover -> pinned) runs `kill_previous` (stops the PREVIOUS engine's wineserver, here CrossOver's) before installing DXVK; a same-engine launch returns `prepared(false)` at L566-578 with NO stop. The Rust non-Steam RF1 kill also only covers a healthy-CrossOver selection (`prepare_left_server_warm` requires probe_healthy and Crossover), i.e. it has the same skip for a fallback engine.
  implication: Launch 1 of an automatic fallback in a boot is protected by the switch's kill (marker crossover -> pinned). A same-boot relaunch (marker already pinned, probe re-runs and re-boots a CrossOver server) has no stop at all. This is the same launch-1-works / relaunch-differs shape as a947febd2, if a Staging client is hurt by the foreign server.

- timestamp: 2026-12-06
  checked: on-disk GameLib state: ~/Library/Application Support/GameLib/GamesConfig/*.json, CrossOver/Bottles/*/.gamelib-engine.json, steam-bridge/overlay/trace
  found: (a) Two installed Windows Steam bridge titles are ALREADY on the built-in engine through an override: Schedule I: Free Sample (appId 3205720, GamesConfig/3205720.json `engineOverride: "pinned:wine-staging-11.20"`, bottle GameLibSteamBridge-3205720, marker pinned) and All Will Fall (2706020, same override, marker pinned, `verboseLogs: true`). Overlay wine traces show 2706020 Staging launches on 2026-11-25, 11-30 and 2026-12-06 07:47 (each with its own wineserver pid started by the launch, i.e. a cold Staging launch works). Both titles are `bridge.mode = tcp`. Every other installed Windows title is `automatic` / unset (Gothic 1 Remake 1297900 and Grim Dawn 219990 are on CrossOver). No retained gamelib.log line mentions either appId (logs were rotated at today's boot).
  implication: For the live check, All Will Fall or Schedule I is ready on Staging with no setup, but that exercises the override path (no probe). To exercise the probe-then-Staging path a title needs `automatic` while CrossOver is expired/broken, which cannot be arranged safely from here.

- timestamp: 2026-12-06
  checked: hand experiment, scratchpad `exp/run2.sh` (APFS `cp -cR` clone of the real bottle GameLibSteamBridge-113200 at `<scratchpad>/bottles/zzisaac`, CX_BOTTLE_PATH pointing at the clone; no real bottle, licence or prefix touched). Real CrossOver 26.3 `wine --demo-status` (output to a FILE; a pipe makes the reader wait for the lingering server, which hides it), then the pinned `wine-staging-11.20/.../bin/wine cmd /c echo STAGING_RAN` with USER=crossover, WINEDEBUG=-all and WINEESYNC=1 WINEMSYNC=1 (the launch's settings), at a delay after the probe exit.
  found: control (cold Staging, no probe): rc 0 STAGING_RAN (first run does a 9 s prefix update, then 1.2 s). Probe then Staging at delay 0, 1, 2 and 3.5 s: probe exit at 1.0-1.3 s with `wineserver` + 2 `winedevice` still up, then the Staging client exits **rc 1 after 0.04-0.06 s** with `wine client error:0: version mismatch 1809/965. Your wine binary was not upgraded correctly, or you have an older one somewhere in your PATH. Or maybe the wrong wineserver is still running?`. Same with no sync env at all (sync=none). At delay 5 s and 7 s the server is gone and the Staging client runs (rc 0).
  implication: A Staging client that meets the probe's CrossOver wineserver in the same prefix dies at once, regardless of sync env (server protocol 965 vs Staging 1809). The window is the server's linger (about 3.2-4 s after the probe wrapper exits). The "a different wine build normally refuses a foreign server" assumption in the todo is TRUE, and the refusal IS a fast exit, which is exactly the "launcher exited before any game process matched" shape.

- timestamp: 2026-12-06
  checked: src-tauri/crates/gamelib-proc/src/spec.rs (POST_EXIT_DRAIN = 2 s) against the retained gamelib.log.old Grim Dawn pair (08:47) and my timings
  found: GameLib's probe runner returns the child's exit plus up to 2 s of pipe drain (the lingering server holds the pipe), so a probe that exits at ~1 s returns after ~3 s (log: `demo-status probe ... elapsedMs=3136 / 3234`). The server (up to ~3.2-4 s after the wrapper's exit) is therefore still alive for about 1.2 s after GameLib's probe returns. In the same log the stop line and `Running Wine command` follow the probe's end within the same wall-clock second.
  implication: The Staging client is spawned inside the server's remaining life, as the CrossOver relaunch was in a947febd2. The race is real but short on paper; the CrossOver twin lost it on both relaunches.

- timestamp: 2026-12-06
  checked: remedy by hand, `exp/remedy.sh`: probe, then `WINEPREFIX=<clone> CX_ROOT=<cx> <cx>/bin/wineserver -k`, then the Staging client immediately
  found: the stock kill returns rc 0 in 0.19 s; the Staging client then runs, rc 0 STAGING_RAN (twice). (A live GameLib game, Gothic 1 Remake, started in the dev app during the run: every command of mine was scoped by WINEPREFIX to the clone and never touched it; the process-count printouts of the last runs include its processes.)
  implication: Stopping the stock server right after the probe is sufficient; this is the call prepareTcpOverlay already makes for CrossOver launches.

- timestamp: 2026-12-06
  checked: the expired-shaped probe (spike 060 sandbox `nolicence.sb`, fake HOME in the scratchpad, clone of the spike's expired bottle SpikeTrial060)
  found: the sandboxed probe exited after 0.99 s with `wineserver` + 2 `winedevice` up, i.e. the expired path also leaves the server (the probe's stdout text was lost to the redirect on that run, so the exact `Demo version (expired ...)` line was not re-read). Later runs on that clone hung to the 90 s alarm (the clone had been through a Staging prefix update), so no end-to-end expired + Staging run was completed.
  implication: The linger holds for the expired probe; the end-to-end expired case rests on the healthy-probe experiment, the code reading (the same wine wrapper path), and not on its own run.

- timestamp: 2026-12-06
  checked: git state of the tests: `git show --stat ec3deff1f` (90.2-25) and a grep for prepareTcpOverlay tests
  found: `src/backend/storeManagers/steam/__tests__/games.test.ts`, which held the a947febd2 recurrence guard ('Phase 60 overlay (TCP route)', 'same overlay runner as before (a relaunch in one boot)...', 'fallback engine with no previous runner: no CrossOver session end'), was deleted by 90.2-25. `prepareTcpOverlay` moved to `bridge/overlay/launchOverlay.ts` (90.2-16) and has NO unit test at HEAD. `gameBridgeLaunch.ts` still calls it on every non-DRM bridge launch.
  implication: The a947febd2 CrossOver-launch stop is currently unpinned by any test (it still runs); my new test file pins both it and the fallback case.

- timestamp: 2026-12-06
  checked: `file /Applications/CrossOver.app/.../bin/wineserver` and the spike 060 harness's own use of it on the expired bottle
  found: `bin/wineserver` is a Mach-O binary, not the perl `bin/wine` wrapper that raises the Expired Bottle nag; spike 060's `backdate` and `launch` arms ran `WINEPREFIX=<expired bottle> wineserver -k` without a hang, and my own `stop_all` did the same on the expired clone. The stock stop the fix adds for `cx-expired` therefore cannot block on the nag.
  implication: Adding the stock stop to the expired/broken fallback path is safe; it is the same call `killBottleWineServer` already makes for CrossOver launches (15 s cap, never throws, logs and returns false when no CrossOver is found).

- timestamp: 2026-12-06
  checked: fix + new test `src/backend/storeManagers/steam/bridge/overlay/__tests__/launchOverlay.stockStop.test.ts` (13 cases; `jest.spyOn`, no `jest.mock`, so the shrink-only jestMock ceiling is unchanged: backendDiCeilings PASS jestMock=1206)
  found: RED at HEAD source (git show HEAD: launchOverlay.ts swapped in): 6 failed / 7 passed (cx-expired, cx-broken, cx-inconclusive pinned, cx-inconclusive wine-manager, relaunch with marker already pinned, previous-clone-runner order). GREEN with the fix: 13/13. Five hand mutants at the fix site all killed (drop override exclusion: 2 failed; drop cx-missing exclusion: 1; CrossOver launches never stop: 3; fallback always stops: 4; fallback never stops = HEAD behaviour: 6). tsc --noEmit clean; eslint 0 errors (3 `i18next` import warnings, same at HEAD); scoped prettier --check clean (both paths `ignored: false`); adjacent suites green (gamesModuleSurface, drmLaunchSetup, bridgeBottleLifecycle, bridgeBottle, bridgeExitedBeforeStart, steamLaunchShimSchedule, engineWineShimSchedule: 252 tests); meta backendDiCeilings + wiring 154 tests green.
  implication: Behaviour pinned at unit level, and the same tests pin the CrossOver stop of a947febd2, which had lost its tests when 90.2-25 deleted games.test.ts. Sidecar rebuilt with `pnpm build:sidecar` (build/main/sidecar.js 10:02 contains probeStartedStockServer; the bundle also carries whatever other uncommitted TS is in the tree).

- timestamp: 2026-12-06
  checked: src-tauri/crates/gamelib-engine/src/state/engine_state.rs L430-433 (the page-read state that the Settings Engine control and game page call)
  found: the page-read probe (`preflight_crossover` with kill_on_timeout false) is skipped for a pinned, Wine Manager or Legacy override ("G12a / D-15: a pinned, Wine Manager or Legacy engine never waits on the pre-flight"). Only `automatic` and `crossover` titles are probed by a page read.
  implication: an override-pinned title (All Will Fall, Schedule I) is never probed, by a launch or by opening its page or settings, so its gamelib.log must show no `demo-status probe bottle=GameLibSteamBridge-<appId>` line at all; that absence is the pass criterion of the live no-regression run.

- timestamp: 2026-12-06
  checked: the operator's live no-regression run through GameLib (`pnpm tauri:dev`), All Will Fall (2706020, engine override `pinned:wine-staging-11.20`), gamelib.log grep for 2706020, one boot, three launches
  found: L130 15:18:43 `Engine: 2706020 uses engine=pinned ... reason=override`; L194 15:18:45 `matched process(es)`, game started (All Will Fall.exe); L221 15:19:33 `gone after 48s of play`, game stopped. Relaunch 2: L229 15:19:35 `reason=override`, L284 15:19:37 game started, L307 15:20:18 gone after 40s. Relaunch 3: L316 15:20:21 `reason=override`, L376 15:20:23 game started, L406 15:21:13 gone after 50s. No demo-status probe line, no `endPerGameBridgeBottleSessionWith` line, no `launcher exited`, no `didn't start` line in the whole boot.
  implication: PASS for the no-regression arm. An override-selected built-in engine title still launches and relaunches twice in one boot with no probe and no stock stop (the fix's `probeStartedStockServer` is false for `reason=override`), which is also the live confirmation that the item's original premise (an override puts the probe's server in front of the client) does not hold. The automatic-fallback (probe) path the fix targets has NO live arm: it rests on the hand experiment (version mismatch 1809/965), the code reading and the RED/GREEN unit tests.

## Eliminated

- hypothesis: "An engine OVERRIDE to the built-in engine puts the probe's CrossOver wineserver in front of the Staging client" (the premise of the todo's item 2 as written)
  evidence: decision/launch.rs L248-281 returns for `pinned:` and `wine-manager:` overrides before `preflight_crossover`; two installed titles (All Will Fall 2706020, Schedule I 3205720) are on `pinned:wine-staging-11.20` with a pinned marker and their Staging launches carry their own wineserver (overlay wine traces 11-25, 11-30, 12-06 07:47). No probe, no CrossOver server, so nothing to stop on that path.
  timestamp: 2026-12-06

- hypothesis: "A Staging client tolerates (joins or ignores) a live CrossOver wineserver in its prefix, so skipping the stop is harmless"
  evidence: hand experiment, real CrossOver 26.3 probe then the pinned Staging 11.20 client: rc 1 in 0.04-0.06 s, "wine client error:0: version mismatch 1809/965", with and without WINEESYNC/WINEMSYNC, at 0/1/2/3.5 s; rc 0 once the server is gone (5 s, 7 s) or stopped.
  timestamp: 2026-12-06

## Resolution

- root_cause: "On the Steam bridge path, an AUTOMATIC fallback to the built-in engine (the pre-flight probe said cx-expired, cx-broken or cx-inconclusive) runs the stock `wine --demo-status` probe on every launch. The probe boots the bottle's CrossOver wineserver, which lingers about 3.2 s after the probe wrapper exits and about 1.2 s after GameLib's runner returns (POST_EXIT_DRAIN 2 s). Launch 1 of the fallback is protected by the engine switch's `kill_previous` (marker crossover -> pinned). Every later launch has the marker already on the pin, so the switch is a no-op, and prepareTcpOverlay skipped the stock stop for any built-in engine (`if (!fallbackEngine)`). The Staging client then meets the CrossOver server in the same prefix and exits 1 within 0.05 s ('wine client error:0: version mismatch 1809/965'), which the monitor reports as 'launcher exited before any game process matched'. A different wine build DOES refuse a foreign server, and the refusal IS a fast exit. An engine OVERRIDE to the built-in engine is not affected: it is decided before any probe, so no CrossOver server exists. AND-gate: needs (probe ran) AND (marker already pinned, so no switch kill) AND (Staging spawned inside the server's remaining life)."
- fix: "launchOverlay.ts: `if (!fallbackEngine)` becomes `if (probeStartedStockServer(sel, fallbackEngine))`. The new module-private helper is true for every CrossOver selection (as before) and, for a built-in engine, true unless the selection's reason is `override` (never probed) or `cx-missing` (no CrossOver to ask), or no selection is registered (unchanged). The call is the same `endPerGameBridgeBottleSessionWith(deps, appId, bottle, undefined, DRM_END_SESSION_TIMEOUT_MS)` as a947febd2, after the previous clone runner's stop. Nothing else touched."
- verification: "Unit: new launchOverlay.stockStop.test.ts, RED at HEAD (6 failed / 13), GREEN with the fix (13/13, re-run before the commit); five hand mutants killed; tsc, eslint (0 errors), scoped prettier, adjacent suites (252 tests) and the DI ceilings (154 tests) pass. Mechanism by hand with the real binaries (see Evidence): probe then Staging client fails with version mismatch 1809/965 inside the server's life and works after the stock `wineserver -k`. Live no-regression (operator, 2026-12-06, All Will Fall 2706020 on the override `pinned:wine-staging-11.20`, one boot, gamelib.log): L130 15:18:43 `Engine: 2706020 uses engine=pinned ... reason=override`; L194 15:18:45 matched process(es), game started; L221 15:19:33 gone after 48s. L229 15:19:35 `reason=override`; L284 15:19:37 game started; L307 15:20:18 gone after 40s. L316 15:20:21 `reason=override`; L376 15:20:23 game started; L406 15:21:13 gone after 50s. No demo-status probe, no endPerGameBridgeBottleSessionWith, no `launcher exited`, no `didn't start` line: three same-boot built-in (override) launches all started, so the override path is unchanged. CAVEAT, NOT live-verified through GameLib: the automatic-fallback (probe) path the fix targets. It needs CrossOver expired or broken, which cannot be arranged without damaging the setup. It rests on the hand experiment (version mismatch 1809/965 with the real CrossOver 26.3 probe and the pinned Staging 11.20 client), the code reading and the RED/GREEN unit tests."
- human_verification: "passed for the no-regression arm (override path), 2026-12-06; the probe path has no live arm (see verification)"
- commit: 7806116fd
- files_changed: [src/backend/storeManagers/steam/bridge/overlay/launchOverlay.ts, src/backend/storeManagers/steam/bridge/overlay/__tests__/launchOverlay.stockStop.test.ts]
- not_done_on_purpose: "The Rust non-Steam path has the same gap: `prepare_left_server_warm` (gamelib-engine/src/launch/step.rs L491) is true only for a healthy CrossOver selection, so a legendary/nile/GOG automatic-fallback relaunch (marker already pinned, probe re-run) leaves the probe's CrossOver server up for the Staging client. Not touched (Rust, other path, out of this item). Filed as .planning/todos/pending/2026-12-06-rust-non-steam-automatic-fallback-relaunch-meets-the-probes-crossover-wineserver.md."
- test_coverage_note: "The a947febd2 unit tests ('Phase 60 overlay (TCP route)' in src/backend/storeManagers/steam/__tests__/games.test.ts) were deleted together with games.test.ts by 90.2-25 (ec3deff1f), leaving the CrossOver stop in prepareTcpOverlay unpinned at HEAD. launchOverlay.stockStop.test.ts restores coverage of that CrossOver stop as well as pinning the fallback case."

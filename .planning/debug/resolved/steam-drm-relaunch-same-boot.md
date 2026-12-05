---
status: resolved
trigger: "fix the DRM relaunch gap too" (follow-up to resolved session gothic-remake-relaunch-after-qu, fix a947febd2)
created: 2026-12-03
updated: 2026-12-06
---

# Debug: Steam DRM-mode relaunch in one boot may skip the bottle wineserver stop

## Symptoms

- **Expected:** A DRM-mode (steamclient-layer) Steam bridge title, quit from its in-game menu, relaunches from GameLib in the same GameLib boot.
- **Actual:** Suspected only, not reproduced. `drmLaunchSetup.ts` gates `endBottleSession(...)` (and `registerRunner`) on `getRunner(appId)?.runner.runnerDir !== runner.runnerDir`. That is the same shape that broke non-DRM relaunches. After the first DRM launch of a boot the runner matches, so the stop is skipped on a relaunch.
- **Error messages:** None expected in the UI. The failure would show up as `launcher exited before any game process matched` in `~/Library/Logs/GameLib/gamelib.log`, with no `wineserver -k` line before the relaunch's wine spawn.
- **Timeline:** Found by code reading during gothic-remake-relaunch-after-qu (2026-12-03). The non-DRM twin has been broken since at least 2026-12-01.
- **Reproduction:** macOS. Launch a DRM-mode Steam bridge title, quit it in-game, and press Play again without restarting GameLib.
- **Source:** .planning/todos/pending/2026-12-03-steam-drm-relaunch-same-boot-runner-change-gate-skips-the-bottle-session-end.md (item 1). Items 2 (fallback engine) and 3 (silent failure UX) are out of scope here.

## Current Focus

- hypothesis: On a same-boot DRM relaunch the engine pre-flight's stock `wine --demo-status` probe (run on every DRM launch by `launchBridgeGameBody`, `preflightCrossover`) boots the DRM bottle's stock wineserver without the launch's sync env, and `drmLaunchSetup` skips the stop because the registered runner's `runnerDir` matches (the registry entry is never cleared at game exit). The DRM client then starts with WINEMSYNC=1 against a non-msync stock server.
- reasoning_checkpoint:
  - hypothesis: "The DRM branch's `endBottleSession` + `registerRunner` sit inside a runner-change gate; on every launch after the first of a boot the gate is false, so the probe's stock wineserver is never stopped before the client spawns."
  - confirming_evidence:
    - "gameBridgeLaunch.ts L263-271 runs preflightCrossover (the Rust `wine --demo-status` probe) on every DRM launch; the Gothic Remake log shows the probe leaving a stock server and the stop landing in the same second."
    - "drmLaunchSetup.ts gate read directly; `clearDrmBridgeRunner` has no call site at game exit; the old unit test 'cached second launch' pinned `endBottleSession` NOT called."
    - "RED at HEAD: the same-runner relaunch tests fail with 0 calls to the stop (including a default-path test that names no new dep)."
  - falsification_test: "A DRM relaunch in one boot whose gamelib.log shows no `endPerGameBridgeBottleSessionWith: wineserver -k` line, or whose relaunch starts fine without it, with the fix reverted, would show the stop is not what makes it start (not run: that needs the live app)."
  - fix_rationale: "Stop the stock wineserver (bin dir undefined) on every DRM launch, after the previous runner's stop (conditional), before registration and the stage. Same shape as a947febd2. The registry-dispatching `endPerGameBridgeBottleSession` cannot be used on a relaunch because with the runner registered it would kill the clone's wineserver, not the probe's stock one."
  - blind_spots: "Not reproduced live; no DRM launch exists in the retained logs, and the old DRM traces (Grim Dawn to 2026-11-20) predate the Rust pre-flight (2026-11-24). Whether the client actually meets the probe's server depends on the ~3 s linger vs the time from probe end to client spawn on the DRM path (not measured). A stock `wineserver -k` ending a server that a still-running game uses is excluded by launch()'s live-monitor guard, not by this code."
  - candidate_causes:
    - "code: runner-change gate skips the stock stop on a relaunch (confirmed)"
    - "environment: the probe's stock server lingers ~3 s after the probe ends, so the client can meet it (premise, observed on the Gothic path)"
    - "config: WINEMSYNC=1 is the macOS default (enableMsync = isMac; Grim Dawn's GamesConfig has enableMsync true), so the client's sync env differs from the probe's"
  - and_gate: "yes: the failure needs the gate skipped AND the probe's server alive at client spawn AND a client with WINEMSYNC=1. The fix removes the first condition; the other two are environment/config and stay as they are, which is why the stop (not the probe) is the right place to act."
- test: unit tests at drmLaunchSetup level, RED at HEAD (5 failures), GREEN after (44/44).
- expecting: live relaunch of Grim Dawn in one boot shows a `wineserver -k` line before the second wine spawn and no `launcher exited before any game process matched`. (Met on 2026-12-06, see the live evidence entry.)
- next_action: none. Resolved 2026-12-06 after the operator's live verification; fix commit b0f4e08ee.
- note: Mechanism from the parent session. A stock wineserver without msync, still up when a WINEMSYNC=1 client starts, makes that client exit 1 silently. Do not touch the registry lifetime; `engine-override-ignored-bridge` depends on it (untouched).

## Evidence

- timestamp: 2026-12-03
  checked: src/backend/storeManagers/steam/gameBridgeLaunch.ts L240-286 (the `wantsDrm` branch of launchBridgeGameBody)
  found: The DRM branch calls `preflightCrossover(deps, { bottleName: <the title's own per-game bridge bottle> })` on EVERY DRM launch (no `key`, `killOnTimeout` default), then `prepareDrmBottleForCrossover` (prepareBottle, marker-keyed switch only; no wineserver start), then `drmLaunchSetup`. It does not call selectLaunchEngine, but preflightCrossover is the same Rust probe selectLaunchEngine uses.
  implication: Answers open question 1: yes, something boots a non-msync wineserver in the DRM bottle before the client spawns, namely the pre-flight probe.

- timestamp: 2026-12-03
  checked: src-tauri/crates/gamelib-engine/src/crossover/demo_status.rs (probe_demo_status) and decision/preflight.rs
  found: The probe runs `<stock CrossOver bin>/wine --demo-status` with only `CX_BOTTLE=<bottle>` added to the inherited env (the real-profile arm), no WINEMSYNC/WINEESYNC. stop_wineserver runs only after a FAILED probe attempt. A healthy first probe leaves the stock server up.
  implication: Same mechanism as RF1 / a947febd2. step.rs `prepare_left_server_warm` documents it for the Epic/GOG path ("the probe boots the bottle without the launch's sync environment").

- timestamp: 2026-12-03
  checked: ~/Library/Logs/GameLib/gamelib.log lines 139-145, 285-293, 436-444 (the Gothic Remake relaunches, non-DRM, after a947febd2)
  found: The probe exits nonzero in 36-45 ms when the previous game's msync wineserver is still up (client without sync env meets a server with it), the Rust retry stops the server, settles ~5 s, and the second probe succeeds in ~2.9 s. `endPerGameBridgeBottleSessionWith: wineserver -k` is logged in the same second the probe ends. So the stock server the probe leaves is a real, observed thing, and the gap between probe end and the stop is under 1 s on that path.
  implication: The same Rust probe runs on the DRM path, so on a DRM relaunch the same stock server is up when drmLaunchSetup runs.

- timestamp: 2026-12-03
  checked: drmLaunchSetup.ts L469-489 and bridgeBottle.ts createDrmBridgeRunners; grep of clearDrmBridgeRunner call sites
  found: `endBottleSession` and `registerRunner` both sit inside `if (getRunner(appId)?.runner.runnerDir !== runner.runnerDir)`. The registry (`runners` Map) is per boot and is cleared only by drmLaunchSetup `fail()` (runner-clone / runner-patch / unsupported-crossover), by the not-applicable branch, and by prepareTcpOverlay. Nothing clears it when the game exits.
  implication: After DRM launch 1 of a boot the entry persists, so launch 2 evaluates the gate to false and no stop runs. Confirmed by existing unit test 'cached second launch: no progress, no session end, no registration', which pins the no-stop behaviour.

- timestamp: 2026-12-03
  checked: bridgeBottleLifecycle.ts killForRegisteredEngine / endPerGameBridgeBottleSession / endPerGameBridgeBottleSessionWith
  found: drmLaunchSetup's default `endBottleSession` is `endPerGameBridgeBottleSession`, which dispatches on the registry: a registered DRM runner => the clone's own wineserver (drmRunnerBinDir). So simply removing the gate would, on a relaunch, kill with the CLONE's wineserver, not the stock server the probe booted. The a947febd2 fix used `endPerGameBridgeBottleSessionWith(..., undefined, ...)` (stock bin dir) for exactly this reason.
  implication: The fix needs a separate stock-stop call (undefined bin dir), not just an ungated call to the existing `endBottleSession` dep.

- timestamp: 2026-12-03
  checked: src/backend/storeManagers/steam/bridge/drm/stageDrmBottle.ts L243-256
  found: The stage's wine `reg add` runs only when `drmRegistryStagedInUserReg` says the registry is NOT already staged, so on a relaunch the stage normally spawns no wine; the first wine spawn after the probe is the game client itself (fireBridgeWineLaunch).
  implication: The client is what meets the stock server on a relaunch, as in the non-DRM case.

- timestamp: 2026-12-03
  checked: gameLaunch.ts L100-115 (single-flight guard on a live bottle monitor)
  found: `launch()` returns early while `getBottleProcessMonitorPhase(appId)` is set, before any bridge work, for DRM and non-DRM alike.
  implication: Same safety argument as a947febd2: nothing of this game runs in the bottle when drmLaunchSetup stops the wineserver, so an unconditional stop cannot kill a running game. The existing runner-change stop already relied on this.

- timestamp: 2026-12-03
  checked: ~/Library/Application Support/GameLib/store_cache/steam_metadata.json (bridge.mode), store_cache/steam_library.json, GamesConfig/219990.json, steam-bridge/drm/trace/*
  found: Titles persisted `bridge.mode = steamclient-layer` and installed: Grim Dawn (219990, scan drmWrapper steamstub, enableMsync true) and Asguaard (332380, steamstub, no per-game config so defaults, enableMsync defaults to isMac). Raft (648800) and Ranch Simulator (1119730) have old DRM traces (Oct 29-31) but no persisted DRM mode now. Latest DRM traces: Grim Dawn 2026-11-20, Asguaard 2026-11-07. All Grim Dawn wine logs show the game client starting; none is an empty/early-exit log.
  implication: Live check should use Grim Dawn. No DRM launch occurs in the retained gamelib.log / gamelib.log.old (both are 2026-12-02/03 Gothic Remake sessions), and the traces predate the Dec 1 breakage, so there is NO log evidence either way for a DRM same-boot relaunch. The hazard is established from the code path, not from an observed failure.

- timestamp: 2026-12-03
  checked: git log for RUST_ENGINE_PREFLIGHT_CROSSOVER / prepare_left_server_warm vs the DRM trace dates
  found: The pre-flight moved to Rust on 2026-11-24 (cd40a6f6e) and RF1 for Epic/GOG landed 2026-11-25 (3dc67f794). The retained DRM traces end 2026-11-20 (Grim Dawn) and 2026-11-07 (Asguaard). A Grim Dawn pair 89 s apart on 2026-11-16 (07:22:35, 07:24:04) both show the game starting.
  implication: Those relaunches predate the Rust pre-flight and do not count as evidence the DRM relaunch works today. There is no observation either way; the finding rests on the code path.

- timestamp: 2026-12-03
  checked: RED run of drmLaunchSetup.test.ts against HEAD source (drmLaunchSetup.ts swapped to `git show HEAD:` and back)
  found: 5 failed, 39 passed. Failing: the same-boot relaunch trio (stock stop called 0 times; default path `endPerGameBridgeBottleSessionWith` called 0 times; a throwing stock stop returned ok), the runner-changed order test, and the happy-path order test.
  implication: The tests fail for the stated reason at HEAD.

- timestamp: 2026-12-03
  checked: same test file against the fixed source; tsc --noEmit; eslint on both files; prettier --check on both files; jest over src/backend/storeManagers/steam
  found: 44/44 pass. tsc exit 0. eslint 0 errors, 3 warnings (all `require-await` on lines that predate this change; my two were removed). prettier clean (both paths `ignored: false`). Steam backend suite: 186 suites passed, 1 failed (`valveClient.test.ts` "rejects a symlink entry", `unzip extraction failed` vs expected "regular file"): that file imports neither drmLaunchSetup nor bridgeBottleLifecycle and is untouched, so it is an environment (macOS unzip) failure unrelated to this change.
  implication: No regression found in the DRM/bridge launch tests, including games.test.ts which mocks drmLaunchSetup at the module boundary.

- timestamp: 2026-12-06
  checked: ~/Library/Logs/GameLib/gamelib.log, a live Grim Dawn (219990) launch pair in one GameLib boot with the fix built into the sidecar (operator ran it; lines verified by the orchestrator)
  found: Launch 1. L125/L127 demo-status probes ok. L129 `endPerGameBridgeBottleSessionWith: wineserver -k for bottle "GameLibSteamBridge-219990"`. L131 drm setup ready. L194 the game stopped after 33 s of play (in-game quit). Launch 2, same boot. L242 probe ok (3136 ms). L245 the stop line. L247 drm setup ready. L276 `bottleProcessMonitor [219990]: matched process(es) — game started` (grim dawn.exe). The window was raised and the overlay attached. No `launcher exited before any game process matched`.
  implication: The falsification test's expected side holds: the stock stop now runs on the same-boot relaunch (L245, before the second drm setup) and the relaunch starts. CAVEAT, recorded honestly: there was no pre-fix live repro, so this proves the stop runs on a relaunch and the relaunch works, not that it failed before. That the relaunch failed before the fix rests on the code reading (gate false after launch 1, RED unit tests at HEAD) plus the Gothic Remake twin (a947febd2), where the failure was reproduced by hand on the real bottle.

- timestamp: 2026-12-06
  checked: operator's human-verify response
  found: "passes"
  implication: Human verification of the live relaunch confirmed; session closed.

## Eliminated

## Resolution

- root_cause: "drmLaunchSetup.ts stopped the bottle's wineserver (and registered the runner) only when the registered runner's runnerDir differed from the new one. Every DRM launch's engine pre-flight runs the stock `wine --demo-status` probe, which boots the bottle's STOCK wineserver without the launch's sync env (no WINEMSYNC) and leaves it up ~3 s. The runner registry entry outlives the game, so the gate is true only for the first DRM launch of a boot; on a relaunch the stop was skipped and the WINEMSYNC=1 client could meet the probe's server and exit 1 silently. This is the DRM twin of gothic-remake-relaunch-after-qu (a947febd2). It is established from the code path and the Gothic log, not from an observed DRM failure (none retained): the DRM path IS exposed in the same way, and whether it bites on a given launch is a race against the ~3 s linger."
- fix: "drmLaunchSetup now (1) stops the PREVIOUS runner's wineserver only on a runner change with a previous runner registered (the old conditional, via the registry-dispatching `endBottleSession`), (2) ALWAYS stops the bottle's stock wineserver through a new `endStockBottleSession` dep whose default is `endPerGameBridgeBottleSessionWith(deps, appId, bottle, undefined, 15000)` (the stock bin dir, as in a947febd2), and (3) registers the runner only on a runner change. Order is previous-runner stop, stock stop, register, stage. The registry-dispatching call cannot do (2) on a relaunch because the registered clone would be the one stopped. The registry lifetime is untouched."
- verification: "Unit: drmLaunchSetup.test.ts RED at HEAD (5 failed / 44), GREEN with the fix (44/44); new cases pin the same-runner relaunch (stock stop once, before the stage, no registration, no previous-runner stop), the default stop's arguments (undefined bin dir, never the registry dispatch), a throwing stop mapping to a bottle-stage error, and the runner-change order. tsc, eslint (0 errors), scoped prettier and the steam backend jest suite pass apart from the unrelated valveClient unzip failure. Sidecar rebuilt (`pnpm build:sidecar`, build/main/sidecar.js contains endStockBottleSession). Live (2026-12-06, Grim Dawn 219990, one boot, gamelib.log): launch 1 L125/L127 probes ok, L129 `endPerGameBridgeBottleSessionWith: wineserver -k for bottle \"GameLibSteamBridge-219990\"`, L131 drm setup ready, L194 stopped after 33 s of play; launch 2 same boot L242 probe ok (3136 ms), L245 the stop line, L247 drm setup ready, L276 `bottleProcessMonitor [219990]: matched process(es) — game started` (grim dawn.exe), window raised, overlay attached, no `launcher exited before any game process matched`. Caveat: no pre-fix live repro exists, so the live run proves the stop now runs on a relaunch and the relaunch works; it does not prove the relaunch failed before. That rests on the code reading plus the Gothic Remake twin."
- human_verification: "confirmed (operator, live on macOS through GameLib, 2026-12-06: 'passes'), backed by the gamelib.log lines above. Not live-checked, and not claimed: a pre-fix failure of the DRM relaunch, a built-in-engine (Wine-Staging) DRM relaunch."
- oracle_type: "derived (behavioural contract: a stock-wineserver stop precedes the stage and the client on every launch); the live relaunch is the independent check."
- files_changed:
  - src/backend/storeManagers/steam/bridge/drm/drmLaunchSetup.ts
  - src/backend/storeManagers/steam/bridge/drm/__tests__/drmLaunchSetup.test.ts
- fix_commit: b0f4e08ee
- why_not_caught: "The 56-01 stop was written for a runner-change reason (D-11: a stock wineserver must not meet the first clone launch), so it was gated on the runner changing, and a test pinned 'cached second launch: no session end'. The Rust engine pre-flight probe (2026-11-24) later added a second reason to stop, on every launch, and nothing re-read the DRM gate when RF1 (2026-11-27) and a947febd2 (2026-12-03) fixed the same probe-warmed-server defect on the Rust non-Steam and Steam non-DRM paths. The retained DRM traces (Grim Dawn to 2026-11-20) all predate the pre-flight, and every manual check was a first launch of a boot or a restart-then-launch with an empty registry, so no check exercised launch 2 against a probe-warmed server. No headless gate runs two launches in one process against a real wineserver with WINEMSYNC."
- recurrence_guard: "drmLaunchSetup.test.ts: the same-boot relaunch cases (stock stop once, before the stage, no registration, no previous-runner stop; default stop is `endPerGameBridgeBottleSessionWith` with an undefined bin dir, never the registry dispatch; a throwing stop maps to a bottle-stage error), plus the runner-change and happy-path order tests (5 red at HEAD, 44/44 with the fix). Structural pin only: the behaviour needs a real bottle. Runtime diagnostic: in gamelib.log the `endPerGameBridgeBottleSessionWith: wineserver -k for bottle \"GameLibSteamBridge-<appId>\"` line precedes `drm setup ready` on every DRM launch, and `launcher exited before any game process matched` is absent. Pattern (shared with a947febd2): anything that boots a wineserver in a pre-flight needs an unconditional stop before the game's client spawns, and a 'state from launch N survives to launch N+1' test must run two launches in one process."
- not_done_on_purpose: "Registry lifetime (engine-override-ignored-bridge). Todo items 2 (fallback engine after a probe) and 3 (silent failure UX) stay open in .planning/todos/pending/2026-12-03-steam-drm-relaunch-same-boot-runner-change-gate-skips-the-bottle-session-end.md; item 1 is marked resolved there."

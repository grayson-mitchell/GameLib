---
status: resolved
trigger: "then fix the Epic/GOG fallback gap too" (todo 2026-12-06-rust-non-steam-automatic-fallback-relaunch-meets-the-probes-crossover-wineserver.md)
created: 2026-12-06
updated: 2026-12-06
---

# Debug: a legendary/nile/GOG relaunch on an automatic fallback engine can meet the probe's CrossOver wineserver

## Symptoms

- **Expected:** An Epic/Amazon/GOG title on the AUTOMATIC engine that falls back to the built-in Wine-Staging engine (pre-flight `Expired` / `Broken` / `Inconclusive`) relaunches in the same GameLib boot.
- **Actual:** Suspected only, not reproduced.
  - `prepare_left_server_warm` (`src-tauri/crates/gamelib-engine/src/launch/step.rs` ~L491) gates the RF1 `kill_bottle_wineserver` on a healthy CrossOver selection.
  - On a fallback relaunch, the engine switch (`bottles/switch.rs` ~L566-578) is a no-op because the marker is already pinned, so nothing stops the probe's CrossOver server.
  - On the Steam twin, a Staging client meeting that server exits 1 in 0.05 s with `version mismatch 1809/965` (reproduced by hand).
- **Error messages:** None in the UI expected for non-Steam (the 261206-cqj notice is Steam-bridge only). Check what the Rust launch path logs on a fast wine exit.
- **Timeline:** Found 2026-12-06 by code reading during steam-fallback-engine-relaunch (Steam fix 7806116fd).
- **Reproduction:** No live arm. An automatic fallback needs CrossOver expired or broken, which can't be arranged safely.
- **Source:** .planning/todos/pending/2026-12-06-rust-non-steam-automatic-fallback-relaunch-meets-the-probes-crossover-wineserver.md (read it in full; it holds the proposed fix and the open question).

## Current Focus

- hypothesis: On a legendary/nile/GOG launch whose AUTOMATIC engine falls back to the built-in engine (preflight Expired / Broken), `select_engine_for_launch` runs the stock `wine --demo-status` probe on the game's bottle (which boots the bottle's CrossOver wineserver), then the engine switch is a no-op because the marker is already pinned, and `prepare_left_server_warm` is false for a non-CrossOver selection, so nothing stops the probe's server before the Staging wine child spawns in the same prefix. The probe's server and the Staging client share the bottle directory (confirmed from code and from the RED test's recorded spawns), so the Steam twin's mechanism (`version mismatch 1809/965`, proven by hand there) applies.
- test: RED cases in tests/crossover_launch_shape.rs: fallback (Expired, marker already pinned) expects the stock `wineserver -k` after the probe; override and cx-missing expect none.
- expecting: 0 kills at HEAD for the fallback cases (RED), 1 after the fix (GREEN); the override and cx-missing cases pass both before and after.
- next_action: none. Resolved 2026-12-06: fix and tests committed (see Resolution.commit); there is no live arm.

## Evidence

- timestamp: 2026-12-06
  checked: src-tauri/crates/gamelib-engine/src/launch/step.rs `select_engine_for_launch` L504-899 with src/game_prefix.rs `resolve_game_prefix`, src/tool_settings.rs `build_fallback_game_settings`, src/engines.rs `bottle_dir`, src/crossover/demo_status.rs
  found: OPEN QUESTION ANSWERED, same bottle. `bottle_name` comes from `resolve_game_prefix` (a per-game bottle `GameLib-<runner>-<app>` for an Automatic/CrossOver game, or the stored shared bottle of a CrossOver-typed game). That one `bottle_name` is passed to the decision (`DecideArgs.bottle_name` -> `preflight_crossover` -> `probe_demo_status`, which sets `CX_BOTTLE=<bottle_name>` in the probe's env), to `prepare`, and, for a non-CrossOver selection, to `get_launch_settings` -> `build_fallback_game_settings(ctx, bottle_name, ...)`, which writes `wineCrossoverBottle = bottle_name` and `winePrefix = bottle_dir(ctx, bottle_name)` = `<home>/Library/Application Support/CrossOver/Bottles/<bottle_name>`. The probe's CrossOver wineserver lives in that directory (the same one `kill_bottle_wineserver` aims `WINEPREFIX` at). So the probe's server is in the fallback client's prefix, exactly as on the Steam bridge.
  implication: the item is NOT closeable from the prefix question; the Staging client meets the probe's server in its own prefix.

- timestamp: 2026-12-06
  checked: src/decision/launch.rs `decide_launch_engine`, src/launch/step.rs L657 (`deps.decide`), src/key.rs eligibility, src/backend/launchEngineStep.ts
  found: DOES THE PROBE RUN FOR NON-STEAM AUTOMATIC LAUNCHES: yes. The TS launcher calls `engine_launch_select` for every launch; the step calls `deps.decide` unconditionally; `decide_launch_engine` returns before `preflight_crossover` only for a `pinned:` or `wine-manager:` override (launch.rs L248-281), so an `automatic` or `crossover` game is probed on every launch. A Plain prefix (no bottle) only arises for a pinned/wine-manager override (game_prefix.rs rule 4 sends Automatic/CrossOver to a bottle), so a Plain prefix is never probed. The probe can end on `Expired`, `Broken` (incl. inconclusive that keeps a pinned marker) or `Missing`; only `Missing` and an override leave no server.
  implication: the probe-ran set is exactly "decision.preflight is Some(Healthy | Expired | Broken)"; override is `None`, cx-missing is `Missing`.

- timestamp: 2026-12-06
  checked: src/launch/step.rs L819-835 `prepare_left_server_warm` and its one call site; src/bottles/switch.rs prepare_body L495-647, install_next_dxvk L838-887
  found: The stop is gated `probe_healthy && !switched && Prepared && selection is Crossover`. A same-engine launch returns `prepared(false)` with no kill (L566-578, L626-647). A real change runs `kill_previous` (CrossOver's wineserver for a crossover -> pin move) then `install_next_dxvk` -> `prepared(true)`. One more path returns `switched == true` WITHOUT any kill: the same-engine "last switch left DXVK failed" retry (switch.rs ~L621-627, comment "retry, no wineserver kill") calls `install_next_dxvk` and returns `prepared(true)`. A `DxvkFailed` refusal on a built-in engine is also non-fatal in the step (`PrepareReason::DxvkFailed =>` "continuing", L795-798), so the launch goes on with `outcome = Refused`.
  implication: do NOT copy the RF1 `!switched && Prepared` guards for the fallback stop. `switched` does not mean the probe's server was stopped (DXVK-retry path), and a DxvkFailed fallthrough is `Refused` yet still launches. The stop should depend only on (the probe ran) and (the selection is not CrossOver) and the existing "no game running in the bottle" ledger guard; a second `wineserver -k` after a real switch's own kill is a no-op on an empty prefix (0.19 s by hand on the Steam side).

- timestamp: 2026-12-06
  checked: RED at HEAD. New cases in tests/crossover_launch_shape.rs (fallback rig: `fx-pinned-current` marker, the installed current pin, a scripted `wine --demo-status` saying `Demo version (expired 3 days ago)` or an unrecognised line, real `select_engine_for_launch` through `dispatch("engine_launch_select")`), run with the new `probe_left_server_for_fallback` NOT yet in step.rs
  found: `cargo test -p gamelib-engine --test crossover_launch_shape`: 14 passed, 3 FAILED, all three with `left: 0 right: 1` on the wineserver-kill count and the recorded spawns showing exactly `plutil`, `wine --demo-status` (env `CX_BOTTLE=GameLib-legendary-54f7949350c949c6a2c47f12e7b15636`) and nothing after: `a_fallback_relaunch_stops_the_wineserver_its_own_probe_started_before_the_launch` (Expired, marker already pinned), `a_fallback_whose_probe_found_crossover_broken_stops_the_probes_wineserver_too` (Unrecognised -> cx-broken), `a_fallback_stops_the_probes_wineserver_whether_or_not_the_switch_says_it_switched` (scripted switch answering switched, killing nothing). The four guard cases (the prefix/probe-bottle case, another game running in the bottle, engine override, cx-missing) PASS at HEAD by design: they pin what must stay unchanged.
  implication: the defect is real at the Rust step level: a fallback relaunch spawns the probe and then nothing stops its server. Also the passing `a_fallback_launch_runs_in_the_bottle_the_probe_named` records the open-question answer as a test: probe `CX_BOTTLE` == game bottle, reply `winePrefix` == that bottle's directory.

- timestamp: 2026-12-06
  checked: the fix in src/launch/step.rs: new `probe_left_server_for_fallback(selection, preflight)` (not a CrossOver selection AND the pre-flight is Healthy | Expired | Broken), OR-ed with `prepare_left_server_warm` at the one call site, under the existing `games_running_in(bottle).is_empty()` and `!bin_dir.is_empty()` guards; same `kill_bottle_wineserver(ctx, bottle, <bin_dir>/wineserver, CX_ROOT=<dirname bin_dir>, KILL_TIMEOUT_MS)` call
  found: GREEN: crossover_launch_shape 17/17; full `cargo test -p gamelib-engine` ok (lib 218 incl. the new predicate truth table, and every integration binary: bottle_reap 14, bottle_removal 26, crossover_launch_shape 17, decision_incidents 26, fetch_replay 24, golden_bottles 14, golden_config 7, golden_decision 3, golden_demo_status 2, golden_fallback 8, golden_launch 8, golden_state 9, golden_switch 6, offline_refusal 17, offline_state_verdict 6, process_match 13, roundtrip_state 7, run_tool_arms 6, switch_incidents 4, twin_vectors 12), 0 failed. Hand mutants: dropping the "not a CrossOver selection" condition fails `the_restore_branch_does_not_add_a_second_kill_after_its_switch`; narrowing the verdicts to Expired only fails the cx-broken case; removing the fix is the RED run. (Dropping the pre-flight half of the predicate is NOT caught by an integration case: an override and cx-missing have an empty bin dir, which the call site's `!bin_dir.is_empty()` guard already stops. The predicate's own truth table in step.rs `tests` pins it.)
  implication: behaviour pinned at the Rust step level.

## Eliminated

- hypothesis: "The fallback launch's wine prefix is not the bottle the probe names, so the probe's server cannot meet the client" (the todo's open question; if true the item would close with no change)
  evidence: `build_fallback_game_settings` sets `winePrefix = bottle_dir(ctx, bottle_name)` for the same `bottle_name` that `DecideArgs` hands the probe as `CX_BOTTLE`; pinned by `a_fallback_launch_runs_in_the_bottle_the_probe_named` (probe env and reply `winePrefix` equal the game's bottle directory).
  timestamp: 2026-12-06

- hypothesis: "The probe does not run at all for non-Steam automatic launches"
  evidence: `select_engine_for_launch` calls `deps.decide` for every eligible launch and `decide_launch_engine` runs `preflight_crossover` for any `automatic` or `crossover` override; only a `pinned:` / `wine-manager:` override returns before it (and a Plain prefix only arises for those). The RED run records the `wine --demo-status` spawn.
  timestamp: 2026-12-06

- hypothesis: "The engine switch's own kill protects every fallback launch"
  evidence: only a real change (launch 1, marker crossover -> pin) runs `kill_previous`; a same-engine launch returns `prepared(false)` with no kill, and the DXVK-retry path returns `switched == true` with no kill either.
  timestamp: 2026-12-06

## Resolution

- root_cause: "In the Rust non-Steam launch step (`select_engine_for_launch`, gamelib-engine `launch/step.rs`), an AUTOMATIC fallback to the built-in engine (the pre-flight said Expired, Broken or inconclusive-with-a-pinned-marker) runs the stock `wine --demo-status` probe on every launch. The probe boots the game's bottle's CrossOver wineserver and leaves it up for about 3 s. The fallback client runs in that same bottle directory (`build_fallback_game_settings`: `winePrefix` is the bottle's; the probe's `CX_BOTTLE` is the same name). Launch 1 is protected by the engine switch's `kill_previous` (marker crossover -> pin); every relaunch has the marker already on the pin, so the switch returns `prepared(false)` and kills nothing. The RF1 stop (`prepare_left_server_warm`, 87-77) required a healthy probe, an unswitched bottle, a `Prepared` outcome AND a CrossOver selection, so it never ran for a built-in engine. A Wine-Staging client that meets the CrossOver server exits 1 within 0.05 s with `version mismatch 1809/965` (measured by hand with the real binaries on the Steam side, debug steam-fallback-engine-relaunch; NOT re-measured here, the mechanism is the same binaries and the same prefix). AND-gate: probe ran (automatic + Expired/Broken) AND marker already pinned (no switch kill) AND Staging spawned inside the server's remaining life. A different mechanism from RF1's own (a sync-env mismatch on a CrossOver client), the same remedy."
- fix: "gamelib-engine `launch/step.rs`: new `probe_left_server_for_fallback(selection, preflight)`, true when the selection is not CrossOver and the pre-flight found a CrossOver (Healthy | Expired | Broken, i.e. the probe ran); OR-ed with `prepare_left_server_warm` at the single RF1 call site, so the existing `kill_bottle_wineserver(<bin_dir>/wineserver -k, CX_ROOT, WINEPREFIX=bottle)` runs for the fallback too, still under `games_running_in(bottle).is_empty()` and `!bin_dir.is_empty()`. It deliberately does not require `!switched` or a `Prepared` outcome (the DXVK-retry path answers `switched` without a kill, and a DxvkFailed fallthrough on a built-in engine still launches). An override (preflight None) and cx-missing (Missing, empty bin dir) stop nothing. No new spawn, task, timer or exit work: it is the existing in-flight `kill_bottle_wineserver` call (15 s cap), so the Rust shutdown contract is untouched."
- verification: "Rust, desk only. RED at HEAD: crossover_launch_shape 14 passed / 3 failed (0 kills where 1 is owed). GREEN with the fix: 17/17; full `cargo test -p gamelib-engine` 0 failed across lib (218) and every integration binary; 2 hand mutants killed (drop the not-CrossOver condition; narrow to Expired only); `cargo fmt -p gamelib-engine --check` clean (after one `cargo fmt -p gamelib-engine` that touched only the two files below); `cargo clippy -p gamelib-engine --all-targets` finished with no warnings; the lib and shape tests were re-run green after the formatting. NOT live-verified: an automatic fallback needs CrossOver expired or broken, which cannot be arranged without damaging the setup, and the Steam-side hand experiment was not repeated on a legendary/nile/GOG bottle. The claim that the pinned Staging client dies at once against the probe's server rests on that Steam-side experiment (same binaries, same prefix layout), the code reading and these tests; the non-regression arms (healthy CrossOver, override, cx-missing, another game in the bottle) are pinned at the unit level only."
- human_verification: "not applicable: no live arm exists for an automatic fallback; no checkpoint raised"
- commit: 9f3c298b6
- files_changed: [src-tauri/crates/gamelib-engine/src/launch/step.rs, src-tauri/crates/gamelib-engine/tests/crossover_launch_shape.rs]
- app_restart: "The Rust change is compiled into the Tauri shell (gamelib-engine is a dependency of src-tauri); a `pnpm tauri:dev` restart rebuilds and picks it up. No TypeScript changed, so no `pnpm build:sidecar` is needed."

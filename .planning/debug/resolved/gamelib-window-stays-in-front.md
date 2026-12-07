---
status: resolved
trigger: "GameLib's window stays in front of the game window on a CrossOver launch"
created: 2026-12-06
updated: 2026-12-06
related_todo: .planning/todos/pending/2026-11-29-gamelib-window-stays-in-front-of-a-crossover-game-window.md
---

## Current Focus

bug_class: Bohrbug (deterministic: a runner launch never reaches a raise)
hypothesis: H1 — No code path raises the game window for a runner (Epic/GOG/Amazon) launch on a CrossOver bottle. GameLib stays the active app because the launch is started from its UI, and macOS cooperative activation lets the unbundled Wine process's window open behind it. The raiser (osascript System Events `set frontmost`) is the only thing that moves it, and only the Steam bottle monitor and the sideload launch call it.
test: (done) grep every caller of the raiser; read each runner's launch(); compare with the bridge launch log, which does show a raise.
expecting: confirmed — runner launches have no caller.
reasoning_checkpoint:
  hypothesis: "A runner (legendary/gog/nile) launch on macOS never calls the Wine window raiser, so the game's Wine window opens behind GameLib, which stays the active app; GameLib does not re-take focus itself."
  confirming_evidence:
    - "Direct read: the only raiser callers are bottleProcessMonitor.ts:346 and storeManagerCommon/games.ts:206 (sideload); nile/gog/legendary launch() and the Rust funnel have none."
    - "Today's gamelib.log.old shows `raiseWineGameWindow [bridge:219990]: raised (grim dawn.exe ...)` after the bridge first match, and the g3m live check confirmed the window comes forward when that raise runs; the Caravan SandWitch nile launch.log has no raise line of any context."
    - "The only main-window calls in the launch crate are raise_main_window for dialogs and hide_main_window under minimize_on_launch; nothing re-activates GameLib."
  falsification_test: "After the fix, a Caravan SandWitch Play on CrossOver logs `raiseWineGameWindow [nile:...]: raised (<exe> pid=N)` and the game window is frontmost without a Dock click. If the log shows a hit but the window stays behind, the cause is activation refusal, not a missing call, and this hypothesis is wrong."
  fix_rationale: "Add the missing raise at the one place every runner's Wine launch passes (prepare_wine_finish -> arm_deadline), found by the install directory on the process command line (spike 068 z-path forms) rather than by an exe name, because the nile/Epic exe is an Unreal stub whose child owns the window; re-list processes on each attempt so a child that starts later is found."
  blind_spots: "Not run live (needs the operator on macOS + CrossOver and a Play of a runner title). Whether System Events reports the Shipping process as `visible` and raises it is inferred from the bridge raise, not observed for a UE title. The raise ends at the first hit plus one 2.5 s settle re-raise, so it can still pull the game forward if the user switched app within that window (the D-21 design, unchanged). Games that launch by a bare basename (cwd + Game.exe) cannot be matched (spike 068 S4)."
  candidate_causes:
    - "code: no raise call for runner launches (confirmed)"
    - "environment: macOS cooperative activation keeps the unbundled Wine process behind the active app (why a raise is needed at all; not GameLib-specific)"
    - "config: Game Start Window mode `keep` leaves GameLib visible; `every` hides it and the game surfaces by itself (a user-level workaround, not the fix)"
    - "data: the declared exe (fuel.json) is a stub, so an exe-name raise targets the wrong process"
  and_gate: "Yes. The symptom needs (a) no raise call [code], (b) macOS activation protection [environment] and (c) GameLib left visible [config]. Only (a) is GameLib's to change; (b) is the platform and (c) is the user's chosen setting. The fix removes (a) and does not alter (b) or (c)."
next_action: operator live check on macOS + CrossOver (`pnpm tauri:dev`, Play Caravan SandWitch, expect the game window frontmost and a `[Backend]: raiseWineGameWindow [nile:...]: raised (...)` line in gamelib.log). On "done": move .planning/todos/pending/2026-11-29-gamelib-window-stays-in-front-of-a-crossover-game-window.md to completed, archive this session, commit the three files below with --files scoping.

## Symptoms

(Prefilled from the pending todo, found by the 88.3-22 live run of 88-HUMAN-UAT on signed v0.14.0, 2026-11-28, R88F2.)

expected: When a Windows title is launched from Play on the CrossOver engine (macOS), the game's window comes to the front once it appears, without later stealing focus back from the user.
actual: GameLib's own window stays in front of the game's window; the game does not come to the front on its own. Seen on Caravan SandWitch (Amazon via nile, CrossOver 26.3), CrossOver launch 1 of the gate run.
errors: none — window-ordering defect, nothing thrown.
timeline: Observed 2026-11-28 on v0.14.0. Unknown whether it ever worked for runner (Epic/GOG/Amazon) launches. The Steam bridge bottle monitor and the sideload launch do call the raiser.
reproduction: macOS + CrossOver. Launch an Amazon/Epic/GOG Windows title (e.g. Caravan SandWitch) with the CrossOver engine from the game page's Play button; watch which window is frontmost once the game window opens.

## Notes from the todo

- 88-HUMAN-UAT.md withdraws the Wine window raiser from live scoring: callers are the Steam bridge bottle monitor and the sideload launch; Epic, GOG and Amazon launches do not call it (read at 703112588, not re-checked live).
- Candidate fix: give runner-launched Windows titles the same raise the sideload launch gets (`raise_wine_window`, which waits on the shutdown token and has a stop). Must not steal focus back from the user.
- Files named: src-tauri/crates/gamelib-launch/src/raise.rs, src/backend/storeManagers/storeManagerCommon/games.ts.
- Rust conventions apply to any new task/spawn (gamelib-proc, shutdown Registrant, bounded work) — load Skill("gamelib-conventions") before writing Rust.
- Live confirmation needs the operator on macOS + CrossOver; per memory, use `pnpm tauri:dev` (never tauri:dev:run) and restart dev / `pnpm build:sidecar` after backend changes.

## Evidence

- timestamp: 2026-12-06
  checked: every non-test caller of the raiser (`grep raiseWineGameWindow|windowRaiser|launch_window_raise` over src, src-tauri)
  found: exactly two TS call sites — `storeManagers/steam/bottleProcessMonitor.ts:346` (on first match, bridge + bottled Steam) and `storeManagers/storeManagerCommon/games.ts:206` (sideload Wine launch, mac only, `processNames: [basename(executable)]`). `nile/games.ts:396`, `gog/games.ts:668`, `legendary/games.ts:963` `launch()` have no raise call; the Rust funnel (`gamelib-launch/src/funnel/run.rs`) has none either (only a hide-window rule, `minimize_on_launch`).
  implication: a runner-launched Windows title never gets the raise. Matches the UAT note.

- timestamp: 2026-12-06
  checked: ~/Library/Logs/GameLib/gamelib.log.old (today's logs) for raise lines; per-game log of Caravan SandWitch (`games/amzn1...ca9b_nile/launch.log`, 2026-11-29)
  found: today's Grim Dawn bridge launch logs `raiseWineGameWindow [bridge:219990]: raised (grim dawn.exe pid=12260)` two seconds after `launch deadline ... cancelled (first-match)`. The Caravan SandWitch launch log has the nile command and then nothing, and no `raiseWineGameWindow [...]` line exists for any nile/legendary/gog context.
  implication: the raiser works on this Tauri build on macOS for a CrossOver game (so the Wine window order, not GameLib refusing to yield, is what a raise fixes), and no raise ran for the runner launch.

- timestamp: 2026-12-06
  checked: quick 261024-g3m SUMMARY (the raiser's origin)
  found: live-checked PASS on the bridge route only (Avernum 6, `raised (Avernum 6.exe pid=...)`); "Bottled-Steam and sideload routes still not live-checked". System Events names a Wine game's window process by its exe name.
  implication: the sideload raise (the todo's proposed template) has itself never been live-verified; cannot be treated as proven for runner launches.

- timestamp: 2026-12-06
  checked: does GameLib itself take focus back during a launch?
  found: the only `raise_main_window()` calls in gamelib-launch are for dialogs (prepare/dialogs.rs, wine_begin.rs, error_handler.rs). The funnel's only window action on Play is `hide_main_window()` when `minimize_on_launch` is set. GameLib does not re-activate itself on a plain launch.
  implication: GameLib's window is "in front" only because it never gave up being the active app; the game's Wine process cannot activate itself past it (macOS cooperative activation). This is GameLib's to fix because GameLib launched the process. It is not a Wine bug.

- timestamp: 2026-12-06
  checked: Caravan SandWitch install on this machine (`~/Games/GameLib/Caravan SandWitch`)
  found: fuel.json `Main.Command` is `CaravanSandWitch.exe`, an Unreal Engine stub. The shipping binary is `CaravanSandWitch/Binaries/Win64/CaravanSandWitch-Win64-Shipping.exe`; `Engine/Binaries/Win64` also has `EpicWebHelper.exe` and `CrashReportClient.exe`. nile's installed.json carries no executable.
  implication: a name-based raise using the runner's declared exe (the sideload recipe) would target the stub and miss the window, so exe-name resolution per runner is not a sufficient fix for the title in the report. Matching on the game's install directory (any process under it) is.

- timestamp: 2026-12-06
  checked: `ps -axo pid,ppid,pgid,command` on this machine (a Wine Staging process set from another session is running)
  found: Wine children show Windows-form command lines (`C:\windows\system32\services.exe`) and each has its own pgid with ppid 1.
  implication: process-group tracking cannot find a Wine game's window process; command-line matching on the install directory (spike 068 `z-path`) is the proven signal.

- timestamp: 2026-12-06
  checked: existing non-Steam first-match watch (`gamelib-engine/src/launch/watch.rs`, armed by `arm_engine_launch_deadline` from `gamelib-launch/src/prepare/wine_finish.rs:343` for every bottle-backed (CrossOver) launch of any runner, sideload included)
  found: it already derives the install-dir command-line prefixes (unix, `Z:`, `Y:`, `C:` forms) and polls `ps` every 1.5 s until a match, then cancels the launch deadline (`first-match`). It ends with `WatchEnd::FirstMatch { pid }` and nothing else listens to it.
  implication: this is the runner-agnostic "the game process exists" moment, equivalent to the bottle monitor's `onFirstMatch` that already drives the bridge raise.

- timestamp: 2026-12-06
  checked: the fix, by test (cargo, gamelib-launch)
  found: `tests/install_window_raise.rs` (7 tests) and two `raise.rs` unit tests pass. They replay an Unreal stub (`CaravanSandWitch.exe`, Y: form) followed 1.5 s later by its `-Win64-Shipping.exe` child (Z: form): attempt 1 targets only the stub and misses, attempt 2 re-lists and targets both and hits, one settle re-raise follows 2.5 s later; a line outside the install folder, a longer-named folder and an editor with a file path are never targeted; twelve misses give one warning; a game that never shows ends at the 185 s cap; the shutdown token ends the wait with no log; it is a no-op off macOS and for a path with no usable form; `arm_deadline` starts it for legendary/gog/nile with an install path and for no other runner.
  implication: the mechanism and its wiring are verified at the seam (scripted `ps`/`osascript`, paused clock). Whether System Events raises the real Shipping process is not verified; that is the live check.

- timestamp: 2026-12-06
  checked: mutation at the fix site, then regression
  found: removing `Runner::Nile` from the runner set in `arm_deadline` makes `the_deadline_arm_starts_the_raise_for_runner_launches_only` fail ("Nile install path true: left false, right true"); restored, it passes. The whole gamelib-launch suite (lib 259, golden_window_raise 7, all other binaries) is green; `cargo clippy -p gamelib-launch --all-targets` is clean; rustfmt --check clean on the three files.
  implication: the wiring test bites; the existing raiser replay (golden/window_raise) is unchanged, so the TS-ported raiser keeps its behavior.

## Eliminated

- hypothesis: "Give runner launches the sideload recipe: raise by `processNames: [basename(executable)]` from TS in each runner's launch()."
  evidence: nile's installed.json has no executable and fuel.json names the Unreal stub `CaravanSandWitch.exe`, whose window-less process is not the one System Events lists with a window; the Shipping child owns the window. GOG and Epic resolve their exe three different ways. An exe-name raise would miss the title in the report and be three call sites, so it was not built.
  timestamp: 2026-12-06

- hypothesis: "Track the game's process group (the Rust registry already holds a leader pid) and raise its members."
  evidence: `ps` on this machine shows Wine children with ppid 1 and a pgid equal to their own pid (services.exe, explorer.exe, ...); the group of the spawned runner does not contain them.
  timestamp: 2026-12-06

- hypothesis: "GameLib re-takes focus after the game window opens (so the fix is to stop GameLib stealing it)."
  evidence: the only `raise_main_window` calls in gamelib-launch are for dialogs; no code activates the main window on a plain launch or on a status update.
  timestamp: 2026-12-06

## Resolution

root_cause: A runner (legendary / gog / nile) launch of a Windows title on macOS never calls the Wine window raiser. GameLib stays the active app after the Play click and macOS keeps the unbundled Wine process from activating past it, so the game's window opens behind GameLib. The raiser has two callers (the Steam bottle monitor and the sideload launch) and none on the runner path. Contributing, not GameLib's to change: macOS activation protection, and the Game Start Window mode `keep` that leaves GameLib visible.
fix: `start_install_raise` in gamelib-launch `raise.rs`, started from `CtxPrepareDeps::arm_deadline` (the one call every runner Wine launch passes, after prerequisite installers) for legendary / gog / nile on macOS. It waits for the first process whose command line is under the install folder and names an `.exe`, then makes the raiser's bounded attempts (12 x 1.5 s, first hit + one 2.5 s settle re-raise) over a fresh `ps` listing each attempt, so an Unreal stub's window-owning child is found.
verification:
  target_test: { result: pass, detail: "tests/install_window_raise.rs 7/7, raise.rs unit tests (game_targets x2) pass" }
  mutation_check: { result: pass, reason_if_skipped: "no Rust mutation tool is configured (Stryker is JS-only), so the mutant was seeded by hand", mutant_killed: "removing Runner::Nile from the arm_deadline runner set fails the wiring test" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: false, detail: "additive; the only edits to existing code thread a log Prefix through try_raise/log_warning and share the argv builder, both pinned by the unchanged golden replay" }
  adjacent_tests: { result: pass, suites_run: ["cargo test -p gamelib-launch (all binaries)", "golden_window_raise", "cargo clippy -p gamelib-launch --all-targets"] }
  revert_and_reconfirm: { result: partial, bug_returned_on_revert: "automated only: the wiring mutant reverts the behavior for nile", fixed_on_reapply: true, live: "pending the operator" }
  guardrail_verdict: accepted
  live_check: pass — operator 2026-12-06, Caravan SandWitch (nile, CrossOver 26.3) launched and came to the front; gamelib.log 10:44:38 `raiseWineGameWindow [nile:...]: raised (CaravanSandWitch-Win64-Shipping.exe pid=76362)`. First attempt was blocked by a stale UAT before/after-launch script path in the game config (unrelated; operator cleared it). Code commit 481eab37b.
files_changed:
  - src-tauri/crates/gamelib-launch/src/raise.rs
  - src-tauri/crates/gamelib-launch/src/prepare/deps.rs
  - src-tauri/crates/gamelib-launch/tests/install_window_raise.rs

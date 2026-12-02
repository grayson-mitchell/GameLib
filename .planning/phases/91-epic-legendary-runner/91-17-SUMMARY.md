---
phase: 91-epic-legendary-runner
plan: 17
subsystem: testing
tags: [legendary, epic, rust, eos-overlay, golden-eos, scripted-runner, stub-binary, settings-seam, d-07, d-28]

requires:
  - phase: 91-14
    provides: the install ProgressSink and the flows replay rig the overlay's -y install reuses
  - phase: 91-10
    provides: golden/eos (53 cases, three platforms) and the eos transcripts
  - phase: 91-16
    provides: the scripted-runner replay pattern with a deltas file and a seed copy
provides:
  - "gamelib-legendary/src/eos.rs: the eight EOS overlay operations (status, latest_version, update_info, install, remove, enable, disable, is_enabled), the two in-sink probe aborts and the Linux-only prefix lookup"
  - "ops legendary_eos_status, _latest_version, _update_info, _install, _remove, _enable, _disable, _is_enabled (CLI_ONLY_OPS; their native channels are 91.1, D-22)"
  - "LegendaryRunner::abort_run (default: gamelib_launch run_abort over the shared abort table) and ScriptedRunner's override"
  - "GameSettingsSource / GameWineSettings / NoGameSettings and LegendaryCtx::game_settings and with_game_settings: the Tauri-free per-game settings seam the 91.1 shell fills (D-24), plus testing::ScriptedGameSettings"
  - "ProgressState::set_current_download_size (the TS setCurrentDownloadSize)"
  - "tests/golden_eos.rs (all 53 golden/eos cases), golden/eos/deltas.json (three deltas), tests/eos_stub.rs (4 tests against the stub binary)"
  - "six todos with the three triage keys"
affects: [91-18, 91-19, 91.1]

actuals:
  tokens: 23000
  tasks: 2
  commits: 2
plan_head_before: b43a6b70228c8ec84c330fc8cb1af51b52d28a68
plan_head_after: 9760ebac6af2055f2df3ebd04fa1ccaf30fc340c

tech-stack:
  added: []
  patterns:
    - "an output handler that ends the run it watches calls the runner seam's abort_run (production: run_abort over the launch abort table; scripted: the delivering run's flag), so one sink is correct in production and in a replay"
    - "a state the TS kept on a game object (the overlay's current download size) is a ProgressState entry in the context, set between the probe and the install run and read back by the test through the wrapped runner"
    - "the Linux prefix lookup asks a context seam instead of a settings reader: unavailable by default, a fixed <op>:settings-unavailable, filled by the shell"
    - "a destructive op takes the raw JSON value of its confirmation and compares it with boolean true; the wire struct holds Option<Value>, never a bool, so a malformed value reaches the gate rather than a decode error"

key-files:
  created:
    - src-tauri/crates/gamelib-legendary/src/eos.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_eos.rs
    - src-tauri/crates/gamelib-legendary/tests/eos_stub.rs
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/deltas.json
    - .planning/todos/pending/2026-12-02-legendary-eos-declined-prefix-is-silent-and-a-game-without-a-wine-version-throws.md
    - .planning/todos/pending/2026-12-02-legendary-eos-install-keeps-two-download-sizes-in-one-field.md
    - .planning/todos/pending/2026-12-02-legendary-eos-overlay-has-no-game-info-so-every-progress-line-logs-an-error.md
    - .planning/todos/pending/2026-12-02-legendary-eos-enabled-probe-is-a-per-chunk-substring-test.md
    - .planning/todos/pending/2026-12-02-legendary-eos-install-with-no-size-line-sends-no-progress-and-a-failed-install-still-ends-done.md
    - .planning/todos/pending/2026-12-02-legendary-eos-latest-version-reads-the-version-file-whether-or-not-the-overlay-is-installed.md
  modified:
    - src-tauri/crates/gamelib-legendary/src/lib.rs
    - src-tauri/crates/gamelib-legendary/src/ctx.rs
    - src-tauri/crates/gamelib-legendary/src/runner.rs
    - src-tauri/crates/gamelib-legendary/src/testing.rs
    - src-tauri/crates/gamelib-legendary/src/parse/progress.rs
    - src-tauri/crates/gamelib-legendary/tests/scaffold.rs

key-decisions:
  - "The probe sinks end their run through LegendaryRunner::abort_run, not a direct run_abort call: the production default is gamelib_launch's run_abort, and ScriptedRunner overrides it, so the same sink is replayed. The key link the plan names (run_abort from inside the probe sink) holds through the seam"
  - "GameSettingsSource answers GameWineSettings { wine_prefix: Option<String>, proton: Option<bool> }: proton None means the game has no wineVersion (the TS TypeError, the op answers <op>:failed), so the three TS outcomes (valid, declined, throws) survive the seam"
  - "legendary_eos_remove takes [{ confirmed }, host] with confirmed as Option<Value> and refuses anything but Value::Bool(true); a malformed argument (an extra key) is <op>:bad-args before any run"
  - "legendary_eos_install answers the -y run's error text or null, the TS return value, and a cancelled or failed install still ends done (copied quirk, todo)"
  - "The golden replay compares the bus progressUpdate-<app> entries as legendaryProgress frames and does not expect the bus gameStatusUpdate, as the flows replay does (delta eos-bus-events-are-sidecar-frames); the replay checks the golden's bus statuses equal the renderer's so the delta is sound"
  - "golden/eos/deltas.json is new (the TS harness skips it when it counts cases); the replay lists cases by the eos-- prefix so it is never read as one"
  - "The floor constant is 53, the MANIFEST count (the plan asks for at least 28), as 91-10 set it"

patterns-established:
  - "Pattern: mutation checks beyond planted goldens: the probe's abort removed (all install replays fail), the remove gate loosened to presence, the proton pfx dropped and the user.reg test dropped (each fails the corpus replay)"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "golden/eos replays in Rust: the eight operations equal the TS on macOS, Windows and Linux for all 53 recorded cases, with the constants verbatim (98bc04bc842e4906993fd6d6644ffb8d, <toolsPath>/eos_overlay, overlay_version.json, overlay_install.json): the result or the thrown answer, every runner call (argv, env, abort id, log message prefix, observes), each run's abort flag and error, the ids aborted, the renderer's messages, the sidecar frames, the log lines, the library state and the overlay's size"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/golden_eos.rs ('golden eos: compared 53 floor 53'; 15 planted mismatches on the tracer, 14 on the other branches)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The two observer probes end their run from inside the sink as the TS: the install size probe on the first Download size line (the size in bytes onto the overlay's progress state before the -y run), the enabled probe on the chunk holding Overlay enabled (enabled is whether that chunk holds Yes); both runs observe"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "golden_eos.rs#the_tracer_install_runs_the_probe_aborted_from_its_sink_then_the_install (one abort with the overlay app name, none before the probe and one before the -y run; results [(true, None), (false, None)]); removing the abort_probe call fails every install replay"
        status: pass
      - kind: integration
        ref: "tests/eos_stub.rs#the_size_probe_is_ended_from_its_sink_and_the_install_follows (a held stub that printed the Download size line is gone, the -y install follows and is ended by the abort id, gameStatusUpdate installing then done, size 247 after the run's own line) and #the_enabled_probe_reads_yes_and_no_from_the_real_output"
        status: pass
    human_judgment: false
  - id: D3
    description: "T-91-39: legendary_eos_remove runs a process only for the JSON literal true; 'true', 1, null, false, an object and an absent confirmation each answer false with a warning and spawn nothing"
    requirement: STO-01
    verification:
      - kind: integration
        ref: "tests/eos_stub.rs#remove_runs_a_process_only_for_the_literal_true (spawn_count 0 after each refusal, 1 after true, argv eos-overlay remove -y); golden_eos.rs refusals (string true, 1, object, undefined, false); loosening the gate to presence fails the corpus replay"
        status: pass
    human_judgment: false
  - id: D4
    description: "D-07: the Wine prefix is looked up only on Linux, for a named app, through the GameSettingsSource seam (proton adds pfx; a folder without user.reg declines; macOS and Windows run prefix-less; the seam's default answers the fixed <op>:settings-unavailable)"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "golden_eos.rs (the Linux enable, disable and is-enabled cases: valid wine prefix, proton pfx, invalid prefix, no app name, a game without settings); dropping the pfx join or the user.reg test fails the corpus replay"
        status: pass
      - kind: integration
        ref: "tests/eos_stub.rs#the_linux_prefix_comes_through_the_settings_seam (default seam: settings-unavailable and no spawn; valid prefix and proton pfx reach the argv; an empty folder answers false and spawns nothing)"
        status: pass
    human_judgment: false
  - id: D5
    description: "D-28: no test or CI step runs a real eos-overlay install, remove, enable or disable; the Windows and Linux enable and disable command goldens replay through the scripted runner and tests/eos_stub.rs runs the probes and the remove gate against the stub binary only"
    requirement: STO-01
    verification:
      - kind: integration
        ref: "grep over golden_eos.rs and eos_stub.rs finds no spawn of a real legendary: the rigs set altLegendaryBin to the stub or the scripted runner; cargo test -p gamelib-legendary --features harness (all suites ok)"
        status: pass
    human_judgment: false
  - id: D6
    description: "The copied quirks are filed as todos with the three triage keys"
    verification:
      - kind: unit
        ref: ".planning/todos/todo-frontmatter-gate.py via pnpm planning-gates (12/12)"
        status: pass
    human_judgment: false
  - id: D7
    description: "A real eos-overlay install, remove, enable or disable, the real Windows registry lines and Linux Vulkan-layer lines of eos-overlay info, the Linux legendarySetup pre-launch sequence and the Wine launch argv and env with the overlay on, and the shell's implementation of the settings seam over the 91.1 settings merge are not exercised here"
    verification: []
    human_judgment: true
    rationale: "The goldens' Windows and Linux info lines are synthetic (91-10 D3) and CI never runs the real overlay (D-28). The launch goldens and the shell's seam implementation are 91.1, and the real-machine facts belong to the Phase 99 Windows and Linux live checks."

duration: "about 10 min of measured clock after the plan-start ledger (05:31Z to the last task commit 05:39Z), plus the reading and design before it"
completed: 2026-12-02
status: complete
---

# Phase 91 Plan 17: The EOS overlay as eight Rust ops, replaying golden/eos on three platforms Summary

The EOS overlay's eight operations are Rust crate ops in `gamelib-legendary::eos`, replaying all 53 `golden/eos` cases on macOS, Windows and Linux, with the two probes ending themselves from inside their output sink, a remove that runs only for the literal `true`, and the Linux Wine prefix read through a Tauri-free settings seam the 91.1 shell fills.

## Accomplishments

- Tracer: `legendary_eos_install` on macOS equals its golden case end to end: the size probe (observed, no `-y`) is ended from its sink on the `Download size:` line, the size in bytes is set on the overlay's progress state, the `-y` install runs through the 91-14 `ProgressSink` (so its progress reaches the renderer and the stall watchdog's `legendaryProgress` frame), and `gameStatusUpdate` goes `installing` (or `updating`) then `done`. The tracer test asserts exactly one abort with the overlay app name, recorded before the `-y` run began. The tracer's `<verify>` was re-run end to end before expansion (tracer verified end-to-end, expanding).
- The other seven operations: `status` (a not-default location warns), `latest_version` (one `status` refresh when the file is missing and the overlay is installed), `update_info`, `remove`, `enable`, `disable` and `is_enabled` (the enabled-probe sink), with the prefix lookup: Linux only, for a named app, through the seam; proton adds `pfx`; a folder without `user.reg` (or a path that is not rooted) declines silently as the TS does.
- Replay: `golden_eos.rs` runs all 53 cases at a floor constant (53) with the platform the case names set on the ctx, the case's seed copied into a fake profile, its files written, its settings put behind a scripted seam, and compares the result (or the thrown answer as `<op>:failed`), the runner calls, each run's answer, the aborted ids, the renderer messages, the sidecar frames, the logs (no path in a line), the library state and the overlay's size. 29 planted mismatches across the tracer and 14 other branches each fail the replay, and four source mutations (the probe's abort, the remove gate, the proton `pfx` join, the `user.reg` test) fail the corpus replay.
- `tests/eos_stub.rs` against the stub binary: the size probe over a held stub (the probe's pid is gone, the install follows, `installing` then `done`, size 247 after the run's own line), the enabled probe over `eos-info-enabled-yes` and `-no`, the Linux seam on a real process (default seam answers `settings-unavailable` and spawns nothing; a valid prefix and a proton `pfx` reach the argv; an empty folder answers false and spawns nothing), and remove called with `true`, `"true"`, `1`, `null`, `false`, an object and nothing (only `true` reaches a process).
- Six todos for the copied quirks (91-10's candidates 1 to 8), each with `severity`, `platform` and `ready`.

## Task Commits

1. Task 1 (tracer): `90d5aedcf` feat(91-17): tracer, legendary_eos_install runs the size probe aborted from its sink then the -y install, equal to golden/eos
2. Task 2: `9760ebac6` feat(91-17): the other seven EOS overlay ops on three platforms, the literal-true remove gate, and the stub tests

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The scaffold test pins the op list**
- **Found during:** Task 1 (full `cargo test -p gamelib-legendary`)
- **Issue:** `tests/scaffold.rs` asserts `CLI_ONLY_OPS` exactly; the new ops made it fail (the plan names this acceptance check).
- **Fix:** `legendary_eos_install` in Task 1, the other seven in Task 2, in sorted place between `legendary_egl_sync` and `legendary_force_uninstall`.
- **Files modified:** src-tauri/crates/gamelib-legendary/tests/scaffold.rs
- **Commits:** 90d5aedcf, 9760ebac6

**2. [Rule 3 - Blocking] The abort from a sink needed a seam on the runner trait**
- **Found during:** Task 1 (design)
- **Issue:** the plan asks the probe to call `run_abort(<launch ctx>, <app>)` and the scripted runner to honour it, but the scripted runner never registers in the launch abort table, so a direct `run_abort` would end nothing in a replay.
- **Fix:** `LegendaryRunner::abort_run(&self, launch, id)` with the production default `run_abort`, overridden by `ScriptedRunner` (it ends the delivering run and notes the id). The sinks call it; the key link holds through the seam (`run_abort` is named in `eos.rs`'s docs and is the default's body in `runner.rs`).
- **Files modified:** src-tauri/crates/gamelib-legendary/src/runner.rs, src/testing.rs
- **Commit:** 90d5aedcf

### Additions beyond the plan's file list

- `src/runner.rs`, `src/parse/progress.rs` (the `set_current_download_size` setter the overlay's install needs) and `golden/eos/deltas.json` (the three differences, in the shape of the other slices' delta files); the plan listed `lib.rs`, `ctx.rs`, `eos.rs` and `testing.rs`. `tests/scaffold.rs` is the pinned op list the plan's acceptance names.

## Auth gates

None.

## Known Stubs

None.

## Issues Encountered

- `legendary_launch_options` still answers `install-info-not-cached` for an uncached title (open since 91-13, 91-14 and 91-16): 91-17's plan does not cover it, so it is left as it was. It remains an open item for whoever ports the launch flow (91.1) or for 91-18's plan if it lists it.
- The TS oracle for `golden/eos` does not mirror `deltas.json` (like `golden/move`); the three deltas are written by hand and `deltas_names_the_three_differences` pins their keys.
- The stub test for the `-y` install ends the second held run by its abort id (the renderer's cancel), because the same stub case answers both runs of the op; it waits for the install's own `Download size:` line to reach the progress state first, so the end is not racing the first chunks.
- Pre-existing and out of scope, as logged in `deferred-items.md`: `cargo fmt --check` over the whole workspace and the generated `ipc_contract.rs`, the shell's clippy debt, and the two failing Jest suites (`iconGeometry.oracle.test.ts`, `valveClient.test.ts`). `cargo fmt --check -p gamelib-legendary` and `cargo clippy -p gamelib-legendary --all-targets --features harness -- -D warnings` are clean; `cargo check --workspace --all-targets` builds.

## Deferred Issues

None from this plan.

## Threat Flags

None. T-91-38 and T-91-39 are mitigated and tested: no test runs a real overlay command (the scripted runner and the stub only), and the confirmation gate compares the raw JSON value with boolean `true` (golden refusals and the stub test with `"true"`, `1`, `null`). T-91-SC: no package was installed.

## Next Phase Readiness

- 91-18 (golden/extra replay) is independent of this plan.
- 91.1 wires the native channels for the eight `legendary_eos_*` ops (D-22), implements `GameSettingsSource` over the settings merge in the shell (`LegendaryCtx::with_game_settings`), and covers the Linux `legendarySetup` pre-launch sequence and the Wine launch argv and env with the overlay on (launch goldens, D-28).

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-legendary/src/eos.rs
- FOUND: src-tauri/crates/gamelib-legendary/tests/golden_eos.rs
- FOUND: src-tauri/crates/gamelib-legendary/tests/eos_stub.rs
- FOUND: src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/deltas.json
- FOUND: 90d5aedcf, 9760ebac6 (ancestors of HEAD)
- Acceptance: `grep -c 98bc04bc842e4906993fd6d6644ffb8d eos.rs` is at least 1; compared 53 floor 53 (the plan asks for at least 28); `CLI_ONLY_OPS` holds the eight `legendary_eos_*` ops, sorted (scaffold test); the remove stub test shows a run only for the JSON literal `true`; the tracer replay asserts exactly one abort with the overlay app name before the `-y` run.
- Plan verification: `cargo test -p gamelib-legendary --features harness` (every suite ok), clippy and `cargo fmt --check -p gamelib-legendary` clean, `pnpm planning-gates` 12/12, `eos.oracle.test.ts` and `legendaryFixtureRedaction.test.ts` still pass with the new deltas file.

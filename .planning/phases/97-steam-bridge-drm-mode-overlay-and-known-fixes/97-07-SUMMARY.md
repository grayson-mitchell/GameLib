---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
plan: 07
subsystem: steam-launch
tags: [steam-bridge, known-fixes, golden, rust, gamelib-steambridge, head, winetricks, gamemaker, dll-overrides]

requires:
  - phase: 97-02
    provides: the known_fixes golden family (50 cases, floor 50) this plan replays, and the bridge-known-fix gate tag
  - phase: 97-05
    provides: the head module (head::wine_log) this plan's modules sit beside
  - phase: 88
    provides: gamelib-knownfix (reader, registry, launch overrides, overlay env) and gamelib-wine (run_wine_command, winetricks install) the applier is built over
provides:
  - "head::known_fixes::{apply, shim_feature_cfg_lines, launch_command_parts, apply_dll_overrides, with_user_game_env, detect_gamemaker_d3d11_runner, settings_value, BRIDGE_BOTTLE_DLL_OVERRIDES, GameMakerSignals}: the bridge's per-game known-fix applier in Rust, dark (D-13)"
  - "head::ports::{KnownFixPorts, WineRun}: the head's first effect port (97-08 to 97-10 extend ports.rs)"
  - "head::prod::ProdKnownFixPorts: the production fill over gamelib-wine, the gamelib-knownfix ops and the in-process PE scan, no new spawn path"
  - "tests/head_ports (ReplayKnownFixPorts, ReplayLog, WineScript): the scripted head ports"
  - "tests/golden_known_fixes.rs: the known_fixes replay, KNOWN_FIXES_FLOOR 50, with named tests for T-97-14, T-97-15, T-97-16 and the precedence rules"
affects: [97-10, 97.3]

actuals:
  tokens: 23000
  tasks: 2
  commits: 2
plan_head_before: 05759320a5fd8fd965c3455cb9a185a4f551177c
plan_head_after: 19cb9083a73cee8312ff4be0759954f793437910

tech-stack:
  added: []
  patterns:
    - "an effect port whose methods are the recorded channels (owned arguments, BoxFuture), so a replay asserts each call against the recording and a production fill is a thin hand-off to the owning crate"
    - "a named-delta table in a golden replay: the Rust line a recorded line becomes (path-free wording), applied to the recording and never to the Rust output"
    - "settings_value: the TypeScript-shaped settings object built from GameSettingsView (which has no Serialize), non-default members only, so it decodes back to the same view"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/src/head/known_fixes.rs
    - src-tauri/crates/gamelib-steambridge/src/head/ports.rs
    - src-tauri/crates/gamelib-steambridge/src/head/prod.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_known_fixes.rs
    - src-tauri/crates/gamelib-steambridge/tests/head_ports/mod.rs
  modified:
    - src-tauri/crates/gamelib-steambridge/src/head/mod.rs

key-decisions:
  - "The applier takes the KnownFixCtx for logging as well as for reading the fix layers: apply_dll_overrides and detect_gamemaker_d3d11_runner take it too (the plan listed them without it), because every line goes through fix.engine.log and a port carries no log"
  - "Tier-1 envVariables and shimFeatures are walked key-sorted, not in the file's order: the reader hands a fix on as a serde_json::Value (preserve_order is off workspace-wide). The replay names the two cases whose recorded order differs and compares the tier-1 span sorted"
  - "The DLL-override write is `reg add ... /t REG_SZ /d \"\" /f` as the recording holds it, not the `/d native` the plan's context paragraph names"
  - "The production fill calls gamelib_knownfix::dispatch for the registry and overlay ops, so each holds its own knownfix shutdown registrant and the shutdown race; the wine commands carry a child of the app's shutdown token"

patterns-established:
  - "a log line names an app id, a fix key or a fixed word and never a path: the GameMaker detector's lines and the PE scan's failure line omit the exe path the TypeScript printed"

requirements-completed: [STM-05]

coverage:
  - id: D1
    description: "A bundled known fix reaches the launch settings through the Rust applier: Mining Mechs (1603180) answers CX_GRAPHICS_BACKEND=dxvk once, logs the recorded env line, and the GameMaker tree is never scanned"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steambridge --test golden_known_fixes the_bundled_mining_mechs_fix_reaches_the_launch_settings"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every known-fix tier and table applies per game in Rust and matches its recording: tier-1 env, winetricks verbs, runInPrefix, tier-2 registry and dllOverrides, GStreamer overlay env, the GameMaker default, shim cfg lines (HOARD 63000), launch args and the contained exe override, the 3410180 nvapi64 override and the per-game env"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steambridge --test golden_known_fixes every_known_fixes_case_replays_through_the_rust_applier (50 of 50, floor 50)"
        status: pass
      - kind: integration
        ref: "golden_known_fixes the_bundled_hoard_profile_answers_its_shim_feature_line, the_user_env_beats_tier_one_and_the_gamemaker_default, a_failing_fix_step_logs_and_the_launch_continues"
        status: pass
    human_judgment: false
  - id: D3
    description: "The threat mitigations hold: a runInPrefix entry outside the install root is refused (lexically, and by real path when it exists), a fix env naming CX_BOTTLE cannot redirect the bottle, and the remote layer's tier 2 is ignored"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "golden_known_fixes a_run_in_prefix_entry_outside_the_install_root_is_refused, a_fix_env_naming_cx_bottle_cannot_redirect_the_bottle, the_remote_layers_tier_two_is_ignored; head::known_fixes::tests::a_link_inside_the_install_root_cannot_lead_out_of_it"
        status: pass
    human_judgment: false
  - id: D4
    description: "ProdKnownFixPorts runs every wine command and winetricks verb through gamelib-wine as a Helper spawn and reaches the registry and overlay ops through gamelib_knownfix::dispatch; nothing in this plan exercises it against a live wine (it is dark until the 97.3 cutover)"
    requirement: STM-05
    verification: []
    human_judgment: true
    rationale: "The production fill is a thin hand-off compiled and clippy-clean but replayed only through the scripted port; its first live caller is head::run (97-10) at the 97.3 cutover, where the live gate holds it"

duration: 35min
completed: 2026-12-13
status: complete
---

# Phase 97 Plan 07: Bridge known fixes in Rust Summary

**The bridge's per-game known-fix applier ported to Rust, dark: tier-1 env, winetricks verbs, runInPrefix, the tier-2 registry and DLL overrides, the GStreamer overlay env and the GameMaker D3D11 default compose onto the bridge bottle settings, and all 50 recorded known_fixes cases replay through it, the bundled Mining Mechs and HOARD fixes included.**

## Performance

- **Duration:** about 35 min
- **Completed:** 2026-12-13
- **Tasks:** 2 (a tracer and an expansion)
- **Files modified:** 6 (5 created, 1 modified)

## Accomplishments

- `head::known_fixes::apply` follows the TypeScript order (registry and dllOverrides, winetricks, runInPrefix, tier-1 env, overlay env, GameMaker default) and never fails: each step that errs logs one line and the launch keeps the settings it had.
- `head::ports::KnownFixPorts` holds exactly the applier's effects (a wine command, a winetricks install, the registry step, the overlay env, a PE import scan, a status frame, a process-env read). `ProdKnownFixPorts` fills it over gamelib-wine and gamelib-knownfix with no new spawn path.
- The whole `known_fixes` family replays at its floor (50 of 50): answers, wine commands, Rust calls, status frames and log lines, with four named deltas (below).
- SC2's bundled-fix proof holds in Rust for Mining Mechs (1603180: one `CX_GRAPHICS_BACKEND=dxvk`, the tier-1 pin checked before any scan) and HOARD (63000: `fix.wgl.hideExtensions=WGL_ARB_create_context*`).
- T-97-14, T-97-15 and T-97-16 each have a named replay test; T-97-14 also has a unit test for a link inside the install root.

## Task Commits

1. **Task 1: Tracer, the bundled Mining Mechs fix end to end** - `6ebd8e897f` (feat)
2. **Task 2: Every tier and table** - `19cb9083a7` (feat)

Task 1's commit holds the whole `apply` path (it needs the winetricks, runInPrefix, overlay and GameMaker steps to be a real applier) and the tracer replay; Task 2 adds the four standalone functions and the rest of the replay.

## Files Created/Modified

- `src-tauri/crates/gamelib-steambridge/src/head/known_fixes.rs` - the applier and its tables
- `src-tauri/crates/gamelib-steambridge/src/head/ports.rs` - `KnownFixPorts`, `WineRun`
- `src-tauri/crates/gamelib-steambridge/src/head/prod.rs` - `ProdKnownFixPorts`
- `src-tauri/crates/gamelib-steambridge/src/head/mod.rs` - the three modules and their doc
- `src-tauri/crates/gamelib-steambridge/tests/golden_known_fixes.rs` - the replay and the named tests
- `src-tauri/crates/gamelib-steambridge/tests/head_ports/mod.rs` - the scripted ports

## Decisions Made

See `key-decisions` above. One more, for the record: the GameMaker byte probe reads the exe in 1 MiB chunks with the last 43 bytes carried over (a probe straddling two reads is found), rather than reading the whole exe into memory as the TypeScript did; the 512 MiB cap is kept.

## Deviations from Plan

### Named deltas from the TypeScript (each in the module doc of `head::known_fixes`, the first two also in the replay's header)

1. **Tier-1 order.** The reader hands a fix on as a `serde_json::Value`, whose objects iterate key-sorted, so tier-1 `envVariables` entries (and their warnings, and the env line's tier-1 items) come out sorted where the TypeScript walked the file's own order. Distinct keys are independent in the wine environment. `tier1-env-is-appended-after-the-user-env` and `tier1-env-value-shapes` are the two recorded cases that differ; the replay compares their tier-1 span and log lines sorted. This is the same order `gamelib-launch`'s `known_fix_env` has always had.
2. **Path-free lines (T-28-04).** The PE scan's failure line omits the exe path; an `exeOverride` is named by the fix file's relative spelling; "could not be verified" carries the OS error's text (`golden/launch_overrides/deltas.json`). The replay turns each recorded line into the line Rust writes, never the reverse.
3. **Non-list fix values.** A `winetricks` or `runInPrefix` value that is not a list runs nothing (the TypeScript threw and dropped every other fix step of the launch), and a `runInPrefix` entry that is not a string is skipped with a warning (it threw before). No recorded case covers either.
4. **Real-path containment (T-97-14).** The plan asked for realpath containment "as `resolve_exe_override`"; the recorded `runInPrefix` entries do not exist on disk, so an entry is contained lexically, and also by real path when it exists (a link inside the install root cannot lead out of it).

### Plan reading, not behaviour

- **[Rule 1 - Plan inconsistency] DLL-override value.** The plan's context says `/d native`; the TypeScript and the recording write `/d "" ` (the disabled override, `Overlooting` nvapi64). Followed the recording.
- **Signatures.** `apply_dll_overrides` and `detect_gamemaker_d3d11_runner` take the `KnownFixCtx` as well (the plan's signatures omit it) because their warnings go through the engine log.
- **Acceptance criterion arithmetic.** Task 1's `grep -c "pub async fn apply"` is 1 and passed at Task 1's commit; after Task 2 it is 2, because `pub async fn apply_dll_overrides` also matches the pattern. Task 2's own criteria (5, at least 1, at least 2) pass.
- **No Cargo change.** The replay's log capture is the test module's own `EngineLog` (`ReplayLog`) rather than gamelib-engine's `testing` feature, so `Cargo.toml` is untouched.

**Total deviations:** 4 named deltas, 4 plan readings, 0 auto-fixed bugs. **Impact:** none on the replayed behaviour; every recorded case passes at its floor.

## Known Stubs

None.

## Threat Flags

None. The production fill adds no endpoint, auth path or schema; every wine command and winetricks verb goes through gamelib-wine as a `SpawnClass::Helper` spawn, and each known-fix op holds its own `knownfix` shutdown registrant (T-97-17). The head's own registrant is 97-11's test.

## Carry-forward for 97-10

`head::run` builds the `KnownFixCtx` provider and the `Frontend` the fill needs, and calls `apply` with `install_root` and `exe`. Nothing in this plan calls the applier live (D-13).

## Self-Check: PASSED

- Created files exist: `head/ports.rs`, `head/known_fixes.rs`, `head/prod.rs`, `tests/golden_known_fixes.rs`, `tests/head_ports/mod.rs` (FOUND).
- Commits are ancestors of HEAD: `6ebd8e897f`, `19cb9083a7` (FOUND).
- Plan verification: `golden_known_fixes` 8 of 8 (50 of 50 cases, floor 50), `head::` unit tests 13 of 13, `gamelib-knownfix` tests all pass, `gate_tags` 13 of 13, clippy `-D warnings` clean, `cargo fmt --check` clean.

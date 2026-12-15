---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
plan: 09
subsystem: steam-launch
tags: [steam-bridge, engine-selection, bottle-settings, runner-registry, golden, rust, gamelib-steambridge, head]

requires:
  - phase: 97-01
    provides: the launch_head golden family (49 cases, 11 tagged builtin-engine-selection) this plan replays
  - phase: 97-07
    provides: head/ports.rs, head/prod.rs, known_fixes::{settings_value, with_user_game_env} and tests/head_ports, which this plan extends
  - phase: 97-08
    provides: NoticePorts and show_engine_dialog, which every refusal dialog goes through
provides:
  - "head::engine::{select_launch_engine, EngineRequest, EngineChoice, offline_launch_certainly_blocked, OfflineFacts, OfflineRefusal, validate_selection, is_drm_mode_from_verdict, engine_state_facts}: TCP engine selection in Rust, dark (D-13)"
  - "head::settings::{bridge_bottle_settings, RunnerRegistry, RunnerEntry, RunnerKind}: the bridge bottle settings composition and the per-app runner state 97.1 and 97.2 insert into"
  - "head::ports::{EnginePorts, SettingsSource, PinFacts, EnsureOutcome}; head::prod::{ProdEnginePorts, ProdSettingsSource}"
  - "tests/head_engine.rs (+ tests/head_engine/scenarios.rs) and tests/head_ports::{ReplayEngine, ReplaySettings, engine_ctx}"
affects: [97-10, 97.1, 97.2, 97.3]

production-readers:
  ProdSettingsSource:
    global_settings: "gamelib_engine::config::global_settings (config.json defaultSettings over the default wine; the reader the Rust launch path already uses)"
    crossover_wine: "gamelib_engine::crossover::locate::CrossoverLocator::resolve_bin_dir_sync over crate::bottled::provision::persisted_wine_bins (the bottled Steam config's persisted wine bin), then CrossOver's own wine on disk"
    engine_selection: "gamelib_engine EngineCtx.registry.get_engine_selection (non-CrossOver only)"
    fallback_settings: "gamelib_engine::tool_settings::build_fallback_game_settings"
  ProdEnginePorts:
    stored_override: "gamelib_engine::config::read_stored_game_config (engineOverride, then steamEngineOverride)"
    pin_facts: "gamelib_engine::engines::{read_bottle_engine_marker_kind, is_pinned_engine_installed}, bottles::marker::restore_needs_absent_pin, pins::pins"
    monitor_phase: "crate::session::current().registry.monitor_phase (what steambridge_session_phase answers); running when it cannot answer"
    state_facts: "gamelib_steaminstall::bridge_facts::find_bridge_install_bottle and crate::verdict::read_bridge_verdict"
    engine_ops: "gamelib_engine::dispatch: engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, engine_fallback_ensure, engine_selection_clear, engine_is_crossover_missing"

actuals:
  tokens: 38000
  tasks: 3
  commits: 4
plan_head_before: 28db4496a3513c6bd1ee18d67c09ef48a5582a76
plan_head_after: be03c4d7902d615fd3f22e427becdeec617831df

tech-stack:
  added: []
  patterns:
    - "an engine port speaks the op's own wire value (the Value rustInvoke carried): production dispatches the gamelib-engine op in process, a replay holds the same arguments to its recording, and the head narrows the reply itself"
    - "a replay runs every local read (stored override, marker and pin facts, engine state facts, the selection registry, the fallback settings) as production does, over a real engine context on the case's fake HOME, and scripts only what the recording holds"
    - "the engine segment of a recorded step is the contiguous run of engine_* ops (plus the session-phase read before the decision and the prepare); the replay trims the head's other steps off both ends and plays the caller's half of a refusal itself"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/src/head/engine.rs
    - src-tauri/crates/gamelib-steambridge/src/head/settings.rs
    - src-tauri/crates/gamelib-steambridge/tests/head_engine.rs
    - src-tauri/crates/gamelib-steambridge/tests/head_engine/scenarios.rs
  modified:
    - src-tauri/crates/gamelib-steambridge/src/head/mod.rs
    - src-tauri/crates/gamelib-steambridge/src/head/ports.rs
    - src-tauri/crates/gamelib-steambridge/src/head/prod.rs
    - src-tauri/crates/gamelib-steambridge/src/bottled/provision.rs
    - src-tauri/crates/gamelib-steambridge/tests/head_ports/mod.rs

key-decisions:
  - "The engine ports take and answer the engine ops' own wire values and ProdEnginePorts dispatches them in process through gamelib_engine::dispatch, so every call holds the engine's own shutdown registrant and spawns through gamelib-proc and the head adds no spawn, no timer and no registrant of its own (T-97-20)"
  - "Research Open Question 6 (accepted default): the per-app runner state is a RunnerRegistry on the head context, not in the session record; 97.1 inserts DRM entries and 97.2 overlay entries"
  - "A selection is registered in the engine's registry (quietly, unlogged) before the bottle prepare, as setSteamEngineSelection wrote its view, because the Rust prepare registers only on success and the built-in engine's DXVK failure continues with the selection in force"
  - "EngineChoice has a third answer, Failed(word), for the calls the TypeScript let throw (a rejected engine op, an engine reply that is not one of its shapes, settings that cannot be composed): the head reports launch-failed for it, never a silent refusal"
  - "offline_launch_certainly_blocked delegates to gamelib-engine's existing twin of offlineRefusal.ts (the engine state reads the same one), behind the plan's typed OfflineFacts and OfflineRefusal; offlineRefusal.test.ts is held case for case"
  - "The offline reading is a plain bool from the caller (97-08's fail-open check): the engine choice never depends on a definite Offline answer, so 97-10's three-state fix for ProdConnectivity does not change this plan's input"

patterns-established:
  - "SettingsSource: the settings composition is plain data over four TypeScript-shaped answers (global settings, CrossOver's wine, the registered non-CrossOver engine, the fallback builder), so one function holds the three arms in the TS order and a replay can hold it to a recording"

requirements-completed: [STM-05]

coverage:
  - id: D1
    description: "TCP engine selection runs in Rust and replays every engine case launch_head recorded (11 of 11): the offline refusal before any decision call, an unavailable override, a rejected selection, a shared and a busy bottle, a newer marker, the CrossOver restore refusal and any other prepare reason (silent), the built-in engine's DXVK failure that continues, a record the engine rejected that still launches, and the tracer (built-in engine when CrossOver is missing, with its toast)"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steambridge --test head_engine every_builtin_engine_case_replays_through_the_rust_head, the_tracer_chooses_the_built_in_engine_in_rust_from_the_decision_to_the_toast (11 of 11, floor 11)"
        status: pass
    human_judgment: false
  - id: D2
    description: "A refused launch selects nothing, routes nothing and launches nothing: each refusal after the selection was registered clears it, shows the recorded engine dialog and leaves the launch's own done status and last clear to the caller; a rejected decision record never stops a ready launch"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "tests/head_engine/scenarios.rs each_prepare_refusal_says_what_it_means_in_english_and_clears_what_it_registered, any_other_prepare_refusal_is_silent_and_still_refuses, a_refused_record_never_stops_a_launch_that_is_otherwise_ready, a_refused_launch_leaves_no_selection_a_later_read_could_see, a_clear_that_does_not_reach_rust_is_logged_and_the_refusal_stands"
        status: pass
    human_judgment: false
  - id: D3
    description: "The arms no recording holds: the first-need download (failed, a failure the engine never saw, cancelled or quit, succeeded), the CrossOver restore's second prepare after the pin is made available, the offline refusal's two arms and an unknown lookup that never refuses, engine replies that are not understood, the English copy of every dialog and each fallback toast"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steambridge --test head_engine scenarios:: (25 passed); cargo test -p gamelib-steambridge --lib head::engine (11 passed, offlineRefusal.test.ts vectors)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The bridge bottle settings compose in Rust (a runner entry wins, else a non-CrossOver selection gives the fallback-engine settings, else stock CrossOver) and, with the per-game env fold, answer the recorded redistSettings of all 26 launch_head cases that reach the launch op"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steambridge --test head_engine the_composed_settings_answer_every_recorded_launch_input (26 of 26, floor 26), a_registered_runner_wins_over_the_recorded_arms_and_clearing_it_gives_them_back"
        status: pass
    human_judgment: false
  - id: D5
    description: "ProdEnginePorts and ProdSettingsSource reach the gamelib-engine ops, the session registry and the engine's registry; before the engine context is installed every port answers the fixed word and nothing is read"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steambridge --lib head::prod (an_engine_context_that_is_not_installed_answers_the_fixed_word, the_stored_override_is_the_generic_key_then_the_older_steam_one, a_registered_selection_is_read_back_by_the_settings_source_and_cleared_by_the_op, a_selection_whose_binaries_are_not_on_disk_is_not_registered)"
        status: pass
    human_judgment: false
  - id: D6
    description: "Nothing calls the engine selection live: the production fills are exercised only through the replay's local reads and unit tests, and head::run (97-10) is their first caller at the 97.3 cutover"
    requirement: STM-05
    verification: []
    human_judgment: true
    rationale: "Built dark by D-13; the live gate at the 97.3 cutover (a real Play with CrossOver missing and a real engine download) is where the production dispatch, the download progress and the toast are held to a running app"

duration: 50min
completed: 2026-12-13
status: complete
---

# Phase 97 Plan 09: TCP engine selection and the bridge bottle settings in Rust Summary

**`select_launch_engine` runs the whole of `selectLaunchEngine` in Rust (offline refusal, launch decision, first-need engine download, selection check, bottle prepare with its refusal arms, recorded decision, built-in-engine toast) and replays all 11 engine cases of the `launch_head` goldens, beside `bridge_bottle_settings` and the per-app `RunnerRegistry`, held to the recorded `redistSettings` of all 26 launch cases**

## Performance

- **Duration:** ~50 min (start time not captured; estimated from the previous plan's last commit)
- **Completed:** 2026-12-13
- **Tasks:** 3 (one tracer, two auto, all TDD) plus one test commit
- **Files modified:** 9 (4 created, 5 modified)

## Accomplishments

- **Tracer.** The `engine-builtin-when-crossover-missing` case replays from the decision's first call to the settings answer: the decide call's arguments, the prepare with `crossoverHealthy` false, the record call, the cx-missing toast, the decision's log lines and the re-read settings. The tracer verified end to end before any expansion. A deliberate break of the toast key and of a dialog tag each failed the replay, so the replay is live.
- **Every refusal.** All 11 `builtin-engine-selection` cases replay, each held to the recorded calls (channel and arguments, in order), frames, toasts and log lines, with the caller's own `done` status and last `engine_selection_clear` played by the replay so the recording is consumed whole. The arms no recording holds (download failed, a failure the engine never saw, cancelled, succeeded; the CrossOver restore's second prepare; replies that are not understood) are held by 25 scenario tests over the shipped English catalogue, which also hold the copy a player reads.
- **The settings.** `bridge_bottle_settings` in the TS order, `RunnerRegistry` with `get`, `set`, `clear`, `kind`, and the composition replayed over all 26 launch cases (the stock arm, the built-in fallback arm, the global env kept, the game's own env replacing a same-named entry).
- **Production fills.** `ProdEnginePorts` dispatches the engine ops in process; `ProdSettingsSource` reads the global config, CrossOver's locator, the engine registry and `build_fallback_game_settings`. The readers are named in the frontmatter.

## Task Commits

1. **Task 1: one built-in-engine launch chosen in Rust, replayed (tracer)** - `715ce13363` (feat)
2. **Task 2: every engine refusal in Rust, replayed from its recording** - `fa7374d4aa` (feat)
3. **Task 3: the bridge bottle settings composition replayed over every recorded launch** - `e714b5e542` (feat)
4. **offlineRefusal.test.ts vectors held case for case** - `be03c4d790` (test)

**Plan metadata:** the docs commit that follows this file.

## Files Created/Modified

- `src-tauri/crates/gamelib-steambridge/src/head/engine.rs` - `select_launch_engine` and its pure parts; 11 unit tests
- `src-tauri/crates/gamelib-steambridge/src/head/settings.rs` - `bridge_bottle_settings`, `RunnerRegistry`; 9 unit tests
- `src-tauri/crates/gamelib-steambridge/src/head/ports.rs` - `EnginePorts`, `SettingsSource`, `PinFacts`, `EnsureOutcome`
- `src-tauri/crates/gamelib-steambridge/src/head/prod.rs` - `ProdEnginePorts`, `ProdSettingsSource`; 6 tests
- `src-tauri/crates/gamelib-steambridge/src/head/mod.rs` - the two modules
- `src-tauri/crates/gamelib-steambridge/src/bottled/provision.rs` - `persisted_wine_bins` made `pub(crate)` (one word), so the settings source reads the one persisted-bin reader
- `src-tauri/crates/gamelib-steambridge/tests/head_engine.rs` - the engine replay (floor 11), the tracer and the settings replay (floor 26)
- `src-tauri/crates/gamelib-steambridge/tests/head_engine/scenarios.rs` - the 25 arms no recording holds
- `src-tauri/crates/gamelib-steambridge/tests/head_ports/mod.rs` - `ReplayEngine`, `ReplaySettings`, `engine_ctx`, and `ReplayNoticePorts::echoing_keys`

## Decisions Made

See `key-decisions` above. Two worth stating in prose:

- **A selection is registered before the prepare.** The TypeScript wrote the selection to its view first (`setSteamEngineSelection`), so the settings re-read saw the built-in engine even when the prepare answered `dxvk-failed` and the launch continued (the recorded `engine-builtin-dxvk-failed-continues` case). The Rust prepare registers only on success, so the head registers first, quietly and without the engine's own log line (the head logs `Engine: <key> uses <label>` itself, once).
- **The caller's half is stated, not assumed.** Every refused launch is followed by the head's own `done` status and one more `engine_selection_clear` (visible as the recorded second clear of each prepare refusal). Those belong to `head::run` in 97-10, so `select_launch_engine` does not send or repeat them, and the replay plays them through the same port.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The settings composition landed with the tracer, not in Task 3**
- **Found during:** Task 1
- **Issue:** The tracer's answer carries the re-read settings, so `select_launch_engine` could not finish without `bridge_bottle_settings`, `RunnerRegistry` and the `SettingsSource` port.
- **Fix:** Built them in Task 1's commit. Task 3 then added what was left: the settings replay over all 26 launch cases, the runner-wins test, and the production-source checks.
- **Files modified:** `src/head/settings.rs`, `src/head/ports.rs`, `src/head/prod.rs`
- **Commit:** `715ce13363`

**2. [Rule 3 - Blocking] The signature carries the settings source and the registry, and a third answer**
- **Found during:** Task 1
- **Issue:** The plan's `select_launch_engine(engine, notices, app_id, title, bottle, offline)` has nowhere to compose "the ready answer uses `bridge_bottle_settings`", and a `-> EngineChoice` of two answers cannot say that the TypeScript threw (a rejected engine op, a reply that is not one of its shapes), which the head reports as launch-failed rather than a silent refusal.
- **Fix:** `select_launch_engine(engine, notices, settings, runners, &EngineRequest { app_id, title, bottle, offline })`; `EngineChoice::{Ready(Box<GameSettingsView>), Refused, Failed(word)}`. `Ready` is boxed (clippy `large_enum_variant`). `bridge_bottle_settings` returns `Result<_, &'static str>` for the same reason (the TS threw on an app id that is not numeric).
- **Commit:** `715ce13363`

**3. [Rule 3 - Blocking] `offline_launch_certainly_blocked` reuses the engine's twin**
- **Found during:** Task 2
- **Issue:** `gamelib_engine::offline` already holds the port of `offlineRefusal.ts` (87-38), read by the game page's engine state too; a second copy here could drift from it.
- **Fix:** The plan's typed `OfflineFacts` and `OfflineRefusal` wrap it; `offlineRefusal.test.ts` is held case for case (its three headline cases, its 15-row table and its three WR-02 cases) in `head::engine` tests.
- **Commit:** `fa7374d4aa`, `be03c4d790`

**4. [Rule 3 - Blocking] The download and abort arms are held by scenarios, not goldens**
- **Found during:** Task 2
- **Issue:** The plan's behaviour lists "download error and download abort" among the replayed cases, but no `launch_head` case holds an `engine_fallback_ensure` call (the family's 11 engine cases are the ones listed in the frontmatter).
- **Fix:** `tests/head_engine/scenarios.rs` holds them over canned answers; the replay holds `ReplayEngine::ensure_pinned_engine` ready to answer a recorded `engine_fallback_ensure` if the recorder ever adds one.
- **Commit:** `fa7374d4aa`

**Total deviations:** 4 auto-fixed (all blocking). **Impact:** none changes a word a player reads; 97-10 calls the signature in 1.

## Named deltas (golden replay)

- *The rig had no catalogue loaded*, so its recorded dialogs and toasts carry the catalogue key where a player reads English. The replay answers every copy as its key (`ReplayNoticePorts::echoing_keys`); the copy itself, default text and parameters, is held by the scenario tests over the shipped English catalogue.
- *A rejected engine call* printed `Error: <word>` in the TypeScript (a JavaScript `Error`) and prints `<word>` here, as 97-08 does for the notice counter's refusal. `rust_line_of` turns the recorded line into the Rust one, never the other way.
- *The recorder's own lines* (`bridgeVerdict:`, `overlay=`, `launching appId`) belong to the head's other steps and are not part of the engine segment's log.

## Findings for 97-10, 97.1, 97.2 and the 97.3 cutover

- **The engine choice does not depend on an Offline answer** beyond the `offline: bool` it is handed. 97-08's `ProdConnectivity` can only say Online or Unknown (`engine_set_online` is one boolean), so a definite Offline reaches `select_launch_engine` only through the OS interface check and the DNS probe; the three-state fix 97-10 owns changes where that bool comes from, not this function.
- **97-10 wires four things**: `ProdEnginePorts::new(engine provider, bridge store)`, `ProdSettingsSource::new(engine provider)`, one `RunnerRegistry` on the head context, and the caller's half of every `Refused` or `Failed` answer (the `done` status, one more `dropEngineSelection`, and launch-failed for `Failed`).
- **`RunnerEntry.settings` is the settings as composed at insert time**, where the TypeScript recomposed `getDrmBridgeBottleSettings` on every read. 97.1 and 97.2 insert the finished settings (`known_fixes::with_user_game_env` is not applied to an entry: the TS did not fold the game's env into the clone's settings either).
- **`ProdSettingsSource::global_settings` reads `config.json`'s `defaultSettings` plus the default wine** (`gamelib_engine::config::global_settings`), the reader the engine's own non-Steam launch step uses. It is not the TypeScript's merged `getSettings()` (factory defaults for every key); the bridge settings read only the wine, the env and the flag members, whose defaults are the view's own, but 97.3's live gate should compare a real profile's composed settings against the TS head's.
- **The bottle prepare's `crossoverSettings` and the head's settings are the view's members** (`settings_value`), so a member of a user's global settings the view does not carry never reaches the CrossOver DXVK restore.

## Issues Encountered

None. `cargo test -p gamelib-steambridge` head suites, `cargo test -p gamelib-engine` (25 binaries), `cargo clippy -p gamelib-steambridge --all-targets -- -D warnings` and `cargo fmt --check` are green. The earlier head replays (`golden_known_fixes`, `golden_notices`) still pass.

## Self-Check: PASSED

- Created files exist: `engine.rs`, `settings.rs`, `tests/head_engine.rs`, `tests/head_engine/scenarios.rs`.
- Commits exist on this branch: `715ce13363`, `fa7374d4aa`, `e714b5e542`, `be03c4d790`.
- Acceptance greps: `pub async fn select_launch_engine` 1, `pub trait EnginePorts` 1, `pub fn offline_launch_certainly_blocked` 1, `builtin-engine-selection` in `tests/head_engine.rs` 1, `pub struct RunnerRegistry` 1, `pub fn bridge_bottle_settings` 1, `Open Question 6` 1.

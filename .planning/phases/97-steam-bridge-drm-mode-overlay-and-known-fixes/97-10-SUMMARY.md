---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
plan: 10
subsystem: steam-bridge-launch-head
tags: [rust, steambridge, launch-head, golden-replay, drm-seam, overlay-seam, dark-launch]

requires:
  - phase: 97-03
    provides: the verdict writers (write_mode_verdict, write_scan_verdict, write_drm_verdict) the head persists through
  - phase: 97-05
    provides: decode_launch_input, within_bounds and within_paths, the strict launch input the head builds for
  - phase: 97-06
    provides: bridge_direct_launch_verdict, whose hand-off the without-Steam arm consumes
  - phase: 97-07
    provides: the known-fix applier, the DLL overrides, launch_command_parts, shim_feature_cfg_lines, with_user_game_env
  - phase: 97-08
    provides: the notices, the fresh connectivity check, NoticeHost
  - phase: 97-09
    provides: select_launch_engine, bridge_bottle_settings and the RunnerRegistry
provides:
  - "head::run (run, HeadCtx, HeadOptions, HeadOutcome, InFlight): the Rust launch head, dark until 97.3"
  - "head::input (LaunchParts, HelperParts, build_launch_input): the launch op's input, through the op's own strict decode"
  - "head::ports HeadOps, DrmSeam, DrmSetupArgs, OverlaySeam, TcpOverlay, TcpOverlayRequest, OverlayMergeRequest, OverlayMerged, OverlayLaunch, LaunchDrm"
  - "head::prod ProdHeadOps, bottle_facts_of, HeadNoticeHost, HostEffects"
  - "tests/golden_launch_head.rs (LAUNCH_HEAD_FLOOR 49) and launch_head/deltas.json"
affects: [97.1 (DRM arm implements DrmSeam), 97.2 (overlay implements OverlaySeam), 97.3 (cutover adds PlayTerminals::bridge_launch over head::run), 98 (router runs the update gate before steamlaunch_play)]

# The seams, as 97.1 and 97.2 implement them
seams:
  DrmSeam: "fn launch(&self, args: DrmSetupArgs) -> BoxFuture<bool>  // everything after the mode verdict and the install root; sends its own notices and the terminal `done`"
  DrmSetupArgs: "{ app_id, app_folder: PathBuf, bottle_name, exe_path: PathBuf, install_root: PathBuf, installdir, drm_wrapper: Option<Wrapper>, ceg_markers: Vec<String>, drm_exe: PathBuf }"
  OverlaySeam: "fn prepare_tcp(&self, request: TcpOverlayRequest) -> BoxFuture<TcpOverlay>; fn merge_for_launch(&self, request: OverlayMergeRequest) -> BoxFuture<OverlayMerged>"
  TcpOverlayRequest: "{ app_id, settings: GameSettingsView, previous_runner: Option<RunnerKind>, overlay_off: bool, facts: Option<BottleFacts> }"
  TcpOverlay: "{ settings: GameSettingsView, overlay: Option<OverlayLaunch> }"
  OverlayMergeRequest: "{ app_id, settings: GameSettingsView, overlay: Option<OverlayLaunch> }"
  OverlayMerged: "{ settings: GameSettingsView, injected: bool, wine_log: Option<String>, shim_lines: Vec<String> }"

# Every replay skip the DRM seam causes
replay_skips:
  - case: launch_head--drm-arm-taken
    skipped: "the recorded calls behind the seam (engine_bottle_reconcile_marker, engine_preflight_crossover, steambridge_session_phase, engine_bottle_prepare) are taken out of the recording unheld; the recorded dialog frame and toast are sent by the scripted seam in 97.1's place; windowRaises is not held (the dialog's raise is the seam's). Held: the DrmSetupArgs equal the recorded drmLaunchSetup input, the mode verdict steamclient-layer, the gate's selection clear, the running flag, the bridge record."
  - case: "the 35 TCP cases"
    skipped: "the recorded drmSetups entry (the not-applicable drmLaunchSetup call): not made in Rust, its one effect on the TCP arm is the runner registry's clear"
  - case: "without-steam-fallback-hands-back-a-route, without-steam-once-does-not-qualify, without-steam-verdict-does-not-apply-uses-steam"
    skipped: "answered by the verdict and the route before the head runs (97-06 and the 97.3 terminal); the replay holds that their recordings contain no head call"

actuals:
  tokens: 39700
  tasks: 3
  commits: 1
commits: 1
plan_head_before: e49c7afe1285b22c60de09fb072ef25e8be87fe1
plan_head_after: ff0a253ebc3aa56986f546ccb98012677dfe3747

tech-stack:
  added: []
  patterns:
    - "the head is one function over typed ports; each port has a scripted replay fill and a production fill"
    - "a seam hands the head's decision to a later phase's implementation (DrmSeam 97.1, OverlaySeam 97.2) and the replay stands a scripted seam in its place"
    - "the in-flight table is a watch per app, released on settle or on drop"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/src/head/run.rs
    - src-tauri/crates/gamelib-steambridge/src/head/input.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_launch_head.rs
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_head/deltas.json
  modified:
    - src-tauri/crates/gamelib-steambridge/src/head/mod.rs
    - src-tauri/crates/gamelib-steambridge/src/head/ports.rs
    - src-tauri/crates/gamelib-steambridge/src/head/prod.rs
    - src-tauri/crates/gamelib-steambridge/tests/head_ports/mod.rs
    - src-tauri/crates/gamelib-steambridge/tests/common/mod.rs

key-decisions:
  - "97-10: head::run matches the op-rejects golden (a rejected steambridge_launch is a launch that did not start: no bridge-launch-failed, no failed mark); head-step-throws-reports-launch-failed is the arm that sends bridge-launch-failed with the mark. No deliberate delta was needed."
  - "97-10: the engine refusal's caller half is the terminal done status only; the one extra engine_selection_clear the recordings hold is the gate's, not the body's (the 97-09 replay's 'caller's half' clear is the gate's)"
  - "97-10 G25: the three-state connectivity feed is NOT built; ProdConnectivity keeps mapping the engine's single online flag to Online or Unknown and the OS check decides. CR-01 holds (an online Play is never refused on a flag that was never set). The monitor short-circuit is an optimisation (it skips one interface read and up to 1.5 s of DNS for a machine the monitor already knows is offline); restoring it needs engine_set_online to carry a third state, a wire change outside this plan's files, which 97.3's cutover wires with the head's caller."
  - "97-10: the head does not log format_direct_launch_started_line (it names the exe path, T-28-04); it logs the fixed path-free line 'launch without Steam started for appId <id>: kind bridge'"
  - "97-10: ProdSettingsSource::global_settings reads config.json defaultSettings plus the default wine, not the TypeScript merged getSettings(); 97.3's live gate must compare a real profile's composed settings against the TypeScript"
  - "97-10: the bridge-bottle facts' protectedNames are empty in the production fill (a shell fact: the stored Phase 17 bottle name and the shared CrossOver bottle); the 96.1 guard refuses GameLibSteam itself; 97.3 wires them"
  - "97-10: HeadNoticeHost owns the display-ack table and the DRM latch but not the 15 s ack timer (a timer is a task, which belongs to the shell's runtime with a shutdown registrant); 97.3 calls HeadNoticeHost::expire"
  - "97-10: a head::run for an id that is not a Steam app id (one to ten digits) is refused at the gate with no side effect"

patterns-established:
  - "a golden replay holds a seam's input and stands a scripted implementation in its place, naming each skip"
  - "a delta table computed from the recordings and held to a deltas.json (the launch_flow pattern)"

requirements-completed: [STM-05]

coverage:
  - id: D1
    description: "head::run assembles the launch op's input for the TCP-plain, no-steam-api, withheld and without-Steam arms; the input equals the recording, decodes through decode_launch_input and stays within GameLib's paths"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "tests/golden_launch_head.rs#every_launch_head_case_replays_through_the_rust_head"
        status: pass
      - kind: unit
        ref: "tests/golden_launch_head.rs#the_tracer_takes_one_tcp_play_from_the_gate_to_the_launch_op"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every refusal arm (exe unresolved, bridge not installed, win64-no-shim, shim refresh failed, CEG refused, op not started, op rejected, head step throws) replays with its recorded frame and failed mark or absence"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "tests/golden_launch_head.rs#every_refusal_arm_answers_not_started_with_its_recorded_mark"
        status: pass
    human_judgment: false
  - id: D3
    description: "The G26 join, the idempotency edge, the DRM seam hand-off and the without-Steam NeedsSteam arm"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "tests/golden_launch_head.rs#a_second_play_joins_the_first_and_the_entry_is_released"
        status: pass
      - kind: unit
        ref: "tests/golden_launch_head.rs#two_sequential_runs_hand_the_op_byte_equal_inputs"
        status: pass
      - kind: unit
        ref: "tests/golden_launch_head.rs#the_drm_arm_stops_at_the_seam_with_the_recorded_setup"
        status: pass
      - kind: unit
        ref: "tests/golden_launch_head.rs#a_launch_without_steam_places_nothing_and_a_bind_exe_needs_steam"
        status: pass
    human_judgment: false
  - id: D4
    description: "ProdHeadOps, HeadNoticeHost and ProdNoticePorts exercised beyond scripted ports; nothing constructs them in production"
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steambridge --lib head::prod::head_tests"
        status: pass
    human_judgment: true
    rationale: "The production fill is dark until 97.3; whether it composes the same settings, facts and notices as the TypeScript on a real profile is 97.3's live gate"

duration: not recorded
completed: 2026-12-13
status: complete
---

# Phase 97 Plan 10: The dark Rust launch head Summary

**`head::run` takes a bridged Play from the in-flight gate to the launch op in Rust, hands the op an input equal to the TypeScript's for every one of the 49 `launch_head` recordings, and stops at typed `DrmSeam` and `OverlaySeam` ports that 97.1 and 97.2 fill.**

## Performance

- **Duration:** not recorded (the start time was not captured)
- **Completed:** 2026-12-13
- **Tasks:** 3 (one commit, see Deviations)
- **Files:** 9 changed, 3344 insertions

## Accomplishments

- **The head.** `run` joins a run already in flight (G26: the `alreadyLaunching` toast, no second launch, both callers answered the same outcome, the entry released on settle or on drop), cancels the exit settle, sets the running flag, takes a fresh connectivity reading, resolves the exe, checks the bottle and exe, reads the DRM wrapper and CEG markers (read-only stamps), writes the mode verdict unless the launch is without Steam, then takes the DRM arm (install root, then the `DrmSeam`) or the TCP arm (engine choice, stale DRM runner clear, the `OverlaySeam`, the placement with the persisted pool and fingerprints, its refusals, the scan verdict write, the stale-SteamStub clear, the CEG refusal, the prescreen reconcile, the fire step) and clears the engine selection for any launch that did not start.
- **The fire step.** The per-game env fold, the known fixes, the DLL overrides, the overlay merge, the start folder (`resolve_launch_working_dir` then the install root then the exe's folder), the command parts, the op input and, on `started`, the limited-functionality notice with the verdict re-read.
- **The input.** `LaunchParts::to_value` is the wire object `buildBridgeLaunchOpInput` made; `build_launch_input` is that object through the op's own strict decode.
- **The replay.** `golden_launch_head` replays 46 cases through `head::run` and holds the other 3 to hold no head call; 36 cases name one delta in `launch_head/deltas.json`.
- **Production fills.** `ProdHeadOps` (in process: `launch_exe`, `place`, `drm_stamp`, the session's settle, flags and failed mark, the registries' bottle facts, `session::launch::launch`) with three unit tests on a fake HOME; `HeadNoticeHost`, whose test drives `ProdNoticePorts` through a dialog, its toast, window raise, ack and DRM latch.

## Task Commits

All three tasks landed in one commit, `ff0a253ebc`. The plan itself says the head is one function replayed by one family and that splitting it would leave a head that cannot be replayed end to end; the tracer, the arms and the production fill share `run.rs`, `ports.rs`, the scripted ports and one test file, and none of them builds or tests without the others.

## Carry-forward obligations, as resolved

- **97-01, op-rejects:** `head::run` matches the `op-rejects` golden with no delta (no `bridge-launch-failed`, no mark). `head-step-throws-reports-launch-failed` sends it with the mark.
- **97-06:** the without-Steam bridge arm consumes the hand-off 97-06 produces; the head runs no verdict itself. The three recorded cases that end in the verdict or the route are held to contain no head call. `bridge_direct_launch_verdict(ctx, &ProdBridgeProbes::new(..), &handoff, now_ms)` is the 97.3 terminal's call, not the head's.
- **97-08 NoticeHost:** `HeadNoticeHost` fills it (toast, both window raises, display-ack table, DRM latch, library title, notice counter) and `ProdNoticePorts` runs over it in a unit test. `show_dialog` always answers `true`, so the display ack decides whether a dialog showed. The 15 s ack timer is not here (decision above).
- **97-08 G25:** the three-state feed is not built; the reason and CR-01 are recorded in key-decisions.
- **97-08 direct-launch line:** logged path-free (decision above).
- **97-09:** the head calls `select_launch_engine` and `bridge_bottle_settings` and performs the caller's half of every `Refused` (the done status) and `Failed` (the done status and `bridge-launch-failed`), with the gate's one selection clear. **`ProdSettingsSource::global_settings` reads `config.json` `defaultSettings` plus the default wine, not the TypeScript merged `getSettings()`: 97.3's live gate must compare a real profile's composed settings against the TypeScript.**

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The three tasks are one commit**
- **Found during:** Task 1
- **Issue:** the tracer needs the whole head (the gate, every arm, the ports, the facts and the in-flight table share one function and one test rig).
- **Fix:** one commit for the code, tests and deltas; this SUMMARY and the state files are the second.
- **Files modified:** all nine
- **Commit:** ff0a253ebc

**2. [Rule 1 - Bug] The engine refusal cleared the selection twice**
- **Found during:** Task 2 (the first full replay)
- **Issue:** the first version cleared the selection in the body's `Refused` arm as well as at the gate; the recordings hold one clear there.
- **Fix:** the body sends the `done` status only; the gate clears.
- **Commit:** ff0a253ebc

**3. [Rule 1 - Bug] The stale-SteamStub clear wrote a record the shape refuses**
- **Found during:** Task 2
- **Issue:** a re-serialised `ScanVerdict` carries `null` for its absent members, which `parse_bridge_verdict` refuses, so the write was dropped.
- **Fix:** the stored `scan` is read raw and the one member removed.
- **Commit:** ff0a253ebc

**4. [Rule 2 - Missing] Facts the overlay seam may not be able to read**
- **Found during:** Task 1 (the `head-step-throws` recording)
- **Issue:** the TypeScript's overlay preparation caught a facts failure and the fire step threw it; one `bottle_facts` call before the overlay would have failed the launch before the placement.
- **Fix:** `TcpOverlayRequest::facts` is an `Option`: the arm logs and goes on, and the fire step's own read fails the launch.

`install/mod.rs` (listed in the plan's files) needed no change: `install::flow` is already a public module, so `reconcile_prescreen` is called in place, with no copy.

**Total deviations:** 4 (1 blocking, 2 bugs, 1 missing). **Impact:** none on scope.

## Deltas

- `launch_head/deltas.json` (36 cases): the TypeScript fabricated a `steam_metadata` entry for an app that had none; the Rust never creates one, so the replay seeds the empty entry the owner would hold before comparing the `.bridge` record. Computed from the recordings and held to the file by `deltas_json_names_exactly_the_deltas_table`.
- The recording keeps the settings' `false` flags (`autoInstallDxvk: false`) the Rust view omits; both sides are compared without them.
- The recorder's bus held no status frames; the replay sends them to the renderer only (`renderer_only`).

## Known Gaps for 97.3 (not stubs: dark by decision D-13)

- `HeadNoticeHost` has no ack timer; `ProdHeadOps::bottle_facts` leaves `protectedNames` empty; the connectivity feed stays two-state; `HostEffects`, `ProdHeadOps` and the `HeadCtx` are built by nobody in production. None is a placeholder in a path a player reaches: no production code calls `head::run`.
- The arms' session reactions (`expectBridgeSessionReactions`, `bindBridgeSessionGeneration`) are the TypeScript residue's until 97.3.
- The `.planning/WINDOWS.md` ledger was not appended to (`gsd_run` is not a function in this shell); the items above are the ones it would hold.

## Threat Flags

None. The head adds no endpoint, no auth path and no file access beyond what the plan's threat model covers (T-97-22 to T-97-24): the DRM reads are read-only stamps, a CEG title is refused unless the player forced the bridge, the replay passes every built input through `decode_launch_input` and `within_paths`, and `git diff` shows `play.rs` and the shell untouched.

## Verification

- `cargo test -p gamelib-steambridge --test golden_launch_head`: 9 passed (49 cases, floor 49).
- `golden_known_fixes`, `golden_notices`, `head_engine`, `golden_verdict`, `golden_launch_flow`, `golden_coverage`, `gate_tags`: all pass; `--lib head::`: 101 passed.
- `cargo clippy -p gamelib-steambridge --all-targets -- -D warnings` and `cargo fmt --check`: clean.
- Acceptance greps: `pub async fn run` 1, `pub fn build_launch_input` 1, no `head::run` caller in `src-tauri/src` or `gamelib-steamlaunch/src`, `in-flight-join` 3, `pub trait DrmSeam` 1, `NeedsSteam` 2, `LAUNCH_HEAD_FLOOR` 5, `struct ProdHeadOps` 1; `play.rs` and `src-tauri/src` have no diff.
- Prettier: every path written is `.rs`, or `deltas.json`, which `--file-info` reports ignored; no prettier check carried.

## Self-Check: PASSED

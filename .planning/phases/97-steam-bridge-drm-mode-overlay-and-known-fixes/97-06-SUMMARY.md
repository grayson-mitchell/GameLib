---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
plan: 06
subsystem: steam-launch
tags: [steam-bridge, direct-launch, verdict, drm-boundary, golden, rust, gamelib-steamlaunch, pe-scan]

requires:
  - phase: 97-02
    provides: the direct_bridge_verdict golden family (31 cases) this plan replays, and its recorded PE bytes
  - phase: 95
    provides: gamelib-steambridge's launch_exe, drm_stamp and walk twins the production probes call
provides:
  - "direct::{BridgeProbes, PeDrm, PeImports, bridge_direct_launch_verdict}: the bridge arm of the Launch-without-Steam verdict in Rust, dark, over the shared v4 cache"
  - "prod::ProdBridgeProbes: the production fill, file reads and PE scans only"
  - "direct::{read_launch_entry, known_fix_says_ceg}: the shared PICS and known-fix reads, now callable over the ports they need"
  - "D-10(a): a bridge install's hand-off installPath is steamapps/common/<installdir>, with direct_launch/deltas.json entries dl--bridge-install-handoff and dl--launch-bridge-handoff"
  - "tests/golden_direct_bridge_verdict.rs: the replay with DIRECT_BRIDGE_VERDICT_FLOOR 31, the real-scan checks and the named D5 finding"
affects: [97-10, 97.3]

actuals:
  tokens: 20000
  tasks: 2
  commits: 3
plan_head_before: 7289aa9b7cb5fe69b90eccd5723c5a22f7a8a0d6
plan_head_after: b8000c01001bf1b4e8e63a9a56ab7ac7b3a6a023

tech-stack:
  added: []
  patterns:
    - "one v4 cache reader (read_cached) and one store rule (log_and_store) shared by both arms of the direct-launch verdict"
    - "a golden replay that holds the real scanners to the recorded answers and names each disagreement as a finding in a table that fails when a finding goes stale"
    - "a documented delta derived from the case's own seed (the bridge manifest's installdir), never typed"

key-files:
  created:
    - src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_bridge_verdict.rs
    - .planning/todos/pending/2026-12-13-bridge-verdict-ceg-fixture-is-appended-ascii-not-a-ceg-resource.md
  modified:
    - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
    - src-tauri/crates/gamelib-steamlaunch/src/prod.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_launch.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/deltas.json

key-decisions:
  - "bridge_direct_launch_verdict takes the clock reading as now_ms: i64 (the plan's signature) and the ctx only for the verdict store; it never reads the clock itself, so 97-10 passes its own reading"
  - "a probe that fails is a panic caught around compute_bridge (the TS caught a thrown probe): applies, unknown, no args, never stored, warned in fixed words"
  - "D-10(a) reads the bridge manifest through ctx.files and gamelib_steamfiles::acf::read_acf_bytes, then the install crate's ACF installdir denylist; it adds no rust channel, so no recorded call sequence changes"
  - "the ceg-markers-steam-drm disagreement is a named finding (CEG_FIXTURE), not a patch: the recorded PE is appended ASCII, not a CEG resource, and the real scan is held to a real CEG resource separately"

patterns-established:
  - "assert_findings: the disagreements between a recording and the real code are exactly a named list, so an unnamed one fails and a stale name fails"

requirements-completed: [STM-05]

coverage:
  - id: D1
    description: "bridge_direct_launch_verdict over BridgeProbes answers every recorded direct_bridge_verdict case: the host and install gates, known-fix CEG, unresolved or unreadable exe as unknown, SteamStub and CEG as steam-drm, steam_api import and runtime dll as steam-api, PICS arguments split with quotes, and each v4 cache rule (same kind, path and buildid; only steam-drm honoured; unknown and empty buildid never stored)"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlaunch --test golden_direct_bridge_verdict every_direct_bridge_verdict_case_does_what_the_typescript_did (31 of 31, floor 31)"
        status: pass
      - kind: integration
        ref: "golden_direct_bridge_verdict a_clean_bridge_install_applies_is_cached_and_is_answered_from_the_cache, a_probe_that_fails_applies_with_the_unknown_warning_and_is_not_cached"
        status: pass
    human_judgment: false
  - id: D2
    description: "ProdBridgeProbes over the recorded PE bytes: the real DRM, import and runtime-dll probes agree with the recording except the one named finding, read a real CEG resource as CEG, and leave the whole profile byte-identical (DRM boundary, T-97-13)"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "golden_direct_bridge_verdict the_real_pe_drm_probe_agrees_with_the_recorded_answers, the_real_import_probe_agrees_with_the_recorded_answers, the_real_runtime_dll_probe_agrees_with_the_recorded_answers, the_whole_verdict_over_the_real_probes_is_the_recorded_verdict"
        status: pass
      - kind: integration
        ref: "golden_direct_bridge_verdict the_real_pe_drm_probe_reads_a_real_ceg_resource, the_real_probes_only_read_the_game_folder"
        status: pass
    human_judgment: false
  - id: D3
    description: "D-10(a): resolve_input hands the game's own folder (steamapps/common/<installdir> from the bridge manifest); no usable installdir is not-installed; dl--bridge-install-handoff and dl--launch-bridge-handoff replay as documented deltas derived from the seeded manifest"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlaunch --test golden_direct_launch (43 of 43 with the two deltas; the_documented_bridge_hand_off_deltas_are_exactly_those_this_replay_treats_differently; a_bridge_manifest_without_a_usable_installdir_is_not_installed)"
        status: pass
    human_judgment: false
  - id: D4
    description: "Dark (D-13): direct_launch_verdict still answers DirectLaunchVerdict::Bridge for a bridge install and nothing live calls bridge_direct_launch_verdict before the 97.3 cutover"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlaunch (every test binary green, golden_route and golden_launch included); grep shows no caller outside tests"
        status: pass
    human_judgment: false
  - id: D5
    description: "Carry-forward from 97-02 D5: the real Rust PE scan run over each case's recorded hex agrees with the recorded probe answer, and the one disagreement is a finding: the recorded ceg PE is appended ASCII, not a CEG resource, so the real scan answers clean. The scanner is right; the fixture is wrong. Recorded here and in a pending todo, not patched"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "golden_direct_bridge_verdict CEG_FIXTURE named in assert_findings, and the_real_pe_drm_probe_reads_a_real_ceg_resource"
        status: pass
    human_judgment: true
    rationale: "Whether to re-record the ceg case now or leave the fixture until the oracle's recorder is next touched is the owner's call; it changes no product behaviour"

duration: about 85 min (not timed at start; estimated from the session)
completed: 2026-12-13
status: complete
---

# Phase 97 Plan 06: The bridge arm of Launch without Steam in Rust Summary

**The bridge arm of the Launch-without-Steam verdict now runs in Rust, dark, over a `BridgeProbes` port: 31 of 31 recorded cases replay, the production probes read real PE bytes and agree with the recording except for one fixture that is not actually a CEG PE, and the hand-off names the game's own folder.**

## Performance

- **Duration:** about 85 min (not timed at start)
- **Completed:** 2026-12-13
- **Tasks:** 2 (tracer, then expansion)
- **Files modified:** 7 (5 code and fixture, 1 todo moved, 1 todo filed)

## Accomplishments

- `direct::bridge_direct_launch_verdict` computes, over `BridgeProbes` and the shared v4 cache, what the TypeScript `getBridgeDirectLaunchVerdict` answered for every recorded case, in the TS order: host gate, install gate, cache read, `compute_bridge` (known-fix CEG, Windows launch entry, exe, DRM, imports, runtime dlls), log line, store rule. Mac-native and bridge now share one `read_cached` and one `log_and_store`.
- `prod::ProdBridgeProbes` fills the port from `gamelib-steambridge` (`resolve_launch_exe`, `detect_launch_drm_wrapper` then `detect_exe_steam_drm`, the in-process import scan, `resolve_walk_root`, `find_unreal_layout`, `find_runtime_loaded_steam_api_dlls`). It only reads; a test snapshots the whole fake HOME before and after the verdict over every PE world and finds it byte-identical.
- D-10(a): `resolve_input` carries `steamapps/common/<installdir>`, the `installdir` read from the bridge manifest through the files port and held to the install crate's ACF denylist; absent, unparseable, blank, traversal and separator names are `not-installed`. The two recorded hand-off cases are documented deltas in `direct_launch/deltas.json`, each derived from its own seeded manifest. No recording was rewritten.
- The carry-forward from 97-02 (D5) ran: the real Rust scan over each case's recorded hex disagrees with the recording in exactly one place (below).

## Task Commits

1. **Task 1 (tracer): one bridge install's verdict computed in Rust, cached and replayed**
   - `39bc32b868` (test, RED: the replay; does not compile at this commit because the port is not there yet)
   - `729645b033` (feat, GREEN: `BridgeProbes`, `compute_bridge`, `bridge_direct_launch_verdict`)
2. **Task 2: every reason and cache rule, the production probes over real bytes, and D-10(a)** - `b8000c0100` (feat)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE, ROADMAP, REQUIREMENTS and the todo move.

Tracer gate: the tracer's own `<verify>` was re-run after the feat commit (green), logged as `Tracer verified end-to-end, expanding`, and the 31-case replay passed on the first run. A mutation check (steamstub no longer a steam-drm) failed the steamstub and unreal cases, so the replay does bite.

## Files Created/Modified

- `src-tauri/crates/gamelib-steamlaunch/src/direct.rs` - `BridgeProbes`, `PeDrm`, `PeImports`, `compute_bridge`, `bridge_direct_launch_verdict`, `read_launch_entry`, `known_fix_says_ceg` (now `pub`, over their ports), `read_cached` and `log_and_store` shared, `bridge_game_folder` (D-10(a)), the ruling-6 module doc
- `src-tauri/crates/gamelib-steamlaunch/src/prod.rs` - `ProdBridgeProbes`
- `src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_bridge_verdict.rs` - the replay, the real-scan checks, the findings table
- `src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_launch.rs` - the D-10(a) delta table and its two new tests
- `src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/deltas.json` - the two entries
- `.planning/todos/completed/2026-12-05-steam-bridge-verdict-install-path-is-the-bottle-common-folder.md` - the folded todo, moved with a resolution note
- `.planning/todos/pending/2026-12-13-bridge-verdict-ceg-fixture-is-appended-ascii-not-a-ceg-resource.md` - the D5 finding as a follow-up

## Decisions Made

- `bridge_direct_launch_verdict(ctx, probes, handoff, now_ms: i64)` as the plan wrote it; the clock is the caller's, so a record's `computedAt` is whatever 97-10 passes.
- A failing probe is a caught panic (`catch_unwind` around `compute_bridge`): applies / unknown / no args, never stored. The trait methods themselves are infallible, each answering its "cannot tell" value.
- The PICS and known-fix reads were made callable over their ports (`read_launch_entry(pics, offline, ...)`, `known_fix_says_ceg(&dyn KnownFixDrm, ...)`) rather than duplicated; the Mac-native arm calls the same functions.
- The ceg fixture disagreement is a named finding with a failing-when-stale table, not a patch to the recording or the scanner.

## D5 finding (carry-forward from 97-02)

The real Rust scan was run over each case's recorded PE hex (`seed.config.binaries`) through `ProdBridgeProbes`, per probe kind and as a whole verdict. 30 of 31 cases agree on every probe (DRM, imports, runtime dlls, including the SteamStub `.bind` PE, the Unreal Shipping `.bind`, the not-a-PE exe, `steam_api.dll` and `steam_api64.dll` imports and both dll layouts). The one case that disagrees:

- **`direct_bridge_verdict--ceg-markers-steam-drm`**: the recording says CEG (`steam-drm`); the real scan says a clean PE (`applies`, warning none). The recorded PE is the import PE with `STEAM_SPLIT_GUID` appended after its content as plain ASCII, and the shared scan stub answered "CEG markers" by finding those bytes. Real CEG is an `RT_RCDATA` resource whose name is the marker, which `gamelib-scan`'s `scan_steam_drm` reads (a port of `peSteamDrm.ts`). The scanner is right and the fixture is not a CEG PE. To prove the scanner on real CEG data, `the_real_pe_drm_probe_reads_a_real_ceg_resource` patches a resource directory into the recorded clean PE in a fresh HOME and the real probe answers `Ceg`. The case is named in `CEG_FIXTURE`; the recording was not touched. Follow-up: the pending todo `2026-12-13-bridge-verdict-ceg-fixture-is-appended-ascii-not-a-ceg-resource.md`.
- The one other difference in the whole-verdict run, `import-scan-error-applies-unknown`, is not a scanner disagreement: that case scripts the scan channel to reject, which a real scan over real bytes cannot be made to do, so it is held by the scripted replay only (and skipped, by name, in the real-probe run).

## Deviations from Plan

### Auto-fixed Issues

None needed under Rules 1-3.

### Plan-text differences

**1. The probe-call comparison is derived, not read from a recorded Rust sequence**
- **Issue:** the plan says each step's probe calls are compared with the recorded order. The recording holds TypeScript probe modules (`detectLaunchDrmWrapper`, `scanSteamApiImports`, `findRuntimeLoadedSteamApiDlls`) and channels (`steambridge_resolve_launch_exe` as one opaque call, the anonymous PICS read), not the Rust port's calls.
- **Fix:** `expected_calls` derives the `BridgeProbes` calls the Rust must make from what the recording reached, and the replay asserts the Rust made exactly those, in order, plus the PICS read and the verdict's own log lines. The real `resolve_launch_exe` is held to its own recording in `gamelib-steambridge`'s `golden_launch_exe`; in the real-probe run it answers the recorded exe.
- **Committed in:** `39bc32b868`

**2. The loader adapts the family's step shape**
- **Issue:** the 97-02 family has no `kills` member and seeds the cache under the TS store name `steam_direct_launch_verdict`, so the crate's strict 90.2 loader rejects it.
- **Fix:** the test loads each case, adds an empty `kills` and renames the store key in memory, then parses it with the strict model. Nothing on disk changes.
- **Committed in:** `39bc32b868`

**3. TDD RED commit does not compile**
- The tracer's RED commit holds the replay without the port it names, because the implementation was already in the working tree; it is a true RED (compile failure on a missing item), not a failing assertion. GREEN follows in `729645b033`.

**4. Unplanned but in scope**
- The folded todo was moved to `completed/` with a resolution note, and the D5 finding was filed as a pending todo (three triage keys present, gate green).

---

**Total deviations:** 0 auto-fixed, 4 plan-text differences noted above.
**Impact on plan:** no scope change; the replay is stricter than the plan asked (real scans, real CEG resource, read-only snapshot, a failing-probe case, the not-installed variants).

## Issues Encountered

- Three edits needed a re-run because `cargo fmt` reflowed the test file and clippy flagged one type-complexity (`Probe` alias added). No test needed changing to pass.
- The shell refuses compound `git` commands and heredocs in this worktree session; the commits and checks ran as separate plain commands and the long test file was appended from a scratch file.

## Known Stubs

None.

## Threat Flags

None. The new surface is read-only file reads and PE scans of the game's install, which is `T-97-13` in the plan's own register; `T-97-12` (cache tampering) is held by the replayed cache cases.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 97-10 can call `bridge_direct_launch_verdict(ctx, &ProdBridgeProbes::new(app_id, known_fix, pics, network, bridge_ctx), &handoff, now_ms)`; the hand-off it gets from `direct_launch_verdict` already carries the game's folder.
- The 97.3 terminal is the first live caller. Nothing before it reads or writes a bridge-kind record.
- The ceg fixture todo is independent of 97-10.

## Self-Check: PASSED

Created files exist (`golden_direct_bridge_verdict.rs`, both todos, the SUMMARY), modified files exist, and commits `39bc32b868`, `729645b033` and `b8000c0100` are ancestors of HEAD. Acceptance criteria re-run: `pub fn bridge_direct_launch_verdict` 1, `pub trait BridgeProbes` 1, the replay file present, `"dl--bridge-install-handoff"` 1 in `deltas.json`, `struct ProdBridgeProbes` 1, no recording under `direct_launch/` changed except `deltas.json`. Plan verification: `golden_direct_bridge_verdict` (9 tests), `golden_direct_launch` (4), `golden_route` (7) and the whole `gamelib-steamlaunch` suite pass; clippy `-D warnings` and `cargo fmt --check` clean. Prettier: every written path is `.rs`, `.json` under an ignored golden tree or `.planning`, so no prettier check applies.

---
*Phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes*
*Completed: 2026-12-13*

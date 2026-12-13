---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
plan: 02
subsystem: testing
tags: [steam-bridge, oracle, golden, known-fixes, notices, direct-launch, jest, recorder, gate-tags]

requires:
  - phase: 97-01
    provides: the head recorder rig (headRig.ts: createHeadRig, seedHeadBottle, headExePath, scriptHeadScans, seedKnownFix, seedKnownFixProfile) and the launch_head family
  - phase: 95
    provides: the steamBridgeOracle harness (fake HOME profile, scripted Rust seam, golden writer, manifest floor)
provides:
  - "the known_fixes golden family (50 cases, MANIFEST 50, floor 50): the contract 97-06 replays for the Rust known-fix port"
  - "the notices golden family (38 cases, MANIFEST 38, floor 38): the contract 97-08 and 97-10 replay for every head notice's copy, frames and log lines"
  - "the direct_bridge_verdict golden family (31 cases, MANIFEST 31, floor 31): the contract 97-07 replays for the bridge arm of Launch without Steam and its v4 cache"
  - "GATE_TAGS entry bridge-known-fix (floor 4 in gate_tags.rs TAG_FLOOR) for the 97.3 gate's known-fix item"
  - "FAMILIES in gate_tags.rs now 29 entries: known_fixes, notices, direct_bridge_verdict added"
  - "headRig.ts seedRemoteKnownFix (remote-layer tier-1 and tier-2 seeds)"
  - "known_fixes cases tagged bridge-known-fix: bundled-mining-mechs-graphics-backend (1603180), bundled-hoard-shim-feature-line (63000), bundled-3205720-graphics-backend, bundled-284100-registry-and-gstreamer-overlay; the other 46 are tag none"
  - "known_fixes case groups (all tag none unless named above): bundled-routing-only-fixes-leave-settings-alone; no-fixes-and-no-profile-settings-unchanged; gamemaker-default-{applies, applies-beside-a-profile, user-env-pins-the-backend, not-on-a-non-crossover-wine, without-data-win, without-the-msaa-probe, without-the-d3d11-import, scan-rejects-reads-as-no-match}; tier1-env-{pins-the-backend-before-the-gamemaker-scan, is-appended-after-the-user-env, naming-cx-bottle-is-appended-not-filtered, value-shapes, not-an-object-ignored}; local-layer-beats-the-bundled-layer; remote-layer-tier1-applies-and-tier2-is-ignored; winetricks-{valid-and-invalid-verbs, only-invalid-verbs-skipped, verb-did-not-install-warns, install-rejects-warns-and-goes-on}; run-in-prefix-{inside-the-install-root, outside-the-install-root-refused, unknown-install-root-skipped, nonzero-exit-warns-and-goes-on}; launch-args-and-exe-override, launch-args-only-keep-the-default-exe, launch-args-of-the-wrong-type-dropped, exe-override-{missing-file-ignored, escaping-the-install-root-dropped, install-root-unknown-ignored}; tier2-registry-{and-dll-overrides-hand-rust-the-bottle, only-hands-rust-the-bottle, call-rejects-warns-and-goes-on}; gstreamer-overlay-{env-merged-after-the-tier1-entries, reply-of-the-wrong-shape-ignored, call-rejects-warns-and-goes-on}; shim-features-{valid-patterns-joined, unknown-feature-and-invalid-pattern-dropped, empty-and-too-many-patterns-dropped, not-a-list-dropped, not-an-object-ignored}; dll-override-{overlooting-reg-add, other-apps-and-a-failed-write}; user-env-{replaces-a-same-named-entry-case-insensitively, empty-or-absent-keeps-the-base}"
  - "notices case groups (all tag none): limited-{clean-verdict-notifies-nothing, first-launch-stubbed-interfaces-notifies, notice-shown-once-per-game-logged-every-time, identity-fallback-notifies-with-the-fallback-sentence, identity-fallback-reason-wins-over-stubbed-interfaces, already-shown-verdict-only-logs, clean-verdict-clears-a-stale-identity-fallback}; drm-step-<each of the 9 DrmStep values>; drm-step-{display-unconfirmed, ack-still-pending}; drm-two-different-steps-each-claim-their-own-dialog; drm-cause-is-normalised-and-tokenised; drm-empty-cause-reads-as-unknown; crossover-required-{drm, bottled}-{expired, broken, missing}; launch-done-sends-the-done-status-each-time; engine-dialog-{download-failed, unconfirmed-keeps-markup-in-the-body}; drm-switch-refusal-texts; direct-launch-notice-{failed, without-a-library-title, seq-unavailable-uses-the-local-fallback, seq-not-a-number-uses-the-local-fallback}; direct-launch-early-exit-{pushes-the-needs-steam-notice, window-boundaries}; direct-launch-started-line"
  - "direct_bridge_verdict case groups (all tag none): host-unsupported-linux; not-installed-no-install-path; clean-applies-with-no-warning; known-fix-ceg-steam-drm; exe-{unresolved-applies-unknown-and-is-not-cached, resolver-rejects-applies-unknown, missing-from-the-bottle-applies-unknown, not-a-pe-applies-unknown}; steamstub-bind-section-steam-drm; ceg-markers-steam-drm; steam-api-import and steam-api64-import applies-with-the-steam-api-warning; import-scan-error-applies-unknown; runtime-loaded-steam-api-dll-{beside-the-exe, unreal-layout}; unreal-layout-shipping-exe-with-steamstub-is-steam-drm; pics-{windows-entry-arguments-split-with-quotes, entry-without-an-oslist-is-the-windows-fallback, public-only-entry-reads-as-no-entry, read-fails-warns-and-goes-on, skipped-when-offline}; cache-{v4-hit-answered-without-probes, hit-steam-drm-honoured, write-then-hit, other-buildid-recomputed, other-install-path-recomputed, other-no-recomputed, stale-version-recomputed, unknown-warning-record-ignored, malformed-launch-args-recomputed}; empty-buildid-never-cached"
affects: [97-06, 97-07, 97-08, 97-10, 97.3]

actuals:
  tokens: 20000
  tasks: 3
  commits: 3
plan_head_before: 19f89f6d966cce7d8c43a10e1f516982645d75aa
plan_head_after: 7042e732ee93c3b33c9a33a5f1951ff922f62a34

tech-stack:
  added: []
  patterns:
    - "probe-module wrappers: jest.mock with requireActual passthroughs that note each probe's answer (an undefined answer kept visible as <undefined>), so a verdict golden records what every probe returned"
    - "display-ack table swapped for one that holds the settle callback, so a case settles confirmed or unconfirmed without the 15 s timer"
    - "synthetic PE bytes recorded as hex under seed.config.binaries with a recipe, never in seed.files"

key-files:
  created:
    - src/backend/__tests__/oracle/steamBridgeKnownFixes.oracle.test.ts
    - src/backend/__tests__/oracle/steamBridgeNotices.oracle.test.ts
    - src/backend/__tests__/oracle/steamBridgeDirectVerdict.oracle.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/known_fixes/MANIFEST.json
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/notices/MANIFEST.json
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/direct_bridge_verdict/MANIFEST.json
    - "src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/{known_fixes,notices,direct_bridge_verdict}/*--*.json (50 + 38 + 31 cases)"
  modified:
    - src/backend/testUtils/steamBridgeOracle/harness.ts
    - src/backend/testUtils/steamBridgeOracle/headRig.ts
    - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs

key-decisions:
  - "The notices recorder runs the real i18next over the shipped en catalog (jest.unmock, the sidecar's init): the backend jest project's i18next mock echoes keys, so only the real one records the copy a user reads"
  - "bridge-known-fix gets a floor of 4 in gate_tags.rs TAG_FLOOR, so a recorder that loses its tag fails the gate test rather than leaving the 97.3 known-fix item with nothing to map to"
  - "seed.config.binaries, not seed.binaries: the steambridge golden loader admits only config, library, stores and files under seed"
  - "Cases record what the TS applier does, named for it: tier-1 env is appended after the user env, and a fix env that names CX_BOTTLE is appended, not filtered"

patterns-established:
  - "A recorder that reads a committed repo layer (public/fixes) names the files in seed.config.bundledLayer and writes nothing there; a replay reads them from the repo"

requirements-completed: [STM-05]

coverage:
  - id: D1
    description: "known_fixes family: the real appliers over seeded fix layers, led by the bundled Mining Mechs fix (SC2), with the GameMaker default, env precedence, winetricks, runInPrefix, launch args and exe override, tier-2 registry and overlays, shim feature lines, the Overlooting DLL override and withUserGameEnv"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "steamBridgeKnownFixes.oracle.test.ts compare mode, 50 cases byte for byte, manifest count 50 floor 50"
        status: pass
    human_judgment: false
  - id: D2
    description: "notices family: every head notice's exact English copy, frames, notifies, dialogs and log lines, with the limited notice recorded twice on one profile (second call notifies nothing)"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "steamBridgeNotices.oracle.test.ts compare mode, 38 cases byte for byte, manifest count 38 floor 38"
        status: pass
    human_judgment: false
  - id: D3
    description: "direct_bridge_verdict family: the bridge arm's verdict reasons, probe answers and v4 cache record over synthetic PE bytes recorded as hex"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "steamBridgeDirectVerdict.oracle.test.ts compare mode, 31 cases byte for byte, manifest count 31 floor 31"
        status: pass
    human_judgment: false
  - id: D4
    description: "gate_tags.rs names the three families (29) and holds bridge-known-fix at a floor of 4; GATE_TAGS gains bridge-known-fix"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steambridge --test gate_tags (13 passed)"
        status: pass
      - kind: unit
        ref: "pnpm exec jest steamBridgeOracle harness.test.ts and fakeHomeIsolation.test.ts (passed)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Scan-channel answers in the direct_bridge_verdict goldens are the shared scan stub's and a byte-reading stand-in's, not the real Rust PE scanner's; the Rust replay must run its own scan over the recorded hex and a disagreement is a finding for 97-07"
    requirement: STM-05
    verification: []
    human_judgment: true
    rationale: "Only the Rust replay in 97-07 can say whether gamelib-scan answers these synthetic PEs the way the stand-ins did"

duration: 55min
completed: 2026-12-13
status: complete
---

# Phase 97 Plan 02: Known fixes, notices and the bridge direct-launch verdict recorded Summary

**Three golden families (119 cases) pin the bridge's per-game known fixes, every head notice's copy and the bridge arm of Launch without Steam over the real TypeScript, with the bundled Mining Mechs fix as the led-by case, before any Rust port.**

## Performance

- **Duration:** about 55 min (not timed at start; estimated from the session)
- **Completed:** 2026-12-13
- **Tasks:** 3
- **Files:** 3 recorders, 3 manifests, 119 golden cases, plus harness.ts, headRig.ts, gate_tags.rs

## Accomplishments

- **known_fixes (50 cases).** The real `applySteamBridgeKnownFixes`, `steamShimFeatureCfgLines`, `steamBridgeLaunchCommandParts`, `applyBridgeBottleDllOverrides` and `withUserGameEnv` over seeded layers. Four bundled fixes are read from the repo's own `public/fixes` (1603180 `CX_GRAPHICS_BACKEND=dxvk`, 63000's `fix.wgl.hideExtensions` line, 3205720, and 284100's registry and GStreamer overlay) and tagged `bridge-known-fix`; the tracer proves a pinned GameMaker title is never scanned (no rustInvoke). Each step holds the settings in and out, the rustInvokes, the wine commands, the status frames and the logger lines.
- **notices (38 cases).** The real notice functions over the shipped en catalog: the limited notice (clean, first launch, once-per-game with the log line every time, identity fallback, stale fallback cleared), one body per `DrmStep` (the cause unescaped, a second claim silent), CrossOver required (drm and bottled by expired, broken, missing), launch done, the engine dialog and its refusal copy, and the direct-launch notices. The display ack is settled by the case (confirmed, unconfirmed or left pending), so no 15 s timer runs.
- **direct_bridge_verdict (31 cases).** The real `bridgeDirectLaunchVerdict` with its real probes, wrapped to record each probe's answer. Every verdict reason (host, not-installed, known-fix CEG, unresolved or unreadable exe, SteamStub `.bind`, CEG markers, steam_api imports, runtime-loaded DLLs including the Unreal layout, clean), the PICS entry's quoted arguments, and the v4 cache (hit, write-then-hit, other buildid or path, stale version, cached unknown, malformed args, empty buildid).
- **Gate.** `bridge-known-fix` joins `GATE_TAGS`; `gate_tags.rs` names 29 families and floors the tag at 4.

## Task Commits

1. **Task 1: known_fixes family (tracer)** - `65b98e5af3` (test)
2. **Task 2: notices family** - `54c818fb28` (test)
3. **Task 3: direct_bridge_verdict family** - `7042e732ee` (test)

The tracer's `<verify>` was run end to end (write, compare, fakeHome isolation, harness test, gate_tags, cargo fmt, codecheck, prettier) before expansion; the plan's expansion cases were recorded in the same pass and committed with it.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The PE hex lives in `seed.config.binaries`, not `seed.binaries`**
- **Found during:** Task 3
- **Issue:** The plan names `seed.binaries` "the direct_launch shape", but that family keeps it under `seed.bridge.binaries`, and the steambridge golden loader (`SEED_MEMBERS`) admits only `config`, `library`, `stores`, `files`. A top-level `binaries` would fail the Rust loader.
- **Fix:** `seed.config.binaries[<HOME-relative path>] = { recipe, hex }`, the same inner shape. Binary files are never in `seed.files`.
- **Files modified:** `src/backend/__tests__/oracle/steamBridgeDirectVerdict.oracle.test.ts`
- **Commit:** `7042e732ee`

**2. [Rule 2 - Missing critical] A floor for `bridge-known-fix`**
- **Found during:** Task 1
- **Issue:** The plan adds the tag to `GATE_TAGS` only; with no `TAG_FLOOR` row, a recorder that lost its tag would pass the gate test while the 97.3 known-fix item had no case to map to.
- **Fix:** `("bridge-known-fix", 4)` in `gate_tags.rs` `TAG_FLOOR` (array length 16 to 17), with a doc line naming the four cases.
- **Files modified:** `src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs`
- **Commit:** `65b98e5af3`

**3. [Rule 3 - Blocking] The notices recorder uses the real i18next**
- **Found during:** Task 2
- **Issue:** The backend jest project shadows i18next with a mock that returns the key, so every copy would have been recorded as a key.
- **Fix:** `jest.unmock('i18next')` and the sidecar's init over `public/locales` (as `engineDialogPlainText.test.ts` does). The goldens hold the shipped en copy.
- **Commit:** `54c818fb28`

**4. [Plan behavior not met as written] An unscripted wine command does not reject**
- The plan's behavior line says "an unscripted rustInvoke or wine command rejects by name". The harness rejects an unscripted rustInvoke by name, and every case asserts `unscripted` is absent from its recording. 97-01's rig, by its own header, answers `code 0` for any wine command. I did not change 97-01's rig; every wine command a step runs is recorded in `result.wineCommands`, so a surprise command shows up as a golden diff, not a silent pass.

**Total deviations:** 3 auto-fixed, 1 plan line not met as written. **Impact:** none on the contract; the case counts exceed the plan's minimums (50 vs 18, 38 vs 15, 31 vs 16).

## Findings for the porting plans

- **Tier-1 env order.** The applier appends the fix's entries after the user's, including a same-named key (`tier1-env-is-appended-after-the-user-env`). "User env > tier-1" in the module comment holds only for the GameMaker default, which checks `lastEnvOption` before scanning. 97-06 must keep the append order.
- **CX_BOTTLE.** A fix env naming `CX_BOTTLE` is appended, not filtered (`tier1-env-naming-cx-bottle-is-appended-not-filtered`). The "a fix can never redirect the bottle" guarantee is downstream (`setupWineEnvVars` sets it last), so the Rust launch op must apply `CX_BOTTLE` last.
- **DRM notice cause.** `maybeNotifyDrmModeFailed` puts the cause in the body as handed in; only the log line is tokenised (whitespace to `-`, other characters to `_`, cut at 160). The caller normalises the body's copy.
- **Scan answers.** The direct-verdict recordings' scan replies come from the shared scan stub (text-based) and a stand-in that reads the `steam_api(64).dll` import name from the bytes. The synthetic PEs carry no thunk table, so `symbols` is `[]`; the verdict only uses `arch`. See coverage D5.

## Known Stubs

None. No placeholder values flow to a UI.

## Threat Flags

None. The recorders add no network endpoint, auth path or file access outside the fake HOME and the read-only `public/fixes` layer (T-97-03, T-97-04 mitigations held: every rustInvoke scripted, `<HOME>` replacement, no `/Users/` in any golden).

## Next Phase Readiness

97-06 (known-fix port), 97-07 (direct-launch verdict port) and 97-08 and 97-10 (notices and head) have their goldens. No production TypeScript changed (`git diff HEAD -- src/backend/storeManagers src/backend/launchrust public/fixes` is empty).

## Self-Check: PASSED

- Recorders, manifests and goldens exist on disk; commits `65b98e5af3`, `54c818fb28`, `7042e732ee` are ancestors of HEAD.
- Plan verification: the four 97 recorders (176 tests) pass in compare mode; `gate_tags` passes with 29 families (13 tests); `pnpm codecheck`, prettier and `cargo fmt --check` clean.
- Acceptance criteria for all three tasks re-run and pass (50 / 38 / 31 golden cases against minimums of 18 / 15 / 16).

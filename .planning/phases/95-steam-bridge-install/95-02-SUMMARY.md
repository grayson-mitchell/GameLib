---
phase: 95-steam-bridge-install
plan: 02
subsystem: steam-bridge
tags: [golden-oracle, fake-home, test-harness, redaction, parity-oracle]
status: complete

requires:
  - phase: 90.1-steam-install
    provides: steamInstallOracle/harness.ts (the shape this harness copies) and bridge_facts.rs (the bottle path the fixture tree matches)
provides:
  - steamBridgeOracle/harness.ts, the Phase 95 golden recorder (write and compare modes, MANIFEST floors, retiredCases, recordDelta, optional step.tree)
  - steamBridgeOracle/fixtureTrees.ts (seedBridgeBottle, writeGamePe, writeBuiltShims, treeManifest)
  - steamBridgeFixtureRedaction.test.ts, the redaction gate over the steambridge golden root
affects: [95-03, 95-04, 95-05, 95-06, 95-07, 95-08, 95-09, 95-10, 95-11, 95-13, 95-14, 95-15]

actuals:
  tokens: 16800
  tasks: 2
  commits: 2
plan_head_before: 151af921888e2176f32acc20924139e87cba3ea2
plan_head_after: d2b774aef70a843310bc22a09c59f886556af4a3

tech-stack:
  added: []
  patterns:
    - "Golden recorder copied, not imported, from the previous phase's harness; its steaminstall-only localconfig beta-key reader is dropped"
    - "The tree manifest hashes only the files the placement rules decide the bytes of (steam_api*.dll, *.gamelib-orig)"

key-files:
  created:
    - src/backend/testUtils/steamBridgeOracle/harness.ts
    - src/backend/testUtils/steamBridgeOracle/fixtureTrees.ts
    - src/backend/testUtils/steamBridgeOracle/__tests__/harness.test.ts
    - src/backend/testUtils/steamBridgeOracle/__tests__/fixtureTrees.test.ts
    - src/backend/__tests__/steamBridgeFixtureRedaction.test.ts
  modified: []

key-decisions:
  - "Isolated fake HOME only, no real-profile arm: the operator's real bottles stay a read-only layout oracle for the 95.3 live gate"
  - "writeBuiltShims writes under <home>/built-shims and returns the shimSourcePath and shim64SourcePath a placement call takes, because the real built shim paths come from appPaths (arch and app root), not from the home"
  - "A synthetic SteamID64 is anything in the 76561190... block; any other 7656119 + 10 digit token fails the redaction gate"
  - "The redaction gate carries no file floor yet (an absent root passes); the plans that commit a family raise one"

requirements-completed: [STM-03]

duration: 25 min
completed: 2026-12-08
---

# Phase 95 Plan 02: Steam bridge golden recorder Summary

**The Phase 95 TS golden recorder: a fake-HOME harness with write and compare modes and MANIFEST floors, bridge bottle fixture trees with a sha1 tree manifest, and a redaction gate over the steambridge golden root.**

## Accomplishments

- `steamBridgeOracle/harness.ts` records a case on a fresh `createFakeHomeProfile()` with `TZ=UTC`, `Date` pinned, the platform injected, an unscripted rustInvoke channel rejecting by name and nothing spawned. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` writes `golden/<family>/<case>.json` and `MANIFEST.json` `{count, floor}`; any other value compares, so a hand edit fails. `GATE_TAGS` is the D-04 live gate list. `GoldenStep` gains an optional `tree`, written as the case built it.
- `steamBridgeOracle/fixtureTrees.ts` seeds a real per-game bottle (`GameLibSteamBridge-<appId>`, `cxbottle.conf`, the ACF, the game folder) matching `bridge_facts.rs`, writes synthetic import and managed PEs from the in-repo builders, writes fake x86 and x64 built shims that `isGameLibShimBytes` reads as shims, and builds the tree manifest.
- `steamBridgeFixtureRedaction.test.ts` fails on a macOS, Linux or Windows account path and on a non-synthetic SteamID64 in any golden `*.json`, each rule proven by a planted negative; an absent root passes so it lands before the first family.

## Task Commits

1. Task 1 (tracer): harness records a planted case, writes it with its MANIFEST, compares green, fails on a tampered byte: `77d43cff1`
2. Task 2: bridge fixture trees, tree manifest, redaction gate: `d2b774aef`

## Verification

- Tracer feedback gate: `<verify>` is automated-only and human_verify_mode is end-of-phase, so it was re-run before Task 2 (20 harness tests green, codecheck clean, prettier clean) and then expanded.
- Plan level: harness.test.ts (20), fixtureTrees.test.ts and steamBridgeFixtureRedaction.test.ts (15 across the two) pass; `pnpm codecheck` is clean; `npx prettier --check` over the five paths is clean; eslint over them is clean.
- Acceptance criteria: `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN` appears 4 times and `createFakeHomeProfile` 3 times in harness.ts; harness.test.ts flips a byte of a written golden and expects the compare to throw; `export function treeManifest` is present; the redaction test has a planted `/Users/` case that fails.

## Deviations from Plan

None - plan executed exactly as written. One scoping choice inside the plan's latitude: the copied harness's localconfig beta-key reader (steaminstall-only) was dropped and `steamfiles_*` is answered by the stock `fsBackedSteamFiles()` (ACF reads and scans over the seeded home).

## Flagged assumption carried from the plan

The STM-03 edge-coverage row stays unclassified and unresolved: this plan builds the recorder and claims no edge. The eight spec-less prohibitions in the plan frontmatter were not violated (no Rust-to-TS channel, no `.bridge` write, no alias, no spawn, no In-Game-as-verified, no reroute, no back-compat code, no real-profile access) but remain flagged-unverified as the plan records them.

## Known Stubs

None.

## Threat Flags

None. T-95-05 (golden JSON disclosure) is mitigated by `<HOME>` normalisation plus the redaction gate; T-95-06 (recorder writes) by a fresh fake HOME per case, disposed in finally, no real-profile arm, nothing spawned; T-95-SC by adding no package.

## Next

Ready for the next plan in the wave; 95-03 onward record families through this harness.

## Self-Check: PASSED

- FOUND: src/backend/testUtils/steamBridgeOracle/harness.ts, fixtureTrees.ts, both self-tests, src/backend/__tests__/steamBridgeFixtureRedaction.test.ts
- FOUND commits 77d43cff1 and d2b774aef on HEAD

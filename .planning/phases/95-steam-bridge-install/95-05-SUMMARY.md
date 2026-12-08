---
phase: 95-steam-bridge-install
plan: 05
subsystem: steam-bridge
tags: [golden-oracle, fake-home, walk, originals, coverage, parity-oracle]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: 95-01 gamelib-steambridge crate; 95-02 steamBridgeOracle harness, fixtureTrees and the redaction gate
provides:
  - golden/walk (36 cases), golden/originals (36), golden/coverage (25), each with a MANIFEST.json {count, floor} and floor == count
  - steamBridgeWalk, steamBridgeOriginals and steamBridgeCoverage oracle tests (record from the TS, compare byte for byte)
  - steamBridgeOracle/treeSpec.ts, the declarative JSON game-tree spec each case seeds and records in seed.config.tree
affects: [95-07, 95-08]

actuals:
  tokens: 28000
  tasks: 3
  commits: 4
plan_head_before: 6858b53a4870aecf0e5a1a6238f1b6f616dd562b
plan_head_after: 961f04bb433f5883be9417b3f184726a12580cb8

tech-stack:
  added: []
  patterns:
    - "A case's tree is a JSON spec (text, base64, import PE, managed PE, symlink, folder, templated bulk files) recorded in seed.config.tree, so the Rust replay rebuilds it from the golden alone"
    - "Walk results whose order is the filesystem's are sorted by path in the case; the Rust owner sorts, it does not mimic a directory order"
    - "A walk cap case records counts, not paths, because which files fall under a cap follows directory order"

key-files:
  created:
    - src/backend/__tests__/oracle/steamBridgeWalk.oracle.test.ts
    - src/backend/__tests__/oracle/steamBridgeOriginals.oracle.test.ts
    - src/backend/__tests__/oracle/steamBridgeCoverage.oracle.test.ts
    - src/backend/testUtils/steamBridgeOracle/treeSpec.ts
    - src/backend/testUtils/steamBridgeOracle/__tests__/treeSpec.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/walk/
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/originals/
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/coverage/
  modified:
    - src/backend/testUtils/steamBridgeOracle/fixtureTrees.ts
    - src/backend/testUtils/steamBridgeOracle/__tests__/fixtureTrees.test.ts
    - src/backend/__tests__/steamBridgeFixtureRedaction.test.ts
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts

key-decisions:
  - "The redaction gate now carries a file floor (100 = 37 walk + 37 originals + 26 coverage JSON files); each later recording plan raises it"
  - "The port-complete gate's KEPT list names the three MANIFEST.json files (the 95-04 note: the recording plan adds its MANIFEST to KEPT), with a GOLDEN constant"
  - "treeManifest lists a symlink as { path, size: 0, link: true } (lstat), never as the size of its target, so a symlinked-folder case is deterministic across filesystems"
  - "The coverage family dumps the tables the Rust ones are pinned to: BARE_ACCESSOR_FAMILY, CORE_STARTUP_FAMILIES, both served-version maps, the x86 null-object list, the full x86 export set, and the x64 export set by count (1139) and sha256 of its sorted names joined by newlines"

requirements-completed: [STM-03]

duration: 50 min
completed: 2026-12-08
---

# Phase 95 Plan 05: Walk, originals and coverage goldens Summary

**Three golden families recorded from the TS before any Rust port of them: 36 walk cases (containment, runtime-loaded and importer walks, Unreal layout, managed scan, arch), 36 originals cases (the `.gamelib-orig` backup, fingerprints, probe and restore with tree manifests) and 25 pure coverage and interface-version cases, each with a floor equal to its count.**

## Accomplishments

- **Walk** (`bridgeScan.ts`, real fixture trees in a per-game bottle in a fake HOME, `scan_steam_api_imports` scripted per case with the Rust answer and recorded in `rust`): containment is resolve-and-relative (a sibling bottle `GameLibSteamBridge-10000000` beside `-1000000`, `..`, a symlink out), the walk root falls back to the exe folder for anything not contained, the runtime-loaded walk (depth 0, 1 and 4 found, depth 5 not, symlinks skipped by entry type and lstat, exact-name rule, `.gamelib-orig` never a candidate, GameLib shims flagged, extra roots deduped), the Unreal layout, the importer-PE walk (priority paths first and outside the cap, the 512-file cap, scan errors skipped), the managed scan (Mono x64 and x86, IL2CPP, none, symlinked folder and assemblies, the 256 cap), its family partition (Pitfall 9) and `readFileEffectiveArch`.
- **Originals** (`shimOriginals.ts`, each step with the game-folder tree manifest): backup, fingerprints, the fingerprint-changed check, byte identity, both shim-marker signals, probe, restore (keeps the backup) and the persisted-versions read.
- **Coverage** (pure vectors): `evaluateShimCoverage` and `evaluateShimCoverageWith` including the x64 null-object fallback through runtime lookup and its refusal by a bare-accessor import, by no runtime lookup and by the flag; the x86 per-version fallback and its refusal; unservable find and classify; runner names; `computeExportSetVersion` on copies; arch-scoped `isScanVerdictNowCovered`; family, pool and required-version resolution; and the tables.
- `treeSpec.ts` is the shared JSON tree builder (with its own test); the walk and originals goldens carry the spec in `seed.config.tree`.

## Task Commits

1. Task 1 (tracer): walk family, tree spec, symlink-aware `treeManifest`, redaction file floor: `b4c5787c8`
2. Task 2: originals family: `c3a4952ab`
3. Task 3: coverage family: `b39c58c92`
4. KEPT rows for the three manifests in the port-complete gate: `961f04bb4`

## Verification

- Tracer feedback gate: `<verify>` is automated-only and human_verify_mode is end-of-phase, so the walk oracle was re-run in compare mode after the write run (39 tests green), with the redaction gate, codecheck and prettier, before Task 2.
- Plan level: the three oracles, `steamBridgeFixtureRedaction.test.ts`, `steamBridgeInstallPortComplete.test.ts`, `fixtureTrees.test.ts` and `treeSpec.test.ts` pass in default compare mode; `pnpm codecheck` has no errors; eslint and `npx prettier --check` over every touched `.ts` path are clean (golden JSON is prettier-ignored, checked with `--file-info`).
- Acceptance: MANIFESTs read `walk` 36/36, `originals` 36/36, `coverage` 25/25 (thresholds 15, 12, 10). The walk family holds `walk--contain-sibling-prefix` and `walk--importer-512-file-cap`; the originals family holds `originals--probe-shim-bytes-backup-refused` and `originals--restore-shim-bytes-backup-refused`; the coverage family holds `coverage--eval-x64-null-object-refused-by-bare-accessor`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `treeManifest` stat'd symlinks through to their target**
- **Found during:** Task 1 (symlink cases)
- **Issue:** `statSync` on a symlink to a folder returns the filesystem's folder size (64 on APFS, 4096 on ext4) and throws on a dangling link, so a symlink case could not be a portable golden.
- **Fix:** `treeManifest` uses `lstatSync` and lists a symlink as `{ path, size: 0, link: true }`; one test added to `fixtureTrees.test.ts`.
- **Files modified:** `src/backend/testUtils/steamBridgeOracle/fixtureTrees.ts`, `__tests__/fixtureTrees.test.ts`
- **Commit:** `b4c5787c8`

**2. [Rule 3 - Blocking] A shared declarative tree builder was needed**
- **Issue:** the walk and originals cases both need symlinks, home-relative files outside the bottle, import and managed PEs and hundreds of bulk files, and the Rust replay needs the tree as data. `seedBridgeBottle`'s `files` map covers none of that.
- **Fix:** `treeSpec.ts` (`buildTree`, `TreeEntry`), JSON-only, path-escape refusal, with `treeSpec.test.ts`. Not in the plan's `files_modified`.
- **Commit:** `b4c5787c8`

**3. [Rule 2 - Missing critical] Gate floors**
- The redaction gate had no file floor (the 95-02 note said the recording plans should raise one): added `GOLDEN_FILE_FLOOR`, now 100. The 95-04 port-complete gate asked the recording plan to add its MANIFEST.json to KEPT: done for all three families. Both in files outside the plan's `files_modified`. Commits `b4c5787c8`, `c3a4952ab`, `b39c58c92`, `961f04bb4`.

### Plan text that did not match the TS

- The plan lists "existing backup carrying shim bytes refused" under `backupOriginalBeforeOverwrite`. The TS does not refuse that: a non-shim target is copied over a backup that carries shim bytes. Recorded as it is (`originals--backup-existing-shim-bytes-backup-overwritten`); the refusal the acceptance criterion names is `probeOriginalBackup` and `restoreOriginalIfBackedUp` on a shim-bytes backup, recorded as `originals--probe-shim-bytes-backup-refused` and `originals--restore-shim-bytes-backup-refused`.
- `bridgeScan.ts` never calls `scan_pe_imported_dlls` or `scan_contained_real` (its containment is lexical `path.relative`), so only `scan_steam_api_imports` is scripted. The symlink-out containment case records the lexical answer (`true` for a path through a symlink inside the bottle) next to the walk refusing to follow the link; the real-path check belongs to the Rust scanner.
- Error text: the backup's refusal strings are recorded as the TS wrote them (`Error: backup path ...`); an unreadable target, whose text is the OS's, is recorded as `errorKind: "ENOENT"`. The Rust owner cannot reproduce a Node error message.
- Counts are 36, 36 and 25, above the plan's 15, 12 and 10 minimums; each floor equals its count.

## Notes for the Rust replay (95-07, 95-08)

- A walk result's order is the filesystem's in the TS; the cases sort by path, so compare as a sorted set. The two cap cases record counts only (512 scans and one warning; 256 unparsed and one warning).
- `findRuntimeLoadedSteamApiDlls` lowercases the reported `name`; a `.EXE` importer is a candidate (the extension test is on the lowercased name).
- The tree spec symlink targets are relative to the link's own folder, or start with `<HOME>`.

## Flagged assumption carried from the plan

The STM-03 edge-coverage row stays unclassified and unresolved: the hostile-path walk cases (sibling prefix, `..`, a symlink out, the 512 cap) are recorded as goldens, not claimed as a verified edge. The eight spec-less prohibitions in the plan frontmatter were not violated (no Rust-to-TS channel, no `.bridge` write, no alias, no spawn, no In-Game-as-verified, no reroute, no back-compat code, no real-profile access) and remain flagged-unverified as the plan records them.

## Known Stubs

None.

## Threat Flags

None. T-95-12 (containment) is mitigated by the sibling-prefix, `..` and symlink-out goldens; T-95-13 (golden disclosure) by `<HOME>` normalisation and the redaction gate, which now fails below 100 files; T-95-SC by adding no package.

## Next

Ready for the next plan in the wave; 95-07 and 95-08 replay these families.

## Self-Check: PASSED

- FOUND: the three oracle tests, `treeSpec.ts`, `treeSpec.test.ts`, and the `walk`, `originals` and `coverage` golden folders with their MANIFEST.json
- FOUND commits b4c5787c8, c3a4952ab, b39c58c92 and 961f04bb4 on HEAD

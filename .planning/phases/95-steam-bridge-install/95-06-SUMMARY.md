---
phase: 95-steam-bridge-install
plan: 06
subsystem: steam-bridge
tags: [golden-oracle, fake-home, place, verdict, launch-exe, dual-writer, parity-oracle]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: 95-01 gamelib-steambridge crate and the moved .bridge verdict twin; 95-02 steamBridgeOracle harness, fixtureTrees and the redaction gate; 95-05 treeSpec.ts and the walk, originals and coverage families
provides:
  - golden/place (83 cases), golden/verdict (27), golden/launch_exe (59), each with a MANIFEST.json {count, floor} and floor == count
  - steamBridgePlace, steamBridgeVerdict and steamBridgeLaunchExe oracle tests (record from the TS, compare byte for byte)
  - the SC2 layout oracle: placeShimForGame on seeded bottles with a tree manifest after every step
  - both Pitfall 5 dual-writer interleavings with the store bytes
affects: [95-07, 95-08, 95-09, 95-10]

actuals:
  tokens: 369000
  tasks: 3
  commits: 4
plan_head_before: f91b14264bff3ccc2250f222f3946fa5d960f168
plan_head_after: 97dededa596d63819e3d03b97f60c3f273235021

tech-stack:
  added: []
  patterns:
    - "Placement is recorded through the real placeShimForGame with the four scan channels scripted per case (answers by path relative to the game folder, recorded in rust); the tree spec, the built-shim availability and the scripted scan answers sit in seed.config so the Rust replay rebuilds the case from the golden alone"
    - "A run of consecutive same-channel rust calls is sorted by args, and shimPaths and restored by path, because a walk's order is the filesystem's; the Rust owner sorts"
    - "The dual-writer race is the real one: the real TS writer reads through the store, the owner's sub-record write lands on the store file right after that read (a spy on the store's get), then the writer's set runs"
    - "A scripted rustInvoke reply is a value or { reject: message }; a channel a step does not script rejects by name and is recorded as such"

key-files:
  created:
    - src/backend/__tests__/oracle/steamBridgePlace.oracle.test.ts
    - src/backend/__tests__/oracle/steamBridgeVerdict.oracle.test.ts
    - src/backend/__tests__/oracle/steamBridgeLaunchExe.oracle.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/place/
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/verdict/
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_exe/
  modified:
    - src-tauri/crates/gamelib-steambridge/src/verdict.rs
    - src/backend/__tests__/steamBridgeFixtureRedaction.test.ts
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts

key-decisions:
  - "The redaction gate's file floor is now 272, exactly the committed JSON files (walk 37, originals 37, coverage 26, place 84, verdict 28, launch_exe 60); the port-complete gate's KEPT list names the place, verdict and launch_exe manifests"
  - "The recorded verdict result carries { returned, entry, entryText, fileText, storeWrites } so the store bytes and the frames a step made are pinned, not only its answer"
  - "The .bridge twin counts launchTarget lengths in code points (zod 4), fixed in verdict.rs with its own astral test, rather than recording the mismatch and leaving it"
  - "Cases that localise a D-04 live item: Avernum 6 206060 (place and launch_exe, x86 init-only imports and the untagged single entry) and Planet Crafter 1284190 (Unity x64 Mono) are verified-reinstall; XCOM 200510 CEG markers is ceg-dead-end"

requirements-completed: [STM-03]

duration: ~75 min (estimated, no start timestamp was taken)
completed: 2026-12-08
---

# Phase 95 Plan 06: Place, verdict and launch_exe goldens Summary

**Three golden families recorded from the TS before the Rust ports of them: 83 placement cases through the real `placeShimForGame` (every status, the runtime-loaded, managed, Unreal and importer arms, the withhold rules, persisted fingerprints and the DRM stamp, each with a tree manifest), 27 `.bridge` verdict cases (schema vectors, every writer and both dual-writer interleavings with the store bytes) and 59 launch-exe cases (every resolution arm, the PICS entry choice, the installdir denylist and the Refresh backfill), each with a floor equal to its count.**

## Accomplishments

- **Place** (`shimGenerate.ts`, `shimPlacement.ts`, `shimDrmWrapper.ts`; real fixture trees in a per-game bottle, fake built shims from `writeBuiltShims`; `scan_steam_api_imports`, `scan_contained_real`, `scan_steamstub_section` and `scan_steam_drm` scripted with the Rust scanner's answer for each synthetic PE and recorded in `rust`): every status is reached (`placed`, `already-placed`, `placed-miss`, `no-steam-api`, `withheld`, `shim-not-built`, `error`), and a guard test fails if one stops being reached. The exe-imports branch covers x86 and x64, a fresh original backed up with the versions read before the overwrite, an older shim with persisted versions, without them and with a restorable backup, misses, the importer PEs (same arch named, other arch ignored, scan errors skipped), the delay-import and blocking-interface withhold rules with their refresh fallbacks, the non-core null-object gaps (ELEX 411300) and a mixed core and non-core withhold. The runtime-loaded branch covers x86, x64 and both, the fingerprint rescans, an older shim re-copied, an up-to-date one, importer PEs, the x86 runner-gap withhold (the undertale shape), a Unity Mono title, IL2CPP, AnyCPU and 32BITREQUIRED launch exes and the Unreal stub plus Shipping layout including the Manor Lords withhold. The error edges are a non-numeric appId, two unsafe bottle names, an exe outside the bottle (absolute and dot-dot), a backup path that is a folder or a symlink, a scan that reports an error and a scan whose transport fails. The DRM stamp covers SteamStub on the launch exe and on an Unreal Shipping exe, CEG markers, a clean PE, an unparsed and an unreadable exe, every scan rejecting, a launch exe the containment check refuses, and the stamp on a withheld and on a `no-steam-api` result.
- **Verdict** (`bridgeVerdict.ts` over a real StoreRoot with the disk sink, so the store file's bytes are recorded): the schema through `readBridgeVerdict` (the zod object is not exported) with what it keeps, drops at every level, refuses (explicit nulls on every optional, bad enums, wrong types, each missing required scan member, launchTarget lengths, Mono counts, the il2cpp reason literal) and the absent and wrong-kind inputs; the launch-target write (with and without a `.bridge` record, an identical target writing nothing, each field changing, the refusals, a fabricated minimal entry); every other writer; and four dual-writer cases on an entry that also holds `mac_arch`, `mac_arch_source` and the metacritic keys: a TS write that read before the owner's `.bridge` sub-record write erases it, the same race erases the Mac arch verdict keys, a sub-record write after the TS write keeps both, and a TS writer that changes nothing never clobbers.
- **Launch exe** (`launchTarget.ts` over the real anonymous PICS source, the real session shim, a real metadata store and a seeded bottle; `steamcm_anon_product_info`, `steamsvc_session_acquire_open`, `steamcm_product_info` and `steamcm_session_release` scripted per step and recorded): offline with a stored target makes no channel call; anonymous, `public_only` and `missingToken` falling to an open session, a refusing or failing session falling to the stored target, nothing anywhere answering `undefined`; the write only after a PICS answer with an installdir (and never from a stored answer or for an identical target); the entry choice (windows over untagged, single untagged, empty oslist, mac and linux never taken, `windows,macos` not windows, betakey skipped, `public` named applies, `type: default` preferred inside a tier, an entry with no executable skipped, first match by numeric key); the installdir denylist (15 shapes, never a path), names that only look reserved, the blank installdir's fallback folder, the backslash executable split (XCOM 200510); `containWorkingDir` and `resolveBridgeLaunchWorkingDir`; and `backfillBridgeLaunchTargets` (only ids missing a target, one bulk read, the count, a failed read and a failure envelope answering 0, an answer without an installdir not recorded).

## Task Commits

1. Task 1 (tracer): place family, KEPT row, redaction floor: `76c22fe3f`
2. Rule 1 fix, the `.bridge` twin's length rule: `be5ccf9fc`
3. Task 2: verdict family: `b77503615`
4. Task 3: launch_exe family: `97dededa5`

## Verification

- Tracer feedback gate: `<verify>` is automated-only and human_verify_mode is end-of-phase, so the place oracle was re-run in compare mode after the write run (88 tests green), with the redaction gate, codecheck and prettier, before Task 2.
- Plan level: the three oracles, `steamBridgeFixtureRedaction.test.ts` and `steamBridgeInstallPortComplete.test.ts` pass in default compare mode (205 tests); `pnpm codecheck` has no errors; eslint and `npx prettier --check` over every touched `.ts` path are clean (the golden JSON is prettier-ignored, checked with `--file-info`); `cargo test -p gamelib-steambridge --lib verdict` and `cargo fmt --check` pass.
- Acceptance: MANIFESTs read `place` 83/83 (threshold 20), `verdict` 27/27 (threshold 8) and `launch_exe` 59/59 (threshold 14). The place family carries `verified-reinstall` (Avernum 6 206060, Planet Crafter 1284190) and `ceg-dead-end` (XCOM 200510); every place step records a `tree` (sha1 on the placed shim and the backup); the verdict folder holds four `dual-writer` goldens; the launch_exe family holds a backfill case and the denylisted-installdir case.
- Actuals: `tokens: 369000` is chars/4 over every changed file, as the plan's estimate scale defines it. About 30k of that is hand-written TS; the other 338k is the recorded golden JSON (1.35 MB), which the 100k estimate did not count.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The `.bridge` twin counted launchTarget lengths in UTF-16 units; zod 4 counts code points**
- **Found during:** Task 2 (the 512/513 vectors)
- **Issue:** the plan, the twin's doc comment and its `utf16_len_ok` all assume `z.string().max(512)` counts UTF-16 units. Zod 4.6.7 (the repo's) counts code points: 256, 257 and 512 astral characters (512, 514 and 1024 UTF-16 units) read as valid and 513 refuse. The recorded golden is the TS truth, and the twin would have refused records the TS accepts.
- **Fix:** `zod_len_ok` counts `chars()`; the twin's own test now holds 512 astral characters valid and 513 refused; the vectors are recorded as `verdict--read-launch-target-length-limits` (ASCII 512/513, astral 256/257/512/513). The writer, `setBridgeLaunchTarget`, uses JS `.length` (UTF-16 units), so it refuses 257 astral characters that the reader accepts: recorded as the last row of `verdict--write-launch-target-refusals-leave-the-store-alone`.
- **Files modified:** `src-tauri/crates/gamelib-steambridge/src/verdict.rs`
- **Commit:** `be5ccf9fc`

**2. [Rule 2 - Missing critical] Gate floors**
- The redaction gate's `GOLDEN_FILE_FLOOR` went 100 to 184 to 212 to 272 (one raise per family, exactly the committed file count) and the port-complete gate's KEPT list gained the three manifests, as the 95-05 handoff asked. Both files are outside the plan's `files_modified`. Commits `76c22fe3f`, `b77503615`, `97dededa5`.

### Plan text that did not match the TS

- The plan says the verdict family records `bridgeVerdictSchema.safeParse`. The schema is module-private, so every vector goes through `readBridgeVerdict` (the one reader), which adds the numeric-appId check, the missing-entry read and the non-object `bridge` inputs to the vectors.
- The plan says "a launchTarget string at 512 and 513 UTF-16 units". See deviation 1: the reader counts code points, the writer UTF-16 units; both are recorded as they are.
- The launch_exe plan says "the harness's scripted rustInvoke answering whatever channels the anonymous client and the open-session lease send". They are the four channels above; the lease release is fire-and-forget, so each step waits one `setImmediate` before it closes so the release is in that step's `rust`.
- `scan_pe_imported_dlls` is not reached by `placeShimForGame` and is not scripted (same as 95-05's finding for `bridgeScan.ts`).
- The dual-writer cases model the owner's `.bridge` sub-record write as an edit of the store file, not a mirror event. The mirror cell orders events by one shell rev counter that the test sink does not share, so a harness-fed event would be dropped or would drop the next TS ack. The race the goldens pin does not need the event: the TS write reads before the owner's write and sets after it.

## Findings for the Rust ports (95-07 and later)

- **`launchTarget.ts` joins the PICS executable's segments without a containment check.** `..\..\Elsewhere\Game.exe` resolves to `steamapps/Elsewhere/Game.exe`, outside the install folder (`launch_exe--executable-with-dot-dot-segments-is-not-contained-today`). Only the installdir is guarded. Recorded as it is; the Rust port should refuse a segment that escapes the install folder (fix, not copy, per the standing rule), and a delta for that case belongs with the port plan.
- **The TS stores the raw PICS installdir before sanitising it.** A denylisted installdir (`..`, `a/b`, `CON`...) is written to `bridge.launchTarget` and only refused when it is next read, so the write happens (`installdir-denylist-never-yields-a-path`, `w=2` on every step) and every later offline launch answers `undefined`. The Rust write should sanitise first.
- **An unreadable original is recorded by its OS code** (`Error: <EISDIR>`) in place's error text, the way 95-05 does it, since the Rust owner cannot reproduce a Node message.
- **`ops.rs`'s argument bounds claim "UTF-16 code units (zod's `.length`, so the two sides count alike)".** For zod 4's `.max()` that holds only for BMP text; the app id bound there is digits-only in practice, so it is harmless, but the comment is the same wrong assumption deviation 1 fixed in the twin.

## Known Stubs

None. No placeholder data reaches a UI; everything here is test and fixture code.

## Threat Flags

None. No new network endpoint, auth path or file access outside the fake HOME; every case runs on a fresh `createFakeHomeProfile`, and the redaction gate covers the 272 committed files.

## Self-Check: PASSED

- Files: the three oracle tests, the `place`, `verdict` and `launch_exe` golden folders (84, 28 and 60 JSON files) and `verdict.rs` exist.
- Commits `76c22fe3f`, `be5ccf9fc`, `b77503615` and `97dededa5` are on the branch.

---
created: 2026-12-04T00:00:00.000Z
title: "TS-only containment checks still refuse a name that merely starts with two dots"
area: backend
severity: minor
platform: any
ready: code
files:
  - src/backend/sidecar/rendererPathGuard.ts (assertContainedPath)
  - src/backend/sidecar/settingsFlowRegistration.ts
  - src/backend/storeManagers/steam/installLocation.ts
  - src/backend/storeManagers/steam/depot/sharedRedist.ts
  - src/backend/storeManagers/steam/bottleProcessMonitor.ts
  - src/backend/storeManagers/steam/bridge/bridgeConfig.ts
  - src/backend/storeManagers/steam/bridge/drm/drmPaths.ts
  - src/backend/storeManagers/steam/bridge/drm/runnerCrossover.ts
  - src/backend/storeManagers/steam/bridge/overlay/overlayPaths.ts
  - src/backend/storeManagers/steam/bridgeInstallState.ts
  - src/backend/storeManagers/steam/bridgeKnownFixes.ts
  - src/backend/storeManagers/steam/cancelDelete.ts
  - src/backend/storeManagers/steam/directLaunch/launchWithoutSteam.ts
  - src/backend/storeManagers/steam/gameDrmLaunch.ts
  - src/backend/storeManagers/steam/gameUninstall.ts
  - src/backend/storeManagers/steam/library/installRoot.ts
  - src/backend/store_backend.ts
  - src/backend/utils/macArch.ts
  - src/backend/jest.setupContainment.ts (test-only)
  - src/backend/testUtils/fakeHomeProfile.ts (test-only)
  - src/backend/testUtils/fakeSafetyRust.ts (test-only)
---

## Problem

Quick 261204-7jd made the depot, bottle-path and scan containment checks compare path segments, with their TS twins
(depotPaths.ts `resolveContainedPath` and enginewine/twin.ts `isInside`), as gamelib-knownfix and knownFixTwins.ts
have since quick 261204-5kv. These are TS-only containment checks with no Rust owner in that item, and they still
refuse a name that only begins with two dots (a file or directory named like `..foo`) as though it were traversal.

The census, at the 261204-7jd fix commits, is 23 non-test lines:

```
grep -rnE "startsWith\('\.\.'\)" src --include=*.ts --include=*.tsx | grep -v __tests__ | grep -c .
```

- `src/backend/sidecar/rendererPathGuard.ts` `assertContainedPath` comes first. Its header says it mirrors
  `resolveContainedPath` "exactly", and since quick 261204-7jd it does not: it still refuses a `..foo` name that
  `resolveContainedPath` accepts. It refuses more, never less, so the drift is strict, but the header claim is now
  false.
- The others are the files listed above, including `installLocation.ts` and `depot/sharedRedist.ts` (its
  `installRel` check on the shared-redist install root; the same file's installscript path already goes through
  `resolveContainedPath`, which now accepts the name), and `macArch.ts` (two
  lines).
- `jest.setupContainment.ts`, `fakeHomeProfile.ts` and `fakeSafetyRust.ts` are test-only utilities (two lines in
  `jest.setupContainment.ts`).

## Why it is minor

No live consequence is known: no shipped install, bottle, overlay, DRM or renderer path is known to hold a name that
begins with two dots.

## Fix

Decide each site. Most should compare the first `relative()` segment (`rel.split(sep)[0] === '..'`), as
depotPaths.ts, twin.ts and knownFixTwins.ts now do. Before changing a site, check for any Rust owner, golden or
vector that pins it (D-20: a twin changes with its Rust owner and a named delta). Fix rendererPathGuard's header
claim with its rule.

Not done in 261204-7jd because that item was scoped to the three Rust sites and their twins, and these sit at a
different trust boundary per site.

## Resolution (2026-12-04)

Closed by quick 261204-9n7 (commits b88d537ef for the sidecar guards and store paths, 3cd8f5ebb for the Steam
install-root, uninstall and mac-arch family, 5e49cb536 for bridge, DRM, overlay, launch and the test utilities).

- The rule. Every site now reads the first `relative()` segment, `rel.split(sep)[0] === '..'` to refuse or `!== '..'`
  to accept, the depotPaths.ts / twin.ts (7jd) and knownFixTwins.ts (5kv) form. Node's `relative()` emits `..` only
  as leading segments, so the first segment is the whole test. Every other clause (empty answer, `isAbsolute`,
  `includes(sep)`, the root-equality checks) is kept. The census went 23 -> 20 (Task 1) -> 11 (Task 2) -> 0 (Task 3):
  `grep -rnE "startsWith\('\.\.'\)" src --include=*.ts --include=*.tsx | grep -v __tests__ | grep -c .`
- Per site, with its Rust-owner finding (D-20: owner checked first):
  - sidecar/rendererPathGuard.ts `assertContainedPath`: no Rust owner (gamelib-wine `run_for_game_guard.rs` mirrors
    only `assertCommandParts`). Segment rule. Header fixed: it names `storeManagers/steam/depotPaths.ts` (not
    `depot.ts`), its "exactly" holds again, and it lists all three callers (protocol.ts `altExe`, utils.ts
    `removeFolder`, shellFilesFlowRegistration.ts `showConfigFileInFolder`). The doc's example label is now
    `'protocol altExe'`.
  - sidecar/settingsFlowRegistration.ts `isContainedGameConfig`: owner gamelib-store `host.rs` `plain_segment`
    (B-WR-07), with storeFrames.ts `isPlainAppName`, both refusing any `..` run. It keeps refusing `..foo`, now by
    that name rule (`appName.includes('..')`), then the segment rule for containment. So `a..b` is now dropped at the
    gate instead of failing later in `writeSettingsDoc`. A single-dot name (`amzn1.adg.product.x`) still passes.
  - store_backend.ts `assertContained`: no Rust owner (gamelib-core `paths.rs` mirrors only the location rule).
    Segment rule; CACHE_STORE_NAME_PATTERN is unchanged.
  - steam/installLocation.ts `sanitizeInstalldir`, steam/cancelDelete.ts, steam/depot/sharedRedist.ts `installRel`:
    no Rust owner (gamelib-steamfiles `acf.rs` leaves traversal containment to the TS callers). Segment rule. No
    reachable input changes, because INSTALLDIR_DENYLIST refuses any `..` run and a leading dot first (T-21-01's name
    policy, unchanged).
  - steam/gameUninstall.ts `uninstallBottleGameDirectly`: owner gamelib-steampoll `acf_copies.rs` `remove_copy` /
    `installdir_shape` (`Component::Normal`, so `..Hoard` is Single). Now `installdirSegment === '..'`, so TS agrees
    with Rust. 967 lines (ceiling 1000).
  - steam/bridgeInstallState.ts `resolveBridgeGameInstallRoot` (`installdirSegment === '..'`) and
    steam/library/installRoot.ts `isPathContainedIn`: no Rust owner. Segment rule.
  - steam/bridgeKnownFixes.ts runInPrefix: no Rust owner on this path (gamelib-launch `install_fixes.rs` is the
    non-Steam path). Segment rule, the knownFixTwins.ts form.
  - utils/macArch.ts `locateMachOBinary` / `locateMachOCandidates`: owner gamelib-steampoll `mac_arch.rs`
    `contained` (component-wise `Path::starts_with`, already accepting `..x`). Segment rule; TS now agrees with Rust.
  - steam/bridge/bridgeConfig.ts `isContainedWithin`: no Rust owner. Segment rule; its doc now points at bridgeScan.ts
    `isContainedWithin` (segment rule since 261026-ku9, 53-REVIEW IN-03) instead of shimGenerate.ts, which no longer
    defines it.
  - bridge/drm/drmPaths.ts and bridge/overlay/overlayPaths.ts `contained`, bridge/drm/runnerCrossover.ts
    `isContained`, directLaunch/launchWithoutSteam.ts `isInside`, gameDrmLaunch.ts `drmBottleWinPath`: no Rust owner
    (gamelib-engine `launch/watch.rs` builds the non-Steam `C:` form separately). Segment rule.
  - steam/bottleProcessMonitor.ts `deriveWindowsPrefix`: the two-dot text-prefix clause deleted; the existing
    any-`..`-segment clause already refuses traversal.
  - jest.setupContainment.ts (two lines), testUtils/fakeHomeProfile.ts, testUtils/fakeSafetyRust.ts: test-only.
    Segment rule; the `gamelib-jest-run-` name test still follows at the first two, so nothing they accept changes.
- Rust: no `src-tauri/` file, golden, vector, fixture or deltas.json changed (`git status --porcelain -- src-tauri`
  showed only the pre-existing, unrelated `gamelib-steamlib/tests/boot_bounds.rs`). No Rust owner changed: the two
  owners touched in spirit (steampoll `remove_copy` and `mac_arch.rs` `contained`) already accepted a two-dot name,
  and the steampoll fixtures hold no two-dot name (planning grep, 0 hits).
- RED at the pre-fix code:
  - rendererPathGuard.test.ts: `1 failed, 39 passed, 40 total`, `allows a name that only begins with two dots, as
    resolveContainedPath does` (threw `PathContainmentError`).
  - settingsFlows.test.ts: `1 failed, 22 passed, 23 total`, the `a..b` case (`mockedGameConfigGet` was called with
    `"a..b"`). The `..foo` drop and the single-dot control passed before and after.
  - cache.test.ts: `2 failed, 18 passed, 20 total`, the new `keeps a store name that only begins with two dots` (threw
    `refusing a store path that resolves outside`) plus the pre-existing Windows NON-VACUITY case.
  - macArch.test.ts `-t 261204-9n7`: `2 failed, 22 skipped, 24 total` (`Received: null` and `[]`).
  - library.installRoot.test.ts: `1 failed, 12 passed, 13 total`, `a child named like ..x is inside`.
  - steamDirectRemovalSafety.test.ts: `1 failed, 14 passed, 15 total`, the `..Hoard` uninstall (refused with
    `install_path does not resolve inside any known root`).
  - games.test.ts `-t drmBottleWinPath`: `1 failed, 772 skipped, 1 passed, 774 total` (`Received: null`).
- Run on this Windows host, after the fixes: rendererPathGuard `40 passed, 40 total`; settingsFlows `23 passed, 23
  total`; cache `1 failed, 19 passed, 20 total` (only the pre-existing NON-VACUITY case); macArch `-t 261204-9n7` 2
  passed; library.installRoot `13 passed, 13 total`; steamDirectRemovalSafety `15 passed, 15 total`; games.test.ts
  `-t drmBottleWinPath` 2 passed. Related suites diffed at assertion level against the 278-suite baseline (43 suites
  red there, all pre-existing): Task 1 (230 suites), Task 2 (149) and Task 3 (175) each showed 0 new failing
  assertions. The infrastructure suites (fakeHomeIsolation, structuralContainment, testContainment, jestGlobalSetup;
  5 pre-existing failures) showed 0 new. steam-line-ceiling PASS, codecheck, eslint (0 errors) and scoped prettier
  clean.
- Owed to ubuntu jest (CI): the pre-existing Windows-local red cases in the touched suites, which this host cannot
  judge: cache NON-VACUITY, macArch's 9 path-form cases, bottleProcessMonitor (1), overlayPaths (1),
  steamBridgeKnownFixes (1), jestGlobalSetup (2) and structuralContainment (3).
- Out of scope, not containment checks of shipped code and outside the census (which excludes `__tests__`):
  `meta/knipRatchet.cjs` line 53 (a display path), and the `__tests__` helpers that use the same idiom on their own
  fixtures (enrichmentFlows, gameDetailsFlows, sidecarRejectionGuard, structuralContainment, testContainment, and
  steamDirectRemovalSafety's own `isInside`).

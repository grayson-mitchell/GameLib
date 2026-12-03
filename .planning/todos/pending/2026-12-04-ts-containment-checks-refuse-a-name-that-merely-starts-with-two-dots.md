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

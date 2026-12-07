---
phase: quick-261207-pbv
plan: 01
subsystem: testing
tags: [jest, backend-di-ceilings, nile, game-page, moduleNameMapper]
requires: []
provides:
  - installStateEntry.test.ts and gamePageLibraryRefetch.test.tsx with zero module mocks
  - frontend jest moduleNameMapper entries for svg?url, raster images and sanitize-html
affects: [pre-push gate meta/backendDiCeilings.cjs]
tech-stack:
  added: []
  patterns:
    - "Reach collaborators through ManagerDeps (backend) or window.api (frontend), never jest.mock"
    - "Import jest cannot load goes through a moduleNameMapper stub, one stub file per distinct asset kind"
key-files:
  created:
    - src/frontend/__mocks__/assetUrlStub.js
    - src/frontend/__mocks__/sanitizeHtmlStub.js
  modified:
    - src/backend/storeManagers/nile/__tests__/installStateEntry.test.ts
    - src/frontend/jest.config.js
    - src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx
    - src/frontend/screens/Game/GamePage/index.tsx
key-decisions:
  - "GamePage imports LaunchOptionSelector from its own module (documented plan fallback taken)"
requirements-completed: [QUICK-261207-pbv]
metrics:
  duration: ~25m
  completed: 2026-12-07
status: complete
commits: 2
plan_head_before: 4885de4ef3bfdadf8e86c7a99e9484ae04dd2ae1
plan_head_after: 832a808093d29b00f106942e0e8c1821afe17efe
actuals:
  tokens: 9000
  tasks: 2
  commits: 2
---

# Phase quick-261207-pbv Plan 01: Remove jest.mock from the two Amazon tests Summary

Both flagged tests now declare zero module mocks, keep every case and expectation, and pass; `node meta/backendDiCeilings.cjs` is green with no baseline or gate edit.

Gate line: `backend-di-ceilings: PASS childProcess=1 (1 files) jestMock=1183 (303 files) sanctioned=1`

## Seam that replaced each removed mock (11)

installStateEntry.test.ts (6):

| Removed mock | Replacement |
| --- | --- |
| `graceful-fs` (in-memory installed.json / library.json) | Real files under a `mkdtempSync` root, `createTestAppPaths(ROOT)` passed as `paths` to both `createTestManagerDeps` calls; `writeInstalled` / `writeLibrary` helpers; temp dir removed in `afterAll` |
| `../setup` | INSTALL_PATH is `join(ROOT,'games','Entry')`, never created; real `setup()` finds no fuel.json and returns early on Windows, skipped by `isWindows` elsewhere |
| `backend/utils` (`getFileSize`) | Real `getFileSize(1234)` used in `INSTALLED_FIELDS` |
| `../user` | `get_nodefault` plain function on the nile configStore stub (truthy for `'userData'`) |
| `backend/signInProbe/verdict` | Real `applySignInVerdict` (resolves `unchanged`; no override needed) |
| `backend/humbleshortcuts/shortcuts` | Real helpers via the `deps.requestRustInvoke` test-host default (resolves undefined); `jest.spyOn(game,'addShortcuts')` kept |

gamePageLibraryRefetch.test.tsx (5):

| Removed mock | Replacement |
| --- | --- |
| `gamelib_card.svg?url` (virtual) | moduleNameMapper `\.svg\?url$` -> `assetUrlStub.js` |
| `StoreLogos` | Real module; raw svg/png resolve through the mapper |
| `sanitize-html` | moduleNameMapper `^sanitize-html$` -> `sanitizeHtmlStub.js` (identity, ESM-only real package) |
| Settings components barrel | Real component, via the fallback below |
| `frontend/helpers` | `getGameInfo` branch in the `window.api` proxy records calls; `getInstallInfo` explicit null |

## Settings-barrel fallback: needed

Yes. With the mapper in place the real barrel still failed to load: `DisableController` -> `helpers/gamepad.ts` calls `structuredClone` at module load, which the jsdom test environment lacks (`ReferenceError: structuredClone is not defined`). Per the plan, `GamePage/index.tsx` now imports `LaunchOptionSelector` from `frontend/screens/Settings/components/LaunchOptionSelector` (the barrel only re-exports that default, so same component, behaviour-free).

## Mutation check

Removed `amazon.library` from the refetch useEffect dependency list in GamePage/index.tsx. Result: exactly one failure, `Test 2: a nile library push refetches this page's game info`; Test 1 and the legendary, gog and steam rows passed. Line restored with Edit; `git diff` on index.tsx shows only the fallback import change.

## Verification

- installStateEntry: 11/11 pass; gate no longer lists it.
- Frontend: 16 suites / 346 tests pass (refetch suite plus the 15 regression suites).
- `meta/backendDiCeilings.cjs` and `meta/backendDiCeilings/` byte-identical to HEAD.
- prettier clean over every written path (plus index.tsx); eslint 0 errors (index.tsx has 13 pre-existing warnings, none from this change).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Settings barrel loads `structuredClone` at import under jsdom**
- **Found during:** Task 2
- **Fix:** the plan's documented LaunchOptionSelector import-path fallback
- **Files modified:** src/frontend/screens/Game/GamePage/index.tsx
- **Commit:** 832a80809

**2. [Rule 3 - Blocking] Real LaunchOptionSelector crashed on the proxy's default null**
- **Found during:** Task 2
- **Issue:** `getLaunchOptions` resolved null, so `useLaunchOptions` read `null.length`.
- **Fix:** the test's `window.api` proxy returns `[]` for `getLaunchOptions` (test-only).
- **Files modified:** gamePageLibraryRefetch.test.tsx
- **Commit:** 832a80809

## Known Stubs

`sanitizeHtmlStub.js` is an intentional identity (jest-only, documented in its header; the real package is ESM-only). Not a goal-blocking stub.

## Commits

- db64cdbab test(quick-261207-pbv): installStateEntry runs with zero module mocks
- 832a80809 test(quick-261207-pbv): gamePageLibraryRefetch runs with zero module mocks

## Self-Check: PASSED

Created files exist, both commits present, gate PASS, suites green.

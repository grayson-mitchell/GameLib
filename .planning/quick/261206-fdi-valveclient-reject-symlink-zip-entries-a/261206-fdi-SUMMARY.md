---
phase: quick-261206-fdi
plan: 01
subsystem: steam-bridge-drm
tags: [valveClient, unzip, zipinfo, symlink]
status: complete
key-files:
  modified:
    - src/backend/storeManagers/steam/bridge/drm/valveClient.ts
    - src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts
actuals:
  tasks: 2
  commits: 2
plan_head_before: be0f1d807f4eaec9d0237430b4cf080622606f77
plan_head_after: 062656c11e5e58734ebee9f30195dd81f7cd8765
commits: 2
---

# Quick 261206-fdi: Valve package listing refuses non-regular entries

`ensureValveClient` now lists the Valve package with `unzip -Z` (zipinfo short format) and refuses a symlink, directory or other non-regular DLL entry at the listing, before extraction. The result no longer depends on what the host unzip does with a symlink.

## What changed

- `valveClient.ts`: the listing call uses `-Z`. `LIST_LINE_RE` captures mode, size and name. `parseListing` checks, in order, missing (`package lacks`), mode not starting with `-` (`<name> is not a regular file`), then size range. A Windows-made package (`-rw-a--` on host `fat`) passes. The post-extract `lstat` check and `unzip listing failed` stay.
- `valveClient.test.ts`: the oversize mock uses zipinfo lines and asserts `toBe('-Z')`. New tests cover the real-unzip symlink fixture (one call, `-Z`, exact cause), fat-host acceptance, directory rejection and the `caution: filename not matched` line. The `createRunUnzip` null-exit test uses `-Z`.

## Commits

- df5a59b90: fix, listing with `-Z` and non-regular rejection (RED confirmed first: 3 failures)
- 062656c11: test, parser pinned on fat-host, directory and not-matched listings

## Verification

- `npx jest src/backend/storeManagers/steam/bridge/drm`: 339 passed, 1 skipped, 0 failed (HEAD had 1 failed).
- `rejects a symlink entry` passes unedited.
- `pnpm codecheck` clean; prettier clean on both paths. Grep gates met (`'-l'` 0, `'-Z', zipPath` 1, `is not a regular file` 3, `toBe('-Z')` 2, ` fat ` 3).
- Not live-verified: no real Valve CDN package was fetched. The fat-host mocked listing stands in for a Windows-made package.

## Deviations from Plan

None. Plan executed as written. Both commits went to `main` (sequential executor on the main tree).

## Known Stubs

None.

## Self-Check: PASSED

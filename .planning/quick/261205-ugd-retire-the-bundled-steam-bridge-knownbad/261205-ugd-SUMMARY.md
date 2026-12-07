---
phase: quick-261205-ugd
plan: 01
subsystem: steam-bridge-routing
status: complete
tags: [steam, bridge, allowlist, known-bad, i18n, census]
requires: []
provides:
  - "bridge-allowlist.json at version 2 with seed only"
  - "known-bad taxonomy narrowed to drm-wrapped (Rust, TS type, reply validator, UI maps)"
affects:
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs
  - src/backend/storeManagers/steam/bridge/allowlist.ts
  - meta/bridgeCensus.ts
tech-stack:
  added: []
  patterns:
    - "throwaway python3 -I catalogue rewrite with a byte-identical round-trip assertion before write"
key-files:
  created:
    - .planning/todos/completed/2026-12-05-steam-bundled-known-bad-list-is-empty.md
  modified:
    - src/backend/storeManagers/steam/bridge/bridge-allowlist.json
    - src-tauri/crates/gamelib-steamlaunch/src/route.rs
    - src/backend/storeManagers/steam/bridge/allowlist.ts
    - src/backend/storeManagers/steam/bridge/bridgeRoute.ts
    - src/common/types/steam.ts
    - src/backend/storeManagers/steam/session/launchReplies.ts
    - src/frontend/state/SteamBridgeRouteNotice.ts
    - src/frontend/screens/Game/GamePage/components/bridgeRouteDisplay.ts
    - src/frontend/screens/Library/components/InstallModal/steamBridgeRouteLine.ts
    - meta/bridgeCensus.ts
    - public/locales/*/gamelib.json (49)
    - public/locales/*/gamelib.mt.json (48)
decisions:
  - "Retired the bundled knownBad list (user decision 2026-12-05); drm-wrapped comes only from a CEG verdict or a known fix drm: ceg"
  - "Kept bridge-allowlist.json at version 2 (D-04): every reader is compiled with the file and ignores unknown keys"
metrics:
  duration: "15 min"
  completed: 2026-12-05
actuals:
  tokens: 39600
  tasks: 3
  commits: 6
plan_head_before: 0bf168a70996b7348418412242c6a965a9c61ea4
plan_head_after: 2af6af13000688f20babb9812bcc1304f2a4ae38
---

# Quick 261205-ugd Plan 01: Retire the bundled Steam bridge knownBad list Summary

The bundled bridge knownBad list is gone. I removed it from `bridge-allowlist.json` (still version 2, seed only) and
from every reader: the Rust route, the TS allowlist, the TS resolver and the census. The known-bad taxonomy is now
`drm-wrapped` alone, from a CEG verdict or a known fix's `drm: "ceg"`, and the three retired strings are gone from
97 catalogue files. All 105 + 53 golden route cases replay unchanged.

## Tasks

| Task | Name | Commit | Files |
| ---- | ---- | ------ | ----- |
| 1 | Drop the knownBad field end to end (tracer) | e36b464b1 | bridge-allowlist.json, route.rs, allowlist.ts, bridgeRoute.ts, 3 tests |
| 2 | Narrow the known-bad reason to drm-wrapped | d17113a57 | route.rs, steam.ts, launchReplies.ts, 3 UI maps, 4 tests |
| 3 | Drop the catalogue strings and the census read; close the todo | 62faf5158, 19fb15ce5, 2af6af130 | 49 gamelib.json, 48 gamelib.mt.json, bridgeCensus.ts + test, todo |

`commits: 6` is the measured `rev-list` count over `0bf168a70..HEAD`. One of the six, `c32fad134` (docs(todos): close
the four Steam 15000/30000 ms boundary todos), was made by another session on main while this plan ran. Five are
this plan's.

## Verification

- `cargo test -p gamelib-steamlaunch`: every binary is ok and the lib has 70 passed (69 before). The `route::` filter
  has 12 passed (11 before), the extra one being `route_bundled_allowlist_still_reads_every_seed`.
- `golden_route`: 5 passed, `golden route: compared 105 floor 105` and `golden route bridge-route: compared 53 floor 53`.
  Both hold after Task 1 and again after Task 2.
- clippy `-D warnings` and `cargo fmt --check` are clean for `gamelib-steamlaunch`.
- Jest:
  - allowlist, bridgeRuntime and bridgeRoute: 75 passed.
  - launchReplies, SteamBridgeRouteNotice, bridgeRouteDisplay, steamBridgeRouteLine and bridgeRoute: 294 passed.
  - bridgeCensus plus the four meta i18n suites: 403 passed (bridgeCensus alone is 148).
- TDD RED for Task 2: with the tests edited and the source not, the new launchReplies rejected case failed (1 failed,
  198 passed). After the enum narrowed, it passed.
- `pnpm codecheck` prints nothing. eslint and scoped `npx prettier --check` are clean on every touched `.ts`/`.json`
  path that prettier sees. `public/locales/**` and `.planning/**` are prettier-ignored, so no check was run there.
- i18n: `lint-translations[gamelib]: 23328 findings, 0 hard failures` (unchanged) and `i18n-churn-guard: clean`. The
  Python shape check passes: every `steam.bridge.knownBad` block is exactly `drmWrapped`, and every sidecar keeps
  drmWrapped and lists none of the three.
- Censuses: no knownBad key lines in the JSON, no Rust reader/input lines, no TS reader lines, no quoted retired
  reasons in production `src`/`meta`, and no census reader lines. In the plan's prose these are "read 0".
- `pnpm planning-gates`: 12/12.
- I ran `graphify update .`. Its output is gitignored, so nothing from it was staged.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Census markdown fixture expected a non-DRM known-bad row to count as routed**
- **Found during:** Task 3
- **Issue:** The `formatCensusMarkdown` test builds a `known-bad` row with an empty detail and expected
  `3 of 3 routed`. After `isRoutedToBridge` became class-only (as the plan specified), every known-bad row is not
  routed, so the line reads `2 of 3 routed`.
- **Fix:** I updated the expectation to `2 of 3 routed` and added a one-line comment saying why. Real census output
  does not change, because the bundled list was empty and every live known-bad row was already the CEG row.
- **Files modified:** meta/__tests__/bridgeCensus.test.ts
- **Commit:** 62faf5158

**2. [Rule 3 - Blocking] Census test fixtures beyond the two `.bind` tests carried `knownBadReason`**
- **Found during:** Task 3
- **Issue:** Fifteen `knownBadReason: null` fixture lines, one of them the last property in an object, plus the
  "bundled known-bad list classifies known-bad" test, would no longer typecheck once the input field was removed.
- **Fix:** I removed every `knownBadReason: null` line. The bundled-list classification test now feeds CEG markers and
  is retitled "a title with detected CEG markers classifies known-bad / drm-wrapped". The count stays exactly two tests
  fewer than HEAD.
- **Files modified:** meta/__tests__/bridgeCensus.test.ts
- **Commit:** 62faf5158

**3. [Rule 1 - Process] The todo-close commit carried only the rename**
- **Found during:** Task 3
- **Issue:** I staged both todo paths in one `git add`. The pending path no longer existed after `git mv`, so the
  `git add` aborted on that pathspec, and `19fb15ce5` committed the R100 rename without the Resolution content.
- **Fix:** A follow-up commit, `2af6af130`, adds the Resolution section. I did not amend, because another session was
  committing to main at the same time. Task 3 therefore has three commits, not the planned two.
- **Commit:** 2af6af130

**4. [Discretion] Lifted-title allowlist tests that had no remaining assertion**
- **Found during:** Task 1
- **Issue:** The Unclaimed World and HOARD tests asserted only `knownBadReason()` null (plus a `knownBad` scan for
  HOARD), so dropping those calls would have left them empty.
- **Fix:** Each now asserts that its known-fix profile ships: `284100-steam.profile.json` names gst-libav, and
  `63000-steam.profile.json` has title HOARD. Both tests are retitled to say that. The ELEX test now asserts `has()`,
  and the XCOM test asserts it is not seeded. Both keep their note and known-fix assertions.
- **Commit:** e36b464b1

## Known Stubs

None.

## Threat Flags

None. No new surface: T-ugd-01 is mitigated by the new Rust seed test, T-ugd-02 by the allowlist test asserting that
the bundled file parses with no knownBad key, T-ugd-03 by the launchReplies rejected case, and T-ugd-05 by the
script's round-trip and presence assertions plus a clean churn guard.

## Self-Check: PASSED

- FOUND: .planning/todos/completed/2026-12-05-steam-bundled-known-bad-list-is-empty.md
- MISSING (as intended): .planning/todos/pending/2026-12-05-steam-bundled-known-bad-list-is-empty.md
- FOUND commits: e36b464b1, d17113a57, 62faf5158, 19fb15ce5, 2af6af130

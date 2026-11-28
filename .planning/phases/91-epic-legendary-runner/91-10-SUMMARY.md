---
phase: 91-epic-legendary-runner
plan: 10
subsystem: testing
tags: [legendary, epic, oracle, golden, eos-overlay, extra-info, game-override, sdl, http-recorder, scripted-runner]

requires:
  - phase: 91-03
    provides: the redacted legendary transcripts and the fixture leak scan
  - phase: 91-04
    provides: the eos-overlay transcripts (size probe, install, info yes/no, enable, disable, remove)
  - phase: 91-06
    provides: the oracle harness (withLegendaryOracleProfile, writeOrCompareGolden, syncManifest, writeOrCheckSeed) and the scripted runner with its recording abort registry
  - phase: 91-08
    provides: libraryRig (a real LegendaryLibraryManager over a seeded fake profile)
provides:
  - "src/backend/storeManagers/legendary/__tests__/oracle/eos.oracle.test.ts: the eight real eos_overlay.ts functions over the scripted runner, on macOS, Windows and Linux"
  - "golden/eos: 53 cases and 3 seeds, MANIFEST { count: 53, floor: 53 }"
  - "src/backend/storeManagers/legendary/__tests__/oracle/extra.oracle.test.ts: getExtraInfo, getGameOverride and getGameSdl over the engine HTTP recorder"
  - "golden/extra: 27 cases and 3 seeds, MANIFEST { count: 27, floor: 27 }; recorded/extra: 27 case folders of exchanges.json and response bodies (20 carry a synthetic exchange, 6 carry a live one)"
affects: [91-17, 91-18]

actuals:
  tokens: 150000
  tasks: 3
  commits: 3
plan_head_before: 07f9242794820638ab83c5168e24de2ba02ca047
plan_head_after: 80e46e9ff1158991cfa8fcebe1cee49981a3e58f

tech-stack:
  added: []
  patterns:
    - "an EOS case is an EosCase table row over an optional seed: a script (one runner step per eos-overlay call, matched by action and the -y flag), per-game settings, a setup that writes profile-dependent files (recorded in input.setupFiles) and a run; the golden records the rig's record plus runnerResults (the abort flag and error text of each run), abortCalls and whatever the case adds"
    - "the platform is injected (injectPlatform), so one macOS host records the Windows and Linux branches; a Linux prefix is a folder of the fake profile that holds, or lacks, a user.reg"
    - "the HTTP oracle installs the recorder in beforeAll, before the modules that make axiosClient are imported, and a test asserts axiosClient shares the dispatcher; each case calls installRecorder and finish, and a request interceptor on both axios instances records what left the code (method, URL, headers, body) into the golden"
    - "a live case may reach only the three public hosts (allowLive); every error, empty and content-type branch is a synthetic response, flagged in exchanges.json"

key-files:
  created:
    - src/backend/storeManagers/legendary/__tests__/oracle/eos.oracle.test.ts
    - src/backend/storeManagers/legendary/__tests__/oracle/extra.oracle.test.ts
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/ (53 cases, MANIFEST.json, seed/)
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/extra/ (27 cases, MANIFEST.json, seed/)
    - src-tauri/crates/gamelib-legendary/tests/fixtures/recorded/extra/ (27 case folders)
  modified: []

key-decisions:
  - "The GraphQL and store-content exchanges are live for Fortnite (app name Fortnite, sandbox fn), not the capture title: no namespace for the capture title is committed anywhere (it is a catalog id in the account's own legendary metadata), and an ad-hoc catalog search to find it was refused by the session's permission classifier and not worked around. The overrides document is live, the SDL is live for Fortnite (JSON) and for the capture title (an HTML page)"
  - "Profile-dependent files (an overlay installed in <tools>/eos_overlay) are written by the case and recorded in input.setupFiles with the path normalised; seeds hold only files with no profile path in them"
  - "The goldens of golden/extra are written with the legendary write flag only; GAMELIB_WRITE_ENGINE_GOLDEN is not used, and GAMELIB_EW_ORACLE=record plus GAMELIB_WRITE_LEGENDARY_GOLDEN=1 is the one recording run"
  - "The runner's answer to each EOS call (abort flag, error text) is recorded as runnerResults, so the abort-from-the-observer is pinned and not only inferred from abortCalls"
  - "Floors equal the counts (53 and 27), constants in the tests; the plan asks for at least 28 and 18"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "golden/eos: getStatus, getLatestVersion, updateInfo, install (installing and updating, the size probe aborted from its observer, the size set on the overlay's game entry, error returned, abort during the install, no size line), remove (literal true runs remove -y; 'true', 1, undefined, false and {} refused), enable, disable and isEnabled on macOS, Windows and Linux (valid wine prefix, proton prefix with pfx, invalid prefix, no appName, a game without settings), plus the Pitfall 13 Windows registry-path and Linux Vulkan-layer info variants, recorded from the real eos_overlay.ts over the scripted runner, 53 cases"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/legendary/__tests__/oracle/eos.oracle.test.ts (56 tests, compare mode; MANIFEST count 53 == floor 53)"
        status: pass
      - kind: unit
        ref: "src/backend/__tests__/legendaryFixtureRedaction.test.ts (the leak scan walks golden/eos and its seeds)"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden/extra and recorded/extra: getExtraInfo (no namespace, cached by namespace, offline, slug found live and not found, the slug request failing, each language mapping pt, zh_Hans, es, a plain one and none, the API missing productHome or its requirements falling back to the GraphQL sandbox query, no configuration, no Windows requirements, every fetch failing, the legendary_gameinfo write), getGameOverride (cached, fetched live and stored, no overrides in the answer, a failure rethrown with its warning) and getGameSdl (live JSON with __required first, a synthetic JSON, a live non-JSON page, a charset-qualified JSON content type, a failure answering []), 27 cases, with the request method, URL, headers and body pinned"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/legendary/__tests__/oracle/extra.oracle.test.ts (32 tests, compare mode, offline; MANIFEST count 27 == floor 27)"
        status: pass
      - kind: unit
        ref: "src/backend/__tests__/legendaryFixtureRedaction.test.ts (the leak scan walks golden/extra and recorded/extra)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The Windows registry-path and Linux Vulkan-layer info lines, the enable, disable, remove and install-run outputs, and every synthetic store response are written in the tests and labelled synthetic; a real Windows or Linux run, a real overlay install, and the capture title's own store page were not recorded"
    verification: []
    human_judgment: true
    rationale: "Whether the real Windows registry lines and Linux Vulkan lines have the shape assumed, and the capture title's own store pages, need a live run on those machines (Phase 99) or an operator-supplied namespace"

duration: about 40min
completed: 2026-11-29
status: complete
---

# Phase 91 Plan 10: golden/eos and golden/extra Summary

**The eight EOS overlay operations recorded from the real TypeScript over the scripted runner on three platforms (53 cases), and the Epic extra-info, game-override and selective-download fetches recorded over the engine HTTP recorder with live and synthetic exchanges (27 cases), before any Rust for them exists**

## Performance

- **Duration:** about 40 min
- **Tasks:** 3 (the first a tracer)
- **Commits:** 3 task commits (plus this summary and the state commit)
- **Files:** 158 changed in the plan (2 test sources, 80 goldens and manifests, 6 seed files, 70 recorded exchange files)

## Accomplishments

- `eos.oracle.test.ts` drives the real `getStatus`, `getLatestVersion`, `updateInfo`, `install`, `remove`, `enable`, `disable` and `isEnabled` of `eos_overlay.ts` through the 91-06 scripted runner with its recording abort registry, on a fresh fake profile, with the platform injected. Each golden holds `calls` (result or thrown error), `runnerCalls` (argv, env, abort id, log message prefix, `observes`), `runnerResults` (the `abort` flag and error text each run answered), `abortCalls`, `frontend` and `bus` messages, `logs`, plus `input` (the platform, per-game settings, files written into the profile, the script) and `meta.notes`.
- Install: the probe run (the real 91-04 capture) ends at its `Download size:` line, whose match aborts it from the observer (`runnerResults[0].abort` true, one `aborts.call` with the overlay app name), the size in bytes is set on the overlay's game entry, then the `-y` run feeds `onInstallOrUpdateOutput`, `done` is sent and the error is returned. Cases: fresh on macOS, Windows and Linux, `updating` when installed, a probe with no size line, the `-y` run failing, and a cancel during the `-y` run.
- `remove` runs `remove -y` only for the literal `true`; `'true'`, `1`, `undefined`, `false` and `{}` are each refused with the warning and no runner call (T-91-24). `enable`, `disable` and `isEnabled` pass `--prefix` only on Linux for a valid prefix: a wine prefix is the folder, a proton prefix is `<prefix>/pfx`, a folder with no `user.reg` runs nothing, and macOS and Windows carry no `--prefix` (D-07). This is the Linux overlay-on command sequence (`info --prefix`, then `enable --prefix`) D-28 asks for; the `legendarySetup` pre-launch that drives it is recorded with the launch goldens in 91.1.
- Pitfall 13: synthetic Windows `info` variants with registry-path lines and Linux variants with Vulkan-layer lines (each labelled in the case input) prove the enabled probe reads only the chunk that holds `Overlay enabled`, and that delivering the same output as one chunk reads a `Yes` from another line (candidate 5 below).
- `extra.oracle.test.ts` installs the engine recorder in `beforeAll`, before it imports the library rig and `backend/utils` (so `axiosClient` is made over the recorder's dispatcher, which a test asserts), then records 27 cases. Each golden holds the rig's record plus `requests` (method, URL, headers and body as they left the code, the GameLib User-Agent written `GameLib/<VERSION>`), `cacheWrites` (`legendary_gameinfo` by namespace, `legendary_games_override` under `gamesOverride`) and `input`. `recorded/extra/<case>/` holds the exchanges: live ones for the Fortnite slug query, store-content page and sandbox query, the overrides document and two SDL documents; synthetic ones for every error, empty and content-type branch.
- Compare mode runs offline: the recorder rejects a request with no recorded twin and fails a case that leaves a recorded exchange unrequested. The leak scan walks `golden/eos`, `golden/extra` and `recorded/extra` and passes.

## Task Commits

1. **Task 1: Tracer, one macOS EOS install (size probe aborted, then the -y install)** - `85a886d80` (feat). Tracer gate: the verify command was re-run end to end and passed, so expansion followed.
2. **Task 2: golden/eos, 53 cases** - `2e75dcc01` (feat)
3. **Task 3: golden/extra and recorded/extra, 27 cases** - `80e46e9ff` (feat)

**Plan metadata:** the docs commit that carries this file, STATE.md and ROADMAP.md.

## D-20 candidates

Kept as the TypeScript recorded them; the Rust plan that copies one files the todo (D-15). Case ids in brackets, without their `eos--` or `extra--` prefix.

1. **A declined prefix is silent.** `enable` with a prefix folder that holds no `user.reg` answers `{ wasEnabled: false }` with no log and no runner call (a `FIXME` in the TS says to notify the user); `disable` returns nothing and `isEnabled` answers `false` (`enable--linux-invalid-prefix-answers-not-enabled`, `disable--linux-invalid-prefix-runs-nothing`, `isEnabled--linux-invalid-prefix-is-false-with-no-run`).
2. **`getWinePrefixFolder` has an unused `runner` parameter** (default `'legendary'`, never passed by an EOS caller) and reads `getGame(appName).getSettings()` for a settings object it only partly uses; a game with no `wineVersion` makes `enable` throw a TypeError (`enable--linux-game-without-settings-throws`).
3. **The overlay's game entry gets two sizes.** `install` sets the probe's size in bytes with `setCurrentDownloadSize`, then the `-y` run's own `Download size:` line overwrites it with the MiB figure inside `onInstallOrUpdateOutput`, so the percent maths mixes the two (`install--macos-fresh`: `setCurrentDownloadSizeCalls` is `[258998272]`, the final size 247).
4. **The overlay has no game info, so every progress line logs an error.** Each progress message logs `Requested game 98bc... was not found in library`, then `Could not get game info for 98bc..., returning empty object`, then `Progress for : ...` with an empty title.
5. **The enabled probe is a per-chunk substring test.** It reads `Overlay enabled` and `Yes` from the same chunk, so output delivered as one chunk with `Overlay enabled: No` and a `Yes` on another line answers `true` (`isEnabled--windows-registry-lines-in-one-chunk-read-a-yes-from-another-line`); the same lines one per chunk answer `false`.
6. **A probe that never prints `Download size:` sends no progress.** The size stays 0, the percent is never a number, and the install run is silent until `done` (`install--macos-probe-without-a-size-line`).
7. **A cancelled or failed install still ends `done`.** An abort during the `-y` run returns no error and sends `done`; a failing run returns the error text and sends `done` (`install--macos-aborted-during-the-install-run`, `install--macos-install-error-is-returned`).
8. **`getLatestVersion` reads `overlay_version.json` whether or not the overlay is installed**, runs `status` only when installed with no file, and answers `''` with an error log when the file is still missing afterwards (`getLatestVersion--macos-version-file-present-not-installed`, `...-file-still-missing-logs-an-error`).
9. **The namespace and the slug are interpolated into the GraphQL query text** (`catalogNs(namespace: "<ns>")`, `sandbox(sandboxId: "<ns>")`), with no escaping: a namespace with a quote would break the query (every `getExtraInfo` case's `requests` body).
10. **An empty configured language makes the URL `.../api//content/products/<slug>`**, and any language other than `pt`, `zh_Hans` and `es` is used as is, so `fr` and the like reach the API unmapped (`getExtraInfo--no-language-configured-leaves-an-empty-path-segment`, `...-language-fr-is-used-as-is`).
11. **A failing slug request is logged and falls back to the title-derived slug** (lower case, anything but `a-z` and space removed, spaces to `-`): `Oracle Quest` becomes `oracle-quest` (`getExtraInfo--slug-request-failing-uses-the-title-derived-slug`); a title with digits loses them.
12. **A product page with no `requirements.systems` throws inside the parse** (`TypeError ... reading '0'`), is logged as `Failed to get info from Epic API`, and the sandbox query answers (`getExtraInfo--api-page-without-requirements-throws-and-falls-back`). Only Windows requirements are read from the sandbox answer; the macOS ones are requested and ignored.
13. **Both the failure and the empty case end in `Error Getting Info from Epic API` and are not cached**; a successful answer is written once under the namespace and never expires through this code path (`cacheWrites`).
14. **`getGameSdl` compares the content type with `===` to `application/json`**, so a real JSON answer with `; charset=utf-8` answers `[]` and logs `No Selective Download data found` (`getGameSdl--json-with-a-charset-is-not-application-json`); the site answers its HTML page with status 200 for an unknown app, which the same check turns into `[]` (`getGameSdl--live-non-json-content-type-answers-empty`).
15. **`getGameOverride` rethrows after a warning and never caches an answer without `game_overrides`** (it returns `undefined`); a cached value is returned with no request (`getGameOverride--failure-is-rethrown-after-a-warning`, `...-response-without-overrides-stores-nothing`).
16. **The GraphQL and store-content calls use bare `axios`, the overrides and SDL calls `axiosClient`.** The first group sends only the headers the code sets (the `EpicGamesLauncher` User-Agent on GraphQL, `Accept` and nothing else on store-content, where axios's own `axios/<version>` User-Agent is added by its http adapter and so is not in `exchanges.json`); the second sends the GameLib User-Agent and a 10 s timeout. 91-18's Fetch replay matches the URL and method and names any header difference.

## Deviations from Plan

**1. [Rule 3 - Blocked] The capture title's namespace is not available, so the live GraphQL and store-content exchanges are for Fortnite**
- **Found during:** Task 3
- **Issue:** the plan records the capture title's slug query, store-content page and sandbox query live. The query needs the title's sandbox id, which is a catalog id kept in the account's own legendary metadata; no committed fixture holds it (the 91-03 and 91-04 transcripts are redacted of it or never carried it), and reading the operator's real profile is outside this plan. An ad-hoc catalog search request to find it was refused by the session's permission classifier, and was not retried by another route.
- **Fix:** the GraphQL slug query, the store-content page and the sandbox query are live for Fortnite (a public first-party title, app name `Fortnite`, sandbox `fn`). The overrides document is live, the SDL is live for Fortnite (an `application/json` document) and for the capture title (the site answers an HTML page, which is the non-JSON branch). Every branch the capture title would also exercise is covered, and a later plan or the operator can add the capture title's own pages by editing one seed and re-recording.
- **Files modified:** `extra.oracle.test.ts`, `recorded/extra/`, `golden/extra/`
- **Committed in:** Task 3 (`80e46e9ff`)

**2. [Rule 1 - Bug] A synthetic path looked like a home directory and failed the leak scan**
- **Found during:** Task 2
- **Issue:** the Windows and Linux `info` variants named `C:\Users\Oracle\...` and `/home/oracle/...`; `legendaryFixtureRedaction.test.ts` flagged five goldens as a Windows or Linux home path.
- **Fix:** the synthetic paths are `C:\Games\Oracle\eos_overlay` and `<HOME>/eos_overlay`.
- **Files modified:** `eos.oracle.test.ts`, `golden/eos/`
- **Committed in:** Task 2 (`2e75dcc01`)

**3. [Rule 1 - Bug] A synthetic JSON SDL answer used the wrong content type**
- **Found during:** Task 3
- **Issue:** the synthetic SDL document carried `application/json; charset=utf-8`, which `getGameSdl` rejects (candidate 14), so the case recorded `[]` instead of the list it was written to pin.
- **Fix:** that case answers exactly `application/json`; a separate case pins the charset-qualified answer.
- **Files modified:** `extra.oracle.test.ts`
- **Committed in:** Task 3 (`80e46e9ff`)

**Total deviations:** 3 (1 blocking, 2 bugs found and fixed before commit). **Impact:** one live recording is for a different public title than the plan names; every file and manifest the plan lists is present and over its floor.

## Issues Encountered

- `pnpm find-deadcode` still fails only on the findings 91-03 introduced (see `deferred-items.md`); nothing new from this plan.
- The plan's `GAMELIB_WRITE_ENGINE_GOLDEN` flag is not used: golden/extra is written with `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` (the plan said to keep the legendary write flag), and the recorder's own mode is `GAMELIB_EW_ORACLE=record` for the one recording run.
- A re-record replaces the live bodies (the Fortnite store page and the overrides document change over time); the committed recording is what compare mode replays, so it is stable until someone re-records.
- The plan's `gsd-plan-head-before` ledger was not written (the sandbox refuses a write under the shared git directory); `plan_head_before` is the HEAD at the start of the plan (`07f924279`) and `commits` is `git rev-list --count 07f924279..HEAD` before this summary (3).
- No live operator step is owed by this plan. Nothing was pushed; the three-OS CI compare of the goldens is owed (D-32b).

## Known Stubs

None.

## Threat Flags

None. T-91-23: only public endpoints were recorded, with no account credential or cookie in any request (the requests carry only `Accept`, `Content-Type` and a User-Agent), and the leak scan walks `recorded/extra` and passes. T-91-24: golden/eos pins the literal `confirmed === true` gate with string, number, undefined, false and object refusals. T-91-SC: no package was installed.

## Next Phase Readiness

- 91-17 replays golden/eos: the argv (with `--prefix` only on Linux, `<prefix>/pfx` for proton), abort ids, `runnerResults`, status and progress messages, the size set on the overlay's game entry and the logs are recorded; the Pitfall 13 variants are synthetic until a real Windows or Linux run (Phase 99).
- 91-18 replays golden/extra through `Fetch::Replay` over `recorded/extra`: the requests (method, URL, headers, body) and the `legendary_gameinfo` and `legendary_games_override` writes are recorded; candidates 9, 10, 12 and 14 are the ones a port is most likely to change by accident.
- D-20 candidates 1 to 16 are the list a Rust plan files todos from.

## Self-Check: PASSED

- Files: `eos.oracle.test.ts`, `extra.oracle.test.ts`, `golden/eos/MANIFEST.json`, `golden/extra/MANIFEST.json` and `recorded/extra/` present.
- Commits `85a886d80`, `2e75dcc01` and `80e46e9ff` are ancestors of HEAD.
- Acceptance: eos MANIFEST count 53 == floor 53 (>= 28); extra MANIFEST count 27 == floor 27 (>= 18); the tracer case records the probe run answered `abort: true` after one `aborts.call` with the overlay app name, then a second run with `-y`; the remove cases include `'true'`, `1` and `undefined`, each refused with no runner call; the Linux proton cases record `--prefix <HOME>/prefixes/proton/pfx`, and the macOS and Windows enable cases record no `--prefix`; `recorded/extra` holds live exchanges for GraphQL, store-content, the overrides document and the SDL, and the compare run makes no network request (an unrecorded request fails the case); `jest.mock(` count over the new files is 0.
- Plan verification: `eos.oracle.test.ts`, `extra.oracle.test.ts`, `legendaryFixtureRedaction.test.ts`, `fakeHomeIsolation.test.ts`, the harness test and all the 91-06 to 91-09 oracles pass in compare mode (589 tests over 12 suites); `tsc --noEmit`, eslint and `prettier --check` are clean over the two test sources.

---
*Phase: 91-epic-legendary-runner*
*Completed: 2026-11-29*

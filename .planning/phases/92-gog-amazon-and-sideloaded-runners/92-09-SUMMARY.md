---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 09
subsystem: testing
tags: [jest, oracle, golden, gogdl, library, refresh, overlay, install-info, updates, d-09]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-05 (recorded/real/library-refresh exchanges, the auth-cached, info-*, import-scratch-copy transcripts, the prettier-ignore, gogFixtureRedaction); 92-06 (the gogOracle harness: withGogOracleProfile, scripted runner, scripted HTTP, golden and manifest helpers)"
provides:
  - "library.oracle.test.ts: the golden/library recorder (LIBRARY_FLOOR 93) over the real GOGLibraryManager and GOGGame"
  - "golden/library: 93 cases, MANIFEST.json { count: 93, floor: 93 }, deltas.json {}"
affects: [92-18, 92-19, 92.1]

actuals:
  tokens: 300600   # chars/4 over the three task commits' diff (1202479 chars; the 93 goldens, 1.1 MB, are nearly all of it)
  tasks: 3
  # MEASURED: `git rev-list --count plan_head_before..HEAD` reads 3, and all three are 92-09 commits.
  commits: 3
plan_head_before: 647e5bd3d04c859e6037fdd8f63eb98186188e73
plan_head_after: 843f9c764626832d66b1b3ed2d6120a7eb23bdaa

tech-stack:
  added: []
  patterns:
    - "Family helpers live in the oracle test file (no gogOracle edit): spies on the logger, the five gog stores, callRunner, the axios adapters, setTimeout (sleeps fire on the next microtask) and the gog runner log writer feed one timeline"
    - "Store hooks: a case registers `after(store, op, nth, run)` and the recorder runs it after that call, so a cache clear or a sign-out lands at an exact write of the pass (D-11)"
    - "A branch-password guard: the sentinel runs through the TS and is written as <TOKEN> at its recorded sites; anywhere else throws `password leaked into <field>`"
    - "Seeds name paths with <HOME>, <CONFIG> and <TOOLS> placeholders, so a golden's input is the same on every host"

key-files:
  created:
    - src/backend/storeManagers/gog/__tests__/oracle/library.oracle.test.ts
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/library/ (93 cases, MANIFEST.json, deltas.json)
  modified: []

key-decisions:
  - "The golden shape is { family, case, platform, entry, input: { args, seed, premise? }, reply, runnerCalls, delivered, result, rust, threw, replyNote, timeline, logs, http, sleeps, emits, runnerLog, store: { calls, before, after }, memory: { library, installedGames }, disk, extra }. result is the entry's return value (an array of { call, result } for a table case)"
  - "apiInfoCache values are recorded as digests (id, etag, external_id, type): the gamesdb body is already inlined in `http`, and the cache holds that body plus its etag"
  - "http exchanges inline each response body as `body` (text) or `bodyBase64` (a deflated manifest), and a galaxy URL carries <USER_ID> decoded"
  - "D-09: the two BEFORE-cases carry input.premise D-09 (overlay--darwin--missing-install-folder, overlay--darwin--missing-install-folder-refresh) and so does offline-installer--darwin--missing-folder-skipped; deltas.json stays {}"
  - "D-11: race, mid-batch clear, joined refresh, concurrent callers, clear-every-pass and sign-out-mid-pass are parity cases with no deltas.json entry"

patterns-established:
  - "Case ids are <entry>--<platform>--<variant>; a table case is <entry>--<platform> with input.args.steps and an array result"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan records one golden family and does not close it

duration: 18min  # by file clocks, 08:13 to 08:31 on 2026-12-12
completed: 2026-12-12
---

# Phase 92 Plan 09: golden/library Summary

**golden/library records 93 cases of the deployed GOG TS library: refresh over the real recorded exchanges, the D-11 clear races, the installed overlay with the D-09 BEFORE-case, boot init, install info over the real `info` transcripts, updates, builds, branch passwords, game-info reads and extra info, byte-stable and leak-clean, for 92-18 and 92-19 to replay.**

## What was built

- `library.oracle.test.ts` (one file, no `gogOracle` edit) drives the real `GOGLibraryManager` (`profile.gog`) and `GOGGame` (`profile.game`) over the real `runRunnerCommand` and `createRunnerAdapter`, in a fresh `createFakeHomeProfile()` through `withGogOracleProfile`. Spies only record and pass through, except the four that stand in for a clock, a queue and a file: the `setTimeout` spy, the online callbacks and the mac-arch sweep registration of `init`, and the gog runner log writer. No `jest.mock`.
- Replies (D-05): the tracer replays the real `library-refresh` galaxy page and two gamesdb answers and the real `auth-cached` transcript, on all three platforms. `install-info--darwin--{real-windows, real-osx, unknown-app}` reply with the real `info-*` transcripts and the boot manifest restore with the real `import-scratch-copy`. Every other reply is labelled synthetic (`replyNote`, and `synthetic: true` on the exchange). Builds replies are all synthetic.
- `LIBRARY_FLOOR = 93` sits beside the comparison, `MANIFEST.json` is `{ count: 93, floor: 93 }`, `deltas.json` is `{}`, and the empty-list, platform-in-id, password-guard and parse-error self-tests are in the file.

## Case ids (93)

- refresh (21): `refresh--{darwin,linux,win32}--single-pass` (real exchanges), `refresh--darwin--{offline, signed-out, galaxy-error, galaxy-paginated, galaxy-page-two-empty, non-gog-platform-filtered, gamesdb-404, gamesdb-cached, gamesdb-etag, partial-fetch-failure, cloud-saves, all-fetches-fail}`, `refresh--linux--no-cloud-saves-on-linux`, and the D-11 cases `refresh--darwin--{race, mid-batch-clear, joined-refresh, concurrent-callers, clear-every-pass, sign-out-mid-pass}`
- overlay (7): `overlay--darwin--{numeric-id-installed, folder-name-empty-survives-refresh, appname-missing-dropped, getgameinfo-falls-back-to-store, install-and-game-info-mutates-cache, missing-install-folder, missing-install-folder-refresh}`
- mac-arch (3): `mac-arch--darwin--{cached-and-stored, stored-only, not-in-library}`
- init (14): `init--darwin--{order, manifest-restore-gen1, manifest-restore-gen2, manifest-exists-skip, linux-install-skip, import-unparseable, no-current-build, redist-no-manifest, redist-count-differs, redist-build-id-differs, redist-same, redist-manifest-unreadable}`, `init--{linux,win32}--mac-arch-candidates`
- install info (15): `install-info--darwin--{cache-hit, offline-no-cache, offline-cached, signed-out, no-game-data, real-windows, real-osx, unknown-app, no-content-system-api, unparseable-stdout, not-in-library-refreshes, mac-alias-osx, branch-and-build, private-branch-password, preferred-language}`
- updates (10): `updates--darwin--{offline, pinned-skipped, etag-200-new, etag-304, meta-url-fallback, cdn-error-is-304, linux-installer-current, linux-installer-new, linux-no-product-api}`, `pinned-status--darwin`
- builds and passwords (4): `builds--darwin--{token, password}`, `branches--darwin--from-info`, `branch-password--darwin`
- read tables (8): `is-native--{darwin,linux,win32}`, `launch-options--darwin`, `executable--{darwin,win32}`, `product-api--darwin`, `linux-installer-languages--darwin`
- offline-installer (6): `offline-installer--darwin--{dlc-changed-manifest-rewritten, build-changed-reimports, unchanged, linux-skipped, resume-file-skipped, missing-folder-skipped}`
- extra info (4): `extra-info--{darwin,linux,win32}`, `extra-info--darwin--no-store-url`

## Quirks recorded as-is (D-13)

- (a) `refresh--darwin--gamesdb-404`: a 404 counts as fetched, so the game drops out of the written library.
- (b) `refresh--darwin--galaxy-page-two-empty`: an empty page after a full one empties the list, so nothing is written and no gamesdb request is made.
- (c) `overlay--darwin--install-and-game-info-mutates-cache`: `getInstallAndGameInfo` sets `is_installed` and `install` on the object the store returned. The store returns a fresh object each read, so the mutation never reaches the store or the file (`extra.storeAfterFirstCall`, `extra.libraryFile`).
- (d) `install-info--darwin--private-branch-password`: the password is in the argv and the `gog_install_info` key; `builds--darwin--password`: it is in the builds url query.
- (e) `updates--darwin--linux-no-product-api`: a linux install with no product-api answer is reported updateable.
- (f) D-09, `overlay--darwin--missing-install-folder{,-refresh}` and `offline-installer--darwin--missing-folder-skipped`: an installed entry whose folder is missing reads as installed with no marker, and `checkForOfflineInstallerChanges` returns silently.
- (g) New: `gamesdb-cached`. A cache entry seeded from an earlier run is never used inside a refresh pass. `use_in_memory()` copies the file's contents, and the file nests the `__timestamp.<key>` entries under one `__timestamp` object, so the batch map has no timestamp for the key and `CacheStore.get` returns the fallback. The first lookup of each game therefore always misses. The case lists Alpha twice: the second Alpha is served from the batch with no request (and lands twice in the written library, the case's other recorded oddity). `gamesdb-etag` shows the same: the seeded etag is not sent.
- (h) New: `install-info--darwin--unknown-app`. The real transcript exits 1, so the result settles to stdout empty and stderr `Process exited with code 1`, and the "Game doesn't support content system api" branch is not reached. It returns `undefined`. The synthetic `no-content-system-api` case (exit 0) takes that branch.
- (i) `refresh--darwin--sign-out-mid-pass`: the sign-out clears the caches, the pass drops its batch, the second pass sees nobody signed in and writes nothing. `refresh--darwin--all-fetches-fail`: 10 waits of 2000 ms, `discard`, and `store.before` equals `store.after`.

## Deviations from Plan

### Plan wording that the TS does not meet (recorded, not worked around)

**1. [Rule 1 - plan acceptance] `.store.after.games` carries one installed entry, not none**
- **Found during:** Task 1
- **Issue:** the acceptance line `jq '[.store.after.games[]|select(.is_installed==true)]|length' == 0` reads 1 on `refresh--darwin--single-pass`: the persisted list holds the `gog-redist` entry, which the TS writes with `is_installed: true` and `install: { is_dlc: true }`.
- **Fix:** none (D-13: the TS is the oracle). Every real game in the list is `is_installed: false` (0 once `gog-redist` is excluded), and `memory.library` holds the installed overlay.
- **Files modified:** none. **Commit:** 7da78dca30

**2. [Rule 1 - plan wording] The builds `password=` query is `REDACTED`, not `<TOKEN>`**
- **Found during:** Task 3
- **Issue:** the plan names four sites where the branch password is written `<TOKEN>`, one being the builds `password=` query. The 92-06 scripted HTTP already records a key-like query parameter (`password` among them) as `REDACTED`, and the plan forbids editing it.
- **Fix:** none needed: the sentinel never reaches a golden there. The guard writes `<TOKEN>` at the other three sites (argv slot, `gog_install_info` key in calls, timeline and snapshots, `privateBranches` value) and throws elsewhere; `cat golden/library/*.json | grep -c oracle-branch-pw` is 0. A case that reads the password (`branch-password--darwin`) masks it itself before returning.
- **Files modified:** none. **Commit:** 843f9c764

**3. [Rule 3 - plan case] `gamesdb-cached` could not be built as described**
- **Found during:** Task 2
- **Issue:** the plan's "an `id`: no GET" never happens for an entry seeded from an earlier run (quirk g).
- **Fix:** the case seeds such an entry (it is ignored, and the golden shows that) and lists one game twice, which does reach the in-pass cache.
- **Files modified:** library.oracle.test.ts. **Commit:** 9f0015fd18

**4. [Rule 2 - not edited] `gogFixtureRedaction` FILES_FLOOR stays 101**
- The tree is 200 files now (92-08 raised nothing either). The plan does not list the file in `files_modified`, so the floor is left for the plan that owns it. It is a vacuous-pass guard (101 against 200), not a failure.

## Harness additions

None: `git status --porcelain src/backend/testUtils/gogOracle` is empty.

## Authentication Gates

None.

## Known Stubs

None. Every recorded value comes from the TS run.

## Threat Flags

None: no new network endpoint, auth path or schema; the test reads no host profile and reaches no network.

## Observations for later plans

- The tracer and the `refresh--*--single-pass` cases seed an installed game whose folder does not exist, so `checkForOfflineInstallerChanges` skips them silently, the same shape as D-09. Their overlay (`memory.library[].is_installed`) is what 92-18 replays; the D-09 delta applies to the cases carrying `premise: 'D-09'` only.
- `init--*` cases start offline so `refresh()` makes no request, then flip the monitor online and run each stored callback. `usedDownloadQueue` is the only redist fact recorded (the queue element is 92-11's).
- `executable--*` results use `/` separators on every host (the case normalises them), because `path.join` follows the host.
- `jsonStep` bodies for `galaxy` pages carry `certificate: <TOKEN>`; the redaction gate passes over all 93 goldens (232 tests green across the oracle folder, the harness test and gogFixtureRedaction).

## Owed forward

- 92-18: land D-09 as one commit and one `deltas.json` entry over every `premise: D-09` case; fix quirks (a), (b), (c), each in its own commit with a delta, or say in the SUMMARY why one stays parity.
- 92-19: the `gog_install_info` key stops carrying the password (quirk d; the builds query keeps it, GOG needs it); fix quirk (e); each with a delta. Replay `pinned-status--darwin`.
- 92-18 / 92-19: replay `golden/library` with `compared N floor N`; leave the `MANIFEST.json` floors alone. Quirks (g) and (h) are new: decide in 92-18 whether the timestamp loss in the batch stays parity or gets a delta.

## Self-Check: PASSED

- `library.oracle.test.ts` and 93 goldens, `MANIFEST.json` and `deltas.json` exist; the three task commits (7da78dca30, 9f0015fd18, 843f9c7646) are ancestors of HEAD; a second write run is byte-identical; `pnpm codecheck`, `pnpm find-deadcode` and prettier are clean.

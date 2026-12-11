---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 12
subsystem: testing
tags: [jest, oracle, golden, gog, save-sync, presence, playtime, achievements, token-leak]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-06 harness (withGogOracleProfile, golden and manifest helpers, scriptedRunner, scriptedHttp); 92-07 save-sync transcripts with twins; 92-05 leak gate"
provides:
  - "gogOracle/sessionRig.ts: withGogSessionRig, the signed-in session rig with a token guard"
  - "golden/saves: 61 cases (34 path--, 27 sync--), floor 61"
  - "golden/presence_playtime: 65 cases (presence, playtime, achievements), floor 65"
  - "the T-92-55 fix: playtime failures log the HTTP status, not the AxiosError snapshot"
affects: [92-20, 92-22, 92.1, 92.2]

actuals:
  tokens: 102700   # chars/4 over the five 92-12 commits' diff outside .planning (410694 chars; the 126 goldens are most of it)
  tasks: 3
  # MEASURED, not narrated: git rev-list --count 914a751eda..HEAD is 5 and every one of the five is a 92-12 commit.
  commits: 5
plan_head_before: 914a751eda1fbfeb54317ce9b9e6ab75043b6cf8
plan_head_after: 7b5d08e299cbf413e6a8e51fd9123ca102f9a011

tech-stack:
  added: []
  patterns:
    - "A session rig over the oracle profile: HOME, USERPROFILE, APPDATA, LOCALAPPDATA, XDG_CONFIG_HOME and os.homedir() point into the case's fake HOME, so $HOME and %USERPROFILE% expand inside it"
    - "Store diff: the parsed content of the gog_store/ and store_cache/ files a case changed, before and after"
    - "One ordered timeline across HTTP, advance steps, log lines, keep-alive counts and online-callback registrations"

key-files:
  created:
    - src/backend/testUtils/gogOracle/sessionRig.ts
    - src/backend/storeManagers/gog/__tests__/oracle/saves.oracle.test.ts
    - src/backend/storeManagers/gog/__tests__/oracle/presencePlaytime.oracle.test.ts
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/saves/ (61 cases, MANIFEST.json, deltas.json)
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/presence_playtime/ (65 cases, MANIFEST.json, deltas.json)
  modified:
    - src/backend/storeManagers/gog/games.ts
    - src/backend/storeManagers/gog/library.ts
    - src/backend/__tests__/gogFixtureRedaction.test.ts
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/hooks/update_gog_playtime--darwin--post-failed-queued.json

key-decisions:
  - "Case ids of golden/presence_playtime carry no platform segment (<area>--<fn>--<variant>, as the plan says); every case runs as darwin because none of the code reads the host"
  - "result is the entry's return value directly (a list of locations, an output string, a queue state), threw its error text; the 92-06 { returned, execResults } nesting is not used, so the plan's .result[0].location holds"
  - "The Windows Documents answers use C:\\Users\\<USERNAME>\\Documents, because an account name in a Windows home path fails the 92-05 leak scan"
  - "Known folders in path-- cases come from the real resolveKnownFolder over the profile (<HOME>/Documents), not the test paths' <HOME>/home/documents"

patterns-established:
  - "A guard that has to be provably able to fail: a planted sentinel in a log line makes record() throw 'token leaked into log' (self-test in saves.oracle.test.ts)"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan records two oracle families and does not close it

duration: 190min
completed: 2026-12-12
---

# Phase 92 Plan 12: golden/saves and golden/presence_playtime Summary

**The deployed GOG TypeScript is recorded over the save paths and the save-sync loop (61 cases) and over presence, playtime and achievements (65 cases), after the token-in-log leak (T-92-55) was fixed in its own commit.**

## Accomplishments

- **Tracer (Task 1).** `path--darwin--app-support`: the native `osx` title resolves `<?APPLICATION_SUPPORT?>/Oracle Saves` through the real `getDefaultSavePath`, `.result[0].location` is `<HOME>/Library/Application Support/Oracle Saves`, `.http[0].request.url` is the remote-config GET. Rewritten byte-identically; the rig's token guard has a self-test.
- **golden/saves (Task 2), 61 cases.** `path--` has 34: darwin native osx (17: every map variable, `$HOME`, `${HOME}`, `~`, an unset variable, a symlink resolved by realpath, a missing folder, two locations, an unknown variable, `__default` from the info file, from a v2 manifest, after a malformed manifest, a v1 manifest, no client id, a remote-config failure, `enabled: false`, an already-defined location with a path and an empty one, no `install_path`); darwin and linux under wine (every variable, `__default`, winepath rejecting: 6); linux native (1, quirk c); win32 native (10: every variable, Documents from the native read as REG_SZ and REG_EXPAND_SZ, the reg.exe fallback, a throwing native read, a bad native answer, an unexpandable value, **`documents-unreadable`: the Documents location is left out with a warning, the other resolves, no runner call**, `__default`, two locations). `sync--` has 27: the three fixed answers, `{download, upload}` on darwin, win32 and linux replaying 92-07's transcripts (`source` and `owedLive` copied), four force arguments, an empty and an arbitrary argument, an empty list, two locations, a stored `--ts` read back, a trailing `\r\n\r\n`, a dotted location name, an abort, and the synthetic refused, CONFLICT, clock skew, exit-0 per-file error, error with stdout and error with empty stdout.
- **T-92-55 fix (Task 3, own commit `39006c6f18`).** `getGOGPlaytime` (`games.ts`) and `postPlaytimeSession` (`library.ts`) log `e.response?.status ?? e.code` in place of `e.toJSON()`; lead text, level and prefix are unchanged. `grep -c 'e\.toJSON()'` over both files is 0 (was 2).
- **golden/presence_playtime (Task 3), 65 cases.** `presence--set--` (10: 204 with and without a game id, 200, the five guards, a 500, a network error), `keepalive--` (4: armed once over two sets, `tick` with `advance(299_999)` posting nothing and `advance(1)` once, a tick while offline, re-arm after a delete), `delete--` (9: quit, not armed, force past `disableGOGPresence`, a failure, the five guards each with the keep-alive still cleared), `setting--` (2), `hook--` (2), `boot--` (2); `playtime--update--` (9), `drain--` (11), `get--` (7); `achievements--fetch--` (7) and `clear--` (2).

### Floors

| Family | Cases | Test floor | MANIFEST |
| --- | --- | --- | --- |
| saves | 61 | `SAVES_FLOOR = 61` | `{ count: 61, floor: 61 }` |
| presence_playtime | 65 | `PRESENCE_PLAYTIME_FLOOR = 65` | `{ count: 65, floor: 65 }` |

Both `deltas.json` are `{}`. `gogFixtureRedaction` `FILES_FLOOR` is 725 (was 595): `find fixtures -type f` measures 725 at the last commit.

## Quirks (recorded as they are, each labelled `input.quirk`, all owed forward)

- (a) `syncSaves` stores `res.stdout` as the next timestamp whenever it is non-empty, error or not. **It cannot be shown through the shell's settle**: a failed run has empty stdout (`call_runner.rs` `classify_failure`), so `sync--darwin--error-with-stdout` stores nothing and `error-empty-stdout` is the same outcome. The code path is the parity fact; the golden pins that the run's output still reaches the caller.
- (b) The log lines carry paths (`path--darwin--disabled`: the install folder in the error line).
- (c) A native Linux title reads the `Windows` remote-config platform (`path--linux--native`, both platform sections scripted, only `windows` resolves).
- (d) Any string reaches gogdl as the sync argument (`sync--darwin--any-arg`); the `syncGOGSaves` channel schema bounds it to 64 characters, no more.
- (e) `syncQueuedPlaytime` pushes a session to `failed` when the monitor says offline and posts it anyway (`playtime--drain--offline-flicker`: posted 201 and still queued); offline throughout, each session is pushed twice (`offline-throughout`: four entries from two).
- Also pinned: `__default` with only a v2 manifest builds `.../Applications/undefined/Storage` (`path--darwin--default-from-manifest`); a v1 manifest has no client id and no info-file fallback.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] golden/hooks recorded the leak as `[object Object]`**
- **Found during:** final verification (`npx jest src/backend/storeManagers/gog`)
- **Issue:** 92-10's `update_gog_playtime--darwin--post-failed-queued` held the debug line `Failed to post session [object Object]`, the stringified AxiosError snapshot, which the T-92-55 fix changed to `Failed to post session 500`. The compare run failed.
- **Fix:** re-recorded that one golden (write mode over the hooks test; every other golden came out byte-identical).
- **Files modified:** `golden/hooks/update_gog_playtime--darwin--post-failed-queued.json`
- **Commit:** 7b5d08e299

**2. [Rule 3 - Blocking] A file outside the plan's list**
- **Found during:** Tasks 1-3
- **Issue:** `src/backend/__tests__/gogFixtureRedaction.test.ts` carries the tree floor; the dispatch said to raise it relative to the measured tree.
- **Fix:** `FILES_FLOOR` 595 to 598 (tracer), 658 (saves), 725 (presence_playtime), with the comment extended.
- **Commits:** 195bf4845d, ffc410f7af, 747f4646f0

**3. [Rule 1 - Bug] A Windows home path in a fixture**
- **Found during:** Task 2
- **Issue:** the Documents answer `C:\Users\Oracle\Documents` named an account and failed the 92-05 leak scan.
- **Fix:** `C:\Users\<USERNAME>\Documents`.
- **Commit:** ffc410f7af

**4. [Rule 1 - Bug] The test paths' known folder is not the real one**
- **Found during:** Task 2
- **Issue:** `createTestAppPaths` answers `knownFolder('documents')` as `<HOME>/home/documents`, which a port could not match.
- **Fix:** the saves oracle gives `getDefaultSavePath` the real `resolveKnownFolder` over the profile (`<HOME>/Documents`), and the rig redirects `XDG_CONFIG_HOME` so the Linux read stays inside the profile.
- **Commit:** ffc410f7af

**5. [Scope] No `recorded/real/save-locations` capture exists**
- **Found during:** Task 2
- **Issue:** the plan's `recorded` replay of 92-07's remote-config exchange has nothing to replay: 92-07 captured no cloud-save title (`--saves-title none`). Only `library-refresh` and `builds-capture-title` exist under `recorded/real`.
- **Fix:** every remote-config answer is synthetic and labelled (`synthetic: true` on the exchange, `replyNote`). Owed live with the save-sync transcripts (92.2 gate item 4).

**6. [Rule 1 - Bug] Rig order of spy and bind (self-found)**
- **Found during:** Task 3
- **Issue:** binding `runOnceWhenOnline` after spying on it recursed; the boot and `sync-when-online` cases failed.
- **Fix:** bind the original, then spy. Same in the axios `get` spy of the oracle.
- **Commit:** 747f4646f0

**Total deviations:** 6. **Impact:** none changes what a port is held to except the labelled limits above; (a) is narrower than the plan expected.

## Auth gates

None. The one checkpoint-shaped risk (a token in a TS log line) was the planned T-92-55 fix and the rig guard never fired afterwards.

## Known Stubs

None. Every synthetic answer is a labelled test input, not a stub in shipped code.

## Threat Flags

None. T-92-55 holds: no TS log line carries a token, `grep -l Bearer golden/presence_playtime/*.json` and `grep -l "$HOME"` over both families count 0, and the guard throws `token leaked into log` for a planted sentinel (self-test). T-92-57 holds: `path--win32--documents-unreadable` leaves the Documents location out with a Warning and `.runnerCalls` is empty. T-92-58 holds: every case runs with scripted HTTP that rejects an unscripted call.

## Self-Check: PASSED

- sessionRig.ts, both oracle tests and both golden folders exist; the five commits (`195bf4845d`, `ffc410f7af`, `39006c6f18`, `747f4646f0`, `7b5d08e299`) are ancestors of HEAD.
- `npx jest src/backend/storeManagers/gog src/backend/__tests__/gogFixtureRedaction.test.ts`: 24 suites passed, 821 tests passed, 17 skipped (the skips are existing). `pnpm codecheck` and `pnpm find-deadcode` green; `npx prettier --check` over the paths written is clean; a second `GAMELIB_WRITE_GOG_GOLDEN=1` run of each family is byte-identical. `git status` of `harness.ts`, `save_sync.ts`, `.prettierignore`, `package.json` and `knip.jsonc` is empty: no harness export was added.

## Owed forward

- 92-22: replay golden/saves with `compared N floor N`, 92-07's save-sync transcripts included; keep (a) as parity; fix (b) and (d) each in its own commit with a `deltas.json` entry; (c) per D-13.
- 92-20: replay golden/presence_playtime with `compared N floor N`; fix (e) in its own commit with a `deltas.json` entry; log no token or URL (T-92-55).
- 92.2: a synthetic save-sync case stays owed live (gate item 4); the remote-config answers of golden/saves are synthetic too.
- COVERAGE.md: presence.gog.com POST/DELETE `users/{id}/status`; gameplay.gog.com POST/GET `games/{id}/users/{galaxyUserId}/sessions` and GET `clients/{id}/users/{id}/achievements`; remote-config GET `clients/{clientId}`; gogdl `save-sync` are all scripted here.

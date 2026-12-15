---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 08
subsystem: testing
tags: [jest, oracle, golden, gogdl, auth, sign-in, sign-out, credentials, probe]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-05 (the auth-refresh, auth-cached, auth-expired and auth-network-down transcripts with --linux and --win32 twins, the prettier-ignore, gogFixtureRedaction); 92-06 (the gogOracle harness: withGogOracleProfile, scripted runner, scripted HTTP, scripted login window, golden and manifest helpers)"
provides:
  - "auth.oracle.test.ts: the golden/auth recorder (AUTH_FLOOR 49) over the real GOGUser static methods, probeGogSession and registerRunnerAuthFlows"
  - "golden/auth: 49 cases, MANIFEST.json { count: 49, floor: 49 }, deltas.json {}"
affects: [92-15, 92-17, 92.1]

actuals:
  tokens: 49400   # chars/4 over the three task commits' diff (197656 chars; the 49 goldens are most of it)
  tasks: 3
  # MEASURED: `git rev-list --count plan_head_before..HEAD` reads 3, and all three are 92-08 commits.
  commits: 3
plan_head_before: 85a5f659dfe5274b846af552fa968c137c10d659
plan_head_after: 1edd5958559e9bc1b8ad793c1e41337c6a84acf3

tech-stack:
  added: []
  patterns:
    - "Family helpers live in the oracle test file and spy through jest.spyOn with call-through (wrap): logs, config and cache stores, credential cache, sign-in notes, callRunner, each login-window seam method and a timed axios adapter feed one timeline"
    - "A sign-in code guard: the sentinel runs through the TS, is written as <TOKEN> in the argv slot after --code, and anywhere else throws `code leaked into <field>`"

key-files:
  created:
    - src/backend/storeManagers/gog/__tests__/oracle/auth.oracle.test.ts
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/auth/ (49 cases, MANIFEST.json, deltas.json)
  modified: []

key-decisions:
  - "The golden shape is { family, case, platform, entry, input: { args, seed }, reply, runnerCalls, delivered, result, rust, threw, replyNote, timeline, logs, http, loginWindow, signIn, store, authJson }, plus verdicts on credentials--darwin--single-flight only. result is the entry's return value (an array for a multi-call case), not the runner oracle's { returned, execResults }"
  - "http exchanges inline each response body as `body` (the runner oracle's bodyFile has no sibling file in a single-JSON golden)"
  - "A JSON.parse failure is logged by the TS as String(error); the golden holds <JSON_PARSE_ERROR excerpt=yes|no> instead of the Node-version text and the stdout excerpt"
  - "The users.gog.com id is the transcript's <USER_ID>, percent-encoded as the TS builds the URL: /users/%3CUSER_ID%3E"

patterns-established:
  - "Case ids are <entry>--<platform>--<variant>; the sign-in code is <TOKEN> in input and argv"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan records one golden family and does not close it

duration: 70min
completed: 2026-12-12
---

# Phase 92 Plan 08: golden/auth Summary

**golden/auth records 49 cases of the deployed GOG TS sign-in, credentials, session probe, user details and sign-out, over the real 92-05 auth transcripts, byte-stable and leak-clean, for 92-15 and 92-17 to replay.**

## What was built

- `auth.oracle.test.ts` (one file, no harness edit) drives the real `GOGUser.login`, `getCredentials`, `getCredentialsWithVerdict`, `getUserDetails`, `isLoggedIn` and `logout`, `probeGogSession`, and the real `registerRunnerAuthFlows` (through a two-method recording ipc whose other slots throw `unexpected <slot>`), each in a fresh `createFakeHomeProfile()` through `withGogOracleProfile`.
- Replies: the sign-in cases reuse the real `auth-refresh` transcript, and `replyNote` says there is no real sign-in capture because a code is single-use. The probe and credentials cases use the real `auth-refresh`, `auth-cached`, `auth-expired` and `auth-network-down` transcripts and their `--linux`/`--win32` twins. Every other gogdl reply and the users.gog.com bodies are labelled synthetic.
- `AUTH_FLOOR = 49` sits beside the comparison, `MANIFEST.json` is `{ count: 49, floor: 49 }`, `deltas.json` is `{}`, and the empty-list, code-guard and parse-error self-tests are in the file.

## Case ids (49)

- login (10): `login--{darwin,linux,win32}--done` (the tracer is darwin), `login--darwin--{gogdl-error, unparseable-stdout, user-details-network-error, user-details-no-username, galaxy-id-drift}`, `channel--darwin--{auth-empty-code, auth-non-string-code}`
- credentials (6): `credentials--darwin--{cache-hit-after-login, ttl-boundary, single-flight, in-flight-clears, offline, unparseable-stdout}`
- probe (14): `probe--{darwin,linux,win32}--{healthy, expired, network-down}`, `probe--darwin--{healthy-cached, expired-without-auth-config, aborted, runner-error, sign-out-while-in-flight}`
- user details (7): `user-details--darwin--{refresh-path, offline, not-logged-in, no-user-id, http-401}`, `is-logged-in--darwin--{absent, present}`
- sign-out (12): `logout--darwin--{cookies-cleared, clear-removes-nothing, clean-jar, census-fails, clear-throws, seam-missing, wiki-clear-rejects, auth-config-absent, twice}`, `logout--{linux,win32}--no-cookie-step`, `channel--darwin--logout-send`

## The TS sign-out timeline as recorded (`logout--darwin--cookies-cleared`)

`rust info_wiki_cache_clear`, `store.apiInfoCache.clear`, `store.libraryStore.clear`, `store.installInfoStore.clear`, `store.achievementStore.clear`, `store.configStore.clear`, `credentials.clear` (auth.json is already gone at this step), `signIn.noteSignedOut gog`, `seam.cookiesForDomain`, `logout() returned`, `seam.clearCookies`.

- Everything up to the first seam call runs synchronously, so `logout() returned` already shows `auth.json=absent | cache=empty`.
- The cookie step is macOS only and non-fatal: `census-fails`, `clear-throws`, `seam-missing` and `wiki-clear-rejects` all resolve with `threw: null`, a warning log and the credential side done. `logout--{linux,win32}--no-cookie-step` record zero login-window calls.
- A zero verified-delete count against a non-empty census warns; a clean jar does not.
- 92-17's outline row says "legendary order, cookie step fatal". The TS order is the one above and its cookie step is not fatal, so 92-17 owes a delta for each difference.

## Quirks recorded as-is (D-13)

- (a) `login--darwin--unparseable-stdout` and `credentials--darwin--unparseable-stdout`: V8 quotes the start of stdout in the logged `String(error)`; the golden holds `<JSON_PARSE_ERROR excerpt=yes>`.
- (b) `probe--darwin--sign-out-while-in-flight`: the probe's credentials are `put` into the cache `logout` just cleared (`credentialCache` is `fresh` after, `signIn.epoch.isCurrentAtEnd` is `false`, `result` is `healthy`).
- `credentials--darwin--ttl-boundary`: +3_539_999 ms is a hit, +3_540_000 ms spawns again. `single-flight`: three callers, one runner call, chunks delivered once, equal credentials, verdicts `["healthy","healthy"]`.

## Deviations from Plan

**1. [Rule 1 - Bug in the plan's recipe] The in-flight probe case waits for the runner call before signing out**
- **Found during:** Task 2
- **Issue:** The recipe is "start the probe, call logout without awaiting it". `probeGogSession` starts with `await import('../storeManagers/gog/user')`, so run literally the sign-out's whole synchronous prefix ran before the probe had asked for credentials, and `runner auth` appeared after the sign-out in the timeline: not a probe in flight across a sign-out, which is what quirk (b) is.
- **Fix:** the case yields microtasks until `profile.runnerCalls` is non-empty (bounded at 1000 turns), then calls `logout`. The recorded timeline now reads `runner auth`, `logout() called`, the sign-out steps, `credentials.put`.
- **Files modified:** `auth.oracle.test.ts`
- **Commit:** `1edd595855` (the case lands in `f96ff16838`, the fix in this one)

**2. [Rule 3 - Blocking] `jest.replaceProperty` cannot wrap the axios adapter**
- `axios.defaults.adapter` is a function once the harness's scripted dispatcher is installed, so `jest.replaceProperty` refuses it. The timed adapter is a `jest.spyOn` on both `defaults` objects that logs the timeline step and calls the dispatcher. No harness edit.
- **Commit:** `957e4f341c`

**3. [Rule 1 - Bug in my own first draft] the redaction scan flagged prose in the golden**
- `replyNote` first said "gogdl auth --code takes a single-use code", and `gogFixtureRedaction` treats `--code <word>` as a flag value. Reworded to "a sign-in code is single-use".
- **Commit:** `957e4f341c`

## Harness additions

None. `git status --porcelain src/backend/testUtils/gogOracle` is empty. `.prettierignore`, `package.json`, `knip.jsonc`, every Rust file and the 92-05 transcripts are untouched.

## Authentication Gates

None.

## Known Stubs

None. Every synthetic reply is labelled `"source": "synthetic"` in the golden's `reply` and `replyNote` (D-05).

## Threat Flags

None. The code guard fired on nothing (the sentinel appears only in the argv slot, never in a log, emit or answer), the case HOME is a fresh fake profile, no process is spawned and no live HTTP is made.

## Observations for later plans

- `gogFixtureRedaction.test.ts` `FILES_FLOOR` is still 101 (92-06's count); the tree now holds 51 more files. It only needs to stay at or below the count, but raising it to the current number would stop a half-scanned tree passing, and it was outside this plan's file list.
- `seam-missing` records the error text of `getLoginWindowSeamOrThrow()` (it names `src/backend/sidecar/loginSeamRegistration.ts`). 92-17 does not need to reproduce that wording, so a delta is the right place for it.
- The recorded `http` request carries `user-agent: HeroicGamesLauncher/0.0.0-test`, which is what the TS sends over bare axios.
- `/users/%3CUSER_ID%3E` is the TS URL for a placeholder id; a real id is numeric, so the Rust replay should match on method and path shape rather than the encoded placeholder.

## Owed forward

- 92-15: fix quirk (a) for credentials, and fix quirk (b), each in its own commit with a `deltas.json` entry.
- 92-17: fix quirk (a) for login. Add a delta wherever `gog_logout` departs from the recorded TS order or makes the cookie step fatal.
- 92-15 / 92-17: replay `golden/auth` with `compared N floor N`, and leave the `MANIFEST.json` floors alone.

## Self-Check: PASSED

- Files: `auth.oracle.test.ts` and `golden/auth/MANIFEST.json` exist; `ls golden/auth | grep -c -- '--'` is 49; `MANIFEST.json` is `{ count: 49, floor: 49 }`; `deltas.json` is `{}`.
- Commits: `957e4f341c`, `f96ff16838` and `1edd595855` are ancestors of HEAD.
- Gates, last run: `auth.oracle.test.ts` + `gogFixtureRedaction.test.ts` 74 passed; a second `GAMELIB_WRITE_GOG_GOLDEN=1` run left `golden/auth` byte-identical; `pnpm codecheck` exit 0; `pnpm find-deadcode` no finding; `eslint` and `prettier --check` on the test file clean (the goldens are prettier-ignored); `grep -c 'oracle-auth-code' golden/auth/*.json` is 0 in every file; no `jest.mock(` outside comments.

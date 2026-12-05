---
phase: quick-261206-fdi
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/steam/bridge/drm/valveClient.ts
  - src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts
autonomous: true
requirements:
  - "quick:261206-fdi"

estimate:
  tokens: 45000
  raw_tokens: 45000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "If a Valve package lists one of the three DLLs as a symlink (zipinfo mode starting `l`) or a directory (mode starting `d`), or as anything else whose mode does not start with `-`, `ensureValveClient` returns `{ status: 'error', step: 'valve-verify' }` with a cause of `<name> is not a regular file`. This happens at the listing step, before any extraction call. It holds whatever the host unzip does with a symlink (macOS 27.2.1's unzip refuses to create one and exits 2; Linux's creates it)"
    - "A Windows-made package (host `fat` or `ntf`, with modes such as `-rw-a--` or `-rwxa--`) passes the listing and goes on to extraction. A regular file is a mode that starts with `-`. The plan does not use a full unix mode pattern"
    - "The listing runs `/usr/bin/unzip -Z <zip> steamclient64.dll tier0_s64.dll vstdlib_s64.dll`, in zipinfo short format. The duplicate-entry, `package lacks <name>` and `<name> length <n> out of range` checks still work on that format. An oversize listed entry is still refused before extraction"
    - "The post-extract `lstat` regular-file check in `installOnce` stays as defence in depth. The listing's non-zero-exit result (`unzip listing failed`) also stays"
    - "The full `src/backend/storeManagers/steam/bridge/drm` jest run is green. At HEAD it shows 1 failed (`rejects a symlink entry`) and 334 passed"
  artifacts:
    - path: src/backend/storeManagers/steam/bridge/drm/valveClient.ts
      provides: "The listing call uses `-Z`. `LIST_LINE_RE`/`parseListing` read the zipinfo short format, capturing mode, size and name, and reject a non-regular mode"
      contains: "'-Z', zipPath"
    - path: src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts
      provides: "Listing mocks in zipinfo format and an assertion on the `-Z` argument. Adds a real-unzip test showing the symlink is refused before extraction, and mocked-listing tests for fat-host acceptance, directory rejection and the `filename not matched` line"
      contains: "toBe('-Z')"
  key_links:
    - from: src/backend/storeManagers/steam/bridge/drm/valveClient.ts
      to: src/backend/storeManagers/steam/bridge/drm/valveClient.ts
      via: "the `installOnce` listing call `runUnzip(['-Z', zipPath, ...VALVE_CLIENT_DLLS])` passes its stdout to `parseListing`, which returns the `ValveFail` that becomes `drmStepError('valve-verify', ...)` before the `-qq -n` extract call"
---

<objective>
Reject a non-regular (symlink or directory) Valve-package zip entry at the listing step, before extraction, so the rejection does not depend on what the host's unzip does with a symlink.

Purpose: on macOS 27.2.1, `/usr/bin/unzip` (Apple's UnZip 6.00) refuses to create the symlink entry. It prints `symlink error: Permission denied`, exits 2, and still extracts the other two DLLs. `installOnce` maps any non-zero extract exit to `unzip extraction failed`, so the post-extract `lstat` check (`<name> is not a regular file`) never runs. The `rejects a symlink entry` test (valveClient.test.ts, about line 334) then fails. The listing runs `unzip -l`, whose output carries no mode bits. `unzip -Z` (zipinfo short format) does carry them.

Output: valveClient.ts lists the package with `-Z` and refuses non-regular modes, and the tests move to the zipinfo format.

Diagnosis is settled (orchestrator). Do not re-derive it. The plan-time grep found nothing else under `src/backend/storeManagers/steam/bridge` that calls `parseListing`, `LIST_LINE_RE` or `createRunUnzip`, or that mocks the listing output, apart from these two files. bridgeReplay and the steamDrm tests do not depend on the listing format.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md

Real zipinfo output on the test fixtures, captured at plan time on this host (`/usr/bin/unzip -Z <fixture> steamclient64.dll tier0_s64.dll vstdlib_s64.dll`). No `Archive:` header or totals footer is printed when names are given:

- bins_win64.symlink.fixture.zip (exit 0): `lrwxrwxrwx  2.0 unx       10 b- stor 26-Oct-21 00:00 steamclient64.dll`, then `-rw-r--r--  2.0 unx       43 b- stor 26-Oct-21 00:00 tier0_s64.dll`, then `-rw-r--r--  2.0 unx       45 b- stor 26-Oct-21 00:00 vstdlib_s64.dll`
- bins_win64.missing.fixture.zip (exit 0 on macOS; Info-ZIP on Linux may exit 11 here, which fails closed as `unzip listing failed`): two regular lines, then `caution: filename not matched:  vstdlib_s64.dll`
- bins_win64.fixture.zip and bins_win64.hostile.fixture.zip (exit 0): three `-rw-r--r--  2.0 unx` lines with sizes 47, 43 and 45

Zipinfo short-format fields, in order: mode, zip version, host OS, uncompressed size, text/binary+extra flags, method, date, time, name. A package made on Windows shows host `fat` (or `ntf`) and a mode such as `-rw-a--` or `-rwxa--`.

Files (read each once; use the line hints):
- src/backend/storeManagers/steam/bridge/drm/valveClient.ts: `LIST_LINE_RE` + `parseListing` at about lines 421-441; the `installOnce` listing call at about lines 580-588 and the extract call plus the post-extract lstat check at about lines 590-610
- src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts: `realRunner` at line 57; `fakes()` at about line 201; the `rejects a symlink entry` test at about line 334; `rejects a package missing one DLL` at about line 344; `refuses an oversize listed entry before extracting` at about lines 353-374; `createRunUnzip maps a rejected spawn to a null exit` at about lines 527-535

Baseline at HEAD (7c864ec17): `npx jest src/backend/storeManagers/steam/bridge/drm` gives `Tests: 1 failed, 1 skipped, 334 passed, 336 total`. Prettier `--file-info` reports both files `"ignored": false`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: List with zipinfo (-Z) and refuse a non-regular DLL entry before extraction</name>
  <files>src/backend/storeManagers/steam/bridge/drm/valveClient.ts, src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts</files>
  <read_first>src/backend/storeManagers/steam/bridge/drm/valveClient.ts (lines 415-445 and 575-615 only), src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts (lines 30-60 and 318-375 only)</read_first>
  <behavior>
    - The existing `rejects a symlink entry` test (real unzip, symlink fixture) passes without being edited. Its cause contains `regular file`
    - New itUnzip test `rejects a symlink entry at the listing, before extracting`. It wraps the real runner and records each runUnzip call's args, then runs the symlink fixture. Result: status `error`, step `valve-verify`, cause exactly `steamclient64.dll is not a regular file`. Exactly one call is recorded and its first arg is `-Z`. `noPartials()` holds
    - The updated `refuses an oversize listed entry before extracting` test feeds zipinfo-format lines, with the first entry's size `MAX_VALVE_DLL_BYTES + 1`. It still gets `valve-verify`, records exactly one call, and asserts the first arg with `toBe('-Z')`
    - The `never writes hostile or nested zip entries` and `rejects a package missing one DLL` tests (real unzip) stay green and unedited
  </behavior>
  <action>
RED first. Write the new test and update the oversize mock, run the file, and confirm that the new test and `rejects a symlink entry` fail. Then implement.

Tests (valveClient.test.ts):
(a) Rewrite the mocked stdout in `refuses an oversize listed entry before extracting` as zipinfo short-format lines, using the captured fixture shape. Line 1: `-rw-r--r--  2.0 unx <MAX_VALVE_DLL_BYTES + 1> b- stor 26-Oct-21 00:00 steamclient64.dll`. Then the tier0_s64.dll line with size 43 and the vstdlib_s64.dll line with size 45. Change the first-arg assertion to `toBe('-Z')`.
(b) Add the itUnzip test from the behavior block next to `rejects a symlink entry`. Build the recording runner as `const real = createRunUnzip({ runner: realRunner.runner })` plus a `ValveUnzipRunner` that pushes a copy of `args` onto a `calls: string[][]` array and returns `real(args, opts)`. Pass `{ ...fakes('bins_win64.symlink.fixture.zip'), runUnzip }` to `ensureValveClient`. Leave the original `rejects a symlink entry` test byte-identical: it is the proof that the default wiring works.

Implementation (valveClient.ts):
(1) In `installOnce`, change the listing call's first argument from the `-l` flag to `-Z`. Leave the zip path, `...VALVE_CLIENT_DLLS`, the timeout and the `listing.code !== 0` result `unzip listing failed` unchanged.
(2) Replace `LIST_LINE_RE` with a zipinfo short-format pattern: `/^\s*(\S+)\s+\S+\s+\S+\s+(\d+)\s+\S+\s+\S+\s+\S+\s+\S+\s+(steamclient64\.dll|tier0_s64\.dll|vstdlib_s64\.dll)\s*$/`. Group 1 is the mode, group 2 the uncompressed size, group 3 the name. The name stays anchored after whitespace, so a nested `dir/steamclient64.dll` or a `caution: filename not matched:` line never matches.
(3) Rewrite `parseListing` so `seen` maps each name to `{ mode, len }`. Keep the duplicate check (`duplicate entry <name>`) in the scan. In the per-name loop over `VALVE_CLIENT_DLLS`, check in this order: missing gives `package lacks <name>`; a mode that does not start with `-` gives `<name> is not a regular file`; a length outside 1..MAX_VALVE_DLL_BYTES gives `<name> length <n> out of range`. Do not test for a unix-specific full mode. A Windows-made package's `-rw-a--` must pass.
(4) Above `LIST_LINE_RE`, write a two-to-four-line comment. It should name the zipinfo short-format fields that are captured, and say why mode is checked here: some unzip builds (macOS 27) refuse to create a symlink and exit non-zero, so the post-extract lstat cannot be relied on to report it. Keep the post-extract `lstat` check in `installOnce` unchanged as defence in depth.

Do not touch the `rejects a package missing one DLL` assertion. Its result differs by host (macOS: `package lacks`; Linux Info-ZIP may exit 11, giving `unzip listing failed`), and both are `valve-verify`. Task 2 covers the `caution` line with a mock instead.
  </action>
  <verify>
    <automated>npx jest src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts 2>&1 | grep -E "✕|●|Tests:"</automated>
    <automated>V=src/backend/storeManagers/steam/bridge/drm/valveClient.ts; grep -vE '^[[:space:]]*(//|\*)' $V | grep -c "'-l'"  # [HEAD=1 EXPECT==0]</automated>
    <automated>V=src/backend/storeManagers/steam/bridge/drm/valveClient.ts; grep -vE '^[[:space:]]*(//|\*)' $V | grep -c "'-Z', zipPath"  # [HEAD=0 EXPECT==1]</automated>
    <automated>V=src/backend/storeManagers/steam/bridge/drm/valveClient.ts; grep -vE '^[[:space:]]*(//|\*)' $V | grep -c "is not a regular file"  # [HEAD=2 EXPECT==3]</automated>
    <automated>grep -c "toBe('-Z')" src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts  # [HEAD=0 EXPECT>=1]</automated>
    <automated>npx prettier --check src/backend/storeManagers/steam/bridge/drm/valveClient.ts src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts</automated>
  </verify>
  <done>
The new real-unzip test is RED before the implementation, failing on two recorded calls and the cause `unzip extraction failed`. After the implementation, the valveClient.test.ts jest run has 0 failures. The symlink fixture is refused with `steamclient64.dll is not a regular file` after exactly one (`-Z`) unzip call, and the untouched `rejects a symlink entry` test passes. All grep gates meet their EXPECT values, and prettier is clean on both paths.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Pin the zipinfo parser on Windows-host, directory and not-matched listings; green the drm suite and typecheck</name>
  <files>src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts, src/backend/storeManagers/steam/bridge/drm/valveClient.ts</files>
  <read_first>src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts (the oversize test as Task 1 left it, and lines 527-535 only)</read_first>
  <behavior>
    - `accepts a Windows-made listing (fat host) and goes on to extract`: the mocked runUnzip answers call 1 (the listing) with three lines in `-rw-a--     2.0 fat       <size> b- defN 26-Oct-21 00:00 <name>` form, using sizes 47, 43 and 45 and one `-rwxa--` mode, then answers call 2 with code 0 and empty stdout (nothing extracted). Exactly 2 calls are recorded, the second one's first arg is `-qq`, and the result is `valve-verify` with cause `unexpected files extracted`. This proves the listing accepted the fat modes
    - `refuses a directory listed entry before extracting`: tier0_s64.dll is listed with mode `drwxr-xr-x` and size 43. Result: `valve-verify`, cause `tier0_s64.dll is not a regular file`, exactly 1 call, `noPartials()`
    - `refuses a listing whose filename was not matched`: two regular lines plus `caution: filename not matched:  vstdlib_s64.dll`, exit 0. Result: `valve-verify`, cause `package lacks vstdlib_s64.dll`, exactly 1 call
    - `createRunUnzip maps a rejected spawn to a null exit` passes `['-Z', 'x']` (only the argument changes; the behaviour under test is the same)
  </behavior>
  <action>
Add the three mocked-listing tests from the behavior block next to the oversize test. Each records args into `calls: string[][]` and passes `{ ...fakes('bins_win64.fixture.zip'), runUnzip }`, which is the oversize test's pattern. For the fat-host test, branch on `calls.length` so only the first call returns the listing stdout. Change the args in the `createRunUnzip` null-exit test to `-Z`, so the file has no listing calls left that use the retired flag.

Then run the whole drm directory, `pnpm codecheck` and prettier. If a new test fails because the Task 1 parser is wrong, fix `parseListing`/`LIST_LINE_RE` in valveClient.ts and do not loosen the test. Leave the `-n`/`-qq` extract arguments and the post-extract checks alone.
  </action>
  <verify>
    <automated>npx jest src/backend/storeManagers/steam/bridge/drm 2>&1 | grep -E "✕|●|Tests:"</automated>
    <automated>T=src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts; grep -vE '^[[:space:]]*(//|\*)' $T | grep -c "'-l'"  # [HEAD=2 EXPECT==0]</automated>
    <automated>grep -c " fat " src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts  # [HEAD=0 EXPECT>=1]</automated>
    <automated>pnpm codecheck 2>&1 | tail -20</automated>
    <automated>npx prettier --check src/backend/storeManagers/steam/bridge/drm/valveClient.ts src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts</automated>
  </verify>
  <done>
The drm directory jest run has 0 failures, up from 1 failed at HEAD; the pass count is about 334 + 4 new. `pnpm codecheck` exits 0 with no errors, prettier is clean on both paths, and the test file has no listing calls left that use the retired flag.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Valve CDN package -> unzip | Zip entry metadata (names, modes, sizes) comes from a download that is trusted only through TLS, the host allowlist and the manifest sha2 |
| unzip stdout -> parseListing | The zipinfo text is parsed, and decides whether extraction runs |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-fdi-01 | Tampering | `parseListing` regular-file gate | medium | mitigate | A listed DLL whose zipinfo mode does not start with `-` (symlink, directory, other) is refused before the extract call (Task 1 real-unzip test with one call; Task 2 directory test). The post-extract `lstat` check stays as a second line |
| T-fdi-02 | Denial of service | Windows-made real package | medium | mitigate | Regular means a leading `-` only, so a `fat`/`ntf` host mode such as `-rw-a--` passes (Task 2 fat-host test proceeds to extraction). A unix-only pattern would block every real install |
| T-fdi-03 | Tampering | listing line spoofing (nested or `caution` lines) | low | mitigate | The name is anchored after whitespace and taken from a fixed three-name alternation, so `dir/steamclient64.dll` and `caution: filename not matched:` lines never match. A missing name gives `package lacks` (Task 2 test) |
| T-fdi-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or added by this plan |
</threat_model>

<verification>
- `npx jest src/backend/storeManagers/steam/bridge/drm 2>&1 | grep -E "✕|●|Tests:"` shows 0 failed. At HEAD it showed 1 failed, 1 skipped and 334 passed.
- `pnpm codecheck` is clean, and `npx prettier --check` is clean on the two written paths.
- `rejects a symlink entry` passes unedited on this macOS 27.2.1 host.
- Not live-verified: no real Valve CDN package was fetched. The fat-host mocked listing stands in for the Windows-made package, and SUMMARY says so.
</verification>

<success_criteria>
- A symlinked or directory DLL entry in the Valve package is refused as `<name> is not a regular file` before anything is extracted, on macOS 27's unzip and on Linux's.
- A Windows-made package still lists and extracts.
- The drm test suite is fully green.
</success_criteria>

<output>
Create `.planning/quick/261206-fdi-valveclient-reject-symlink-zip-entries-a/261206-fdi-SUMMARY.md` when done
</output>

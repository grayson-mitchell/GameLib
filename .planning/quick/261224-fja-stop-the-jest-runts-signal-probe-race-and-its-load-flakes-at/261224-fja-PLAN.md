---
phase: quick-261224-fja
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - meta/__tests__/runTsSignals.test.ts
  - meta/__tests__/rustSourceRules.test.ts
  - meta/__tests__/sharedBridgeBottleRetired.test.ts
  - meta/__tests__/fakeHomeIsolation.test.ts
  - src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx
autonomous: true

must_haves:
  truths:
    - 'No jest suite writes a runTs probe inside the repository, and no tree scan needs a skip for one'
    - 'T8 delivers SIGTERM inside the widened window by construction, whatever the machine load'
    - 'Another suite running meta/runTs.cjs at the same time cannot fail runTsSignals'
    - 'No test in steamLoginPollLifecycle waits on real time in proportion to the fake time it advances'
  artifacts:
    - path: meta/__tests__/runTsSignals.test.ts
      provides: 'probe and wrapper temp dirs in a per-test disposable profile; T8 handshake; T7 waits on exit'
    - path: src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx
      provides: 'advance() that steps fake time synchronously, one poll interval per act'
  key_links:
    - from: meta/__tests__/runTsSignals.test.ts
      to: meta/runTs.cjs
      via: 'the probe is a mutated copy at <profile>/probe/meta/runTs.cjs with <profile>/probe/node_modules linked to the repo'
      pattern: 'node_modules'
---

<objective>
Remove the causes of three jest flakes: the probe file that tree scans trip over, runTsSignals T8 under load, and
steamLoginPollLifecycle under load.

Purpose: these suites have cost re-runs in at least ten phases. Every cause is a race or a real-time wait in the test, not a
product defect.
Output: five edited test files. No production code, no longer bounds, no `jest.retryTimes`, no serial project.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
Read only: `meta/__tests__/runTsSignals.test.ts`, `meta/runTs.cjs` from `async function main()` down,
`createFakeHomeProfile()` in `meta/testUtils/fakeHomeProfile.ts`, the `walk()` function of each of the three scans, and
`advance()`/`flush()` in the poll suite.

**Measured at 2f9e4e7020 on 2026-12-24 (macOS, node 22). Do not re-diagnose.**

`taskpolicy -b` runs a command at macOS background priority. It reproduces load without loading the machine.

1. **Probe race.** T5, T7 and T8 write `meta/runTs.__probe__.cjs`. It sits in `meta/` because the wrapper finds dependencies
   from its own location: `path.join(__dirname, '..', 'node_modules')` for the symlink it makes, and
   `require.resolve('esbuild/bin/esbuild')`. A temp root shaped `meta/runTs.cjs` + `node_modules` (a link to the repo's)
   satisfies both with no edit to the source copy. T5 also needs that link: without it the wrapper skips `symlinkSync`, and the
   forced failure never fires.
2. **T8, cause A.** It sends SIGTERM 150 ms after spawn. When node takes longer than that to boot, no handler exists yet, and
   the wrapper dies by default disposition. Reproduced: `taskpolicy -b` gives `Expected: 143, Received: null`.
3. **T8, cause B, and every test's leak check.** They list `gamelib-runts-*` in the shared temp dir.
   `updaterSigningKey.test.ts` also runs the wrapper, so its directories look like leaks. Reproduced with foreign directories
   that live 8 s: T8 fails. With a private `TMPDIR` for the child, all 8 pass.
4. **T7 always takes 20 s.** It awaits `close`, which needs the stdio pipes to end, and the fixture it orphans on purpose
   holds them until its own 20 s deadline. The limit is 30 s.
5. **Poll suite.** It already uses fake timers. `jest.advanceTimersByTimeAsync` makes one real timer trip per fake timer it
   fires; jsdom has no `setImmediate`, so each trip is a real `setTimeout` of 1 ms or more. MUI's FocusTrap (in the real
   Dialog) runs a 50 ms interval, so advancing 110 s costs about 2,200 trips: 3 s of wall time for 0.3 s of CPU, against
   jest's 5 s limit. Four tests do this. When the first of them times out, its unfinished `act` breaks every later test.
   `--testTimeout=2500` at HEAD gives exactly the recorded failure: 16 failed, 9 passed.

The shapes below were tried on scratch copies: 8/8 five times and 25/25 at background priority. The signals suite went from
30 s to 2 s, and the slowest poll test from 3.3 s to 0.6 s.

**Worktree prep:** `pnpm install --frozen-lockfile --prefer-offline` if `node_modules` is missing. No build is needed.

**Limits:** do not touch `meta/runTs.cjs` (99-27 owns it), `package.json`, `.github/workflows`, `.planning/`, or push. Phase 99-15
edits the `EXEMPTIONS` table in `fakeHomeIsolation.test.ts`, so change only the skip in its `walk()`.
</context>

<tasks>

<task type="auto">
  <name>Task 1: Keep the runTs probe out of the repo, and order the signal tests by events</name>
  <files>meta/__tests__/runTsSignals.test.ts, meta/__tests__/rustSourceRules.test.ts, meta/__tests__/sharedBridgeBottleRetired.test.ts, meta/__tests__/fakeHomeIsolation.test.ts</files>
  <action>
In `runTsSignals.test.ts`:

Per-test profile. In `beforeEach`, create `createFakeHomeProfile({ prefix: 'runts-signals-' })` (do not start the prefix with
`gamelib-runts-`, the name the wrapper uses) and make a `tmp` directory in its root. `launch()` passes
`env: profile.childEnv(...)` with a base of `process.env` plus `TMPDIR`, `TEMP` and `TMP` pointing at that `tmp`. Nothing here
depends on the user's profile, so this is the isolated arm of the fake-HOME rule; never write any of the eight home keys by hand.

Leak check. `listRunTsDirs()` reads the private `tmp` only. In `afterEach`, assert at once that it is empty, with no before-set and
no 5 s poll, then `profile.dispose()` in a `finally`. T8's own check becomes the same assertion. This is stricter than today.

Probe. Replace the probe path constant and its unlink with a helper `writeProbe(source)`: write the source to
`probe/meta/runTs.cjs` under the profile root, link `probe/node_modules` to the repo's `node_modules` (type `junction`, as the
wrapper does), run `node --check` on it, and return the path. T5, T7 and T8 use it. State in one short comment why the layout
mirrors the repo. Keep each "marker occurs exactly once" assertion.

T8. Replace the 800 ms busy-wait and the 150 ms sleep with a handshake. The code spliced in after the `mkdtempSync` marker
writes one line to fd 1 with `fs.writeSync`, then loops synchronously until a release file under the profile root exists, and
throws after 20 s so a broken test cannot hang. It must stay synchronous: the window is a blocked event loop. The test waits for
that line, sends SIGTERM, and only then creates the release file, so the signal is always inside the window. The wait for
the line resolves from the stdout `data` event and rejects, with stderr in the message, if the wrapper closes first. Make it a
function called on demand, because an eager promise like `ready` would reject unhandled in tests that never print the line. Keep
the assertions (143, null signal, no directory left).

T7. Wait for the wrapper's `exit` event, not `close`, and also assert the orphaned child is still alive at that moment. Keep
the existing assertions and the `finally` cleanup.

Update the comments these changes make false (shared temp dir polling, the unlink, the timing notes in T8). Keep them short.

In the three scans, delete the probe-name skip and its comment from `walk()`. Nothing else.

Then prove T8 still bites, once, without committing it: in T8's probe source only, stop the wrapper registering its forwarded
signals (for example, turn the `process.on(sig, ...)` call into an unused expression). T8 must fail with code null and signal
SIGTERM. Restore, and give the output in your final report.

Commit: `test(quick-261224-fja): keep the runTs probe out of the tree and order T7/T8 by events`.
  </action>
  <verify>
    <automated>set -o pipefail; set -- meta/__tests__/runTsSignals.test.ts meta/__tests__/rustSourceRules.test.ts meta/__tests__/sharedBridgeBottleRetired.test.ts meta/__tests__/fakeHomeIsolation.test.ts; npx prettier --check "$@" && test -z "$(git grep -n '__probe__' -- meta src)" && for i in 1 2 3 4 5; do taskpolicy -b npx jest --selectProjects Meta --runTestsByPath "$@" 2>&1 | grep -E "^(Tests|Test Suites|Time):|✕|●" | head -20 || exit 1; done</automated>
    Baselines: probe-name lines `[HEAD=8 EXPECT==0]`; failed tests in each background-priority run `[HEAD=1 EXPECT==0]` (T8 fails today; 123 tests, 32 s).
  </verify>
  <done>
The four suites pass five times at background priority. T7 takes about a second. The mutated T8 failed. No scan names the probe,
and `git status` shows nothing under `meta/` but the four edited files after a run.
  </done>
</task>

<task type="auto">
  <name>Task 2: Make the Steam login poll suite independent of real time</name>
  <files>src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx</files>
  <action>
Rewrite only the body of `advance(ms)`: step through `ms` in slices of at most 2000 ms (the component's poll interval), each slice
in its own `await act(async () => ...)` that calls the synchronous `jest.advanceTimersByTime(slice)`. Leaving the act flushes the
poll reply before the next tick, as in the app, and nothing waits on a real timer per fake timer. Name the 2000 as a constant and
say why in two or three lines: the async variant takes one real millisecond or more per fired timer under jsdom, and MUI's
FocusTrap fires every 50 ms.

Do not change any test body, assertion or timeout, do not mock the Dialog, and keep `flush()`.

Then prove the suite still bites, once per mutation, without committing. In the component, (a) delete the
`gen !== qrPollGenRef.current` return inside the QR poll tick: the "does not redraw the dead challenge" and "overlapping QR
ticks" tests must fail. (b) delete `clearQrRefreshTimer()` in the QR `approved` branch: "an approved flow is not restarted" must
fail. Restore the component with `git checkout --` on that one file and give both results in your final report.

Commit: `test(quick-261224-fja): advance the Steam login poll suite without real timer waits`.
  </action>
  <verify>
    <automated>set -o pipefail; T=src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx; npx prettier --check $T && npx jest --selectProjects Frontend --runTestsByPath $T --testTimeout=2500 2>&1 | grep -E "^(Tests|Time):|✕" && for i in 1 2 3; do taskpolicy -b npx jest --selectProjects Frontend --runTestsByPath $T 2>&1 | grep -E "^(Tests|Time):|✕" || exit 1; done; git diff --quiet -- src/frontend/screens/Login/components/SteamLogin/index.tsx</automated>
    Failed tests with `--testTimeout=2500`: `[HEAD=16 EXPECT==0]` (25 tests). The short timeout is the check, never a committed setting.
  </verify>
  <done>25 of 25 pass with a 2.5 s limit and three times at background priority, both mutations failed the named tests, and the component is unchanged.</done>
</task>

</tasks>

<threat_model>
| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261224-fja-01 | Tampering | probe run from the temp dir | low | mitigate | it lives in the `mkdtemp` 0700 root of `createFakeHomeProfile()`, never at a predictable path |
| T-261224-fja-02 | Denial of service | `dispose()` over a link to the repo's `node_modules` | medium | mitigate | `rmSync` removes the link and does not follow it; the later jest runs in the verify block would fail if it did |
</threat_model>

<verification>
After both commits, start these three together and wait for all of them (about a minute; do not add a full jest run):

1. `pnpm codecheck 2>&1 | tail -5`
2. `npx eslint` on the five files, `2>&1 | tail -8` (today: 0 errors, one existing `QRCode` warning)
3. `npx jest --selectProjects Meta --runTestsByPath meta/__tests__/runTsSignals.test.ts meta/__tests__/updaterSigningKey.test.ts meta/__tests__/runTs.test.ts 2>&1 | grep -E "^(Tests|Test Suites|Time):|✕"`: the
   other suite that runs the wrapper, side by side with this one.

`git status --short` is clean.
</verification>

<success_criteria>
- The probe never exists inside the repository, and the three skips are gone.
- Both flakes reproduce at HEAD with the commands above and do not after the change.
- No assertion was removed or loosened, no timeout was raised, and the recorded mutations fail the tests they should.
</success_criteria>

<output>
Do not write under `.planning/`. Return a final report with the two commit hashes, the last line of each verify run, and the three mutation results. The
orchestrator writes `261224-fja-SUMMARY.md` from it and closes the todo.
</output>

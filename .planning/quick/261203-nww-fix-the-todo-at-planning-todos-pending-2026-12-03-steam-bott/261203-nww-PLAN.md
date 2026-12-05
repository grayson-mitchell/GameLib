---
phase: quick-261203-nww
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/steam/setupPayloadMemory.ts
  - src/backend/storeManagers/steam/__tests__/setupPayloadMemory.test.ts
  - src/backend/storeManagers/steam/steamLaunchRuntime.ts
  - src/backend/storeManagers/steam/__tests__/steamLaunchRuntime.test.ts
  - src/backend/storeManagers/steam/provisionBottle.ts
  - src/backend/storeManagers/steam/__tests__/provisionBottle.test.ts
  - src/backend/storeManagers/steam/setupDownloads.ts
  - .planning/todos/pending/2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md
  - .planning/todos/completed/2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md
files_deleted:
  - .planning/todos/pending/2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md
autonomous: true
requirements: ["quick:261203-nww"]

estimate:
  # T1 tracer 28k (one small new module, one runtime field, step (5) of provisionBottle, 3 provisionBottle tests) +
  # T2 18k (9 real-fs unit tests, two mutation checks, one doc paragraph) + T3 8k (todo move, Resolution, gates).
  # estimate-calibration not run in quick-batch mode: factor 1, 0 samples.
  tokens: 54000
  raw_tokens: 54000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "provisionBottle runs `<steam_store>/redist/SteamSetup.exe` in the bottle only if this sidecar boot downloaded it whole. A file already at that path (cut by a kill or a full disk while `downloadFile` joined its chunks, or left by an older build) is downloaded again and replaced before anything runs"
    - "When that download fails, nothing runs in the bottle, whatever is in `redist`, and the result is the existing `{ status: 'error', error: 'Failed to download SteamSetup.exe: ...' }`"
    - "A re-provision in the same boot runs the installer this boot downloaded, with no new download, while the file still has the size it had when the download finished. Any other size, or no file, means a new download"
    - "Two overlapping provisions never download at once. The second waits for the first download and then reuses it. A rejected download does not block the next call"
    - "No new top-level mutable binding in `src/backend` (the module-state census stays green). The memory lives in a per-boot closure on `SteamLaunchRuntime`, arms no timer and holds no handle"
    - "The todo is in `.planning/todos/completed/` with a `## Resolution (2026-12-03)` section, the pending copy is gone, and `pnpm planning-gates` passes"
  artifacts:
    - path: "src/backend/storeManagers/steam/setupPayloadMemory.ts"
      provides: "`createSetupPayloadMemory()` and `SetupPayloadMemory.fetchWhole(dest, download)`: the size this boot finished, and one download at a time"
      contains: "export function createSetupPayloadMemory"
    - path: "src/backend/storeManagers/steam/steamLaunchRuntime.ts"
      provides: "the per-boot `setupPayload` memory"
      contains: "setupPayload: createSetupPayloadMemory("
    - path: "src/backend/storeManagers/steam/provisionBottle.ts"
      provides: "step (5) downloads through the boot's memory, never skipping on existence alone"
      contains: "setupPayload.fetchWhole("
    - path: "src/backend/storeManagers/steam/__tests__/setupPayloadMemory.test.ts"
      provides: "real-filesystem proof of the memory's rules, including overlap and rejection"
      contains: "261203-nww"
    - path: ".planning/todos/completed/2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (2026-12-03)"
  key_links:
    - from: "provisionBottle.ts step (5)"
      to: "SetupPayloadMemory.fetchWhole"
      via: "`deps.steamLaunchRuntime.setupPayload.fetchWhole(steamSetupExePath, () => downloadSetupPayload(...))` in place of the existence-only skip"
      pattern: "setupPayload\\.fetchWhole\\("
    - from: "steamLaunchRuntime.ts createSteamLaunchRuntime"
      to: "setupPayloadMemory.ts createSetupPayloadMemory"
      via: "one memory per boot, built in the 'steam-launch-runtime' boot step (bootstrap.ts ~1913)"
      pattern: "createSetupPayloadMemory\\("
    - from: "provisionBottle deps type"
      to: "SteamLaunchRuntime"
      via: "`Pick<SteamLaunchRuntime, 'raiser' | 'setupPayload'>`"
      pattern: "'raiser' \\| 'setupPayload'"
---

<objective>
Close the todo `2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md`: the CrossOver
bottle's Steam provisioning may only run a `SteamSetup.exe` that this GameLib run downloaded whole.

**The defect.** `provisionBottle` step (5) downloads `<steam_store>/redist/SteamSetup.exe` only when no file is at that
path. The TypeScript `downloadFile` (easydl) joins its downloaded chunks into the final path in place, so a kill or a
full disk during that join leaves a cut `SteamSetup.exe` there. Every later re-provision then runs it in the bottle
until the user deletes it by hand. It is not elevated (it runs inside the user's own bottle). The cost is a failed or
broken Steam install in that bottle.

**Approach, as the todo's own Direction says.** The same rule as quick 261203-7fy: trust only an installer this process
downloaded whole. The todo offers two places. This plan takes the first one, in TypeScript beside `provisionBottle.ts`:
remember, in memory, the size of the file this run finished, and download again when the file at the path is anything
else. The todo prefers the Rust port, but Phase 96 (which owns `provisionBottle.ts` and `setupDownloads.ts`) is not
planned yet, and the operator scheduled this fix now, in this batch. `ClientSetup::fetch_payload` in
`src-tauri/crates/gamelib-steamsvc/src/client_setup.rs` is the model, copied rule for rule:

- Hold one call at a time for the whole download (Rust: an async mutex. Here: a promise chain in a closure).
- Keep the file when a size is remembered and the file at the path is a regular file of that size.
- Otherwise forget the size *before* the download starts, run the download, then remember the size now on disk
  (nothing when there is no regular file).
- A rejected download rejects the call and leaves nothing remembered.

**Where the memory lives.** `src/backend/__tests__/moduleStateCensus.test.ts` forbids any top-level mutable binding in
`src/backend` outside a frozen list, and `managerDeps()` is rebuilt on every IPC call. So the size cannot be a module
`let` in `provisionBottle.ts`. It goes in a `create*()` closure held by the boot's one `SteamLaunchRuntime`, which
`provisionBottle` already receives (`raiser`) and whose doc names it as the home of exactly these per-boot
"maps, chains, latches". The memory gets its own small module rather than living in `setupDownloads.ts`, because that
file imports `backend/utils` and `testServices` builds a launch runtime for every backend suite. The runtime's other
modules import none of `backend/utils`, and this one must not either.

Purpose: a cut installer left in `redist` by anything is never run in the bottle again.
Output: the memory module and its tests, step (5) through it, and the todo closed.

Execution host: Windows, inline. No live bottle provisioning (needs a Mac with CrossOver), so do not attempt one.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md
@src/backend/storeManagers/steam/provisionBottle.ts
@src/backend/storeManagers/steam/steamLaunchRuntime.ts
@src/backend/storeManagers/steam/setupDownloads.ts

Facts measured at planning time (HEAD `2a8385417`), so the executor does not re-derive them:

- `provisionBottle.ts` (510 lines): header doc lines 1-5 and function doc 154-168 both say SteamSetup.exe is fetched
  "once". The deps type has `steamLaunchRuntime: Pick<SteamLaunchRuntime, 'raiser'>` at ~182. Step (5) is ~401-424: it
  builds `steamSetupDir` and `steamSetupExePath`, does `mkdirSync(steamSetupDir, { recursive: true })`, then guards the
  `downloadSetupPayload(deps, 'steam-bottle', { url: STEAM_SETUP_EXE_URL, dest: steamSetupExePath })` call with an
  existence-only check. The catch returns `Failed to download SteamSetup.exe: ${String(error)}`. Step (8) (~497-502)
  still needs `existsSync` for the bottled `steam.exe`, so that import stays.
- `steamLaunchRuntime.ts` (52 lines): `interface SteamLaunchRuntime { monitors, raiser, drmRunners, drmNotice,
  platformCapture }` and `createSteamLaunchRuntime(deps)` returning one of each. Built once per boot at
  `src/backend/sidecar/bootstrap.ts:1913` and passed whole through `services/managerDeps.ts:72` to every consumer,
  including the `steamBottleProvision` IPC handler (`sidecar/steamAuthFlowRegistration.ts:165`). No non-test code
  builds a `SteamLaunchRuntime` by hand. `games.test.ts:417-442` builds one by hand but casts it with
  `as unknown as SteamLaunchRuntime`, so a new field does not break it.
- The census (`meta/backendDiCeilings.cjs` `moduleStateSites`) counts only top-level statements. A `let` inside an
  exported factory function is not a site. `createDrmModeNoticeLatch` and `createPlatformCaptureQueue` are the
  precedent.
- `downloadSetupPayload` has one production caller: `provisionBottle`. The `steam-client` kind is Rust's now
  (`ClientSetup`, 90-15).
- No two writers share this file. The Rust guided install writes `SteamSetup.exe` to the same `redist` folder only on
  win32, which has no CrossOver. On darwin the Rust install writes `steam.dmg`, and on linux it only opens a URL.
- `provisionBottle.test.ts` (763 lines, 22 tests) mocks `graceful-fs` with `existsSync`, `mkdirSync`, `readdirSync`,
  `readFileSync` and `rmSync` (lines 39-45, no `statSync`), and mocks `backend/utils` `downloadFile` (55-57). It shares
  one `steamLaunchRuntime` (97-99) whose raise loops `afterEach` cancels (178-181), and one `provisionDeps` cast
  `as unknown as Parameters<typeof provisionBottle>[0]` (124-135). `setBottleFs(flags)` (189-197) answers
  `existsSync` by path substring. jest `resetMocks` is on. No existing test seeds `steamSetupExe: true`, so no existing
  assertion depends on the skip.
- **Windows baseline of `provisionBottle.test.ts` on this host: 20 of 22 pass.** The two red ones fail on a path
  separator in the win32-recreate branch (`endsWith('/bin/wineserver')` against a `join`ed path) and have nothing to do
  with step (5):
  `GAP-17-CEF-RECREATE-RUNNING: win32 recreate runs a wineserver -k BEFORE cxbottle --delete` and
  `GAP-17-CEF-RECREATE-RUNNING: wineserver -k is scoped to the target bottle WINEPREFIX (never the shared GameLib bottle) and sets CX_ROOT`.
  CI is ubuntu and runs them green. Do not "fix" them in this plan. The jest filter in the verify blocks allows exactly
  these two titles, and only when `process.platform` is `win32`. Every other failure, and any suite that fails to run,
  fails the check. The filter was run at HEAD: exit 0 with threshold 0, and exit 1 with threshold 3 (no `261203-nww` tests
  yet).
- `setupDownloads.test.ts`, `steamLaunchRuntime.test.ts`, `moduleStateCensus.test.ts` and
  `meta/__tests__/logSecretGate.test.ts` all pass on this host at HEAD.
- Lint baseline: `pnpm exec eslint --max-warnings 0` exits 0 on `provisionBottle.ts`, `setupDownloads.ts`,
  `steamLaunchRuntime.ts` and `steamLaunchRuntime.test.ts`. `provisionBottle.test.ts` already carries 4 warnings
  (two `unbound-method` at 108-109, two `require-await` at 574 and 686), so its check is `--max-warnings 4`: new test
  code adds none. Do not write an `async` mock implementation without an `await`. Return `Promise.resolve()` instead.
- `pnpm codecheck` (incremental tsc, main and meta) exits 0 in about 7 s. `pnpm -s steam-line-ceiling` prints
  `PASS (213 files scanned, 0 allowlisted over 1000)`. It skips `__tests__`.
- Formatter: `npx prettier --file-info` reports `{ "ignored": false, "inferredParser": "typescript" }` for all seven
  `src/` paths in `files_modified` (the two new ones included), and `{ "ignored": true, "inferredParser": null }` for
  the `.planning/todos/` paths.
- Working tree: `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs`,
  `src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs` and
  `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx` carry someone else's
  uncommitted edits, and several `.planning/` paths are untracked. Never stage or revert them. Stage by explicit path
  only (`git add <path>...`), never `git add -A` or `git add .`. To undo a temporary edit of your own, edit it back.
  Do not use `git checkout -- <file>`: the husky post-checkout hook runs `pnpm install`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: run only a SteamSetup.exe this boot downloaded whole, end to end through provisionBottle</name>
  <files>src/backend/storeManagers/steam/setupPayloadMemory.ts, src/backend/storeManagers/steam/steamLaunchRuntime.ts, src/backend/storeManagers/steam/provisionBottle.ts, src/backend/storeManagers/steam/__tests__/provisionBottle.test.ts, src/backend/storeManagers/steam/__tests__/steamLaunchRuntime.test.ts</files>
  <behavior>
    - A half-provisioned bottle (cxbottle.conf present, steam.exe absent) with a cut `SteamSetup.exe` already in `redist` and a fresh memory: `downloadFile` is called once with `STEAM_SETUP_EXE_URL`, and before `runWineCommand` (by `invocationCallOrder`). Result `{ status: 'done' }`.
    - The same seeded file with `downloadFile` rejecting: result `status: 'error'` with an `error` starting `Failed to download SteamSetup.exe`, and `runWineCommand` is never called.
    - Three provisions through one deps object and one memory: the first downloads, the second does not (same size on the fake disk), and after the fake file is cut to a smaller size the third downloads again. `runWineCommand` runs three times, `downloadFile` twice.
    - Two runtimes from `createSteamLaunchRuntime` hold different `setupPayload` objects, and construction still arms no timer.
  </behavior>
  <action>
1. Baseline. Run the Task 1 jest command from the verify block below with threshold 0 instead of 3 and confirm exit 0 with 20 of 22 provisionBottle tests passing (the two named Windows-only failures). Record the counts for the SUMMARY.

2. Create `src/backend/storeManagers/steam/setupPayloadMemory.ts`. Its imports: `statSync` from `graceful-fs`, nothing else at runtime. No `backend/utils`, no logger.
   - Export `interface SetupPayloadMemory` with one method, `fetchWhole(dest: string, download: () => Promise<void>): Promise<void>`. Doc: it makes sure `dest` holds a file this memory saw downloaded whole, and calls `download` only when it does not.
   - Export `createSetupPayloadMemory(deps: { sizeOf?: (path: string) => number | undefined } = {})`. The default `sizeOf` calls `statSync(path, { throwIfNoEntry: false })` and returns its `size` only when the result exists and `isFile()` is true. It returns `undefined` for anything else, and also when statSync throws (catch it, for EACCES and the like). Construction does no I/O and arms nothing.
   - Closure state, inside the factory only: the remembered size (`number | undefined`, unset at first) and the tail of a promise chain (starts resolved).
   - `fetchWhole` chains its work on the tail, so calls run one at a time in call order. The work: if a size is remembered and `sizeOf(dest)` equals it, return without downloading. Otherwise forget the size first, then await `download()`, then remember `sizeOf(dest)` (`undefined` when no regular file is there, so the next call downloads again). The tail becomes this call's promise with rejections swallowed, so a rejected call never blocks the next one. The call itself returns the unswallowed promise, so a download's error reaches the caller unchanged.
   - Module doc, short: what is remembered and why it is memory and not a marker file (a file found at the path may be what a killed run or an older build left half joined, and only a download this run finished is known to be whole). Name the Rust model, `ClientSetup::fetch_payload` (quick 261203-7fy). Say the state lives on the boot's `SteamLaunchRuntime` because the module-state census forbids module state. Say it holds no timer and no handle (sidecar exit contract). Say Phase 96 deletes it when it ports `provisionBottle.ts` to Rust, and the port copies `fetch_payload`.

3. In `steamLaunchRuntime.ts`: import `createSetupPayloadMemory` and the `SetupPayloadMemory` type. Add the field `setupPayload: SetupPayloadMemory` to the interface and `setupPayload: createSetupPayloadMemory()` to the returned object. Add "the bottle installer's whole-download memory" to the header doc's list of what the bundle builds. In `steamLaunchRuntime.test.ts`, add `expect(a.setupPayload).not.toBe(b.setupPayload)` to the existing test `keeps two runtimes fully independent`.

4. RED, in `provisionBottle.test.ts` (step (5) is still unchanged at this point):
   - Add `statSync: jest.fn()` to the `graceful-fs` mock factory, so the shared runtime's default size probe gets a stub that answers "no file". Without it the probe would rely on a TypeError swallowed by its catch.
   - Add three tests inside `describe('provisionBottle')`, each titled with the prefix `261203-nww: `, for the first three behaviours above. Each test builds its deps as the shared `provisionDeps` spread with a `steamLaunchRuntime` that is the shared `steamLaunchRuntime` spread with `setupPayload: createSetupPayloadMemory({ sizeOf })`. Keeping the shared `raiser` is required because `afterEach` cancels only that runtime's raise loops. Here `sizeOf` reads a one-file fake disk local to the test (a variable holding the `SteamSetup.exe` byte count or `undefined`). It answers for any path ending in `SteamSetup.exe` and `undefined` for everything else, so the test does not depend on the path separator. The mocked `downloadFile` sets that variable to the whole size (or rejects, for the failure test). Seed the cut size before the first provision, and use `setBottleFs({ conf: true, steamExe: false, steamSetupExe: true })` so the old code sees a file in `redist`.
   - Run the suite. Expected RED, and record it: the "already in redist" test and the "download fails" test fail, because the old code skips the download and runs the file. The three-provision test fails at its third provision.

5. GREEN, in `provisionBottle.ts`:
   - Widen the deps type to `steamLaunchRuntime: Pick<SteamLaunchRuntime, 'raiser' | 'setupPayload'>`.
   - In step (5), keep the `mkdirSync`, drop the existence-only guard, and inside the existing try await `deps.steamLaunchRuntime.setupPayload.fetchWhole(steamSetupExePath, () => downloadSetupPayload(deps, 'steam-bottle', { url: STEAM_SETUP_EXE_URL, dest: steamSetupExePath }))`. The catch, its `logError` and its returned error text stay byte for byte.
   - Rewrite the step (5) comment: only an installer this boot downloaded whole is run, and anything else in `redist` (a copy cut by a kill or a full disk while `downloadFile` joined its chunks in place, or one an older build left) is downloaded again first (quick 261203-nww, the rule of 261203-7fy). Keep the HTTPS (T-17-02) and mkdir/ENOENT sentences.
   - In the header doc (lines 3-4) and the function doc (~155-157), replace "fetches ... once" with "downloads SteamSetup.exe unless this run already downloaded it whole". The "Idempotent" paragraph still holds (step 3 returns before step 5), so leave it.
   - Do not change steps (1)-(4) or (6)-(8), the result type, or `downloadSetupPayload`. Do not hold the memory across `runWineCommand`: two overlapping provisions still launch two installers, as before. That is not this todo.

6. Run the verify block. Every test titled `261203-nww: ` passes, and the census stays green.
  </action>
  <verify>
    <automated>pnpm exec jest --runTestsByPath src/backend/storeManagers/steam/__tests__/provisionBottle.test.ts src/backend/storeManagers/steam/__tests__/steamLaunchRuntime.test.ts src/backend/storeManagers/steam/__tests__/setupDownloads.test.ts src/backend/__tests__/moduleStateCensus.test.ts --json 2>/dev/null | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{const r=JSON.parse(s);const known=new Set(["GAP-17-CEF-RECREATE-RUNNING: win32 recreate runs a wineserver -k BEFORE cxbottle --delete","GAP-17-CEF-RECREATE-RUNNING: wineserver -k is scoped to the target bottle WINEPREFIX (never the shared GameLib bottle) and sets CX_ROOT"]);const all=r.testResults.flatMap(t=>t.assertionResults);const bad=all.filter(a=>a.status==="failed"&&!(process.platform==="win32"&&known.has(a.title)));const mine=all.filter(a=>a.title.startsWith("261203-nww"));console.log("tests",all.length,"261203-nww",mine.length);if(bad.length||r.numRuntimeErrorTestSuites||all.length===0||!(mine.length>=+process.argv[1])||mine.some(a=>a.status!=="passed")){console.error("UNEXPECTED",bad.map(a=>a.title));process.exit(1)}})' 3 && pnpm codecheck && pnpm exec eslint --max-warnings 0 src/backend/storeManagers/steam/setupPayloadMemory.ts src/backend/storeManagers/steam/steamLaunchRuntime.ts src/backend/storeManagers/steam/provisionBottle.ts src/backend/storeManagers/steam/__tests__/steamLaunchRuntime.test.ts && pnpm exec eslint --max-warnings 4 src/backend/storeManagers/steam/__tests__/provisionBottle.test.ts && pnpm -s steam-line-ceiling && grep -qF 'setupPayload.fetchWhole(' src/backend/storeManagers/steam/provisionBottle.ts && ! grep -vE '^[[:space:]]*(//|\*|/\*)' src/backend/storeManagers/steam/provisionBottle.ts | grep -qF 'existsSync(steamSetupExePath)' && npx prettier --check src/backend/storeManagers/steam/setupPayloadMemory.ts src/backend/storeManagers/steam/steamLaunchRuntime.ts src/backend/storeManagers/steam/provisionBottle.ts src/backend/storeManagers/steam/__tests__/provisionBottle.test.ts src/backend/storeManagers/steam/__tests__/steamLaunchRuntime.test.ts</automated>
    The jest filter needs at least 3 passing `261203-nww` tests. It allows only the two named Windows-only failures, and
    only on win32. The prettier check covers exactly the five paths this task writes. All five report
    `"ignored": false`.
  </verify>
  <done>The three new provisionBottle tests failed on the old step (5) as step 4 says and pass now. Step (5) downloads through the boot's `setupPayload` memory, so a file merely present in `redist` is never run. Census, typecheck, lint (no new warning), line ceiling and prettier are clean.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: prove the memory's rules on a real filesystem (overlap, rejection, changed file) and document the download contract</name>
  <files>src/backend/storeManagers/steam/__tests__/setupPayloadMemory.test.ts, src/backend/storeManagers/steam/setupDownloads.ts, src/backend/storeManagers/steam/setupPayloadMemory.ts</files>
  <behavior>
    - A file already at `dest` before any call (a cut one): the first call downloads, and the file then holds the whole bytes.
    - After a whole download, a second call with the file untouched downloads nothing.
    - After a whole download, a file cut to fewer bytes, or replaced by one of another size, is downloaded again. So is a deleted one.
    - A download that writes some bytes and then rejects: the call rejects with that same error, and the next call downloads again although a file is at `dest`.
    - A whole download, then the file is cut, then a re-download writes exactly the remembered number of bytes and rejects: the next call still downloads (the size was forgotten before the failed download started).
    - A download that resolves but leaves no file: the next call downloads again.
    - Two calls started together, with a download that writes half, yields a macrotask, then writes the rest: one download in total, never more than one in flight, both calls resolve, and the file is whole when each resolves.
    - A first call whose download rejects and an overlapping second call: the second runs its own download and resolves.
    - Construction calls no `sizeOf` (an injected spy sees zero calls until the first `fetchWhole`).
  </behavior>
  <action>
1. Create `src/backend/storeManagers/steam/__tests__/setupPayloadMemory.test.ts` with one test per behaviour above, every title starting `261203-nww: `. Use the real filesystem: a fresh `mkdtempSync(join(tmpdir(), 'setup-payload-'))` per test, removed in `afterEach` with `rmSync(dir, { recursive: true, force: true })`. Import from `node:fs`, `node:os` and `node:path`, and do not mock `graceful-fs` (the real `statSync` path is what is under test). Use the default `sizeOf` everywhere except the construction test. The scripted downloads are plain functions that write with `writeFileSync`, count calls, track how many are in flight, and for the overlap case `await new Promise((resolve) => setImmediate(resolve))` between the two writes. No spawn, no timer left behind, so neither the fake-HOME rule nor the exit contract applies.

2. Run it. All nine should pass against the Task 1 implementation. If one fails, fix `setupPayloadMemory.ts` to the rule in Task 1 step 2. Do not bend the test.

3. Show that the two subtle tests can fail, then restore, and record both results in the SUMMARY. Do the edits and the restores by hand in the editor (no `git checkout`):
   - Temporarily make `fetchWhole` run its work without waiting on the tail. The overlap test must fail (two downloads, or two in flight).
   - Temporarily move "forget the size" to after the download. The "re-download writes the remembered size and rejects" test must fail.
   After restoring, `git diff` of `setupPayloadMemory.ts` against the Task 1 commit is empty.

4. In `setupDownloads.ts`, add a short doc comment on `downloadSetupPayload` stating its contract. A resolved call means `dest` holds the whole file. A rejected call, or one the process dies in, can leave a cut file at `dest`, because `downloadFile` joins its chunks into `dest` in place. So a caller never trusts a file merely because it is at `dest`. `provisionBottle` goes through the boot's `SetupPayloadMemory` (quick 261203-nww). No code change in this file.
  </action>
  <verify>
    <automated>pnpm exec jest --runTestsByPath src/backend/storeManagers/steam/__tests__/setupPayloadMemory.test.ts src/backend/storeManagers/steam/__tests__/provisionBottle.test.ts src/backend/storeManagers/steam/__tests__/setupDownloads.test.ts src/backend/__tests__/moduleStateCensus.test.ts --json 2>/dev/null | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{const r=JSON.parse(s);const known=new Set(["GAP-17-CEF-RECREATE-RUNNING: win32 recreate runs a wineserver -k BEFORE cxbottle --delete","GAP-17-CEF-RECREATE-RUNNING: wineserver -k is scoped to the target bottle WINEPREFIX (never the shared GameLib bottle) and sets CX_ROOT"]);const all=r.testResults.flatMap(t=>t.assertionResults);const bad=all.filter(a=>a.status==="failed"&&!(process.platform==="win32"&&known.has(a.title)));const mine=all.filter(a=>a.title.startsWith("261203-nww"));console.log("tests",all.length,"261203-nww",mine.length);if(bad.length||r.numRuntimeErrorTestSuites||all.length===0||!(mine.length>=+process.argv[1])||mine.some(a=>a.status!=="passed")){console.error("UNEXPECTED",bad.map(a=>a.title));process.exit(1)}})' 12 && pnpm codecheck && pnpm exec eslint --max-warnings 0 src/backend/storeManagers/steam/setupPayloadMemory.ts src/backend/storeManagers/steam/setupDownloads.ts src/backend/storeManagers/steam/__tests__/setupPayloadMemory.test.ts && npx prettier --check src/backend/storeManagers/steam/__tests__/setupPayloadMemory.test.ts src/backend/storeManagers/steam/setupDownloads.ts src/backend/storeManagers/steam/setupPayloadMemory.ts</automated>
    Threshold 12 = the 3 provisionBottle tests from Task 1 plus the 9 here. The same two-title Windows allowance applies.
    The prettier check covers the three paths this task may write, all `"ignored": false`.
  </verify>
  <done>Nine real-filesystem tests pin the memory's rules. Both mutation checks were seen to fail and the module was restored unchanged. `downloadSetupPayload` documents that only a resolved call yields a whole file. Typecheck, lint and prettier are clean.</done>
</task>

<task type="auto">
  <name>Task 3: close the todo, refresh the graph, run the planning gates</name>
  <files>.planning/todos/pending/2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md, .planning/todos/completed/2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md</files>
  <action>
1. `git mv` the todo from `.planning/todos/pending/` to `.planning/todos/completed/`, keeping its file name, and keep its frontmatter keys and their order. In `files:`, keep the two entries and add `src/backend/storeManagers/steam/setupPayloadMemory.ts (createSetupPayloadMemory, fetchWhole)` and `src/backend/storeManagers/steam/steamLaunchRuntime.ts (setupPayload)`.

2. Append `## Resolution (2026-12-03)`, in the style and wrap of the Resolution in `.planning/todos/completed/2026-12-02-steam-guided-install-launches-a-truncated-installer-left-by-a-failed-download.md`, covering:
   - fixed by quick 261203-nww, naming the fix commits by hash;
   - why it was fixed ahead of the Phase 96 port, which the todo preferred: the operator scheduled it in this batch. When Phase 96 ports `provisionBottle.ts` and `setupDownloads.ts`, it copies `ClientSetup::fetch_payload` and deletes `setupPayloadMemory.ts`;
   - the rule (the same as 261203-7fy): the size this boot finished, one download at a time, the size forgotten before each download, nothing run when the download fails;
   - why the memory lives on `SteamLaunchRuntime` and in its own small module: the module-state census, the per-call `managerDeps()`, and the import weight of `setupDownloads.ts`;
   - the cost: one re-download of `SteamSetup.exe` per app run when the bottle is not yet ready, the same trade 261203-7fy accepted;
   - test counts before and after from the executor's own runs, the RED evidence from Task 1 step 4, and the two mutation results from Task 2 step 3;
   - accepted residue: no hash or signature check of Valve's file. Two overlapping provisions still launch two installer windows, but they now share one download. The two `GAP-17-CEF-RECREATE-RUNNING` provisionBottle tests stay red on Windows hosts only (a path separator, not this change; CI is ubuntu). The live provisioning on a Mac with CrossOver was not run.

3. Run `graphify update .` from the repo root after the last code commit (AST only, and `graphify-out` is not tracked), then `pnpm planning-gates`.
  </action>
  <verify>
    <automated>T=2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md; C=.planning/todos/completed/$T; test -f "$C" && test ! -e .planning/todos/pending/$T && grep -q '^## Resolution (2026-12-03)' "$C" && grep -q '^severity: medium$' "$C" && grep -q '^platform: any$' "$C" && grep -q '^ready: code$' "$C" && grep -qF 'setupPayloadMemory.ts' "$C" && L=$(git log --name-only --format= --grep='261203-nww') && test -n "$L" && ! printf '%s\n' "$L" | grep -qE 'boot_bounds\.rs|golden_write_sites\.rs|steamLoginPollLifecycle\.test\.tsx' && pnpm planning-gates</automated>
    No prettier check: both paths this task writes are under `.planning/`, which reports
    `{ "ignored": true, "inferredParser": null }`, so a `--check` would match nothing. Hand-match the surrounding
    completed todos' wrap and frontmatter order. The `git log` clause proves that no commit of this plan carried the
    three unrelated working-tree files.
  </verify>
  <done>The todo is in `completed/` with its updated `files:` and a Resolution, and the pending copy is gone. The graph is refreshed, `pnpm planning-gates` passes, and no commit of this plan touched the unrelated working-tree edits.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Valve CDN -> `<steam_store>/redist/SteamSetup.exe` | installer bytes arrive over HTTPS and are run in the user's CrossOver bottle |
| user profile -> bottle run | `redist` is writable by any process of the same user, by a killed earlier run, and by older GameLib builds |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261203nww-01 | Tampering | `provisionBottle` step (5) running a file that was already in `redist` (cut by a kill or a full disk, or left by an older build) | medium | mitigate | Only a file this boot downloaded, still of the size it was finished at, is run. Anything else is downloaded again first, and nothing runs when that download fails (Task 1 tests through `provisionBottle`, Task 2 real-filesystem tests). |
| T-261203nww-02 | Tampering | two overlapping provisions writing `SteamSetup.exe` at once (easydl joins in place) | medium | mitigate | `fetchWhole` chains calls, so there is one writer at a time. Covered by the overlap test and its mutation check (Task 2). |
| T-261203nww-03 | Tampering | another process of the same user swaps the file between the download and the run | low | accept | Not elevated: such a process can already run anything in the user's own bottle. The window shrinks from "every re-provision, forever" to one run. A publisher signature check is a separate feature. |
| T-261203nww-04 | Spoofing | the download source | high | mitigate | Unchanged: `STEAM_SETUP_EXE_URL` is HTTPS (T-17-02), and the existing test `downloads SteamSetup.exe from the HTTPS STEAM_SETUP_EXE_URL when un-provisioned` keeps asserting it. |
| T-261203nww-05 | Denial of service | a provision waiting on the chain behind a slow or stalled download | low | accept | It waits only for the download it would otherwise race and corrupt. A rejected download never blocks the next call (tested). |
| T-261203nww-06 | Information disclosure | `steamSetupDownloadProgress` frames | low | accept | Unchanged: `{kind, state, bytes, percent}` only. No URL or path is emitted, and this plan adds no frame and no log line. |
| T-261203nww-SC | Tampering | npm/pip/cargo installs | low | accept | No package is installed or added by this plan. |
</threat_model>

<verification>
- The Task 1 and Task 2 jest commands exit 0: every `261203-nww` test passes (at least 12), with only the two named
  `GAP-17-CEF-RECREATE-RUNNING` titles allowed to fail, and only on a Windows host. The module-state census stays green.
- `pnpm codecheck`, the scoped ESLint calls (no new warning in `provisionBottle.test.ts`, 0 elsewhere),
  `pnpm -s steam-line-ceiling` and the scoped `npx prettier --check` calls pass.
- `provisionBottle.ts` calls `setupPayload.fetchWhole(` and no longer guards the download on the file's existence.
- `pnpm planning-gates` passes after the todo move.
- Not run here: a live bottle provisioning on a Mac with CrossOver.
- The executor does not push, and does not write STATE.md, ROADMAP.md or the batch's own files.
</verification>

<success_criteria>
- A `SteamSetup.exe` found in `redist` that this run did not download whole is downloaded again before anything runs in
  the bottle. It is never run when that download fails.
- A re-provision in the same run reuses the whole installer without a second download, and overlapping provisions
  share one download.
- No module state is added to `src/backend`. The memory is one per boot, on `SteamLaunchRuntime`.
- The todo is closed with a Resolution that names the Phase 96 hand-off.
</success_criteria>

<output>
Create `.planning/quick/261203-nww-fix-the-todo-at-planning-todos-pending-2026-12-03-steam-bott/261203-nww-SUMMARY.md` when done
</output>

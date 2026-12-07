---
phase: quick-261129-adu
plan: 01
type: execute
wave: 1 # quick-batch update recomputes it from depends_on and files_modified
# No dependency. Sibling 261129-ads edits callRunner in src/backend/runnerAdapter.ts (and, most likely, the
# createRunnerAdapter.callRunner tests in runnerAdapter.test.ts). This plan adds one test to the
# createRunnerAdapter.runWineCommand describe block and edits no production code, so either order lands cleanly; the
# shared test file only makes the coordinator put the two in separate waves. Siblings adr/adt target the deleted
# src/backend/commandRunner.ts and do not touch runWineCommand.
depends_on: []
files_modified:
  - src/backend/__tests__/runnerAdapter.test.ts
  - .planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md
  - .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md
files_deleted:
  - .planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md
autonomous: true
requirements:
  - "quick:261129-adu"

must_haves:
  truths:
    - "A caller that hands `runWineCommand` one prepared options object twice (the todo's retried-launch case) sends `['gamemoderun', 'mangohud']` as `options.wrappers` on BOTH wire requests, and its own `wrappers` array still reads `['gamemoderun', 'mangohud']` after both calls"
    - "The `options.wrappers` array on each wire request is a copy: neither is the caller's own array, and the two requests do not share one array"
    - "No non-comment line under `src/` removes the first element of a wrappers array in place (the deleted TS runner's behaviour cannot come back unnoticed)"
    - "The Rust wine_launch golden replay still passes (14 at d4db04823) with no fixture, case or delta edited: `caller-arrays-mutated` stays the recorded delta that governs `wrappersAfter`, and the replay keeps comparing `commandPartsAfter` with the spawned argv"
    - "The todo is in `.planning/todos/completed/` by `git mv`, carrying a `## Resolution (quick 261129-adu, 2026-11-29)` section that records where the defect went, the deltas.json decision the todo deferred, and the regression test; the planning gates still pass 12/12"
  artifacts:
    - path: src/backend/__tests__/runnerAdapter.test.ts
      provides: "the reuse regression test in the createRunnerAdapter.runWineCommand block"
      contains: "reuses one prepared options object"
    - path: .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (quick 261129-adu, 2026-11-29)"
  key_links:
    - from: src/backend/__tests__/runnerAdapter.test.ts
      to: src/backend/runnerAdapter.ts
      via: "the test drives createRunnerAdapter(...).runWineCommand twice and reads both requests the fake requestRustInvoke received; the spread copy of options.wrappers in runWineCommand (88.2-17) is what it pins"
      pattern: "\\[\\.\\.\\.options\\.wrappers\\]"
    - from: src/backend/runnerAdapter.ts
      to: src-tauri/crates/gamelib-launch/src/runner/wine_command.rs
      via: "RUST_LAUNCH_WINE_COMMAND -> launch_wine_command(ctx, args: LaunchWineCommandArgs, ...), which takes its arguments by value and builds the argv on its own copy"
      pattern: "pub async fn launch_wine_command"
---

<objective>
Close the todo `2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md` (severity minor),
following its own fix and verification notes.

**What planning found (measured at `d4db04823`, 2026-11-29).** The defect the todo names no longer exists on the live path:

- The file the todo points at, `src/backend/commandRunner.ts:335`, was deleted in 88.2-24 (`686537757`). The in-place
  removal of the first wrapper (old lines 340-345: take `options.wrappers`, remove its first element as the spawned
  binary, put the rest in front of `commandParts`) went with it. No `.ts` file under `src/` does that any more.
- The live `runWineCommand` is the adapter in `src/backend/runnerAdapter.ts` (88.2-17). It sends a spread copy of
  `options.wrappers` (line 287) and of `commandParts` (line 259, "87 finding 3"), so the caller's arrays are only read.
- The Rust end, `launch_wine_command` in `src-tauri/crates/gamelib-launch/src/runner/wine_command.rs:258`, takes
  `LaunchWineCommandArgs` by value. Its module doc (line 27) says the caller's `commandParts` and `wrappers` lists are only
  read and the argv is built on a copy.
- The decision the todo's Solution deferred ("record this as a `deltas.json` entry for the wine_launch slice, since a
  comparison on `wrappersAfter` cannot hold on the Rust side") is already made: `caller-arrays-mutated` is in
  `golden/wine_launch/deltas.json` (and in `golden/script` and `golden/wine_path`). It was added by 88.2-04 (`35e93e2cf`),
  the same commit that filed this todo. `golden_wine_launch.rs:2103` requires its reason, and the replay
  (lines 1222-1237 and 1737-1746) compares `commandPartsAfter` with the spawned argv and never compares `wrappersAfter`.
  Seven recorded cases have `wrappersAfter` shorter than `wrappersBefore`, matching the todo's count.
- `runnerAdapter.test.ts:330` ("leaves the caller commandParts, wrappers and options untouched") already proves that one
  call leaves the caller's lists alone. It does not cover the failure mode the todo describes: a caller that reuses its
  prepared options for a second call, which would run with the first wrapper missing and raise no error. It also proves
  that only `commandParts` is sent as a copy, not `wrappers`.

So nothing in production code changes. The work is to pin the todo's own failure mode with a regression test that is
proved able to fail, confirm the Rust replay unchanged, and close the todo with a Resolution that records all of the
above, the deferred delta decision included.

Purpose: a retried launch keeps every wrapper (gamemoderun, mangohud, a user's own) on every attempt, and nothing that
reintroduces caller mutation can land silently.
Output: one new test in `src/backend/__tests__/runnerAdapter.test.ts`, and the todo moved to `completed/` with a Resolution.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/STATE.md
@.planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md
@src/backend/runnerAdapter.ts
@src/backend/__tests__/runnerAdapter.test.ts

Interfaces the executor needs, from the code at `d4db04823` (no need to explore further):

- `src/backend/__tests__/runnerAdapter.test.ts` helpers: `rig(behaviour?)` returns `{ adapter, events, invokes, runnerWriter, streams }`, where `behaviour(streamId, send)` answers each fake Rust call. `invokeAt(r, index)` returns `{ channel, args }` for the index-th call, or throws. `WINE_SETTINGS` is the `GameSettings` constant defined just above `describe('createRunnerAdapter.runWineCommand', ...)`. `rustInvokeArgs` and `RUST_LAUNCH_WINE_COMMAND` are already imported. The existing non-mutation test starts at line 330.
- `src/backend/runnerAdapter.ts` `runWineCommand(args)`: builds `request.commandParts` as `[...args.commandParts]` and `wineOptions.wrappers` as `[...options.wrappers]` (lines 259 and 287), then `wineCommandRun(deps, request)`.
- Baselines measured at `d4db04823` on this Windows machine: `npx jest --runTestsByPath src/backend/__tests__/runnerAdapter.test.ts` passes 33/33. `cargo test -p gamelib-launch --test golden_wine_launch` (run from `src-tauri`) passes 14/14. `python meta/runPlanningGates.py` passes 12/12. `npx eslint --no-cache` and `npx prettier --check` are clean on the test file. `npx prettier --file-info` reports `.planning/todos/completed/*.md` as `"ignored": true`.
</context>

<tasks>

<task type="tracer">
  <name>Task 1: Reuse one prepared options object through runWineCommand twice, to both wire requests, and prove the test can fail</name>
  <files>src/backend/__tests__/runnerAdapter.test.ts</files>
  <precondition>`src/backend/commandRunner.ts` does not exist and `src/backend/runnerAdapter.ts` still builds the wine request's wrappers from a spread copy (`test ! -e src/backend/commandRunner.ts && grep -c '\[\.\.\.options\.wrappers\]' src/backend/runnerAdapter.ts` prints 1 or more). If either fails, halt: the premise of this plan has changed.</precondition>
  <read_first>
    - src/backend/__tests__/runnerAdapter.test.ts lines 52-111 (the `rig` and `invokeAt` helpers) and 300-365 (`WINE_SETTINGS` and the existing 'leaves the caller commandParts, wrappers and options untouched' test this one sits after)
    - src/backend/runnerAdapter.ts lines 242-296 (`runWineCommand`)
  </read_first>
  <behavior>
    - One `wrappers = ['gamemoderun', 'mangohud']` and one `options = { wrappers, trackKey: 'key-1' }`, passed in two successive `runWineCommand` calls with the same `gameSettings` (`WINE_SETTINGS`) and the same `commandParts` array. Both `invokeAt(r, 0)` and `invokeAt(r, 1)` are on `RUST_LAUNCH_WINE_COMMAND`, both parse under `rustInvokeArgs[RUST_LAUNCH_WINE_COMMAND]`, and both have `options.wrappers` equal to `['gamemoderun', 'mangohud']`.
    - The raw `options.wrappers` on each request (read from `args[0]` before parsing) is `not.toBe(wrappers)`, and request 0's array is `not.toBe` request 1's.
    - After both calls `wrappers` is still `['gamemoderun', 'mangohud']` and `options.wrappers` is still `toBe(wrappers)`: the caller's object still holds its own, whole array.
    - Both calls resolve `{ stdout: 'ok', stderr: '', code: 0 }`.
  </behavior>
  <action>
    Add one `it(...)` to the `describe('createRunnerAdapter.runWineCommand', ...)` block, directly after the existing
    'leaves the caller commandParts, wrappers and options untouched' test. Name it
    'sends the whole wrappers list on every call when a caller reuses one prepared options object'. Its title must contain the
    phrase `reuses one prepared options object`, because the verify filter and the artifact check select on it. Implement the
    `<behavior>` above with the file's own helpers: `rig(() => ({ stdout: 'ok', stderr: '', code: 0 }))`, `invokeAt`,
    `WINE_SETTINGS`, `rustInvokeArgs`, `RUST_LAUNCH_WINE_COMMAND`. Add no import, no helper and no new constant.

    Put a short prose comment above the test that names the case it pins. The TS runner deleted in 88.2-24 (`686537757`) took
    the first wrapper out of the caller's own list as the spawned binary, so a launch retried with the same prepared options
    ran without that wrapper and raised no error. The todo is 2026-11-27-run-wine-command-shifts-the-first-wrapper. Write
    this in words. Do not write the JavaScript array call that removes a first element, in a comment or anywhere else:
    Task 1's grep gate scans `src/` for it.

    Do NOT edit `src/backend/runnerAdapter.ts`. The fix is already there (the spread copy in `runWineCommand`, 88.2-17), and
    this task pins it. Do NOT touch the `describe('createRunnerAdapter.callRunner', ...)` block: sibling 261129-ads owns
    callRunner's writer list and its tests. If ads has landed first and that block looks different, leave it as it is.

    Prove the test can fail (guard mutations), and keep neither mutation. With the test written and green, make two
    mutations to `src/backend/runnerAdapter.ts` one at a time, and run the `-t` filtered jest command after each:
    (a) send the caller's own array as the wine request's wrappers (drop the spread). The identity assertion must go red.
    (b) restore the spread, then make `runWineCommand` take the first element out of the caller's `options.wrappers` in
    place before it builds the request (the deleted TS behaviour). The second request must carry `['mangohud']` and the
    test must go red.
    Revert after each with `git show HEAD:src/backend/runnerAdapter.ts > src/backend/runnerAdapter.ts`, not
    `git checkout --`, which fires the husky post-checkout `pnpm i`. Then confirm the file matches HEAD. Record both red
    runs (the failing assertion line) for the SUMMARY.

    Then run the Rust end of the slice unchanged. `cargo test -p gamelib-launch --test golden_wine_launch` must still pass.
    It replays wine-launch-pairwise-008 and the six other two-wrapper cases, checks that the spawned argv equals the TS
    `commandPartsAfter`, and requires the `caller-arrays-mutated` reason. Edit no Rust file and no fixture under
    `golden/wine_launch/`, `golden/script/` or `golden/wine_path/`. The deltas.json decision the todo deferred is already
    recorded (see `<objective>`), and Task 2 writes it into the Resolution.

    Commit: `test(quick-261129-adu): a reused wrappers list reaches every runWineCommand request whole`, staging only the
    test file.
  </action>
  <verify>
    <automated>npx jest --runTestsByPath src/backend/__tests__/runnerAdapter.test.ts -t 'reuses one prepared options object'   # 1 passed, rest skipped [HEAD=0 passed EXPECT==1 @d4db04823 GUARD MUTATION (a) drop the spread of options.wrappers in runWineCommand -> red on the identity assertion; (b) remove the caller's first wrapper in place -> red on request 1's wrappers]</automated>
    <automated>npx jest --runTestsByPath src/backend/__tests__/runnerAdapter.test.ts   # 0 failed; passed = start count + 1 [HEAD=33 EXPECT==34 when sibling 261129-ads has not added tests @d4db04823; otherwise Task-start count + 1]</automated>
    <automated>grep -rhE 'wrappers\??\.shift\(' src/ --include=*.ts --include=*.tsx | grep -cvE '^[[:space:]]*(//|\*|/\*)'   # non-comment lines that take a wrapper out of a list in place [HEAD=0 EXPECT==0 @d4db04823 GUARD MUTATION: mutation (b) written that way makes it 1]</automated>
    <automated>grep -c '\[\.\.\.options\.wrappers\]' src/backend/runnerAdapter.ts   # the adapter's copy is still there [HEAD=1 EXPECT>=1 @d4db04823; >=1 because sibling 261129-ads may copy in callRunner too]</automated>
    <automated>git diff --quiet HEAD -- src/backend/runnerAdapter.ts && echo clean   # prints clean: both guard mutations reverted, no production edit [EXPECT==clean]</automated>
    <automated>cd src-tauri && cargo test -p gamelib-launch --test golden_wine_launch   # 0 failed [HEAD=14 EXPECT==14 @d4db04823: no Rust or fixture edit]</automated>
    <automated>out=$(git status --porcelain -- src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch src-tauri/crates/gamelib-launch/tests/fixtures/golden/script src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_path src-tauri/crates/gamelib-launch/tests/golden_wine_launch.rs) && printf '%s' "$out" | grep -c .   # no golden fixture, delta or replay edited [HEAD=0 EXPECT==0]</automated>
    <automated>npx eslint --no-cache src/backend/__tests__/runnerAdapter.test.ts   # exit 0 [HEAD=0 EXPECT==0 @d4db04823]</automated>
    <automated>npx prettier --check src/backend/__tests__/runnerAdapter.test.ts   # exit 0, "All matched files use Prettier code style!" [HEAD=0 EXPECT==0 @d4db04823]</automated>
  </verify>
  <done>
    The new test passes, and each guard mutation turned it red before it was reverted. The full adapter suite is green at
    start count + 1. No non-comment line under `src/` removes a wrapper in place. `runnerAdapter.ts` matches HEAD. The Rust
    golden_wine_launch replay is green at 14 with no fixture edited. ESLint and prettier are clean on the test file. One
    commit holds only the test file.
  </done>
</task>

<task type="auto">
  <name>Task 2: Move the todo to completed/ with a Resolution that records where the defect went and the deferred delta decision</name>
  <files>.planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md, .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md</files>
  <read_first>
    - .planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md (the whole todo, 28 lines)
    - .planning/todos/completed/2026-11-25-launch-command-log-line-carries-the-raw-home-path-and-env.md from line 41 (the house shape of a `## Resolution` section)
  </read_first>
  <action>
    Run `git mv .planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md .planning/todos/completed/`.
    Use `git mv`, not a copy and a delete. Leave the frontmatter and the Problem and Solution sections exactly as they are,
    including the `files:` entry that names the deleted `commandRunner.ts:335`. The Resolution explains it.

    Append a section headed exactly `## Resolution (quick 261129-adu, 2026-11-29)`, in the plain, factual prose of the
    sibling resolution named in read_first. Re-check each fact against the repo before you write it. It must state:
    - Where the defect went. `src/backend/commandRunner.ts` was deleted in 88.2-24 (`686537757`), and the in-place removal of
      the first wrapper went with it. No non-comment line under `src/` does it now (Task 1's gate).
    - What the live path does. The adapter `runWineCommand` in `src/backend/runnerAdapter.ts` (88.2-17) sends a copy of
      `options.wrappers` and of `commandParts`. Rust `launch_wine_command`
      (`src-tauri/crates/gamelib-launch/src/runner/wine_command.rs`) takes `LaunchWineCommandArgs` by value and builds the
      argv on its own copy (module doc).
    - The decision the Solution deferred. The deltas.json entry is already recorded as `caller-arrays-mutated` in
      `golden/wine_launch/deltas.json`, and in `golden/script` and `golden/wine_path`, by 88.2-04 (`35e93e2cf`), the commit
      that filed this todo. `golden_wine_launch.rs` requires its reason, compares `commandPartsAfter` with the spawned argv,
      and does not compare `wrappersAfter`. The seven recorded cases whose `wrappersAfter` is shorter than `wrappersBefore`
      stay as the TS recorded them. No delta was added and no fixture edited.
    - What this quick added. The test 'sends the whole wrappers list on every call when a caller reuses one prepared options
      object' in `src/backend/__tests__/runnerAdapter.test.ts`, with Task 1's commit hash. It covers the case the todo names
      (a retried launch with the same prepared options) and checks that the wire request's wrappers are a copy, which the
      line-330 test did not. Name the two guard mutations that turned it red.
    - The verification counts Task 1 measured: the adapter suite, golden_wine_launch, and the grep gate.

    Do not edit `.planning/STATE.md` or `.planning/quick/COMPLETED-INDEX.md`. The batch coordinator records the item.

    Commit: `docs(todo): close the runWineCommand wrappers-mutation todo`, staging only the rename (both paths).
  </action>
  <verify>
    <automated>test ! -e .planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md && test -f .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md && echo moved   # prints moved [EXPECT==moved]</automated>
    <automated>out=$(git log -1 --name-status --no-renames --format=) && printf '%s\n' "$out" | grep -cE '^(D[[:space:]].*todos/pending/2026-11-27-run-wine-command-shifts|A[[:space:]].*todos/completed/2026-11-27-run-wine-command-shifts)'   # after the commit: the pending path deleted and the completed path added in one commit. --no-renames because a Resolution longer than the todo drops git's similarity under 50% and the move then shows as D+A anyway (the sibling close a3ce73f51 counts 2 this way) [EXPECT==2]
    <automated>grep -c '^## Resolution (quick 261129-adu, 2026-11-29)$' .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md   # [HEAD=error EXPECT==1]</automated>
    <automated>for t in 686537757 35e93e2cf caller-arrays-mutated wine_command.rs runnerAdapter.ts 'reuses one prepared options object'; do grep -qF "$t" .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md || echo "MISSING $t"; done | grep -c MISSING   # every fact the Resolution must carry is there [EXPECT==0]</automated>
    <automated>sed -n '8,10p' .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md   # prints severity: minor / platform: any / ready: code, unchanged [EXPECT==those three lines]</automated>
    <automated>python meta/runPlanningGates.py 2>&1 | tail -1   # "12/12 planning gates passed." [HEAD=12/12 EXPECT==12/12 @d4db04823; this is the pnpm planning-gates body, run with python because python3 is not on PATH on this Windows machine]</automated>
    <automated>npx prettier --file-info .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md 2>/dev/null | grep -c '"ignored": true'   # 1: the only path this task writes is prettier-ignored (measured for .planning/todos/completed/*.md at d4db04823), so no npx prettier --check is carried for it [EXPECT==1]</automated>
  </verify>
  <done>
    The todo is in `.planning/todos/completed/`, committed as a rename, with its frontmatter unchanged and a
    `## Resolution (quick 261129-adu, 2026-11-29)` section that carries every listed fact. The planning gates pass 12/12.
    One commit holds only the rename.
  </done>
</task>

</tasks>

<source_audit>
| Source | Item | Covered by |
|---|---|---|
| GOAL (batch item) | Fix the todo: `runWineCommand` must not change the caller's `options.wrappers` | Already true on the live path (88.2-17 adapter copy, 88.2-24 deletion, Rust by value). Task 1 pins it for the todo's reuse case, with guard mutations |
| TODO Problem | A caller that reuses its wrappers list for a second call runs with the first wrapper missing and no error | Task 1, the two-call test |
| TODO Solution | Rust `run_wine_command` takes its arguments by value and never changes a caller's list | Task 1 runs golden_wine_launch unchanged; Task 2 cites `wine_command.rs` |
| TODO Solution | Decide after the port whether to record a `deltas.json` entry, since `wrappersAfter` cannot be compared on the Rust side | Already recorded as `caller-arrays-mutated` (88.2-04). Task 1 gates that no fixture or delta changes; Task 2 writes the decision into the Resolution |
| GOAL (batch item) | Move the todo to `.planning/todos/completed/` | Task 2 (`git mv` plus Resolution) |
| Catalog | Siblings ads, adr, adt, adw on adjacent code | `depends_on: []` with the reason in the frontmatter comment; Task 1 leaves callRunner and its tests alone |
</source_audit>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| TS sidecar to Rust shell (`RUST_LAUNCH_WINE_COMMAND`) | The adapter serialises the caller's wine request, the wrapper list included, and Rust spawns from it. The data is local (game settings, wrapper options) and is not crossing a privilege boundary here. The risk is the integrity of what the caller asked for |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261129-adu-01 | Tampering | `runnerAdapter.ts` `runWineCommand`, its wrappers option | low | mitigate | A caller's wrapper list changed by the call would make a retried launch run without a wrapper the user configured (for example gamemoderun or mangohud), silently. Task 1's two-call test pins the copy and its identity, two guard mutations prove the test bites, and a grep gate over `src/` refuses an in-place removal |
| T-261129-adu-02 | Repudiation | `golden/wine_launch/deltas.json` `caller-arrays-mutated` | low | mitigate | The recorded difference from the TS is kept, not silently dropped. Task 1 gates that no fixture or delta is edited, and the replay's key check requires the reason |
| T-261129-adu-SC | Tampering | npm/pip/cargo installs | low | accept | This plan installs no package. The package-legitimacy gate does not fire |
</threat_model>

<verification>
- `npx jest --runTestsByPath src/backend/__tests__/runnerAdapter.test.ts` is green at start count + 1, and the `-t 'reuses one prepared options object'` filter runs exactly one passing test.
- Both guard mutations went red and were reverted. `git diff --quiet HEAD -- src/backend/runnerAdapter.ts` holds.
- `cd src-tauri && cargo test -p gamelib-launch --test golden_wine_launch` passes 14/14, with no golden fixture, delta or replay edited.
- The grep gate finds no non-comment line under `src/` that removes a wrapper in place.
- The todo has been moved by `git mv` and carries its Resolution. `python meta/runPlanningGates.py` passes 12/12.
- ESLint and `npx prettier --check` are clean on `src/backend/__tests__/runnerAdapter.test.ts`, the only path written that prettier does not ignore.
</verification>

<success_criteria>
- A reused prepared options object reaches every `runWineCommand` wire request with its whole wrappers list, and that is pinned by a test proved able to fail.
- No production file changes. The fix that already landed (88.2-17 and 88.2-24) is what the test pins.
- The todo's deferred deltas.json decision is written down as already made (`caller-arrays-mutated`, 88.2-04), and the todo is closed.
- Two commits: the test, then the todo rename.
</success_criteria>

<output>
Create `.planning/quick/261129-adu-fix-the-todo-at-planning-todos-pending-2026-11-27-run-wine-c/261129-adu-SUMMARY.md` when done.
</output>

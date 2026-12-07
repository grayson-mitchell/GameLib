---
phase: quick-261129-ads
plan: 01
type: execute
wave: 1 # quick-batch update recomputes it from depends_on and files_modified
# No sibling must land first. 261129-adr (callRunner chunk trim) and 261129-adt (result window) fix Rust code
# (`call_runner.rs`, `stream.rs`), and their todos' `src/backend/commandRunner.ts` path was deleted in 88.2-24.
# 261129-adu (runWineCommand wrappers) is a later id: `runWineCommand` in runnerAdapter.ts already copies the wrappers
# (`[...options.wrappers]`, line 287), so it may add a test to runnerAdapter.test.ts after this item. If it does, the
# later id depends on this one, never the other way.
depends_on: []
files_modified:
  - src/backend/runnerAdapter.ts
  - src/backend/__tests__/runnerAdapter.test.ts
  - .planning/todos/pending/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md
  - .planning/todos/completed/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md
files_deleted:
  - .planning/todos/pending/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md
autonomous: true
requirements:
  - "quick:261129-ads"

estimate:
  tokens: 40000
  raw_tokens: 40000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "After `callRunner(parts, props, options)` resolves, `options.logWriters` is the same array object with the same contents it had before the call, and an options object that had no `logWriters` still has none (`options.logWriters` is `undefined`)"
    - "One options object reused for several `callRunner` calls (a retry loop) sends each call exactly the caller's writers plus the runner's writer once, the runner's writer last, so every chunk is written once per writer and never once per earlier call"
    - "The hand-off contract is unchanged: caller writers in their order, the runner writer last, each `handOff()` claimed once per call, a closed or refused writer left out, and the claims made after `flushLogs()` with nothing awaited before the invoke"
    - "No file under `src/` or `meta/` other than `src/backend/runnerAdapter.ts` reads `.logWriters`, so no caller relied on reading the appended writer back (the todo's check, run as a gate)"
    - "The todo has moved from `.planning/todos/pending/` to `.planning/todos/completed/` by `git mv`, with a `## Resolution (quick 261129-ads, <date>)` section"
  artifacts:
    - path: src/backend/runnerAdapter.ts
      provides: "`callRunner` building a local writer list (the caller's, copied, then the runner's) and handing off from that copy; the header doc bullet saying the caller's array is never changed"
      contains: "options.logWriters ?? []"
    - path: src/backend/__tests__/runnerAdapter.test.ts
      provides: "the caller-array-unchanged assertion on the hand-off test, and the two reused-options tests"
      contains: "a reused options object"
    - path: .planning/todos/completed/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (quick 261129-ads"
  key_links:
    - from: src/backend/runnerAdapter.ts
      to: src/backend/launchrust/runner.ts
      via: "callRunner -> runnerCall(deps, request): `request.logTargets` is built from the local writer copy, so the Rust `launch_runner_call` sees one target per distinct writer of this call"
      pattern: "logTargets"
    - from: src/backend/__tests__/runnerAdapter.test.ts
      to: src/backend/runnerAdapter.ts
      via: "the rig's fake `requestRustInvoke` records each request; the reused-options tests compare the second call's `logTargets`"
      pattern: "invokeAt\\(r, 1\\)"
---

<objective>
Stop `callRunner` changing the caller's `options.logWriters`. Build a local list instead: a copy of the caller's
writers followed by the runner's own writer, and hand off from that copy. Then close the todo.

What the code does today (measured at `d4db04823`). The todo's `files:` entry names `src/backend/runnerAdapter.ts:181-182`.
The lines have moved: the mutation is now at `src/backend/runnerAdapter.ts:171-173` (a comment, a nullish assignment
that gives the caller's options an array, and a push of `deps.getRunnerLogWriter(runnerProps.name)` onto it). The
hand-off loop at lines 189-193 iterates the caller's array. The header doc's first bullet (line 28) describes the
append as TS parity.

Why it matters: each `LogWriter.handOff()` (`src/backend/logger/targetWriter.ts:128`) answers one target per call. A
caller that reuses one options object gets the runner writer once more on every call, so Rust is sent one target per
copy and writes every chunk once per copy. Today no live caller does that: every call site under
`src/backend/storeManagers/` passes a fresh object literal, including the legendary `MemoryError` retry
(`legendary/games.ts:650`), which builds a new options object. The defect is latent, and it is minor (88.2 code review
IN-01, deferred at 88.2 UAT test 2).

The todo's second sentence, "check no caller relies on reading the appended writer back", was checked at planning
time and is kept as a gate in Task 1. `grep -rlE '\.logWriters\b' src meta` outside `__tests__` lists only
`src/backend/runnerAdapter.ts`. The only reader of the appended array is the adapter's own test at
`runnerAdapter.test.ts:168`, which asserts the mutation and is inverted here.

Rust side: unchanged. `launch_runner_call` takes `log_targets` by value (`call_runner.rs:140`). No golden records the
caller's array after a `callRunner` call. The `logWriters` key in `golden/wine_launch/cases.json` belongs to
`runWineCommand`, which never mutated the caller's writers (it passes them to `handOffAll`).

Purpose: a caller's options object means the same thing on its second use as on its first.
Output: the fix and its tests (commit 1); the todo closed (commit 2).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@.planning/todos/pending/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md
@src/backend/runnerAdapter.ts
@src/backend/__tests__/runnerAdapter.test.ts

Host and tree facts (encode, do not rediscover):
- Windows host, Git Bash, inline on `main` (`workflow.use_worktrees=false`). Stage and commit explicit paths only.
  Never `git add -A`, `git add .` or `git commit -a`. Commit with the paths as a pathspec (`git commit -m ... -- <paths>`),
  so nothing another session staged rides along.
- Never `git checkout -- <file>`: the husky post-checkout hook runs `pnpm i`. To revert a file use
  `git show HEAD:<path> > <path>`.
- Baselines measured on this host at `d4db04823`, all green:
  - `npx jest --runTestsByPath src/backend/__tests__/runnerAdapter.test.ts` reports `Tests: 33 passed, 33 total` in
    about 3 s. This suite is not one of the Windows-local jest failures.
  - `npx eslint --no-cache` over the two TS paths exits 0 (about 14 s).
  - `pnpm -s codecheck` exits 0 (about 9 s, incremental).
  - `npx prettier --check` over the two TS paths exits 0. `npx prettier --file-info` reports both as
    `{"ignored":false,"inferredParser":"typescript"}`. A path under `.planning/` reports `{"ignored":true,"inferredParser":null}`.
  - `pnpm -s planning-gates` reports `12/12 planning gates passed.`
- Conventions (`Skill("gamelib-conventions")`): this plan spawns no child process, creates no timer, watcher, socket or
  handle in the sidecar, and touches no Rust. The fake-HOME, sidecar-exit and Rust-shutdown rules do not fire. The
  `<verify>` formatter rule does: every task that writes a TS path runs `npx prettier --check` over exactly those paths.

Source audit (every source item has a task):

| Source | Item | Covered by |
|--------|------|------------|
| GOAL (batch item) | Fix the todo, follow its fix and verification notes | Task 1 |
| GOAL (batch item) | Move the todo to `completed/` | Task 2 |
| CONTEXT (todo Solution) | Copy the array instead of mutating the caller's | Task 1 action, step 2 |
| CONTEXT (todo Solution) | Check no caller relies on reading the appended writer back | Objective (checked) and Task 1's read-back gate |
| CONTEXT (planner brief) | Scoped tests and scoped `npx prettier --check` | Task 1 verify; Task 2 states why no prettier check is written |
| CONTEXT (planner brief) | Threat model, ASVS L1, block on high | `<threat_model>` |
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: callRunner hands off from a local copy of the writers, proven through the adapter to the request Rust is sent</name>
  <files>src/backend/__tests__/runnerAdapter.test.ts, src/backend/runnerAdapter.ts</files>
  <precondition>At the dispatched HEAD, `npx jest --runTestsByPath src/backend/__tests__/runnerAdapter.test.ts` reports 0 failed. Record its passed count as this task's start count (33 at `d4db04823`). A red start cannot prove this task's RED and GREEN, so stop and report instead.</precondition>
  <read_first>
    - src/backend/runnerAdapter.ts lines 20-37 (header doc), 162-225 (`callRunner`), 227-240 (`handOffAll`, which `runWineCommand` uses and which is left as it is).
    - src/backend/__tests__/runnerAdapter.test.ts lines 52-110 (`Rig`, `rig()`, `invokeAt`) and 155-196 (the flush test, the hand-off test at line 162, the closed-writer test).
    - src/backend/logger/targetWriter.ts lines 121-136 (`handOff()`: one target per call; the rotation is claimed by the first call only).
  </read_first>
  <behavior>
    - Test A, the existing hand-off test at line 162, renamed to `'hands each caller writer off and the runner writer last, once, and leaves the caller array as it was'`. Hold the caller's array in a local `callerWriters = [gameWriter]` and pass `{ logWriters: callerWriters }`. After the call, `options.logWriters` is `toBe(callerWriters)` and `toEqual([gameWriter])`. The rest of the test (both calls' `logTargets`, rotate true then false) is unchanged. At HEAD the `toEqual([gameWriter])` fails, because the array holds two writers.
    - Test B, new: `'a reused options object hands the runner writer off once per call, not once per earlier call'`. Build one `options: RunnerAdapterCallOptions = { logWriters: [gameWriter] }` and call `callRunner` twice with that same object. The second invoke's `logTargets` (`invokeAt(r, 1)`) equals exactly `[{ target: GAME_TARGET, disabled: false, rotate: false }, { target: RUNNER_TARGET, disabled: false, rotate: false }]`, and `options.logWriters` equals `[gameWriter]` after both calls. At HEAD the second call sends three targets, the runner's twice.
    - Test C, new: `'a reused options object with no writers gains no logWriters and hands off only the runner writer'`. Build one `options: RunnerAdapterCallOptions = {}` and call `callRunner` twice with it. `options.logWriters` is `toBeUndefined()` after both calls, and the second invoke's `logTargets` mapped to `.target` equals `[RUNNER_TARGET]`. At HEAD the property is created and the second call sends `[RUNNER_TARGET, RUNNER_TARGET]`.
  </behavior>
  <action>
    1. RED. Write Tests A, B and C in `src/backend/__tests__/runnerAdapter.test.ts`, next to the existing hand-off test,
       using the existing `rig()`, `invokeAt`, `runnerProps`, `GAME_TARGET`, `RUNNER_TARGET` and `LogWriter`. Add no new
       helper and no new import. Run the suite and record the RED in SUMMARY: exactly 3 failed (A, B and C), the
       others passing. A different failure set means the test is not testing the defect, so stop and report.
    2. GREEN, per the todo's Solution. In `callRunner` in `src/backend/runnerAdapter.ts`, delete the comment, the nullish
       assignment and the push at lines 171-173. Replace them with one local
       `const logWriters = [...(options.logWriters ?? []), deps.getRunnerLogWriter(runnerProps.name)]`, with a one-line
       comment saying it is a copy, so the caller's array is never changed and a reused options object hands the
       runner's writer off once per call (quick 261129-ads). Keep it where the old lines were, before the stream opens,
       so `getRunnerLogWriter` is still called once per call, before the flush.
    3. Make the hand-off loop at lines 189-193 iterate the local `logWriters`. Keep the loop and its claim-after-flush
       comment exactly where they are, so nothing is awaited between the claims and the invoke. Do not fold the loop
       into `handOffAll`: its return type comes from the wine command's zod schema, and this fix does not need it.
       Leave `runWineCommand` and `handOffAll` untouched (sibling 261129-adu's area).
    4. Rewrite the header doc's first bullet (line 28). It should say that the adapter hands Rust the caller's writers
       and then the runner's own, from a copy (the caller's array is left as it was), through `LogWriter.handOff()`,
       the runner's own last. Keep the D-30 note. Drop the words that call the append TS parity: the TS behaviour is
       what this fix changes on purpose.
    5. Leave `CallRunnerOptions.logWriters` in `src/common/types.ts` as it is (`LogWriter[]`, mutable). No caller passes
       a frozen array, and a type change there would touch the shared frontend types for no behaviour.
    6. Run the verify battery. Then commit only the two TS paths:
       `git commit -m "fix(quick-261129-ads): callRunner hands off a copy of the caller's log writers, so a reused options object writes each chunk once" -m "<one line: the copy, and the two reused-options tests>" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" -- src/backend/runnerAdapter.ts src/backend/__tests__/runnerAdapter.test.ts`.
       Record the short sha for Task 2.
  </action>
  <verify>
    <automated>out=$(npx jest --runTestsByPath src/backend/__tests__/runnerAdapter.test.ts 2>&1); st=$?; printf '%s\n' "$out" | grep -E '^Tests:'; [ "$st" = 0 ]   # jest's status is captured before the grep [HEAD prints "Tests:       33 passed, 33 total", exit 0; EXPECT prints "Tests:       35 passed, 35 total" (start count + 2, 0 failed), exit 0 @d4db04823]</automated>
    <automated>[ "$(grep -vE '^\s*(//|\*)' src/backend/runnerAdapter.ts | grep -cE 'logWriters(\s*\?\?=|\.push\()')" = 0 ]   # no code line in the adapter assigns to or pushes onto the caller's array [HEAD=exit 1 (count 2) EXPECT=exit 0 @d4db04823]</automated>
    <automated>[ "$(grep -c "to the caller's writers" src/backend/runnerAdapter.ts)" = 0 ] && [ "$(grep -c 'appends the runner writer' src/backend/__tests__/runnerAdapter.test.ts)" = 0 ]   # the parity bullet and the old test name are gone [HEAD=exit 1 (1 and 1) EXPECT=exit 0 @d4db04823]</automated>
    <automated>grep -q "it('a reused options object hands the runner writer off once per call, not once per earlier call'" src/backend/__tests__/runnerAdapter.test.ts && grep -q "it('a reused options object with no writers gains no logWriters and hands off only the runner writer'" src/backend/__tests__/runnerAdapter.test.ts && grep -q "it('hands each caller writer off and the runner writer last, once, and leaves the caller array as it was'" src/backend/__tests__/runnerAdapter.test.ts   # Tests B and C exist and Test A is renamed, each anchored on its it( call so a comment cannot stand in [HEAD=exit 1 EXPECT=exit 0 @d4db04823]</automated>
    <automated>[ "$(grep -rlE '\.logWriters\b' src meta --include=*.ts --include=*.tsx | grep -v __tests__ | grep -vx 'src/backend/runnerAdapter.ts' | wc -l)" = 0 ]   # the todo's check: no other file reads .logWriters back [HEAD=exit 0 EXPECT=exit 0 @d4db04823]</automated>
    <automated>npx eslint --no-cache src/backend/runnerAdapter.ts src/backend/__tests__/runnerAdapter.test.ts   # [HEAD=exit 0 EXPECT=exit 0]</automated>
    <automated>pnpm -s codecheck   # [HEAD=exit 0 EXPECT=exit 0]</automated>
    <automated>npx prettier --check src/backend/runnerAdapter.ts src/backend/__tests__/runnerAdapter.test.ts   # both paths have the typescript parser and are not ignored [HEAD=exit 0 EXPECT=exit 0]</automated>
    <automated>s=$(git log -1 --format=%s -- src/backend/runnerAdapter.ts) && printf '%s\n' "$s" | grep -q '^fix(quick-261129-ads)'   # the fix is committed; git's status is captured before the grep [HEAD=exit 1 EXPECT=exit 0]</automated>
  </verify>
  <done>
    - RED was observed (A, B and C failing, nothing else) and is recorded in SUMMARY.
    - The suite reports 35 passed and 0 failed on the Windows host. Eslint, codecheck and the scoped prettier check exit 0.
    - `callRunner` no longer changes the caller's options. A reused options object sends one target per distinct
      writer, the runner's last.
    - The two TS paths are committed alone as `fix(quick-261129-ads): ...`.
  </done>
</task>

<task type="auto">
  <name>Task 2: Close the todo with its Resolution, refresh the graph</name>
  <files>.planning/todos/completed/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md</files>
  <read_first>
    - .planning/todos/pending/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md (21 lines).
    - .planning/todos/completed/2026-11-27-redaction-only-redacts-the-first-occurrence-of-a-repeated-sensitive-flag.md, its `## Resolution` section only (the shape: bold-lead paragraphs, plain prose).
  </read_first>
  <action>
    - Run
      `git mv .planning/todos/pending/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md .planning/todos/completed/`.
      Use `git mv`, not a copy and a delete.
    - Leave the frontmatter alone. `completed/` is exempt from the todo gate, and the three triage keys are already
      present.
    - Append `## Resolution (quick 261129-ads, <today's date, YYYY-MM-DD>)` in the sibling's plain prose. Cover:
      - **Cause.** The 88.2-16 adapter kept the deleted TS runner's append onto the caller's array as parity (88.2 code
        review IN-01, deferred at 88.2 UAT test 2). With one `handOff()` target per writer, a reused options object
        sent the runner's target once per copy.
      - **Change.** `callRunner` in `src/backend/runnerAdapter.ts` builds a local copy (the caller's writers, then the
        runner's) and hands off from it. The caller's array, or its absence, is left as it was. The hand-off order,
        the once-per-call claim and the claim-after-flush ordering are unchanged. The header doc no longer calls the
        append parity.
      - **Callers.** No file under `src/` or `meta/` other than the adapter reads `.logWriters`, and every call site
        passes a fresh object literal (the legendary `MemoryError` retry included), so no caller relied on the
        appended writer and none changes. The only reader was the adapter's own test, which is inverted.
      - **Rust side.** `launch_runner_call` takes `log_targets` by value, and no golden records the caller's array
        after a `callRunner` call, so no Rust code, golden or `deltas.json` changes.
      - **Verified.** Task 1's RED (3 failed) and GREEN (35 passed) on the Windows host, and Task 1's commit sha.
    - Name no user path.
    - Run `graphify update .` (CLAUDE.md: after modifying code). `graphify-out/` is gitignored, so nothing from it is
      staged.
    - Commit only the rename:
      `git commit -m "docs(quick-261129-ads): close the callRunner log-writers todo" -m "<one line>" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" -- .planning/todos/pending/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md .planning/todos/completed/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md`.
      Leave PLAN, SUMMARY and STATE to the quick workflow's own docs commit.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md && test ! -e .planning/todos/pending/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md   # [HEAD=exit 1 EXPECT=exit 0 @d4db04823]</automated>
    <automated>grep -qE '^## Resolution \(quick 261129-ads, 20[0-9]{2}-[0-9]{2}-[0-9]{2}\)$' .planning/todos/completed/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md   # [HEAD=exit 2 (file absent) EXPECT=exit 0]</automated>
    <automated>r=$(sed -n '/^## Resolution/,$p' .planning/todos/completed/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md) && printf '%s\n' "$r" | grep -q 'IN-01' && printf '%s\n' "$r" | grep -q 'log_targets' && printf '%s\n' "$r" | grep -q 'runnerAdapter.ts'   # the Resolution section itself names the review finding, the Rust argument and the adapter (the frontmatter's runnerAdapter.ts line is outside the slice) [HEAD=exit 1 (file absent) EXPECT=exit 0]</automated>
    <automated>s=$(git log -1 --format=%s -- .planning/todos/completed/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md) && printf '%s\n' "$s" | grep -q '^docs(quick-261129-ads)'   # the rename is committed; git's status is captured before the grep [HEAD=exit 1 EXPECT=exit 0]</automated>
    <automated>pnpm -s planning-gates 2>&1 | tail -1   # [HEAD="12/12 planning gates passed." EXPECT="12/12 planning gates passed."]</automated>
    Formatter: the only path written is under `.planning/` and is prettier-ignored (`{"ignored":true,"inferredParser":null}`), so no `npx prettier --check` is written. It would be a green that proves nothing.
  </verify>
  <done>
    - The todo is in `.planning/todos/completed/`, moved by `git mv` with its history kept. Its Resolution records the
      cause, the change, the caller check, the Rust decision and the counts.
    - The rename is committed alone, and the planning gates pass 12 of 12.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| store caller options -> runner adapter | A caller hands `callRunner` its own options object, which it may reuse |
| sidecar adapter -> Rust `launch_runner_call` | `logTargets` decides which log files Rust writes each chunk to, and whether it rotates them |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-ads-01 | Denial of Service | `callRunner` writer list (a reused options object) | low | mitigate | Task 1: a local copy, so the runner target is sent once per call. Each extra copy meant every chunk was written again, so a retry loop grew the runner log by a factor of its retry count. Test B asserts the second call sends exactly two targets |
| T-ads-02 | Tampering | the caller's `options` object | low | mitigate | Task 1: the adapter never writes to the caller's options. Tests A and C assert the array is the same object with the same contents, and that no property is created |
| T-ads-03 | Repudiation | runner log integrity (duplicated lines) | low | mitigate | Covered by T-ads-01's fix. A log read for support no longer shows each line once per earlier call |
| T-ads-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or upgraded, and no lockfile is touched, so there is no legitimacy gate to run |
</threat_model>

<verification>
- Task 1's battery is green on this host:
  - RED: 3 failed (A, B and C), recorded in SUMMARY;
  - GREEN: `runnerAdapter.test.ts` at its start count + 2, with 0 failed;
  - no code line assigns to or pushes onto the caller's array;
  - the read-back gate holds;
  - eslint, codecheck and the scoped prettier check exit 0.
- Task 2's battery: the todo has moved and holds its Resolution, the rename is committed, and the planning gates pass
  12 of 12.
- Nothing here is platform-specific. CI's ubuntu jest run re-runs the same suite.
</verification>

<success_criteria>
- `callRunner` leaves the caller's `options.logWriters` as it was, present or absent.
- Reusing one options object for several calls hands off each writer once per call, the runner's writer last.
- The todo is closed in `.planning/todos/completed/` with a Resolution, in its own commit.
</success_criteria>

<output>
Create `.planning/quick/261129-ads-fix-the-todo-at-planning-todos-pending-2026-11-27-call-runne/261129-ads-SUMMARY.md` when done
</output>

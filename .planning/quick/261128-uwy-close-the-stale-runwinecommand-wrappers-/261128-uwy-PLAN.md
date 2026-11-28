---
phase: quick-261128-uwy
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md
files_deleted:
  - .planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md (moved to completed/)
autonomous: true
requirements:
  - "quick:261128-uwy"

estimate:
  tokens: 15000
  raw_tokens: 15000
  tasks: 1
  confidence: low

must_haves:
  truths:
    - "`.planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md` no longer exists, and the same filename exists in `.planning/todos/completed/`, moved with `git mv` so git records a rename"
    - "The moved todo's frontmatter is byte-identical to HEAD `e2c0ba2b2`, so all three of `severity: minor`, `platform: any` and `ready: code` are kept, and the `files:` entry `src/backend/commandRunner.ts:335` is kept as written. Its `## Problem` and `## Solution` sections are byte-identical too. The only change is an appended `## Resolution` section"
    - "The Resolution opens `Closed 2026-11-28 by quick 261128-uwy, no code change.` and records why the defect is gone. The TS runner whose `wrappers.shift()` the todo names, `src/backend/commandRunner.ts`, was deleted in `686537757` (88.2-24), so the `files:` entry names a deleted file. Its replacement, `runWineCommand` in `src/backend/runnerAdapter.ts`, sends copies of both caller lists (`commandParts: [...args.commandParts]` at line 259 and `wineOptions.wrappers = [...options.wrappers]` at line 287). The Rust `prepare` in `src-tauri/crates/gamelib-wine/src/wine_cmd/command.rs` (line 304, `bin = wrappers.remove(0)`) works on its own deserialized, by-value `options.wrappers` and cannot reach a caller's list"
    - "The Resolution names the proof: the jest test `leaves the caller commandParts, wrappers and options untouched` in `src/backend/__tests__/runnerAdapter.test.ts` (line 330) pins `['gamemoderun', 'mangohud']` unchanged after the call, and `npx jest src/backend/__tests__/runnerAdapter.test.ts -t runWineCommand` reports 6 passed"
    - "The Resolution answers the todo's open Solution question: the delta is already recorded as `caller-arrays-mutated` in `src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/deltas.json`, and `src-tauri/crates/gamelib-launch/tests/golden_wine_launch.rs` lists it (about lines 1235 and 2119). The recorded `wine-launch-pairwise-008/result.json` the todo's `files:` names is unchanged and still holds the TS behaviour as the oracle. No follow-ups are filed"
    - "No code, test, fixture or other planning file changes. The task commit holds exactly the two todo paths (the pending delete and the completed add) and nothing another session has dirty: `.planning/state.json`, `.planning/debug/`, the spike logs, the two modified `.planning/todos/completed/` files, the other untracked `.planning/quick/261128-*` directories, `.planning/phases/100-game-page-without-the-menu/.gitkeep`, `Schedule I Free Sample.dxvk-cache` and `src-tauri/crates/gamelib-humble/tests/fixtures/recorded/real/`"
    - "`pnpm planning-gates` stays 12/12"
  artifacts:
    - path: ".planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md"
      provides: "the closed todo, frontmatter and body unchanged, with a `## Resolution` section citing the deletion commit, the adapter copies, the Rust by-value list, the jest test and the existing delta"
      contains: "## Resolution"
  key_links:
    - from: ".planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md"
      to: "src/backend/runnerAdapter.ts"
      via: "the Resolution cites the `[...options.wrappers]` copy at line 287 and the `[...args.commandParts]` copy at line 259"
    - from: ".planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md"
      to: "src/backend/__tests__/runnerAdapter.test.ts"
      via: "the Resolution names `leaves the caller commandParts, wrappers and options untouched` as the test that pins the caller's list"
    - from: ".planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md"
      to: "src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/deltas.json"
      via: "the Resolution cites the `caller-arrays-mutated` delta as the answer to the todo's open Solution question"
---

<objective>
Close the stale todo `2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md`. The defect it records
cannot happen any more. The TS runner that called `wrappers.shift()` on the caller's `options.wrappers` is deleted. The adapter
that replaced it sends copies. The Rust `prepare` only edits its own by-value list. The todo's one open question, whether to
record a `deltas.json` entry for the wine_launch slice, is already answered by `caller-arrays-mutated`.

Purpose: `ready: code` todos in `pending/` are the pick-up list (`grep -l 'ready: code' .planning/todos/pending/*.md`). A todo whose
defect is gone wastes the next reader's time and points at a file that no longer exists.

Output: the todo moved to `.planning/todos/completed/` with a `## Resolution` section in the house shape. No code change.

One task and no tracer: this plan has no layers to wire. It moves and annotates one planning file, and the defect's absence is
already proven by an existing jest test. The orchestrator scoped it to a single task.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md
@.planning/todos/completed/2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md

Facts confirmed at HEAD `e2c0ba2b2` on 2026-11-28. Re-check them with the verify block rather than re-deriving them.
- `src/backend/commandRunner.ts` does not exist. `git log --oneline -1 686537757` prints
  `686537757 refactor(88.2-24): delete the TS command runner behind commandRunnerPortComplete`.
- `src/backend/runnerAdapter.ts:259` is `commandParts: [...args.commandParts],` with the comment above it
  `// A copy: Rust builds its own argv, and the caller's list is never touched (87 finding 3).`
- `src/backend/runnerAdapter.ts:287` is `if (options?.wrappers) wineOptions.wrappers = [...options.wrappers]`, inside
  `runWineCommand`.
- `src/backend/runnerAdapter.ts:211` (`request.wrappers = options.wrappers`) is in `callRunner`, the `runRunnerCommand` path,
  not `runWineCommand`. It passes the reference into the request for the Rust call. The file has no call to `shift`, `unshift`
  or `splice` at all (count 0 with comment lines stripped), so neither path changes a caller's array.
- `src-tauri/crates/gamelib-wine/src/wine_cmd/command.rs:304` is `bin = wrappers.remove(0);`, where `wrappers` is
  `let mut wrappers = options.wrappers;` (line 301), the Rust function's own deserialized, by-value copy.
- `src/backend/__tests__/runnerAdapter.test.ts:330` is
  `it('leaves the caller commandParts, wrappers and options untouched', ...)` under
  `describe('createRunnerAdapter.runWineCommand', ...)`, with `const wrappers = ['gamemoderun', 'mangohud']` and a JSON snapshot
  compared after the call. `npx jest src/backend/__tests__/runnerAdapter.test.ts -t runWineCommand` prints
  `Tests:       27 skipped, 6 passed, 33 total`. The repo uses jest, not vitest.
- `src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/deltas.json` has the key `caller-arrays-mutated` (line 3).
  Its text says the TS `runWineCommand` changed both caller arrays (`commandPartsAfter` and `wrappersAfter` in `result.json`) and
  the Rust side compares the spawned argv and leaves both lists as the caller had them.
  `src-tauri/crates/gamelib-launch/tests/golden_wine_launch.rs` names it twice: the comment at line 1235 and the
  documented-deltas key list at line 2119.
- The moved file must keep the frontmatter. `completed/` is exempt from the todo frontmatter gate, but the constraint here is to
  leave all three keys as they are.
</context>

<tasks>

<task type="auto">
  <name>Task 1: Move the todo to completed/ and append its Resolution, then commit only the two todo paths</name>
  <files>.planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md (moved from .planning/todos/pending/)</files>
  <precondition>`.planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md` is tracked and has no uncommitted edit (`git diff --quiet -- <that path>` exits 0, and `git ls-files <that path>` prints it); if another session has edited or moved it, stop and report.</precondition>
  <read_first>
    - .planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md (the todo; 27 lines, frontmatter is lines 1-11)
    - .planning/todos/completed/2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md (the `## Resolution` house shape: a dated opening line with the quick id, what changed and where, the TS file the `files:` names and its fate, the test that proves it, and a closing `No follow-ups filed.`)
  </read_first>
  <action>
1. Check the precondition. Then run `git diff --cached --name-only` and note what is already staged by anyone else. The commit in
   step 4 is a pathspec commit, so it leaves that staged content alone, but say in the SUMMARY if anything was staged.

2. Move the file with `git mv .planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md`.
   Do not edit any of its 27 existing lines. The frontmatter stays exactly as it is, including `severity: minor`, `platform: any`,
   `ready: code` and the `files:` entry that names `src/backend/commandRunner.ts:335`.

3. Append one blank line and then a `## Resolution` section after the `## Solution` paragraph. Write it in the precedent's
   prose style, wrapped near the width of this file's own Problem section (about 115 characters per line), with no bold and no
   fenced blocks. It records the following, in this order:
   - The opening line reads exactly `Closed 2026-11-28 by quick 261128-uwy, no code change.` Follow it with one sentence saying the
     caller's `options.wrappers` (and `commandParts`) can no longer be changed by a wine command call.
   - The TS runner is gone. `src/backend/commandRunner.ts`, whose `wrappers.shift()` at line 335 the todo's `files:` names, was
     deleted in `686537757` (88.2-24, "delete the TS command runner behind commandRunnerPortComplete"). Say plainly that the
     `files:` entry now names a deleted file and was left as written.
   - Its replacement copies both lists. `runWineCommand` in `src/backend/runnerAdapter.ts` sends `[...args.commandParts]`
     (line 259) and `[...options.wrappers]` (line 287) in the request, so the caller's arrays are never handed over.
   - Rust cannot reach the caller's list. `prepare` in `src-tauri/crates/gamelib-wine/src/wine_cmd/command.rs` takes the first
     wrapper as the spawned binary with `wrappers.remove(0)` (line 304), but on its own deserialized, by-value
     `options.wrappers`, which matches what the todo's Solution expected of the Rust `run_wine_command`.
   - The proof is the jest test `leaves the caller commandParts, wrappers and options untouched` in
     `src/backend/__tests__/runnerAdapter.test.ts` (line 330). It passes `['gamemoderun', 'mangohud']` and asserts the caller's
     `commandParts`, `wrappers` and `options` are unchanged after the call.
     `npx jest src/backend/__tests__/runnerAdapter.test.ts -t runWineCommand` reports 6 passed on 2026-11-28. Use the count the
     verify block measures; if it differs, write the measured count.
   - The open Solution question is already answered. The wine_launch slice records this as the delta `caller-arrays-mutated` in
     `src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/deltas.json`, covering both `commandPartsAfter` and
     `wrappersAfter`. `src-tauri/crates/gamelib-launch/tests/golden_wine_launch.rs` lists it among the documented deltas (about
     lines 1235 and 2119). The recorded `wine-launch-pairwise-008/result.json` the todo's `files:` names is unchanged and still
     records the TS behaviour as the oracle. Nothing was re-recorded or edited.
   - The closing line reads `No follow-ups filed.`

4. Commit only the two todo paths with a pathspec commit:
   `git commit -m "docs(quick-261128-uwy): close the stale runWineCommand wrappers-shift todo, the TS runner is gone and nothing touches the caller's list" -- .planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md`.
   End the message with the attribution lines from the session's system reminder. Do not run `git add -A`, `git add .`,
   `git commit -a`, or gsd-tools `commit` without `--files`. Do not stage, revert, stash or commit any other dirty path, such as
   `.planning/state.json`, `.planning/debug/`, the spike logs, the two modified `.planning/todos/completed/` files, the other
   `.planning/quick/261128-*` directories, `.planning/phases/100-game-page-without-the-menu/.gitkeep`,
   `Schedule I Free Sample.dxvk-cache` or `src-tauri/crates/gamelib-humble/tests/fixtures/recorded/real/`.

The todo is prettier-ignored (`.planning` is in `.prettierignore`), so `npx prettier --check` over it would be vacuous and is
omitted on purpose. The verify block proves the ignore with `--file-info`. The Resolution hand-matches the precedent's wrap.
  </action>
  <verify>
    <automated>test ! -e .planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md && grep -c '^## Resolution' .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md   # [HEAD: pending exists and completed is absent, exit 1 EXPECT==1]</automated>
    <automated>B=$(git show e2c0ba2b2:.planning/todos/pending/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md) && diff <(printf '%s\n' "$B" | head -n 27) <(head -n 27 .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md) && echo same   # frontmatter and Problem/Solution byte-identical to HEAD; the git status is captured before the pipeline [HEAD: completed absent, diff fails EXPECT==same]</automated>
    <automated>sed -n '1,11p' .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md | grep -cE '^(severity: minor|platform: any|ready: code)$'   # all three triage keys kept [HEAD: completed absent, 0 EXPECT==3]</automated>
    <automated>sed -n '/^## Resolution/,$p' .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md | grep -cE '^Closed 2026-11-28 by quick 261128-uwy, no code change\.|^No follow-ups filed\.$'   # opening and closing lines [HEAD: completed absent, 0 EXPECT==2]</automated>
    <automated>sed -n '/^## Resolution/,$p' .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md | grep -oE '686537757|src/backend/commandRunner\.ts|src/backend/runnerAdapter\.ts|wine_cmd/command\.rs|__tests__/runnerAdapter\.test\.ts|caller-arrays-mutated' | sort -u | wc -l | tr -d ' '   # distinct citations inside the Resolution only [HEAD: completed absent, 0 EXPECT==6]</automated>
    <automated>npx jest src/backend/__tests__/runnerAdapter.test.ts -t runWineCommand 2>&1 | grep -cE '^Tests:.* 6 passed'   # the caller-list test and its runWineCommand siblings still pass [HEAD=1 EXPECT==1 @e2c0ba2b2 GUARD MUTATION: replace the [...options.wrappers] copy at runnerAdapter.ts:287 with the bare reference and shift it]</automated>
    <automated>test ! -e src/backend/commandRunner.ts && grep -v '^[[:space:]]*//' src/backend/runnerAdapter.ts | grep -cE '\.(shift|unshift|splice)\('   # the deleted runner stays deleted and the adapter has no array-mutating call; grep exits 1 on a 0 count [HEAD=0 EXPECT==0 @e2c0ba2b2 GUARD MUTATION: add options.wrappers.shift() to runWineCommand in src/backend/runnerAdapter.ts]</automated>
    <automated>cat src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/deltas.json src-tauri/crates/gamelib-launch/tests/golden_wine_launch.rs | grep -c 'caller-arrays-mutated'   # the delta the Resolution cites exists (deltas.json line 3) and is listed (golden_wine_launch.rs lines 1235 and 2119) [HEAD=3 EXPECT==3 @e2c0ba2b2 GUARD MUTATION: delete the caller-arrays-mutated key from wine_launch/deltas.json]</automated>
    <automated>L=$(git log -1 --name-only --format= --grep='quick-261128-uwy): close the stale runWineCommand') && printf '%s\n' "$L" | grep -c .   # paths in the task commit: exactly the pending delete and the completed add [HEAD=0 EXPECT==2]</automated>
    <automated>L=$(git log -1 --name-only --format= --grep='quick-261128-uwy): close the stale runWineCommand') && printf '%s\n' "$L" | grep -c '^\.planning/todos/\(pending\|completed\)/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array\.md$'   # both commit paths are this todo's [HEAD=0 EXPECT==2]</automated>
    <automated>pnpm -s planning-gates 2>&1 | grep -c '12/12 planning gates passed'   # the move leaves every planning gate green [HEAD=1 EXPECT==1 @e2c0ba2b2 GUARD MUTATION: drop the ready: key from a pending todo]</automated>
    <automated>npx prettier --file-info .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md | grep -Ec '"ignored":[[:space:]]*true'   # prettier-ignored, so npx prettier --check is omitted on purpose [HEAD=1 EXPECT==1 @e2c0ba2b2 GUARD MUTATION: remove .planning from .prettierignore]</automated>
  </verify>
  <done>
- The todo is in `.planning/todos/completed/` under the same filename, its first 27 lines byte-identical to HEAD `e2c0ba2b2`, with an appended `## Resolution` that opens `Closed 2026-11-28 by quick 261128-uwy, no code change.`, cites all six anchors (`686537757`, `src/backend/commandRunner.ts`, `src/backend/runnerAdapter.ts`, `wine_cmd/command.rs`, `__tests__/runnerAdapter.test.ts`, `caller-arrays-mutated`), and closes `No follow-ups filed.`
- The pending path is gone, and the task commit holds exactly those two paths.
- The runWineCommand jest tests report 6 passed, and `pnpm planning-gates` is 12/12.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| working tree -> task commit | other sessions have dirty `.planning/` and repo files; a broad commit would publish their half-done work under this quick's name |
| closed todo -> future readers | a Resolution that claims a defect is gone is trusted by whoever reads `completed/`; a false claim hides a live bug |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261128-uwy-01 | Tampering | the task commit sweeping another session's dirty `.planning/` files (`state.json`, `debug/`, spike logs, two modified `completed/` todos, other quick dirs) | medium | mitigate | Step 4 is a pathspec commit (`git commit -m ... -- <pending> <completed>`), never `git add -A`, `commit -a` or gsd-tools `commit` without `--files`. Two commit-scope gates assert the commit holds exactly the two todo paths |
| T-261128-uwy-02 | Repudiation | a Resolution that says the wrappers-shift defect is gone when it is not | medium | mitigate | The claim is backed in the verify block, not prose alone: the caller-list jest test must report 6 passed, `src/backend/commandRunner.ts` must stay absent, `src/backend/runnerAdapter.ts` must hold no `shift`/`unshift`/`splice` call, and the cited delta must exist in both files |
| T-261128-uwy-03 | Tampering | silently rewriting the todo's original record (frontmatter, Problem, Solution) while closing it | low | mitigate | A `diff` gate compares the first 27 lines with HEAD `e2c0ba2b2` byte for byte, and a key gate checks `severity`, `platform` and `ready` are all kept |
| T-261128-uwy-04 | Information disclosure | the Resolution text | low | accept | It carries only repo paths, line numbers, a commit sha and a test name. No profile data, tokens or user paths |
| T-261128-uwy-SC | Tampering | npm/pip/cargo installs | high | mitigate | No install in this plan: no dependency is added and the commit-scope gate shows only the two todo paths. No package-legitimacy checkpoint is needed |
</threat_model>

<verification>
- The pending todo is gone and the completed todo exists with a `## Resolution` heading, its first 27 lines unchanged.
- `npx jest src/backend/__tests__/runnerAdapter.test.ts -t runWineCommand` reports 6 passed.
- The task commit holds exactly the two todo paths.
- `pnpm planning-gates` is 12/12.
- `npx prettier --check` is omitted on purpose: the only written path is under `.planning/`, which `npx prettier --file-info` reports as `"ignored": true`.
</verification>

<success_criteria>
- `grep -l 'ready: code' .planning/todos/pending/*.md` no longer lists the wrappers-shift todo, so the pick-up list holds no defect that cannot happen.
- A reader of `.planning/todos/completed/` learns why it closed: the runner was deleted, the adapter copies the lists, the Rust works on its own copy, a jest test pins it, and the delta already exists. Each claim cites a path, line or commit.
- No code, test, fixture or other planning file changed.
</success_criteria>

<output>
Create `.planning/quick/261128-uwy-close-the-stale-runwinecommand-wrappers-/261128-uwy-SUMMARY.md` when done
</output>

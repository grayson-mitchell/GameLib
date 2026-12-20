---
phase: quick-261220-gsr
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/legendary/router/legendaryRouterGame.ts
  - src/backend/storeManagers/legendary/router/__tests__/legendaryRouter.test.ts
autonomous: true

must_haves:
  truths:
    - "One Epic import writes the `Importing <appName>.` line to the general log exactly once, from the Rust op (gamelib-legendary game/import.rs)"
    - "A failed Epic import writes the `Failed to import <appName>: ...` line once, from the Rust op, with the folder path scrubbed; the TS router no longer writes a second, unscrubbed copy"
    - "A clean import still adds the desktop shortcuts and a failed one still does not"
  artifacts:
    - path: src/backend/storeManagers/legendary/router/legendaryRouterGame.ts
      provides: "LegendaryRouterGame.importGame with no log line of its own for the start or the failure of the import"
    - path: src/backend/storeManagers/legendary/router/__tests__/legendaryRouter.test.ts
      provides: "importGame test asserting the router logs neither line"
  key_links:
    - from: src/backend/storeManagers/legendary/router/legendaryRouterGame.ts
      to: src-tauri/crates/gamelib-legendary/src/game/import.rs
      via: "legendaryImport -> rust channel legendary_import -> game::import::import_game, which logs both lines (pinned by the flows--import--* goldens)"
---

<objective>
Make one Epic import log `Importing <appName>.` once, not twice (todo
`.planning/todos/pending/2026-12-11-legendary-import-logs-importing-twice.md`, seen in the 91.2-26 live gate).

The problem still exists at HEAD (checked 2026-12-20). There are two writers of the same text:
- TS: `src/backend/storeManagers/legendary/router/legendaryRouterGame.ts:125`, a `logInfo` under `LogPrefix.Legendary` at the
  top of `importGame`, before it sends `legendaryImport`.
- Rust: `src-tauri/crates/gamelib-legendary/src/game/import.rs:50`, a `ctx.log(Level::Info, ...)` under `Prefix::Legendary`
  before `run_legendary`.

The `Failed to import <app>: <error>` line is doubled the same way: the router's `logError` inside `if (answer.error)`
(lines 134-139), and import.rs lines 72-79. The Rust copy scrubs the folder path out of the error
(`scrub(&error, &[folder_path])`); the TS copy logs it raw.

Keep the Rust writers and delete both TS ones. The Rust lines are the canonical ones: the golden flows pin them
(`Importing a65a0afe...` in `tests/fixtures/golden/flows/flows--import--*.json`, and the `Failed to import` rewrite in
`tests/golden_flows_other.rs` around line 818). Phase 98 (98.2-13, `ec37e07b0f` in `.claude/worktrees/phase-98`) also deletes
the whole TS `importGame` and keeps import.rs as it is, so after that merge only the Rust lines are left. Removing the Rust
lines here would leave no line at all once 98 lands.

Output: the router's `importGame` writes no log line of its own for the start or the failure of an import. Rust is unchanged.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
</execution_context>

<context>
@src/backend/storeManagers/legendary/router/legendaryRouterGame.ts
@src/backend/storeManagers/legendary/router/__tests__/legendaryRouter.test.ts
@src-tauri/crates/gamelib-legendary/src/game/import.rs

Merge risk with Phase 98 (read only, never edit `.claude/worktrees/phase-98`): 98.2-13 deletes `importGame` from
legendaryRouterGame.ts and the importGame test from legendaryRouter.test.ts, and drops `logInfo` from the logger import
(its line 19 is `import { logError, logWarning, LogPrefix } from 'backend/logger'`). When main is merged into the phase-98
branch, the importGame hunks in both files will conflict. Resolve by taking phase-98's side (the method and its test are
deleted). The logger-import edit is the same on both sides. To keep that conflict to one hunk per file, keep every test
edit inside the existing importGame test body and leave `beforeEach` alone.
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: The Epic router stops writing its own copy of the import's start and failure log lines</name>
  <files>src/backend/storeManagers/legendary/router/legendaryRouterGame.ts, src/backend/storeManagers/legendary/router/__tests__/legendaryRouter.test.ts</files>
  <behavior>
    - After a clean `importGame('/games/f', 'Windows')`, no call to the spied `logger.logInfo` has a first argument containing the text `Importing`. Fails at HEAD: line 125 makes one such call.
    - After the failed import in the same test (rig answering `run({ error: 'ERROR: bad' })`), `logError` has not been called. Fails at HEAD: the `if (answer.error)` branch calls it once.
    - These still hold: the channel call shape, `addShortcuts` called once for the clean import and not at all for the failed one, and `res.error` equal to `'ERROR: bad'`.
  </behavior>
  <action>
RED: in legendaryRouter.test.ts, extend only the body of the existing test named "importGame sends legendary_import and
adds shortcuts only when the import answered no error" (line 211). Do not touch `beforeEach`, which already spies on
`logger.logInfo` and assigns `logError`; that would widen the Phase 98 merge conflict. After the clean import, read
`jest.mocked(logger.logInfo).mock.calls` and assert that no call's first argument is a string containing `Importing`.
After the failed import, assert `expect(logError).not.toHaveBeenCalled()`. Rename the test to say that the router logs
neither line because the Rust op does. Run the file and confirm both new assertions fail. Commit the failing test with
`test(quick-261220-gsr): ...`.

GREEN: in legendaryRouterGame.ts `importGame`:
(1) Delete the `logInfo` call that opens the method (line 125).
(2) Delete the `logError` call in the `if (answer.error)` branch (lines 134-139), and invert the branch to
`if (!answer.error)` around the existing fire-and-forget `addShortcuts().catch(...)` with its `logWarning`, unchanged.
(3) `logInfo` then has no other use in the file (its only use is line 125), so remove it from the
`from 'backend/logger'` import on line 29 and keep `logError`, `logWarning` and `LogPrefix`.
(4) Extend the method's JSDoc with one sentence: the start and failure log lines are written by the Rust
`legendary_import` op (gamelib-legendary `game/import.rs`, which also scrubs the folder path), so the router writes
neither. Do not quote the TS template literal or the single-quoted log fragment in that comment, because the grep gates
below match them.

Do not edit import.rs or any Rust file. It is the writer that stays, and its goldens already pin both lines. Do not touch
`gogRouterGame.ts`. It has the same doubled failure line but is out of scope for this item.

Commit only the two files, staged by explicit path (`git add <path> <path>`). Never `git add -A`. The main checkout has
unrelated uncommitted files (92.3-HUMAN-UAT.md, .planning/debug/*, a .dmg) that must stay unstaged. Commit as
`fix(quick-261220-gsr): log an Epic import's start and failure once, from Rust`.
  </action>
  <verify>
    <automated>npx jest --runTestsByPath src/backend/storeManagers/legendary/router/__tests__/legendaryRouter.test.ts 2>&1 | tail -15</automated>
    <automated>npx eslint src/backend/storeManagers/legendary/router/legendaryRouterGame.ts src/backend/storeManagers/legendary/router/__tests__/legendaryRouter.test.ts 2>&1 | tail -20</automated>
    <automated>grep -v '^\s*//' src/backend/storeManagers/legendary/router/legendaryRouterGame.ts | grep -v '^\s*\*' | grep -cF 'Importing ${' || true # [HEAD=1 EXPECT==0 @fae27421a3]</automated>
    <automated>grep -v '^\s*//' src/backend/storeManagers/legendary/router/legendaryRouterGame.ts | grep -v '^\s*\*' | grep -cF "'Failed to import'" || true # [HEAD=1 EXPECT==0 @fae27421a3]</automated>
    <automated>grep -cF 'ctx.log(Level::Info, &format!("Importing {app_name}."))' src-tauri/crates/gamelib-legendary/src/game/import.rs # [HEAD=1 EXPECT==1 @fae27421a3 GUARD MUTATION: deleting the ctx.log line at import.rs:50 reads 0 (the Rust writer must stay)]</automated>
    <automated>npx prettier --check src/backend/storeManagers/legendary/router/legendaryRouterGame.ts src/backend/storeManagers/legendary/router/__tests__/legendaryRouter.test.ts</automated>
  </verify>
  <done>
The legendaryRouter test file passes (33 tests at HEAD, same count after; the importGame test now also asserts no Importing
logInfo and no logError). eslint is clean on both files. Both TS grep gates read 0 and the Rust gate reads 1. Prettier
check passes. Two commits, a red test then the fix, each touching only the two declared files.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| app -> general log file | Log lines are written to disk and may be shared in bug reports |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-gsr-01 | Information disclosure | LegendaryRouterGame.importGame failure log | low | mitigate | Delete the TS `logError` that logged the raw error, which can name the user's folder path. The Rust line kept in its place scrubs the path (`scrub(&error, &[folder_path])` in import.rs) |
</threat_model>

<verification>
- The jest run of legendaryRouter.test.ts passes with the new assertions, and they fail at HEAD (proven by the red commit).
- The Rust writer in import.rs is untouched (Rust grep gate == 1, and `git diff --stat` shows no src-tauri change).
</verification>

<success_criteria>
One `legendary import` run produces one `Importing <appName>.` line and, on failure, one scrubbed
`Failed to import <appName>: ...` line, both from Rust. Shortcut behaviour is unchanged.
</success_criteria>

## Decision for user

Phase 98 (98.2-13) already fixes this by deleting the TS `importGame`. It is not merged yet, and its live gate is deferred to
98.5. The conservative choice taken here is to fix it on main now, so builds from main stop doubling the line (and stop
logging the raw folder path on failure). The cost is a small conflict when main is merged into phase-98: take 98's side. The
alternative is to skip the code change and close the todo as fixed by 98.2-13 once 98 merges.

Out of scope, noted for the coordinator: `src/backend/storeManagers/gog/router/gogRouterGame.ts:178-181` doubles GOG's
`Failed to import` line the same way (the TS `logError` plus `gamelib-gog` `game/import.rs:142/149/165`). It may deserve its
own todo.

<output>
Create `.planning/quick/261220-gsr-an-epic-import-logs-importing-appname-twice-for-one-legendar/261220-gsr-SUMMARY.md` when done
</output>

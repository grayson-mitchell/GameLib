---
phase: quick-261220-gsy
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - .planning/todos/pending/2026-12-08-remove-the-humble-session-expired-toast-rely-on-the-per-screen-banners.md
autonomous: true
requirements: ["quick:261220-gsy"]

must_haves:
  truths:
    - "No Humble session-expired toast exists in the app: the component directory is gone, nothing in src/ or meta/ names it, and the notice stack does not mount it"
    - "The toast's three i18n keys (login.humble_expired_title, login.humble_expired_body, login.humble_reconnect_short) are absent from src, meta, public and src-tauri"
    - "The dev notice preview has no humble() entry"
    - "The surfaces the operator's decision relies on are intact: the Keys screen's humbleExpiredBanner, the Library sign-in banner, and the Login tile's login.humble_reconnect state"
    - "The todo records that quick 261212-9us already did the work, with its three commits, so the coordinator can close it"
  artifacts:
    - path: ".planning/todos/pending/2026-12-08-remove-the-humble-session-expired-toast-rely-on-the-per-screen-banners.md"
      provides: "A ## Resolution section naming quick 261212-9us and its commits"
  key_links:
    - from: "src/frontend/components/UI/NoticeStack/index.tsx"
      to: "src/frontend/screens/Humble/Keys/index.tsx"
      via: "with the toast gone from the notice stack, the Keys screen's humbleExpiredBanner is the Keys-side expiry surface"
---

<objective>
Close todo 2026-12-08-remove-the-humble-session-expired-toast-rely-on-the-per-screen-banners. The work is already done.

**The problem no longer exists.** Quick 261212-9us (completed 2026-12-12, on main) did every item in the todo's
"Wanted" list, but nobody tied it to this todo file, so the todo stayed in pending/:

- `c605838f4f` deleted `src/frontend/components/UI/HumbleExpiryToast/` (component, scss and the suppression test,
  which held the rearm path). It also removed the component from `AppNoticeStack`, retargeted the two-toast test, the
  stylesheet gate and the theme-token test, and removed its entries from the i18n gate scope, the fork-touched list
  and the DI ceilings shard.
- `d9b94d1e16` dropped `humble()` from `src/frontend/dev/noticePreview.ts` and deleted the three catalogue keys.
- `58c749faeb` reworded the comments in 16 files that still pointed at the deleted component.

Planner evidence at HEAD `fae27421a3`: `src/frontend/components/UI/HumbleExpiryToast` does not exist. `git grep` of
the component name in `src meta` returns 0 files, and of the three keys in `src meta public src-tauri` returns 0
files. `noticePreview.ts` has 0 `humble()` matches. `humbleExpiredBanner` is still rendered at
`src/frontend/screens/Humble/Keys/index.tsx:654`, and `login.humble_reconnect` at
`src/frontend/screens/Login/index.tsx:516`.

This plan only re-checks that evidence and writes it into the todo. It changes no code. Per the brief, it does not
move the todo out of pending/; the coordinator does that.

Purpose: stop a finished todo from being picked up and planned again.
Output: one `## Resolution` section appended to the todo file, plus one docs commit.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-12-08-remove-the-humble-session-expired-toast-rely-on-the-per-screen-banners.md

Read the frontmatter and the "## Commits" table only (nothing else) of
`.planning/quick/261212-9us-remove-the-humble-bundle-session-expired/261212-9us-SUMMARY.md`.

Constraints from the batch brief:
- The main checkout has unrelated uncommitted files (`92.3-HUMAN-UAT.md`, `.planning/debug/*`,
  `.planning/quick-batches/*`, a `.dmg`). Never stage them. Never run `git add -A`, `git add .` or an unscoped
  gsd-tools commit: per memory, a gsd-tools commit without `--files` sweeps every dirty `.planning` file.
- Do not touch `.claude/worktrees/phase-98`. It has not changed any file this plan reads or edits.
- Do not move the todo file. The coordinator moves it to completed/.
</context>

<tasks>

<task type="auto">
  <name>Task 1: Re-confirm at the current HEAD that the toast is gone and the kept surfaces remain</name>
  <files>(none, read-only)</files>
  <action>
  Read-only check. It edits nothing and makes no commit. There is no tracer task, because this plan changes no
  code and so has no path through the layers to wire.

  Run each gate in the verify block and compare the result with its recorded baseline. Then run the focused jest
  suites. They cover the notice stack without the toast, the dev preview, the Keys banner and the two sign-in
  surfaces, which shows that the surfaces the operator's 2026-12-08 decision relies on still render.

  If any gate differs from its baseline, stop and report it instead of going on to Task 2. Examples: the component
  directory exists, a key or the component name reappears, `humbleExpiredBanner` or `login.humble_reconnect` is
  missing, or a suite fails. A difference means the todo is not fully resolved and needs a code plan, not a
  closure note.
  </action>
  <verify>
    <automated>test ! -e src/frontend/components/UI/HumbleExpiryToast && echo GONE # [HEAD=GONE EXPECT==GONE GUARD MUTATION: restoring the dir from c605838f4f^ makes the test fail and print nothing]</automated>
    <automated>git grep -l "HumbleExpiryToast" -- src meta; test $? -eq 1 && echo NONE # git grep exits 1 only on no match, 0 on a match, 2+ on error [HEAD=NONE EXPECT==NONE GUARD MUTATION: git revert c605838f4f puts the name back in src, exit 0, NONE not printed]</automated>
    <automated>git grep -l -E "humble_expired_title|humble_expired_body|humble_reconnect_short" -- src meta public src-tauri; test $? -eq 1 && echo NONE # [HEAD=NONE EXPECT==NONE GUARD MUTATION: git revert d9b94d1e16 restores the keys in public/locales/en/translation.json, NONE not printed]</automated>
    <automated>grep -cE "humble\(\)" src/frontend/dev/noticePreview.ts # [HEAD=0 EXPECT==0 GUARD MUTATION: git revert d9b94d1e16 restores the humble() preview entry, count rises above 0]</automated>
    <automated>grep -c 'className="humbleExpiredBanner"' src/frontend/screens/Humble/Keys/index.tsx # kept surface [HEAD=1 EXPECT==1 GUARD MUTATION: deleting the Keys banner JSX at index.tsx:654 drops the count to 0]</automated>
    <automated>grep -c "t('login.humble_reconnect'" src/frontend/screens/Login/index.tsx # kept surface [HEAD=1 EXPECT>=1 GUARD MUTATION: deleting the Login tile reconnect label at index.tsx:516 drops the count to 0]</automated>
    <automated>npx jest --selectProjects Frontend --runTestsByPath src/frontend/components/UI/NoticeStack/__tests__/NoticeStack.test.tsx src/frontend/components/UI/NoticeStack/__tests__/NoticeStackTwoToast.test.tsx src/frontend/components/UI/NoticeStack/__tests__/noticeStackStylesheetGate.test.ts src/frontend/dev/__tests__/noticePreview.test.ts src/frontend/screens/Humble/Keys/__tests__/index.test.tsx src/frontend/screens/Library/__tests__/signInStateParity.test.ts src/frontend/screens/Login/__tests__/signInTileState.test.ts 2>&1 | grep -E "^(PASS|FAIL)|Tests:|Test Suites:|✕" | tail -40</automated>
  </verify>
  <done>Every gate matches its recorded baseline and every listed suite passes. Nothing is modified or staged.</done>
</task>

<task type="auto">
  <name>Task 2: Write the resolution into the todo and commit only that file</name>
  <files>.planning/todos/pending/2026-12-08-remove-the-humble-session-expired-toast-rely-on-the-per-screen-banners.md</files>
  <action>
  Append a section headed `## Resolution` at the end of the todo body. It is the form 657 files in
  `.planning/todos/completed/` use. Leave the frontmatter unchanged, so `pnpm planning-gates` keeps passing: the
  three triage keys `severity:`, `platform:` and `ready:` stay exactly as they are.

  Write the section in plain prose and cover these points:
  - The date (2026-12-20).
  - That quick 261212-9us did the work on 2026-12-12, without linking this todo. List its three commits and what
    each did: `c605838f4f` deleted the component, its scss and its suppression test (the rearm path), removed it
    from `AppNoticeStack`, and dropped it from the stylesheet gate, the i18n gate scope, the fork-touched list and
    the DI ceilings shard. `d9b94d1e16` dropped `humble()` from the dev notice preview and deleted the three en
    catalogue keys. `58c749faeb` reworded comments that pointed at the deleted component.
  - How each of the todo's three "Wanted" items was met. Item 1: component, rearm path, mount, dev-preview entry and
    tests removed. Item 2: the Keys `humbleExpiredBanner`, the Library sign-in banner and the Login tile's
    `login.humble_reconnect` state are kept, and the Rust probe is unchanged. Item 3: the three i18n keys were
    deleted, and the gates that named the toast were updated.
  - The Task 1 evidence and the short HEAD hash at which it was re-checked (`git rev-parse --short HEAD`).
  - That quick 261220-gsy made no code change.

  Keep to plain, short sentences. Do not write the todo's title phrase or any toast wording as a new requirement.

  Commit only this file. Stage it with an explicit `git add` of this one path, then run `git diff --cached --name-only`
  and confirm it lists exactly this one path before committing. Commit message:
  `docs(quick-261220-gsy): record that quick 261212-9us already removed the Humble session-expired toast`. End the
  message with the session's attribution trailer lines.

  No prettier check: `npx prettier --file-info` on this todo file reports `"ignored": true` (checked at planning
  time), so a scoped prettier check would prove nothing. That follows the CLAUDE.md verify convention.
  </action>
  <verify>
    <automated>grep -c "^## Resolution" .planning/todos/pending/2026-12-08-remove-the-humble-session-expired-toast-rely-on-the-per-screen-banners.md # [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c -E "c605838f4f|d9b94d1e16|58c749faeb" .planning/todos/pending/2026-12-08-remove-the-humble-session-expired-toast-rely-on-the-per-screen-banners.md # [HEAD=0 EXPECT>=3]</automated>
    <automated>test "$(git diff-tree --no-commit-id --name-only -r HEAD)" = ".planning/todos/pending/2026-12-08-remove-the-humble-session-expired-toast-rely-on-the-per-screen-banners.md" && echo ONLY-TODO # [HEAD=not printed, HEAD is fae27421a3 EXPECT==ONLY-TODO]</automated>
    <automated>pnpm planning-gates 2>&1 | tail -3 # [HEAD="13/13 planning gates passed." EXPECT==same]</automated>
  </verify>
  <done>The todo has one `## Resolution` section that names quick 261212-9us, its three commits and the re-checked
  evidence. Its frontmatter is unchanged. The new HEAD commit touches only that file. `pnpm planning-gates` reports
  13/13 passed. The todo file is still in pending/, for the coordinator to move.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| none | Documentation-only change to one planning file. No code, IPC, secret store or network path is touched. |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-gsy-01 | Tampering | git index on the shared main checkout | low | mitigate | Task 2 stages one explicit path and asserts `git diff --cached --name-only` lists exactly that path, so the unrelated uncommitted UAT, debug, quick-batch and .dmg files are never committed |
| T-gsy-SC | Tampering | npm/pip/cargo installs | low | accept | No package installs in this plan |
</threat_model>

<verification>
- Task 1 gates all match their baselines and the seven jest suites pass. This proves the toast is gone and the
  Keys, Library and Login surfaces are intact.
- Task 2: the todo carries a `## Resolution` section and the commit touches only that file.
</verification>

<success_criteria>
- No code changes. The only change is the todo's resolution note, in one commit.
- The todo is ready for the coordinator to move to completed/.
</success_criteria>

<output>
Create `.planning/quick/261220-gsy-remove-the-global-humble-bundle-session-expired-toast-the-pe/261220-gsy-SUMMARY.md` when done
</output>

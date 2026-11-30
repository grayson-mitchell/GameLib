# Quick-batch 261128-dt6 — planner brief

Batch context: 11 items, all in the launch funnel (the Rust crate src-tauri/crates/gamelib-launch — the TS launcher.ts was deleted in 6a42fbb6e). They are EXECUTED SEQUENTIALLY in catalog order on the main checkout, so each item runs after every earlier item's code has landed. Earlier items' plans already exist — READ them (`.planning/quick/<id>-*/<id>-PLAN.md`) and build on them: reuse helpers they introduce (e.g. dt7 adds `end_before_launch` in funnel/run.rs and `case_named`/`release_tail` test helpers) and declare those items in depends_on; never redo or conflict with their edits. Golden-delta convention: add a new delta in the relevant tests/fixtures/golden/*/deltas.json rather than editing recorded expected files (as quick a20 and dt8 do).

| quick_id | todo file (.planning/todos/pending/...) |
|---|---|
| 261128-dt7 | 2026-11-28-launch-wine-check-and-persist-failures-escape-the-launch-with-nothing-released.md |
| 261128-dt8 | 2026-11-28-rejected-before-launch-script-strands-the-display-blocker.md |
| 261128-dt9 | 2026-11-28-rejected-after-launch-script-skips-the-whole-launch-tail.md |
| 261128-dta | 2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md |
| 261128-dtb | 2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md |
| 261128-dtc | 2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md |
| 261128-dtd | 2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md |
| 261128-dte | 2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md |
| 261128-dtf | 2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md |
| 261128-dtg | 2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md |
| 261128-dth | 2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md |

## Constraints
- SINGLE plan, 1-3 focused tasks, for YOUR item only.
- ALWAYS emit `depends_on` (sibling quick_ids from the table, empty if none), `files_modified` (repo-relative, including the pending todo path and its .planning/todos/completed/ destination), `files_deleted` (the pending todo path), and `must_haves` (truths, artifacts, key_links).
- If the todo is already fixed by an earlier item's plan, or is stale against current code, say so and plan only verification + closing the todo with a Resolution note.
- Follow CLAUDE.md conventions (Skill("gamelib-conventions") where relevant); each task's <verify> runs scoped `npx prettier --check` on written paths when prettier covers them (check with --file-info).
- Windows dev machine: ~95 of 1011 jest suites already fail for environment reasons (CI is ubuntu-only). Verify with specific relevant tests (e.g. `cargo test -p gamelib-launch --test <name>`), compared against pre-change state.
- Do not commit the plan.
- Return: `## PLANNING COMPLETE` with plan path, depends_on and files_modified, under 150 words.

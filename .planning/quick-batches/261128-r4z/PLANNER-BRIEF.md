# Quick-batch 261128-r4z — planner brief

Batch context: 8 INDEPENDENT items (run 2 of today's todos). Planning runs in parallel; execution is SEQUENTIAL on the main checkout in catalog order (no worktrees). Batch 261128-dt6 has just landed 11 launch-funnel fixes (src-tauri/crates/gamelib-launch, src/backend/launchrust, src/backend/storeManagers/steam) — plan against current HEAD. If you discover your item shares files with a sibling below, declare depends_on on the EARLIER sibling and say so.

| quick_id | todo file (.planning/todos/pending/...) |
|---|---|
| 261128-r50 | 2026-11-28-gog-installs-invisible-to-cross-store-removal-guard.md (NOTE: this todo file is UNTRACKED in git — the close step must `git add` it first, then `git mv`) |
| 261128-r51 | 2026-11-28-linux-desktop-exec-writes-app-name-and-runner-unencoded.md |
| 261128-r52 | 2026-11-28-nile-has-no-override-exe-so-an-amazon-exe-override-launches-nothing.md |
| 261128-r53 | 2026-11-28-quit-dialog-says-pending-operations-not-that-a-game-is-running.md |
| 261128-r54 | BOTH 2026-11-28-runs-for-me-record-reads-the-store-twice-per-write.md AND 2026-11-28-runs-for-me-store-holding-an-array-is-read-by-index.md |
| 261128-r55 | 2026-11-28-windows-exe-name-from-command-splits-on-backslash-only.md |
| 261128-r56 | 2026-11-28-wine-window-raise-stop-never-settles.md |
| 261128-r57 | 2026-11-28-launches-folder-is-created-0755-by-the-capture-file.md (macOS behaviour; the dev machine is Windows — pin the mode with a unit test, gated or mocked as the codebase does elsewhere) |

## Constraints
- SINGLE plan, 1-3 focused tasks, for YOUR item only.
- ALWAYS emit `depends_on` (sibling quick_ids, empty if none), `files_modified` (repo-relative, including each pending todo path and its .planning/todos/completed/ destination), `files_deleted` (the pending todo path(s)), and `must_haves` (truths, artifacts, key_links).
- If the todo is already fixed in current code (e.g. by batch 261128-dt6) or stale, say so and plan only verification + closing the todo with a Resolution note.
- If the todo leaves a product decision open, choose the least surprising option, state it as a decision in the plan objective, and keep it isolated in its own task/commit.
- Follow CLAUDE.md conventions (Skill("gamelib-conventions") where relevant: fake-HOME for spawns in src/meta, Rust shutdown contract, sidecar unref); each task's <verify> runs scoped `npx prettier --check` on written paths when prettier covers them (check with --file-info).
- Windows dev machine: ~95 of 1011 jest suites already fail for environment reasons (CI is ubuntu-only). Verify with specific relevant tests run by path, compared against pre-change state.
- Do not commit the plan.
- Return: `## PLANNING COMPLETE` with plan path, depends_on and files_modified, under 150 words.

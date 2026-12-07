---
phase: quick-261204-5ky
plan: 01
status: complete
subsystem: launch / renderer dialogs
tags: [i18n, escaping, MessageBoxModal, error_handler, todo-triage]
requires: []
provides:
  - "Jest pin of the ERROR modal's escape/decode pair, read from the Rust error_handler golden"
  - "Guard comment at the box.error.legendary.generic call in error_handler.rs"
affects:
  - src-tauri/crates/gamelib-launch/src/runner/error_handler.rs
  - src/frontend/components/UI/DialogHandler/components/MessageBoxModal
key-files:
  created:
    - src/frontend/components/UI/DialogHandler/components/MessageBoxModal/__tests__/errorFrameDecode.test.tsx
    - .planning/todos/pending/2026-12-04-escaped-interpolation-reaches-plain-text-notices.md
    - .planning/todos/completed/2026-11-27-error-handler-legendary-modal-html-escapes-the-error-text.md
  modified:
    - src-tauri/crates/gamelib-launch/src/runner/error_handler.rs
  deleted:
    - .planning/todos/pending/2026-11-27-error-handler-legendary-modal-html-escapes-the-error-text.md
decisions:
  - "The 2026-11-27 legendary-modal escaping todo is not a defect: MessageBoxModal's decodeHTML decodes ERROR frames, so the escaping t stays (switching to t_unescaped would let decodeHTML rewrite &amp; / &region=)"
  - "The real form of the bug (escaped interpolation on plain-text surfaces: ui.notify, MESSAGE frames) is filed as a medium/any/code pending todo"
metrics:
  duration: ~25 min
  completed: 2026-12-04
  tasks: 2
actuals:
  tasks: 2
  commits: 2
plan_head_before: 96b4438bbc4fa5ff5a03a0d3ef7a8b50292d4d67
plan_head_after: 14f43b81fc276193810643a2a6cbe188003b2f91
---

# Quick 261204-5ky: close the legendary-modal escaping todo as not a defect, and pin why

The legendary generic ERROR modal keeps its escaped text: a new jest suite renders the Rust golden's 21 escaped
legendary ERROR frames through MessageBoxModal and sees each raw error, a guard comment at the Rust call site names the
escape/decode pair, and the real plain-text-surface bug is filed as its own todo.

## Commits

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 | `d9aaa13aa` | `test(quick-261204-5ky): pin the ERROR modal's escape/decode pair` (errorFrameDecode.test.tsx + guard comment in error_handler.rs) |
| 2 | `14f43b81f` | `docs(quick-261204-5ky): close the legendary-modal escaping todo; file the plain-text notices todo` |

## Evidence

- Baseline (before any change): `golden_error_handler` `compared 108 floor 108`, 1 passed; `autoFocus.test.tsx` 2 passed.
- After Task 1:
  - `golden_error_handler`: `compared 108 floor 108`, `test result: ok. 1 passed`.
  - jest (new suite + autoFocus): `Test Suites: 2 passed, 2 total`, `Tests: 5 passed, 5 total`.
  - The golden holds exactly 21 legendary generic ERROR frames across 108 cases (counted independently with node).
  - `npx prettier --check` on the test: clean. `cargo fmt -p gamelib-launch -- --check`: exit 0.
    `npx eslint --max-warnings 0` on the test: exit 0. `pnpm -s codecheck`: exit 0.
  - `grep -c decodeHTML` / `grep -c 261204-5ky` in error_handler.rs: 1 / 1.
  - `git diff --stat HEAD` over the error_handler golden dir and MessageBoxModal/index.tsx: empty.
- Step C (mutation, `txt.innerHTML = html` -> `txt.value = html`): all 3 `it` blocks failed (plan expected 1 and 2; 3
  also fails because its escaped-markup `toContain('<img ...')` needs the decode). Restored with `git show HEAD:... >`;
  `git diff --quiet` exit 0. Re-run after the eslint fix below, same result.
- After Task 2: `moved`; Resolution heading count 1; decodeHTML/errorFrameDecode/follow-up mention count 5;
  `severity: medium` / `platform: any` / `ready: code` in order; todo-frontmatter gate `OK: 56 pending todo(s)`;
  `meta/runPlanningGates.py` `12/12 planning gates passed.`

## Deviations from Plan

1. **[Rule 1 - lint] `expect.stringContaining` inside `toEqual` raised `@typescript-eslint/no-unsafe-assignment`.**
   Found by the `--max-warnings 0` verify line. Replaced with a boolean `showsRaw: shown.includes(raw)` compared together
   with the case id, raw and shown text (so a failure still names the case). Step C was re-run after the change.
2. **Guard comment is 4 lines** (the plan's maximum); the first draft was 3 lines but two exceeded 120 columns, so it
   was rewrapped. No code changed.
3. **Commit 2 records a delete + add, not a rename**: git's similarity heuristic did not pair the 26-line original with
   the 58-line closed copy. Intentional deletion of the pending copy, as planned.
4. The new todo's `created:` is the UTC instant (`2026-12-03T15:48:48.000Z`, i.e. 2026-12-04 local), matching the
   corpus's `Z` timestamps.

## Notes

- `graphify update .` was run after Task 1 (backgrounded); it logs pre-existing Windows long-path warnings for the
  `wine_launch` golden directory names, unrelated to this item.
- Every Task 2 path is under `.planning/` and prettier-ignored, so it carries no prettier check (as planned).
- No golden, `deltas.json` or `MANIFEST.json` changed; nothing else under `gamelib-launch/` was edited.

## Self-Check: PASSED

- FOUND: errorFrameDecode.test.tsx, completed/2026-11-27-... todo, pending/2026-12-04-... todo; pending/2026-11-27 copy absent.
- FOUND: commits `d9aaa13aa`, `14f43b81f`.

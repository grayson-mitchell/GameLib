---
phase: quick-261204-7je
plan: 01
subsystem: i18n escaping per surface (gamelib-engine launch notices and dialogs, gamelib-shortcuts Add to Steam)
tags: [i18n, escaping, notifications, dialogs, golden, todo]
status: complete
requires: []
provides:
  - "Plain-text surfaces (OS notification, MESSAGE frame) render interpolated values with t_unescaped"
  - "Add to Steam's ERROR dialog renders with the escaping call, for decodeHTML"
  - "golden/steam/deltas.json escaping-per-surface entry"
affects: [gamelib-engine, gamelib-shortcuts, gamelib-i18n, MessageBoxModal tests, .planning/todos]
tech-stack:
  added: []
  patterns: ["escaping chosen per surface: plain text unescaped, ERROR frame escaped"]
key-files:
  created:
    - src/frontend/components/UI/DialogHandler/components/MessageBoxModal/__tests__/messageFramePlainText.test.tsx
    - .planning/todos/completed/2026-12-04-escaped-interpolation-reaches-plain-text-notices.md
    - .planning/todos/pending/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md
    - .planning/todos/pending/2026-12-04-linux-notification-body-may-be-parsed-as-markup.md
  modified:
    - src-tauri/crates/gamelib-engine/src/launch/deadline.rs
    - src-tauri/crates/gamelib-engine/src/launch/step.rs
    - src-tauri/crates/gamelib-engine/src/launch/dialogs.rs
    - src-tauri/crates/gamelib-i18n/src/lib.rs
    - src-tauri/crates/gamelib-shortcuts/src/steam/mod.rs
    - src-tauri/crates/gamelib-shortcuts/tests/golden_steam.rs
    - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/steam/deltas.json
decisions:
  - "Plain-text surfaces (ui.notify, MESSAGE frame) take t_unescaped; ERROR-frame text takes the escaping t, because MessageBoxModal's decodeHTML decodes it"
  - "The escaping-per-surface golden delta is OS-aware: 7 add goldens change on unix, 6 on Windows (add-only-0-and-ac's only escapable characters are path separators)"
metrics:
  duration: 13m
  completed: 2026-12-04
actuals:
  tokens: 10200
  tasks: 3
  commits: 3
plan_head_before: 9ed87f703b570012c7a652df50b6d1553a6770e9
plan_head_after: 2c8726695fc38310bb6ac26450df6e5d095e0ee9
---

# Quick 261204-7je: escaped interpolation reaches plain-text notices — Summary

Escaping is now chosen per surface. The engine's launch-deadline notice, every `Step::dialog` refusal and the four
Add/Remove to Steam notifications render with `t_unescaped`, so `Baldur's Gate 3` no longer shows as
`Baldur&#39;s Gate 3`. The Add to Steam ERROR dialog now renders with the escaping call, so MessageBoxModal's `decodeHTML`
no longer rewrites an `&`-sequence in an error. Tests pin each surface, from the Rust step through to the React
MESSAGE branch.

## Commits

| Task | Commit      | Message |
| ---- | ----------- | ------- |
| 1    | `454225fba` | fix(quick-261204-7je): engine notices and refusal dialogs show interpolated values as written |
| 2    | `9f6f7f061` | fix(quick-261204-7je): Add to Steam escapes its ERROR dialog and shows notifications as written |
| 3    | `2c8726695` | docs(quick-261204-7je): close the plain-text notices todo; file the remaining-sites and Linux markup todos |

Base: `9ed87f703` (7jd had landed). The plan was measured at `f0fcd3993`. 7jd touched `gamelib-engine/src/bottles/paths.rs`
only. No file overlaps this plan, and every baseline below re-measured equal to the plan's.

## Measured results (Windows, this machine)

Baselines, re-measured at `9ed87f703` before any change: `cargo test -p gamelib-engine --lib launch::` 24 passed. jest
errorFrameDecode + autoFocus 5 passed. golden_steam 17 passed, `steam add: 54 replayed`. `--lib steam::` 22 passed.
`shortcutsFixtureRedaction.test.ts` 8 passed. All equal to the plan's figures.

Task 1:
- RED: 25 passed, 3 failed. The 3 failures were `a_deadline_notice_shows_a_title_with_an_apostrophe_and_a_slash_as_written`,
  `a_refusal_dialog_shows_a_title_with_an_apostrophe_and_a_slash_as_written` and
  `a_refusal_reason_holding_markup_characters_reaches_the_dialog_as_written`. Their left values held `&#39;` and `&#x2F;`;
  the reason test's also held `&amp;`, `&lt;`, `&gt;` and `&quot;`. The dialogs.rs pin passed, as intended.
- GREEN: `launch::` 28 passed. The full `cargo test -p gamelib-engine` passed too: 178 lib, 24 + 9 integration, and
  `golden_launch`/`offline_refusal` ran 0 tests because they are cfg(unix).
- `cargo test -p gamelib-i18n`: 6 unit + 5 render passed.
- jest, 3 suites / 8 tests passed. In Step D, with the MESSAGE branch mutated to return the decoded message, `it` 2
  failed and `it` 1 and `it` 3 passed. `index.tsx` was then restored, and `git diff --quiet` exited 0.
- prettier: `--file-info` printed `{ "ignored": false, "inferredParser": "typescript" }` and `--check` passed. eslint
  `--max-warnings 0` exit 0. `pnpm -s codecheck` exit 0.
- `cargo fmt -p gamelib-engine -p gamelib-i18n -- --check` exit 0, after rustfmt of the new step.rs test. clippy 1.99.1
  over the three crates: 0 warnings.
- Greps: `i18n.t(` non-comment counts in deadline/step/dialogs were 0/0/0. `t_unescaped` counts were 2/2/4.
  `dangerouslySetInnerHTML` gave 0 hits. The golden diff was empty.
- Every file under `gamelib-engine/tests/fixtures/golden` holds 0 entity spellings. That backs the planner's claim that
  the unix-only `golden_launch`/`offline_refusal` replay unchanged.

Task 2:
- The Part A refactor was neutral: `--lib steam::` 22 passed, golden_steam 17 passed.
- RED:
  - `--lib steam::` gave 22 passed, 2 failed (`the_error_dialog_text_is_escaped_for_the_renderer_to_decode` and
    `a_notification_is_plain_text`).
  - `every_add_to_steam_golden_replays` failed: `add-invalid-garbage-file: the dialog text is escaped exactly once`.
- GREEN:
  - `--lib steam::` 24 passed.
  - golden_steam 17 passed, `steam add: 54 replayed, 6 against the escaping-per-surface delta`. That is 6 on Windows;
    see deviation 2.
  - The full `cargo test -p gamelib-shortcuts` passed: 12 result lines, all ok.
- The redaction jest passed 8. deltas.json now holds 11 keys. The golden diff touched only `golden/steam/deltas.json`
  (1 insertion).
- `cargo fmt -p gamelib-shortcuts -- --check` exit 0. clippy 1.99.1 gave 0 warnings.

Task 3: the moved/Resolution/4-hit checks passed, and both triage triples are in order. The todo frontmatter gate
passed with 57 pending todos. Planning gates: 12/12.

## Deviations from Plan

**1. [Rule 1 - Bug in plan] The jest header selector.** The plan read the title from `.Dialog__headerContent`. That
element only renders when `Dialog` gets its `header` prop. MessageBoxModal renders its title through `DialogHeader`
(MUI `DialogTitle`), so the selector found nothing and all 3 tests threw. The test reads `.MuiDialogTitle-root`
instead, with a comment saying why. Commit `454225fba`.

**2. [Rule 1 - Bug in plan] The changed add goldens depend on the OS.** The plan said the 7 changed ids hold an
escapable character "on every OS". That is false for `add-only-0-and-ac`: its only escapable characters are the
separators of the filled `<HOME>/Steam/userdata`, and the port writes them as `\` on Windows. The replay now expects
the six OS-independent ids, plus `add-only-0-and-ac` when `!cfg!(windows)`. The header doc and the deltas.json reason
say "seven (six on Windows)". The unix arm (7) follows from the code; it was not run here. CI's ubuntu leg exercises it.
Commit `9f6f7f061`.

**3. [Rule 3 - Blocking] Two golden_steam tests the plan did not list.**
- `the_families_cover_the_whole_manifest` asserted every deltas.json key is an add/remove case id. Its loop now skips the
  named `escaping-per-surface` entry, and its delta-case chain dropped `ESCAPED_TITLE`.
- `the_steam_ops_validate_their_arguments_and_need_the_shell_seam` pinned the raw `Can't add/remove` dialog text. It
  now pins the escaped frame text, plus its `html_unescape` decode.

Commit `9f6f7f061`.

**4. [Documentation] The TS census was re-measured.** I measured 152 `i18next.t(` calls (equal to the plan) in 31
non-test files (the plan said 37). 20 of those files call `notify(`/`showDialogBoxModalAuto(` (the plan said 32). The
plan's 7 non-test `escapeValue` occurrences matched. Todo A cites the measured figures, the command behind them, and
the planner's figures.

## Known Stubs

None.

## Threat Flags

None. No new surface: T-261204-7je-01 and -02 are mitigated as planned (jest `it` 3, the dangerouslySetInnerHTML grep,
and the escaped-once golden check). T-03 (Linux body markup) is accepted and filed as todo B.

## Self-Check: PASSED

- FOUND: messageFramePlainText.test.tsx, the completed todo, both new pending todos, and the deltas.json
  `escaping-per-surface` key.
- FOUND: commits `454225fba`, `9f6f7f061` and `2c8726695` in `git log`.
- The user's `boot_bounds.rs` and `steamLoginPollLifecycle.test.tsx` are still unstaged and unmodified by this run.

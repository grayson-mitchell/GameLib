---
phase: quick-261204-5kw
plan: 01
subsystem: steam-library
tags: [rust, gamelib-steamlib, mac-arch, golden, poll_events]
status: complete
requires: []
provides:
  - "StateSink::apply answers mac_arch_check false for an installed event the library holds no entry for"
  - "golden/poll_events reply delta (REPLY_DELTAS) with guard tests"
affects:
  - gamelib-steampoll install loop (wants_mac_arch_probe reads the answer)
key-files:
  created:
    - .planning/todos/completed/2026-11-29-mac-arch-check-answers-true-for-an-app-with-no-library-entry.md
  modified:
    - src-tauri/crates/gamelib-steamlib/src/sink.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/deltas.json
  deleted:
    - .planning/todos/pending/2026-11-29-mac-arch-check-answers-true-for-an-app-with-no-library-entry.md
decisions:
  - "The fix reads install_set's OpReply.entry in the sink; mac_arch_check_needed and mac_arch.rs are unchanged"
  - "No TS twin: the steamPollStateEvent handler was deleted in 89-15/89-19, so no TS file changed"
  - "The related ready:blocked i386-prompt todo is narrowed, not unblocked, and was not edited"
metrics:
  completed: 2026-12-04
  tasks: 2
actuals:
  tasks: 2
  commits: 3
plan_head_before: 961ed66642f5f736c9fa34eeabfc273d9d43df67
plan_head_after: 272e6816d
---

# Quick 261204-5kw: an installed event with no library entry asks for no Mach-O check

The sink's `installed` arm now keeps `install_set`'s `OpReply` and answers `mac_arch_check` true only when that
reply holds an entry, so the install poll no longer starts a Mach-O probe (and the verdict's metadata write, known-fix
report and i386 frame) for an app the library does not hold. The changed expectation is a named golden reply delta,
committed RED before the fix.

## Start state

- HEAD at start: `961ed6664` (main moved past the planned base `8d86ebc8c` by item 261204-5kv, which touched only
  gamelib-knownfix and src/backend/launchrust; nothing under gamelib-steamlib).
- Baseline (from `src-tauri`, user's uncommitted `boot_bounds.rs` edit in the tree): lib 39, golden_poll_events 8
  (`golden poll_events: compared 62 floor 62`), golden_mac_arch 5, dispatch 20, golden_write_sites 5, all passed.
  clippy `-D warnings` clean; scoped `rustfmt --check` exit 0. Matches the plan's measurements.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 RED | 6ab5c46e1 | test(quick-261204-5kw): golden poll_events names the no-entry install as a reply delta (RED) |
| 1 GREEN | 5c3fd7978 | fix(quick-261204-5kw): an installed event for an app with no library entry asks for no Mach-O check |
| 2 | 272e6816d | docs(quick-261204-5kw): close the mac-arch no-entry check todo |

## RED evidence (sink unchanged, delta recorded)

`cargo test -j 2 -p gamelib-steamlib --test golden_poll_events`: 8 passed, 2 failed (the new guard test passed):

```
---- an_installed_event_for_an_app_the_library_does_not_hold_asks_for_no_mac_arch_check stdout ----
panicked at crates\gamelib-steamlib\tests\golden_poll_events.rs:444:5:
no Mach-O check for an app the library does not hold

---- golden_poll_events_replay_through_the_state_sink stdout ----
panicked at crates\gamelib-steamlib\tests\golden_poll_events.rs:182:13:
assertion `left == right` failed: poll_events--installed-native-no-entry: step 0: reply macArchCheck
  left: true
 right: false
```

## After the fix

- Task 1 verify: lib 39, golden_poll_events 10 (`golden poll_events: compared 62 floor 62`), golden_mac_arch 5,
  dispatch 20, golden_write_sites 5, 0 failed. clippy clean, scoped rustfmt exit 0. `deltas.json` is the only path
  under `golden/poll_events` that differs from `8d86ebc8c` (recorded cases, `cases.json`, `MANIFEST.json` untouched).
- Whole crate (`cargo test -j 2 -p gamelib-steamlib --no-fail-fast`): 168 passed, 0 failed (166 baseline + 2 new),
  including the user's uncommitted `boot_bounds.rs` target at 7 of 7.
- Task 2 verify: todo absent from `pending/`, `## Resolution (` present, `pnpm planning-gates` 12/12 passed, this
  plan's commits name no `boot_bounds` path.
- No TS file changed and `mac_arch.rs` is unchanged (`git diff --name-only 961ed6664..HEAD -- src/ .../mac_arch.rs`
  is empty). No package manifests or lockfiles changed.
- Formatter: no prettier check applies (`deltas.json` and the todo are prettier-ignored; the `.rs` files have no
  prettier parser), so scoped `rustfmt --check` was the formatter check, per the plan.

## Deviations from Plan

- `deltas.json`: the existing second entry's line gained a trailing comma (required by JSON to add a third key); its
  text is otherwise byte-for-byte unchanged.
- The `graphify update .` run was moved to the background by the harness after 180 s; its output is gitignored and
  its completion was not awaited before this summary.
- Otherwise none - plan executed as written. Commits landed on `main` directly, per the orchestrator's isolation
  mode `none`.

## Not claimed

No live run on a Mac: the race that produces an `installed` event for an app with no entry (a Refresh landing during
an install) cannot be produced on demand. The golden reply delta and the direct pin (with its held-entry control) are
the evidence.

## Self-Check: PASSED

- FOUND: sink.rs, golden_poll_events.rs, deltas.json, completed todo; pending todo absent.
- FOUND commits: 6ab5c46e1, 5c3fd7978, 272e6816d (`git rev-list --count 961ed6664..HEAD` = 3).

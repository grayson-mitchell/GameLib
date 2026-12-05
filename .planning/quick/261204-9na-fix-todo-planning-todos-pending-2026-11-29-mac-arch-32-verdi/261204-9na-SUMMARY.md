---
phase: quick-261204-9na
plan: 01
status: complete
subsystem: steam-library (gamelib-steamlib, Mac arch group)
tags: [rust, steamlib, mac-arch, golden, race, lock]
requires: []
provides:
  - "Owner::apply_mac_arch_verdict refuses a verdict for a settled arch under Inner::mac_arch_op"
  - "golden/poll_events refusal delta (REFUSAL_DELTAS) and its replay expectation"
affects:
  - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
  - src-tauri/crates/gamelib-steamlib/src/owner.rs
tech-stack:
  added: []
  patterns:
    - "a per-op Mutex<()> held across separate Store calls, taken before Inner::state"
    - "golden refusal delta whose expectation is derived from the recorded before-state"
key-files:
  created:
    - .planning/todos/pending/2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict.md
  modified:
    - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
    - src-tauri/crates/gamelib-steamlib/src/owner.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/deltas.json
    - src-tauri/crates/gamelib-steamlib/tests/field_groups.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_mac_arch.rs
    - src-tauri/crates/gamelib-steamlib/tests/dispatch.rs
    - .planning/todos/completed/2026-11-29-mac-arch-32-verdict-overwrites-an-already-verified-64.md (moved from pending/)
decisions:
  - "The refusal lives in Owner::apply_mac_arch_verdict, so the poll sink, the steamlib_mac_arch verdict op and the shell's verify_flipped_native all get it; sink.rs is unchanged"
  - "Only the check gate's metadata half is re-read (shared helper arch_settled); a verdict carries no source"
  - "Inner gains mac_arch_op: Mutex<()>, held from the verdict's metadata read to its return, taken before state and never while state is held"
  - "A refused verdict writes nothing, pushes nothing, reports nothing, sends no frame, and logs one 'was refused' line"
metrics:
  duration: "~40 min"
  completed: 2026-12-04
estimate:
  tokens: 90000
  tasks: 3
actuals:
  tokens: 9850
  tasks: 3
  commits: 4
plan_head_before: bd59c831bbc357cb1523e70de9a1f97a5f88e46a
plan_head_after: 52ee48a30c6103104b606ee681fc7b2651891ce2
---

# Quick 261204-9na: A Mach-O verdict over an already-settled arch is refused under one lock

`Owner::apply_mac_arch_verdict` now takes `Inner::mac_arch_op` before its metadata read and refuses a verdict when the
arch is already settled (verified, or a Mach-O `'32'`). A refused verdict writes, pushes, reports and frames nothing,
so a racing probe's `'32'` can no longer overwrite a verified `'64'` and start the i386 prompt.

## Baseline (HEAD bd59c831b at start; gamelib-steamlib identical to c5247fe6e)

- `cargo test -j 2 -p gamelib-steamlib --lib --test golden_poll_events --test golden_mac_arch --test field_groups --test dispatch --test golden_write_sites`:
  lib 39, dispatch 20, field_groups 5, golden_mac_arch 5 (`golden mac_arch: compared 31 floor 31`), golden_poll_events
  10 (`golden poll_events: compared 62 floor 62`), golden_write_sites 5. All passed.
- clippy (`--lib` plus the four test targets, `-D warnings`): clean. Scoped `rustfmt --check` over the six `.rs` files:
  exit 0.
- `npx jest --runTestsByPath src/backend/__tests__/steamLibPortComplete.test.ts`: 62 passed.

## RED (commit e4438acc3, before mac_arch.rs/owner.rs changed)

`cargo test -j 2 -p gamelib-steamlib --test golden_poll_events --test field_groups --no-fail-fast` failed exactly twice,
with golden_poll_events at 9 passed (the guard among them) and field_groups at 4 passed:

```
golden_poll_events_replay_through_the_state_sink:
assertion `left == right` failed: poll_events--macArchVerdict-32-already-verified: step 0: entry
  left: ... "canRunOffline": Bool(false), "mac_arch": Str("32")}))
 right: ... "canRunOffline": Bool(false)}))

mac_arch_ops_touch_only_mac_arch_key:
assertion `left == right` failed: round 5 op 0: a verdict for a settled arch changed mac_arch
  left: Some(Str("32"))
 right: Some(Str("unknown"))
```

## After the fix (commit 0005945b3)

- Task 1's verify: lib 39, dispatch 20, field_groups 5, golden_mac_arch 5 (`compared 31 floor 31`),
  golden_poll_events 10 (`compared 62 floor 62`), golden_write_sites 5. Clippy and the scoped rustfmt were clean,
  jest showed 62 passed, and `deltas.json` is the only path under `golden/` that differs from c5247fe6e.
- After Task 2: golden_mac_arch 7 (`compared 31 floor 31`) and dispatch 20.
- Whole crate (`cargo test -j 2 -p gamelib-steamlib --no-fail-fast`): **170 passed, 0 failed**. That is the 168 at
  baseline plus Task 2's two new tests. The run compiled the user's uncommitted `boot_bounds.rs` edit, and it passed.

## No-reentry grep

`grep -rn 'apply_mac_arch_verdict\|seed_known_fix' src-tauri/src src-tauri/crates --include=*.rs`, with `target/` and
`tests/` excluded, lists only these:
- `src-tauri/src/steamsvc_dispatch.rs:312`, inside `impl OwnerPort for ShellOwnerPort`, which is not an `OwnerHost`;
- `crates/gamelib-steamlib/src/dispatch.rs:573,578`;
- `crates/gamelib-steamlib/src/sink.rs:113`, the `StateSink` impl;
- `mac_arch.rs` itself;
- a doc comment in `lib.rs:21`.

The `impl OwnerHost` blocks (`steamlib_dispatch.rs`, `steampoll_dispatch.rs` and test hosts) call no Mac arch op. So
the lock held during `edit_existing`'s effect delivery cannot re-enter.

## Mutations (on a scratchpad copy of mac_arch.rs, restored, `git diff --quiet` exit 0 after each)

- **M2, the refusal's early return deleted.** Three tests failed:
  - `the_mac_arch_ops_check_judge_and_seed` failed with `a verdict for a verified arch is refused` (left `"32"`, right
    `"64"`).
  - `a_verdict_for_an_arch_already_settled_is_refused` failed with `row 0: mac_arch not pushed` (left `Some(Str("32"))`).
  - `racing_verdicts_for_one_app_apply_exactly_once_under_the_verdict_lock` failed with
    `exactly one verdict was framed` (left 8, right 1).
- **M1, `drop(_verdict_lock);` right after the guard is taken.** The race pin failed in **5 of 5** runs, with 8, 5, 7,
  4 and 6 frames. The race window is hit on this host, so the pin does detect a lock that does not span the read and
  the writes.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 (RED) | e4438acc3 | test(quick-261204-9na): golden poll_events names the verdict over a verified arch as a refusal delta (RED) |
| 1 (fix) | 0005945b3 | fix(quick-261204-9na): a Mach-O verdict for an arch already verified is refused under the verdict lock |
| 2 | 281fdf15b | test(quick-261204-9na): pin the refused verdict, the one-winner race and the wire reply |
| 3 | 52ee48a30 | docs(quick-261204-9na): close the verified-arch verdict todo; file the known-fix seed todo |

Each commit was staged by explicit path. `git log --grep=261204-9na c5247fe6e..HEAD --name-only` lists only this
plan's `files_modified` and `files_deleted`. Neither `boot_bounds.rs` nor `steamLoginPollLifecycle.test.tsx` appears in
any commit.

## Statements

- **No TS file changed in this plan.** `git diff --name-only c5247fe6e..HEAD -- src/` lists only
  `src/backend/__tests__/runnerAdapter.test.ts`. Sibling item 9n9's commit 4395bfc2e changed that file, not this plan.
- **`sink.rs` is unchanged**, even though the todo named it. The refusal is in the op, so every caller gets it.
- The seed-race claim was confirmed by reading `seed_known_fix`'s `says_mac32` branch, which checks only `seeded` and
  never `mac_arch_verified`. It is filed as `2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict.md` with
  `severity: minor`, `platform: any` and `ready: code`. `pnpm planning-gates` passes 12/12.
- `graphify update .` ran after the last code commit. The harness moved it to the background (its output is
  gitignored).
- Not claimed: no live run on a Mac. The evidence is the golden refusal delta, the refusal table, the race pin and the
  wire step.

## Deviations from Plan

None in substance. One note: the plan's formatter rule calls for a scoped `rustfmt --check`, but I applied
`rustfmt --edition 2021` directly to each test file I edited before checking it. That rustfmt follows `mod common;`,
and `git status` confirmed `tests/common/mod.rs` and `boot_bounds.rs` were left untouched.

## Self-Check: PASSED

- All four commits exist: e4438acc3, 0005945b3, 281fdf15b, 52ee48a30.
- All files in `key-files` exist. The pending copy of the closed todo is gone.

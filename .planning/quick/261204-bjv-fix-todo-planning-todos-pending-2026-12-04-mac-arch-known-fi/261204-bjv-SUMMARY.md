---
phase: quick-261204-bjv
plan: 01
subsystem: steam-library (gamelib-steamlib Mac arch group)
status: complete
tags: [rust, gamelib-steamlib, mac-arch, race, golden, known-fix]
requires: [quick-261204-9na (Inner::mac_arch_op)]
provides: [seed_known_fix refuses a hint over a verified arch, seed and verdict serialized on mac_arch_op]
affects: [steamlib_mac_arch seedKnownFix op, TS seedMacArchFromKnownFix (no edit)]
tech-stack:
  added: []
  patterns: [stale-read golden replay with a named case set, mutation checks in a scratch copy]
key-files:
  created:
    - .planning/todos/completed/2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict.md
  modified:
    - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
    - src-tauri/crates/gamelib-steamlib/src/owner.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_mac_arch.rs
    - src-tauri/crates/gamelib-steamlib/tests/field_groups.rs
    - src-tauri/crates/gamelib-steamlib/tests/dispatch.rs
  deleted:
    - .planning/todos/pending/2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict.md
decisions:
  - "The seed refuses on mac_arch_verified only, not arch_settled: it is the one metadata term of the TS's knownFixSaysMac32, so the op answers as a fresh TS read would"
  - "The verified check runs before the seeded check, so a verified known-fix '32' is refused with the log line rather than passing as already seeded"
  - "seed_known_fix holds mac_arch_op across both branches, which also closes the retraction's own read-to-write window"
metrics:
  started: 2026-12-03T20:16:30Z
  completed: 2026-12-03T20:27:00Z
  duration: ~11 min
actuals:
  tokens: 6200
  tasks: 3
  commits: 4
plan_head_before: ec35e9c87bd5f1fa079bfd7f025beab86dd3dc6e
plan_head_after: 1c23436bf6061375beb3446fb0a0d6d743b8d071
---

# Quick 261204-bjv Plan 01: Known-fix seed refused over a verified Mac arch Summary

`Owner::seed_known_fix` now takes `Inner::mac_arch_op` before its metadata read and holds it to its return, and refuses a
`says_mac32` hint when `steam_metadata` holds `mac_arch_verified: true`. A stale TS answer can no longer write
`'32'`/`known-fix` over a Mach-O verdict that landed after the TS read the metadata.

## Start state

- HEAD at start: `ec35e9c87` (the plan's base was `d824a0ace`; `git diff --stat d824a0ace -- gamelib-steamlib gamelib-store`
  was empty, so the plan's line numbers held).
- Baseline (whole crate, `cargo test -j 2 -p gamelib-steamlib --no-fail-fast`): **170 passed, 0 failed**. lib 39,
  dispatch 20, field_groups 5, golden_mac_arch 7 (`golden mac_arch: compared 31 floor 31`), golden_poll_events 10
  (`golden poll_events: compared 62 floor 62`), golden_write_sites 5, boot_bounds 7. Clippy `-D warnings` clean, scoped
  rustfmt clean, jest port gate `steamLibPortComplete.test.ts` 62 passed.
- prettier `--file-info`: all five `.rs` paths `{"ignored":false,"inferredParser":null}`; the completed todo path
  `{"ignored":true,"inferredParser":null}`. So no prettier check applies; scoped `rustfmt --check` is the formatter check.
- The user's uncommitted `tests/boot_bounds.rs` shows as `M` in `git status` but `git diff` of it is empty (a stat-only
  or line-ending difference). It compiled and passed (7) at baseline and at the end; it does not change any count. It
  was never touched or staged.

## RED (commit 4cac15269, before mac_arch.rs changed)

`cargo test -j 2 -p gamelib-steamlib --test golden_mac_arch --test field_groups --no-fail-fast`:

- golden_mac_arch 7 passed, 1 failed:
  `mac_arch--seed-known-fix-verified-no-write (stale seed read): step 0: entry` (the owner's entry carried
  `"mac_arch": Str("32")`; the recording has none).
- field_groups 4 passed, 1 failed:
  `round 10 op 2: a seed over a verified arch changed mac_arch` (left `Some(Str("32"))`, right `None`).

## GREEN (commit c4b70aa59)

- `mac_arch.rs`: `let _seed_lock = self.inner.mac_arch_op.lock().unwrap_or_else(|e| e.into_inner());` is the op's first
  statement. In the hint branch, before `if seeded`, `is_true(&existing, "mac_arch_verified")` logs
  `app {app_id}: the known-fix seed was refused; steam_metadata already holds a verified mac_arch '{held}'` and returns
  `self.current_reply(app_id)`. The retraction branch is unchanged apart from running under the guard. Doc comment
  extended as the plan specified.
- `owner.rs`: the `mac_arch_op` doc comment names both holders (9na verdict, bjv seed). The only edit there.
- No-reentry grep (`apply_mac_arch_verdict\|seed_known_fix` over `src-tauri/src` and `src-tauri/crates`, excluding
  `target/` and `tests/`): `steamsvc_dispatch.rs:312`, `dispatch.rs:573`, `dispatch.rs:578`, `lib.rs:21` (doc),
  `mac_arch.rs` (doc lines 4-5 and the two definitions), `sink.rs:113`. None of these files holds an `impl OwnerHost`
  (those are in `steamlib_dispatch.rs`, `steampoll_dispatch.rs` and test files). Claim holds.

Post-fix verify (Task 1): lib 39, golden_mac_arch 8 (`golden mac_arch: compared 31 floor 31` and
`golden mac_arch stale seed read: compared 31, raced 1`), golden_poll_events 10 (`compared 62 floor 62`), field_groups 5,
dispatch 20, golden_write_sites 5; clippy and scoped rustfmt clean; no fixture path differs from `d824a0ace`; jest 62
passed.

## Pins (commit 09bb3224c)

- `a_known_fix_seed_for_a_verified_arch_is_refused`: three refused rows (verified `'64'`/macho, `'32'`/macho,
  `'32'`/known-fix) each assert reply entry equals `owner.get`, no `mac_arch` pushed, same `rev`, no emits, frames or
  reports, `persist_writes()` unchanged after flush, library and metadata bytes identical, exactly one
  `known-fix seed was refused` line. Controls: absent metadata with a hint seeds (one push, entry `'32'`, metadata
  `'32'`/`known-fix`, no `mac_arch_verified`, no `was refused`); verified `'64'`/macho with no hint retracts nothing.
- `a_seed_and_a_verdict_released_together_end_on_the_verdicts_arch`: multi_thread, 64 rounds, each resetting the three
  metadata sub-keys; even rounds race `seed_known_fix(true)` against a `64` verdict; odd rounds plant a known-fix `'32'`
  (asserted) then race `seed_known_fix(false)` against a `64` verdict; two scoped threads on one `Barrier::new(2)`.
  Each round asserts metadata `64`/`macho`/verified and entry `64`.
- `dispatch.rs` `the_mac_arch_ops_check_judge_and_seed`: a `seedKnownFix` with `saysMac32: true` answers
  `entry.mac_arch == "64"` and the `64` verdict's `rev`.

Task 2 verify: golden_mac_arch 10 passed (both report lines), dispatch 20 passed, clippy and rustfmt clean,
`git diff --quiet -- src-tauri/crates/gamelib-steamlib/src` exit 0, jest 62 passed.

### Mutation M2 (refusal `if` block deleted), required to fail

Run: `--test golden_mac_arch --test dispatch --test field_groups --no-fail-fast`. Five failures:

- `golden_mac_arch_replays_a_seed_from_a_stale_read_as_recorded`: `mac_arch--seed-known-fix-verified-no-write (stale seed read): step 0: entry`
- `a_known_fix_seed_for_a_verified_arch_is_refused`: `row 0: mac_arch not pushed` (left `Some(Str("32"))`)
- `a_seed_and_a_verdict_released_together_end_on_the_verdicts_arch`: `round 0: the seed and the verdict ended on {... "mac_arch": "32", "mac_arch_source": "known-fix", "mac_arch_verified": true}` (hint arm, verdict won)
- `the_mac_arch_ops_check_judge_and_seed`: `a known-fix seed for a verified arch is refused` (left `"32"`, right `"64"`)
- `mac_arch_ops_touch_only_mac_arch_key`: `round 10 op 2: a seed over a verified arch changed mac_arch`

Restored from the scratchpad copy; `git diff --quiet` on `mac_arch.rs` exit 0.

### Mutation M1 (`drop(_seed_lock);` right after it is taken), recorded

Race pin alone, five runs: **4 of 5 failed**.

- Run 1: round 20 (hint arm): metadata ended `64`/macho/verified but the entry held `'32'` (the seed's propagate landed
  after the verdict's push).
- Runs 2, 3, 4: rounds 7, 15, 15 (retraction arm): metadata ended `mac_arch: "unknown"`, `mac_arch_source: "macho"`,
  `mac_arch_verified: true`.
- Run 5: passed.

Restored from the scratchpad copy; `git diff --quiet` exit 0.

## Final verification

- Whole crate `cargo test -j 2 -p gamelib-steamlib --no-fail-fast`: **173 passed, 0 failed** (170 + the stale replay,
  the refusal table, the race pin). boot_bounds (user's dirty file) 7 passed, unchanged.
- `golden mac_arch: compared 31 floor 31`, `golden mac_arch stale seed read: compared 31, raced 1`,
  `golden poll_events: compared 62 floor 62`.
- `git diff --name-only d824a0ace -- src-tauri/crates/gamelib-steamlib/tests/fixtures`: empty.
- `git log --grep=261204-bjv d824a0ace..HEAD --name-only -- src/`: empty. **No TS file changed.** `macArchKnownFix.ts`
  was read: `seedMacArchFromKnownFix` calls `steamlibMacArch` -> `callAndApplyMacArch`, which applies the reply entry to
  the mirror, so a refusal leaves the verdict's arch there.
- `pnpm planning-gates`: 12/12 passed.
- The four commits list only the plan's `files_modified` and `files_deleted` paths; none names `boot_bounds` or
  `steamLoginPollLifecycle`.
- `graphify update .` was run after the last code commit; the harness moved it to the background after 180 s, and it
  then finished with exit 0 (its output is gitignored).
- Not claimed: no live run on a Mac.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 (RED) | 4cac15269 | test(quick-261204-bjv): golden mac_arch replays a known-fix seed from a stale read (RED) |
| 1 (GREEN) | c4b70aa59 | fix(quick-261204-bjv): a known-fix seed for an arch already verified is refused under the Mac arch lock |
| 2 | 09bb3224c | test(quick-261204-bjv): pin the refused seed, the seed-verdict race and the wire reply |
| 3 | 1c23436bf | docs(quick-261204-bjv): close the known-fix seed todo |

## Deviations from Plan

None. Plan executed as written. Two notes:

- Baseline was taken at `ec35e9c87`, not `d824a0ace`; the crate was byte-identical between them, so the counts matched
  the plan's interfaces exactly. The todo's Resolution names `ec35e9c87` as the RED's HEAD.
- The property's RED fired (round 10), so its counter was not needed as a fallback record.

## TDD Gate Compliance

RED commit `4cac15269` (test only, failing as shown above) precedes GREEN commit `c4b70aa59` (source only). Pins
`09bb3224c` follow, with M2/M1 showing what they catch.

## Known Stubs

None.

## Self-Check: PASSED

- Files: all five `.rs` paths and the completed todo exist; the pending todo is gone.
- Commits: 4cac15269, c4b70aa59, 09bb3224c, 1c23436bf all present in `git log`.

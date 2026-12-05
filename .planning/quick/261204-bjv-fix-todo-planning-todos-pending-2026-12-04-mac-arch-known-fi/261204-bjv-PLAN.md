---
phase: quick-261204-bjv
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
  - src-tauri/crates/gamelib-steamlib/src/owner.rs
  - src-tauri/crates/gamelib-steamlib/tests/golden_mac_arch.rs
  - src-tauri/crates/gamelib-steamlib/tests/field_groups.rs
  - src-tauri/crates/gamelib-steamlib/tests/dispatch.rs
  - .planning/todos/completed/2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict.md
files_deleted:
  - .planning/todos/pending/2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict.md
autonomous: true
requirements: ["quick:261204-bjv"]

must_haves:
  truths:
    - "`Owner::seed_known_fix(app_id, true)` is refused when the app's `steam_metadata` entry holds `mac_arch_verified: true`. A refused seed writes no metadata, changes no entry, pushes nothing, leaves `rev` and `persist_writes()` alone, and logs one line containing `known-fix seed was refused`. Its reply is the current `rev` and the entry as held. The only production caller is the `steamlib_mac_arch` `seedKnownFix` op (`dispatch.rs:578`), which the TS `seedMacArchFromKnownFix` calls, so a Mach-O verdict that lands between the TS's metadata read and the op is no longer overwritten. At d824a0ace it was overwritten with `mac_arch: '32'` and `mac_arch_source: 'known-fix'` while `mac_arch_verified: true` was kept, and `'32'` was pushed to the library entry"
    - "The seed op takes `Inner::mac_arch_op` (quick 261204-9na's lock) into a named guard before its metadata read and holds it to its return, on both the hint branch and the retraction branch. So a seed and a verdict for one app cannot interleave. Released together, they always end with the verdict's arch: metadata `mac_arch` equal to the verdict, `mac_arch_source: 'macho'`, `mac_arch_verified: true`, and the library entry carrying the verdict"
    - "Every seed over an unverified arch answers exactly as before. golden/mac_arch's fresh-read replay compares all 31 cases unchanged (`compared 31 floor 31`), and golden/poll_events still reports `compared 62 floor 62`. A curated known-fix `'32'` that is already seeded is still left alone, and the retraction is unchanged. Only `mac_arch_verified`, the one metadata term in the TS's `knownFixSaysMac32`, is re-read. The verdict side's full settled rule is not"
    - "The golden case comes first. A second replay of every golden/mac_arch case gives the seed the answer a stale TS read would give: the TS's answer without its verified term, as though a verdict landed after the read. That replay expects the recordings unchanged. `STALE_SEED_CASES` names exactly `mac_arch--seed-known-fix-verified-no-write` as the case whose stale answer differs, and the replay fails if that set differs. It is committed RED before `mac_arch.rs` changes. Every recording, MANIFEST and `deltas.json` under `tests/fixtures/` is byte-identical to d824a0ace, and no golden/mac_arch `deltas.json` is created"
    - "No TS file changes, and `steamLibPortComplete.test.ts` stays green (62 passed). The TS `seedMacArchFromKnownFix` already applies the op's reply entry to its mirror, so a refusal leaves the mirror holding the verdict's arch"
    - "The todo is in `.planning/todos/completed/` with a `## Resolution` section, `pending/` no longer holds it, and `pnpm planning-gates` passes"
  artifacts:
    - path: src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
      provides: "The seed op's refusal of a hint for a verified arch, taken under `mac_arch_op` before the metadata read and held to the return"
      contains: "_seed_lock"
    - path: src-tauri/crates/gamelib-steamlib/src/owner.rs
      provides: "The `mac_arch_op` doc comment naming both holders (verdict and seed)"
      contains: "261204-bjv"
    - path: src-tauri/crates/gamelib-steamlib/tests/golden_mac_arch.rs
      provides: "The stale-read seed replay and its STALE_SEED_CASES guard, the seed refusal table and the seed-verdict race pin"
      contains: "STALE_SEED_CASES"
    - path: src-tauri/crates/gamelib-steamlib/tests/field_groups.rs
      provides: "The Mac arch property's seed arm, made verified-aware, with a counter proving the arm met a verified arch"
      contains: "a seed over a verified arch changed mac_arch"
    - path: src-tauri/crates/gamelib-steamlib/tests/dispatch.rs
      provides: "The wire step: `seedKnownFix` with `saysMac32: true` over a verified arch answers the verdict's arch and the same rev"
      contains: "a known-fix seed for a verified arch is refused"
    - path: .planning/todos/completed/2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict.md
      provides: "The closed todo with its Resolution"
      contains: "## Resolution ("
  key_links:
    - from: src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
      to: src-tauri/crates/gamelib-steamlib/src/owner.rs
      via: "`seed_known_fix` holds `self.inner.mac_arch_op` in a named guard from before its first metadata read to its return, the same lock `apply_mac_arch_verdict` holds, so the seed's check and write are one step relative to a verdict"
      pattern: "mac_arch_op\\.lock\\("
    - from: src-tauri/crates/gamelib-steamlib/src/dispatch.rs
      to: src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
      via: "The `seedKnownFix` arm (dispatch.rs:578) calls the op unchanged, so the TS caller gets the refusal without a dispatch edit"
      pattern: "seed_known_fix\\("
    - from: src-tauri/crates/gamelib-steamlib/tests/golden_mac_arch.rs
      to: src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/mac_arch/mac_arch--seed-known-fix-verified-no-write.json
      via: "The stale-read replay passes `says_mac32 = true` over that recording's verified `'64'`/`macho` before-state and expects its recorded after-state (nothing written)"
      pattern: "STALE_SEED_CASES"
---

<objective>
Close the todo `2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict` (severity minor, platform any, ready
code).

The TS works out `saysMac32` from its own `steam_metadata` read: `knownFixSaysMac32` (`macArchKnownFix.ts:34-50`)
returns false when the entry is `mac_arch_verified`. It then sends `steamlib_mac_arch { op: 'seedKnownFix', saysMac32 }`.
On the Rust side, `Owner::seed_known_fix(app_id, true)` (`mac_arch.rs:199-222`) checks only whether the app is already
seeded, never `mac_arch_verified`, and it takes no lock. A Mach-O verdict that lands between the TS read and the op is
therefore overwritten with `mac_arch: '32'` and `mac_arch_source: 'known-fix'`. `mac_arch_verified: true` is kept and
`'32'` is pushed to the library entry, so the check gate never asks again. Quick 261204-9na found this while closing the
verdict-side race, and filed it.

Purpose: a known-fix hint that arrives after a verdict has verified the arch must change nothing.
Output: a stale-read golden replay with its named case (committed RED first), the refusal and the lock in the seed op,
pins for the refusal, the seed-verdict race and the wire reply, and the todo in `completed/`.

## Decisions recorded

**Mirror 9na's shape.** The refusal goes in the Rust op, under 9na's `Inner::mac_arch_op`. Its golden expectation is
committed RED before the fix. A refusal table, a race pin and a wire step follow, and mutations M2 and M1 show what the
pins catch.

**Refuse on `mac_arch_verified` only, not on the verdict side's `arch_settled` (Claude's discretion).**
- The todo says "when the metadata is `mac_arch_verified`".
- Verified is the one metadata term of the TS's own answer (`existing?.mac_arch_verified === true` makes
  `knownFixSaysMac32` false). So the op now answers exactly as a fresh TS read would, and a stale read cannot get past
  it.
- The retraction branch already keys on the same term (`!is_true(&existing, "mac_arch_verified")`).
- `arch_settled` also counts an unverified Mach-O `'32'`. No current writer leaves that shape: the verdict op writes
  `mac_arch`, `mac_arch_source` and `mac_arch_verified` together. A seed over it would keep `mac_arch` at `'32'` and only
  move the source to `known-fix`, which reopens the check so a probe re-verifies. That is no wrong arch, and refusing it
  would make the op disagree with the TS predicate it guards. So `arch_settled` is not reused here.

**The order inside the hint branch.**
- The verified check comes before the existing `seeded` check. A verified known-fix `'32'` (the shape this bug left
  behind) is then refused with the log line instead of passing silently as "already seeded".
- Both paths write nothing. Only the log differs.

**The lock spans the whole op, both branches.**
- `seed_known_fix` takes `self.inner.mac_arch_op.lock().unwrap_or_else(|e| e.into_inner())` into a named binding (for
  example `_seed_lock`) as its first statement, before `let existing = self.metadata_entry(app_id)`, and holds it to its
  return. Never `let _ =`: that drops the guard at once, and rustc's deny-by-default `let_underscore_lock` lint rejects
  it.
- Holding it on the retraction branch also closes that branch's own read-to-write window. Without it, a verdict could
  land between the retraction's `!verified` read and its `remove_metadata_subkey("mac_arch_source")` plus its
  `mac_arch: 'unknown'` write. That would leave a verified flag with an `'unknown'` arch and no source. No recording
  shows this, the race pin covers it, and it needs no separate todo.
- Lock order is unchanged from 9na: `mac_arch_op` first, then whatever `Store` and `state` take inside. `state` is never
  held while `mac_arch_op` is taken.
- `propagate_mac_arch` -> `edit_existing` -> `after_op` -> `kick` delivers queued effects on the calling thread while
  the guard is held. That is safe for the same reason as the verdict: no `OwnerHost` callback calls a Mac arch op. The
  executor re-runs 9na's no-reentry grep before committing.

**The refusal log line** carries the app id and the held `mac_arch` only, no path. For example:
`app {app_id}: the known-fix seed was refused; steam_metadata already holds a verified mac_arch '{held}'`. It contains
`known-fix seed was refused`, which separates it from the verdict's `the Mach-O verdict '{v}' was refused`. Both contain
`was refused`.
- 9na's two pins that count `was refused` lines (the verdict refusal table, the eight-thread verdict race) call no seed,
  so their counts do not move.
- `the_verdict_and_the_seed_write_no_other_store` now meets a refused seed after its verdict. It asserts store file
  names only, so it still passes.

**"Record a golden case first".** The mac_arch oracle was deleted in Phase 89, so no new case can be recorded, and no
recording may be edited. The race's exact before-state is already recorded:
- `mac_arch--seed-known-fix-verified-no-write` seeds verified `'64'`/`macho`, with `appleSilicon: true` and
  `knownFix32: true`.
- Its recorded after-state is the one the fix must produce: nothing written, the entry unchanged, the same bytes.
- The fresh TS answer there was `false`. A stale read (taken before the verdict) answers `true`.

So the golden case is a second replay of every golden/mac_arch case. The seed's answer in it is
`appleSilicon && knownFix32`, the TS's answer without its verified term, and the replay expects every recording
unchanged. A scan of the corpus (2026-12-04) found 6 seed steps, all at step 0, and this case is the only one whose
before-state is verified. So `STALE_SEED_CASES` names exactly that one case, and a guard fails if the set of cases where
the stale answer differs is anything else. No recorded expectation changes, so no `deltas.json` entry is needed and
golden/mac_arch gains no `deltas.json`. This replay and the property change are committed RED before `mac_arch.rs`
changes.

**TS: no change.**
- `seedMacArchFromKnownFix` (`macArchKnownFix.ts:62-95`) awaits the op and applies the reply entry to its mirror. A
  refusal's reply is the entry as held, which carries the verdict's arch, so the mirror lands right.
- `knownFixSaysMac32` still decides the hint, and the Rust re-check is a guard behind it.
- The todo lists `macArchKnownFix.ts`. It is read to confirm this, not edited.
- `seedMacArchFromKnownFix` and `knownFixSaysMac32` are not in `steamLibPortComplete.test.ts`'s FORBIDDEN list. Only
  `steamPollStateEvent`, `macArchCheckNeeded` and `applyMacArchVerdict` matter to the Rust files here.

**Related todos, out of scope, not edited:**
- `2026-11-29-steam-metadata-read-modify-write-by-the-ts-can-erase-a-mac-arch-verdict` (`ready: blocked`, Phase 97).
  A different writer. Unchanged.
- `2026-11-29-mac-arch-32-verdict-prompts-i386-recovery-for-an-app-with-no-library-entry` (`ready: blocked`).
  Unchanged.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict.md
@.planning/quick/261204-9na-fix-todo-planning-todos-pending-2026-11-29-mac-arch-32-verdi/261204-9na-SUMMARY.md
@src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
@src-tauri/crates/gamelib-steamlib/tests/golden_mac_arch.rs
@src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/mac_arch/mac_arch--seed-known-fix-verified-no-write.json

<interfaces>
All line numbers are at d824a0ace (the batch `base_revision`). gamelib-steamlib, gamelib-store and
`steamLibPortComplete.test.ts` are byte-identical to 9na's last commit 52ee48a30 (`git diff --stat` empty, 2026-12-04).

`src/mac_arch.rs` (287 lines):
- Private helpers: `str_key(&Option<Json>, &str) -> Option<&str>` (63-65), `is_true(&Option<Json>, &str) -> bool`
  (67-69), `arch_settled(&Option<Json>) -> bool` (74-78, the verdict side's rule; not used by the seed).
- `apply_mac_arch_verdict` (108-190): guard `let _verdict_lock = self.inner.mac_arch_op.lock().unwrap_or_else(|e| e.into_inner());`
  (109-113), then `existing` (114), then the refusal (115-122): log containing `was refused`, then
  `return self.current_reply(app_id)`. Not edited.
- `seed_known_fix(&self, app_id: &str, says_mac32: bool) -> OpReply`, with its doc comment at 192-198 and its body at
  199-243:
  - `let existing = self.metadata_entry(app_id)` (200);
  - `seeded` (201-202);
  - the hint branch (204-222): `if seeded { return self.current_reply(app_id); }`, then the write of `mac_arch: '32'` and
    `mac_arch_source: 'known-fix'`, then `log_seed_write`, then `propagate_mac_arch(app_id, "32")`;
  - the retraction branch (224-242): `retract` is source `known-fix` and `!is_true(&existing, "mac_arch_verified")`,
    then `remove_metadata_subkey("mac_arch_source")` and the `mac_arch: 'unknown'` write, then
    `propagate_mac_arch(app_id, "unknown")`.
- `log_seed_write` (245-256), `propagate_mac_arch` (259-263, `edit_existing(..., PersistClass::Coalesced, Vec::new(), ...)`),
  `current_reply` (266-271), and `self.inner.host.log(&str)`.

`src/owner.rs`: the `mac_arch_op` doc comment (178-180) reads "Held by a Mac arch verdict from its metadata read to
its last write, so two verdicts for one app cannot both find the arch unsettled (quick 261204-9na). Taken before
`state`, never while `state` is held." The field is at 181 and its one initialiser at 378.

Production callers of `seed_known_fix`: only `src/dispatch.rs:578` (plus a doc mention at `lib.rs:21`).
`src-tauri/src/ipc_contract.rs:3098` is the wire enum's `#[serde(rename = "seedKnownFix")]`.

`tests/golden_mac_arch.rs` (567 lines, exempt from the jest port gate):
- `Replay { owner, view, platform }` (68-72), and `run(&self, case, step, app_id) -> (Json, Vec<Value>)` (76-143). The
  `seedMacArchFromKnownFix` arm (116-125) computes
  `says = flag(case, "appleSilicon") && flag(case, "knownFix32") && !meta_flag(&meta, "mac_arch_verified")` from
  `self.owner.metadata_entry(app_id)`.
- `replay_case(id, case, handle) -> usize` (153-246) checks, in order: reply, entry, metadata entry, emits, dialogs
  against frames, frames, reports, and the bytes of the three files.
- The main test `golden_mac_arch_replays_every_case` (248-273) reports `golden mac_arch: compared {n} floor 31`.
- Direct tests:
  - `the_verdict_and_the_seed_write_no_other_store` (316-339);
  - the absent-entry test (341-394);
  - 9na's `a_verdict_for_an_arch_already_settled_is_refused` (396-500), the shape to mirror;
  - 9na's `racing_verdicts_for_one_app_apply_exactly_once_under_the_verdict_lock` (502-567).
- Helpers from `tests/common/mod.rs`: `Fixture::new(HostPlatform)`, `fx.seed(&[game("1000")], Some(PINNED_NOW_MS))`,
  `fx.seed_metadata(&[(String, Json)])`, `fx.open(handle)`, `fx.file_text(name)`, `fx.recording.take_emits()`,
  `take_frames()`, `take_reports()`, `log_lines()`, `parse_text`, `reports_of`, `slice_cases`, `manifest`, `report`,
  `jstr`, `jarr`. `game("1000")` carries no `mac_arch` key.

Golden scan (2026-12-04). The 6 `seedMacArchFromKnownFix` steps in golden/mac_arch are all at step 0:
- `absent`, `existing` and `not-apple-silicon`: no metadata keys;
- `already-seeded-noop`: `'32'`/`known-fix`;
- `retraction`: `'32'`/`known-fix`, with `knownFix32: false`;
- `verified-no-write`: `'64'`/`macho`/verified, with `appleSilicon` and `knownFix32` both true.

Only the last has a verified before-state. golden/poll_events and golden/write_sites have no seed step.

`tests/field_groups.rs`:
- `random_entry` (120-) gives `mac_arch` one of `"32"`, `"64"` or `"unknown"` when the key is present.
- The reference `arch_settled` is at 456-465.
- `mac_arch_ops_touch_only_mac_arch_key` (467-529): 600 rounds on app "1000"; `op_no = rng.below(4)`; a 50% reopen
  removes `mac_arch_verified` and `mac_arch`. Its seed arm (op 2, 516-519) accepts `'32'` or the loaded value, so it
  cannot see this race today.

`tests/dispatch.rs`: `call(op, json) -> Value` (367), `rev(&Value) -> u64` (371).
`the_mac_arch_ops_check_judge_and_seed` (585-640) runs, in order:
- the checks;
- the `64` verdict (`let verdict`);
- 9na's refused `32` verdict;
- the `seedKnownFix` step with `saysMac32: false` (631-639), which asserts `"64"`.

Baseline, from 9na's post-fix SUMMARY. It still holds because the crate is unchanged since 52ee48a30, and the
executor confirms it:
- lib 39, dispatch 20, field_groups 5, golden_mac_arch 7 (`golden mac_arch: compared 31 floor 31`), golden_poll_events
  10 (`golden poll_events: compared 62 floor 62`), golden_write_sites 5;
- the whole crate 170 passed, compiling the user's uncommitted `boot_bounds.rs` edit;
- the jest port gate 62 passed;
- clippy `-D warnings` and the scoped rustfmt clean.

prettier, as measured by 9na on 2026-12-04: the `.rs` paths report `"ignored": false` with `"inferredParser": null`
(prettier has no parser for them), and `.planning/todos/` paths report `"ignored": true`.
</interfaces>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Replay the known-fix seed from a stale read against the golden (RED), then refuse a hint for a verified arch under the Mac arch lock</name>
  <files>src-tauri/crates/gamelib-steamlib/tests/golden_mac_arch.rs, src-tauri/crates/gamelib-steamlib/tests/field_groups.rs, src-tauri/crates/gamelib-steamlib/src/mac_arch.rs, src-tauri/crates/gamelib-steamlib/src/owner.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlib/tests/golden_mac_arch.rs lines 1 to 273 (header, Replay, the seed arm, replay_case, main test)
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/mac_arch/mac_arch--seed-known-fix-verified-no-write.json
    - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs lines 63 to 122 and 192 to 271
    - src-tauri/crates/gamelib-steamlib/src/owner.rs lines 165 to 183
    - src-tauri/crates/gamelib-steamlib/tests/field_groups.rs lines 115 to 145 and 455 to 529
  </read_first>
  <behavior>
    - Stale-read golden replay (RED at d824a0ace):
      - Every golden/mac_arch case is replayed a second time. In that replay the `seedMacArchFromKnownFix` arm passes
        `flag(case, "appleSilicon") && flag(case, "knownFix32")`, the TS's answer without its verified term. Every
        other op is replayed exactly as in the main test.
      - Every step's reply, entry, metadata entry, emits, frames, reports and file bytes must equal the recording, with
        the same assertions as the main test.
      - The ids of the cases where the stale answer differed from the fresh one must equal `STALE_SEED_CASES`
        (`["mac_arch--seed-known-fix-verified-no-write"]`). The fresh answer is the one the main test computes from the
        metadata the owner holds before the step.
      - At d824a0ace the new test fails with
        `mac_arch--seed-known-fix-verified-no-write (stale seed read): step 0: entry`: the owner pushes `mac_arch: "32"`.
    - The main fresh-read replay is unchanged in meaning and still reports `golden mac_arch: compared 31 floor 31`.
    - Property (`field_groups`):
      - In op 2 (`seed_known_fix("1000", true)`), when the metadata read before the op (after the optional reopen)
        holds `mac_arch_verified: true`, `mac_arch` must equal the loaded entry's. Otherwise the existing `'32'`-or-held
        rule applies.
      - A counter of op-2 rounds that met a verified arch must end above zero, so the arm is shown to run.
      - Expected RED at d824a0ace with `round {round} op 2: a seed over a verified arch changed mac_arch`.
  </behavior>
  <action>
    **Baseline first.** From `src-tauri`, run the verify command's cargo test, clippy and rustfmt parts once, and the
    jest gate once. Record the counts and the HEAD hash in the SUMMARY. Expect the `<interfaces>` baseline, with
    golden_mac_arch at 7. Also run `npx prettier --file-info` once over the five `.rs` paths in `files_modified` and
    record the result. If any of them reports a real `inferredParser`, add a scoped `npx prettier --check` of that path
    to the verify commands that cover it. Sibling batch items 261204-bjt, bju and bjw do not touch gamelib-steamlib.

    **RED: the golden case first.**

    1. `golden_mac_arch.rs`. Implement the stale-read replay in the behaviour block:
       - Add `const STALE_SEED_CASES: [&str; 1] = ["mac_arch--seed-known-fix-verified-no-write"];` with a one-line doc
         comment.
       - Give `Replay` two new fields:
         - a `stale_seed_read: bool`;
         - a `std::cell::Cell<bool>` (for example `raced`), set in the seed arm when the stale answer and the fresh
           answer differ.
       - The seed arm computes both answers from the same `metadata_entry` read, passes the stale one when
         `stale_seed_read` is set, and passes the fresh one otherwise.
       - `replay_case` takes the mode, and returns the compared count together with whether any step raced. In stale
         mode it labels its assertion messages with the id suffixed ` (stale seed read)`, so a failure names its mode.
       - The main test passes the fresh mode, and its assertions and report line do not change.
       - Add a `#[tokio::test]`, for example `golden_mac_arch_replays_a_seed_from_a_stale_read_as_recorded`. It loops
         over `slice_cases("mac_arch")` in stale mode, asserts every step was compared, and collects the raced ids. It
         asserts they equal `STALE_SEED_CASES`, with the message
         `"a stale seed read differs from a fresh one exactly in the cases STALE_SEED_CASES names"`.
       - It reports, for example, `golden mac_arch stale seed read: compared 31, raced 1`.
       - Add one paragraph to the module header. It is not a bullet under "Three things differ from the TS", because
         this replay is not a difference. It says:
         - every case is replayed again with the seed's answer taken from a read that predates the metadata it meets,
           as if a verdict landed between the TS's read and the op;
         - the op must still answer as recorded (quick 261204-bjv);
         - STALE_SEED_CASES names the cases where that answer differs.
       - Edit no recording and no MANIFEST, and create no `deltas.json`.
    2. `field_groups.rs`. Implement the property change from the behaviour block.
       - Compute `verified` from `owner.metadata_entry("1000")` right after the optional reopen, next to `settled`, using
         the test's own check: `mac_arch_verified` is `Json::Bool(true)`.
       - Add an arm `2 if verified` before the existing `2` arm, with the assertion message
         `"round {round} op {op_no}: a seed over a verified arch changed mac_arch"`.
       - Count those rounds, and after the loop assert the count is above zero with the message
         `"the seed arm never met a verified arch"`.
       - Leave the other arms, the every-other-key assertion and the position assertion unchanged.
       - Port-gate code-text rule: `field_groups.rs`, `dispatch.rs`, `mac_arch.rs` and `owner.rs` are scanned with
         comments stripped and string literals kept. So `steamPollStateEvent`, `macArchCheckNeeded` and
         `applyMacArchVerdict` must not appear in them outside a comment. Write "the check gate", "the verdict op" or
         "the TS handler" instead.
    3. Run `cargo test -j 2 -p gamelib-steamlib --test golden_mac_arch --test field_groups --no-fail-fast`. Expect:
       - the new stale replay to fail at `mac_arch--seed-known-fix-verified-no-write (stale seed read): step 0: entry`,
         with golden_mac_arch at 7 passed;
       - `mac_arch_ops_touch_only_mac_arch_key` to fail at its new seed arm, with field_groups at 4 passed.

       Paste both messages into the SUMMARY. The stale replay's RED is required. If the property does not fail at
       d824a0ace, record its counter value and continue: the arm's assertion and its counter still pin the fix.
    4. Stage exactly `golden_mac_arch.rs` and `field_groups.rs` with an explicit `git add <path> <path>`, never `-A`, `.`
       or `-u`. Check `git diff --cached --name-only`, then commit:
       `test(quick-261204-bjv): golden mac_arch replays a known-fix seed from a stale read (RED)`.

    **GREEN, in `mac_arch.rs` and `owner.rs`:**

    - `mac_arch.rs` `seed_known_fix`:
      - Make the first statement a named guard on `self.inner.mac_arch_op`, poison-tolerant exactly like
        `_verdict_lock`. Never `let _ =`.
      - Then read `existing` and `seeded` as today.
      - In the hint branch, before `if seeded`: if `is_true(&existing, "mac_arch_verified")`, log one line through
        `self.inner.host.log` containing `known-fix seed was refused` (the objective gives an example) and return
        `self.current_reply(app_id)` before any write.
      - The retraction branch is unchanged, apart from now running under the guard.
      - Extend the op's doc comment with what the code cannot show:
        - a hint for an arch already verified is refused, and its reply is the entry as held;
        - `says_mac32` comes from the TS's own metadata read, so a verdict that lands between that read and this op
          would otherwise be overwritten, and the verified term is re-read here under `mac_arch_op`, held across both
          branches (quick 261204-bjv, the golden/mac_arch stale-read replay);
        - only the verified term is re-read, because it is the one metadata term of the TS's answer;
        - the lock also closes the retraction's own read-to-write window;
        - holding it while `edit_existing` delivers effects is safe, as for the verdict.
    - `owner.rs`: rewrite the `mac_arch_op` doc comment so it names both holders:
      - a Mac arch verdict and the known-fix seed hold it from their metadata read to their return;
      - so two verdicts for one app cannot both find the arch unsettled (quick 261204-9na), and a seed cannot write
        over a verdict that landed after the TS's read (quick 261204-bjv);
      - it is taken before `state`, never while `state` is held.

      This is the only edit to owner.rs.
    - Before committing, re-check the no-reentry claim:
      `grep -rn 'apply_mac_arch_verdict\|seed_known_fix' src-tauri/src src-tauri/crates --include=*.rs`, with
      `target/` and `tests/` excluded. It must list only `sink.rs`, `dispatch.rs`, `steamsvc_dispatch.rs`,
      `mac_arch.rs` and the `lib.rs` doc line, none of them inside an `impl OwnerHost`. If it lists more, stop and
      report.
    - Run the verify command until it is green. Expected:
      - lib 39, golden_mac_arch 8 (`compared 31 floor 31` and the stale line with `raced 1`), golden_poll_events 10
        (`compared 62 floor 62`), field_groups 5, dispatch 20, golden_write_sites 5;
      - clippy and the scoped rustfmt clean;
      - the jest port gate 62 passed;
      - no path under `tests/fixtures/` differing from d824a0ace.
    - Stage exactly `src-tauri/crates/gamelib-steamlib/src/mac_arch.rs` and
      `src-tauri/crates/gamelib-steamlib/src/owner.rs`, then commit:
      `fix(quick-261204-bjv): a known-fix seed for an arch already verified is refused under the Mac arch lock`.

    **Rules for every commit in this plan:**
    - Never touch or stage `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs` or
      `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`. Both carry the
      user's uncommitted, unrelated edits.
    - Never stage the untracked `.planning/debug/`, `.planning/quick-batches/` or `.planning/quick/261114-2gg-*` paths.
    - To undo a file, use `git show HEAD:path > path`, not `git checkout -- path`: the latter runs `pnpm install` here.
    - Commit on the branch or worktree the orchestrator dispatched you to.
    - The Rust shutdown contract is not engaged. No production spawn, task, timer or exit work is added. The lock is
      held only for one seed's metadata and entry writes. The test threads are scoped and joined.

    **Formatter check.** prettier cannot check any path in this task: the `.rs` paths report `"inferredParser": null`
    (9na, 2026-12-04, re-probed at baseline above). Scoped `rustfmt --check` over the four Rust files written is the
    formatter check. It is scoped, not `cargo fmt -p`, so the user's `boot_bounds.rs` edit never decides the result.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo test -j 2 -p gamelib-steamlib --lib --test golden_mac_arch --test golden_poll_events --test field_groups --test dispatch --test golden_write_sites && cargo clippy -j 2 -p gamelib-steamlib --lib --test golden_mac_arch --test field_groups -- -D warnings && rustfmt --check --edition 2021 crates/gamelib-steamlib/src/mac_arch.rs crates/gamelib-steamlib/src/owner.rs crates/gamelib-steamlib/tests/golden_mac_arch.rs crates/gamelib-steamlib/tests/field_groups.rs && cd .. && test -z "$(git diff --name-only d824a0ace -- src-tauri/crates/gamelib-steamlib/tests/fixtures)" && npx jest --runTestsByPath src/backend/__tests__/steamLibPortComplete.test.ts   # EXPECT 0 failed; golden_mac_arch 8 ("compared 31 floor 31" and "stale seed read: compared 31, raced 1"), golden_poll_events 10 "compared 62 floor 62", field_groups 5, dispatch 20; no fixture path differs from d824a0ace; jest 62 passed. No prettier check: the .rs paths have no prettier parser (--file-info, 2026-12-04), so the scoped rustfmt is the formatter check</automated>
  </verify>
  <done>
    - Both RED results were seen and recorded before `mac_arch.rs` or `owner.rs` changed. The stale replay's RED is
      required, and the property's is recorded either way.
    - The RED commit holds only `golden_mac_arch.rs` and `field_groups.rs`. The fix commit holds only `mac_arch.rs` and
      `owner.rs`.
    - All six targets pass at the counts above, clippy and the scoped rustfmt are clean, and the port gate is green.
    - Every fixture under `tests/fixtures/` is byte-identical to d824a0ace.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Pin the refused seed, the seed-verdict race and the wire reply, and show each pin can fail</name>
  <files>src-tauri/crates/gamelib-steamlib/tests/golden_mac_arch.rs, src-tauri/crates/gamelib-steamlib/tests/dispatch.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlib/tests/golden_mac_arch.rs lines 314 to 567 (the direct tests, including 9na's refusal table and race pin, which are the shapes to mirror)
    - src-tauri/crates/gamelib-steamlib/tests/dispatch.rs lines 365 to 375 and 585 to 640
  </read_first>
  <behavior>
    - The seed refusal table: one fresh Mac `Fixture` per row, seeded `[game("1000")]` and one metadata entry on the
      fabricated base (`"art_cover":"","art_square":"","extra":{"reqs":[]}`), each row calling
      `seed_known_fix("1000", true)`.
      - Refused rows:
        - verified `'64'`/`macho` (the todo's case);
        - verified `'32'`/`macho` (the source is not moved to `known-fix`);
        - verified `'32'`/`known-fix` (the shape this bug left behind: the verified check runs before the seeded
          check, so the refusal is logged).
      - Each refused row expects:
        - the reply's `entry` equal to `owner.get("1000")` and carrying no `mac_arch` key;
        - the reply's `rev` equal to the `rev` before;
        - no emits, no frames and no reports;
        - after `flush`, `persist_writes()` unchanged;
        - `steam_metadata` and `steam_library` text byte-identical to before;
        - exactly one log line containing `known-fix seed was refused`.
      - Control rows:
        - No metadata entry, with a hint: the seed applies. One `pushGameToLibrary`, the entry ends with
          `mac_arch: '32'`, and the metadata holds `mac_arch: '32'` and `mac_arch_source: 'known-fix'` with no
          `mac_arch_verified`. No line contains `was refused`.
        - Verified `'64'`/`macho` with `seed_known_fix("1000", false)`: nothing is retracted, the entry has no
          `mac_arch`, and no line contains `was refused`.
    - The race: on a `multi_thread` runtime, one Mac fixture seeded `[game("1000")]` with no metadata, for 64 rounds.
      - Each round resets the arch: it removes the metadata sub-keys `mac_arch_verified`, `mac_arch` and
        `mac_arch_source` through `owner.remove_metadata_subkey(...).expect(...)` (absent keys answer `Ok(false)`).
      - Even rounds are the hint arm: the reset arch, then `seed_known_fix("1000", true)` racing a `64` verdict.
      - Odd rounds are the retraction arm: a single-threaded `seed_known_fix("1000", true)` first plants a known-fix
        `'32'` (assert it is planted), then `seed_known_fix("1000", false)` races a `64` verdict.
      - The two calls run on two scoped threads released by one `std::sync::Barrier::new(2)`.
      - After each round: the metadata holds `mac_arch: "64"`, `mac_arch_source: "macho"` and
        `mac_arch_verified: true`, and `owner.get("1000")` holds `mac_arch: "64"`. The message is
        `"round {round}: the seed and the verdict ended on {meta:?}"`.
      - Drain the recording's emits, frames and reports each round. No log count is asserted, because the order the
        two calls take decides it.
      - Flush once at the end.
    - The wire: in `the_mac_arch_ops_check_judge_and_seed`, after the existing `saysMac32: false` step, a `seedKnownFix`
      with `saysMac32: true` answers `entry.mac_arch == "64"` and the same `rev` as the `64` verdict's reply. The
      message is `"a known-fix seed for a verified arch is refused"`. The existing steps are unchanged.
  </behavior>
  <action>
    These pins are written after Task 1's fix, so they pass when written. Their power is shown by mutation, in a scratch
    copy, never by `git checkout`.

    1. In `golden_mac_arch.rs`, add the two new tests from the behaviour block after 9na's race pin. Suggested names:
       - `a_known_fix_seed_for_a_verified_arch_is_refused` (`#[tokio::test]`);
       - `a_seed_and_a_verdict_released_together_end_on_the_verdicts_arch`
         (`#[tokio::test(flavor = "multi_thread")]`, with `std::thread::scope`, so every thread joins before the round
         ends).

       Give each a one-line doc comment naming quick 261204-bjv. This file is exempt from the port gate, but write no
       new use of the forbidden names anyway.
    2. In `dispatch.rs`, add the wire step from the behaviour block after line 639, using `call` and `rev`. `dispatch.rs`
       is scanned by the port gate, so follow Task 1's code-text rule.
    3. Run `cargo test -j 2 -p gamelib-steamlib --test golden_mac_arch --test dispatch`. Expect golden_mac_arch 10
       passed (`compared 31 floor 31` and the stale line) and dispatch 20 passed.
    4. **Mutation M2, required to fail.**
       - Copy `src-tauri/crates/gamelib-steamlib/src/mac_arch.rs` to your session scratchpad.
       - Delete only the seed refusal's `if` block (the verified check and its early return).
       - Run `cargo test -j 2 -p gamelib-steamlib --test golden_mac_arch --test dispatch --test field_groups --no-fail-fast`.
         Record each failing test and its message. Expect these to fail:
         - the stale-read replay;
         - the seed refusal table;
         - the race pin, on a hint round where the verdict won;
         - the dispatch test;
         - most likely the property.
       - Restore the file from the scratchpad copy, and confirm
         `git diff --quiet -- src-tauri/crates/gamelib-steamlib/src/mac_arch.rs` exits 0.
    5. **Mutation M1, recorded, not required to fail.**
       - Keep the refusal, and release the seed's guard at once: add `drop(<guard binding>);` on the line right after it
         is taken. Do not use `let _ =`: the `let_underscore_lock` lint rejects it, so the mutant would not compile.
       - Run only the race pin five times, with `--test golden_mac_arch a_seed_and_a_verdict`, and record how many runs
         failed and at which arm.
       - Restore from the scratchpad copy, and confirm `git diff --quiet` as above.
       - If no run failed, write in the SUMMARY that the race window was not hit on this host, and that the lock is
         shown by the guard spanning the read and the writes. Do not claim the test proves it.
    6. Re-run the verify command green. Stage exactly the two test files by explicit path, check
       `git diff --cached --name-only`, and commit:
       `test(quick-261204-bjv): pin the refused seed, the seed-verdict race and the wire reply`.

    Formatter check: both paths are `.rs` with no prettier parser (`--file-info`, 2026-12-04), so a scoped
    `rustfmt --check` over the two files is the formatter check, not `prettier --check`.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo test -j 2 -p gamelib-steamlib --test golden_mac_arch --test dispatch && cargo clippy -j 2 -p gamelib-steamlib --test golden_mac_arch --test dispatch -- -D warnings && rustfmt --check --edition 2021 crates/gamelib-steamlib/tests/golden_mac_arch.rs crates/gamelib-steamlib/tests/dispatch.rs && git -C .. diff --quiet -- src-tauri/crates/gamelib-steamlib/src && cd .. && npx jest --runTestsByPath src/backend/__tests__/steamLibPortComplete.test.ts   # EXPECT golden_mac_arch 10 passed ("compared 31 floor 31", stale "raced 1"), dispatch 20 passed, clippy and rustfmt clean, src/ restored after both mutations (diff --quiet exits 0), jest 62 passed. No prettier check: .rs paths have no prettier parser (--file-info, 2026-12-04)</automated>
  </verify>
  <done>
    - The seed refusal table, the race pin and the wire step pass.
    - M2 made them fail, and the failures are recorded. M1's five-run result is recorded honestly.
    - `src/` is byte-identical to the Task 1 fix commit.
    - The commit holds only `golden_mac_arch.rs` and `dispatch.rs`.
  </done>
</task>

<task type="auto">
  <name>Task 3: Close the todo with its Resolution</name>
  <files>.planning/todos/completed/2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict.md</files>
  <read_first>
    - .planning/todos/pending/2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict.md
    - .planning/todos/completed/2026-11-29-mac-arch-32-verdict-overwrites-an-already-verified-64.md (its `## Resolution` section is the shape and tone to match)
  </read_first>
  <action>
    1. `git mv` the todo from `.planning/todos/pending/` to `.planning/todos/completed/` under the same file name. Keep
       its frontmatter and body as they are. Append `## Resolution (<execution date>)` (2026-12-04 when planned), in the
       shape and tone of 9na's completed todo. It states:
       - It was closed by quick 261204-bjv, with the RED, fix and pin commit hashes.
       - The fix:
         - `seed_known_fix` holds `Inner::mac_arch_op` (9na's lock) from before its metadata read to its return, on
           both branches. It refuses a hint when `steam_metadata` holds `mac_arch_verified: true`: nothing is written or
           pushed, one `known-fix seed was refused` line is logged, and the reply is the current `rev` and the entry as
           held.
         - Only the verified term is re-read, not `arch_settled`, because it is the one metadata term of the TS's
           `knownFixSaysMac32`.
         - The lock also closes the retraction branch's read-to-write window.
         - The no-reentry grep result.
       - The golden:
         - No recording, MANIFEST or `deltas.json` changed.
         - The stale-read replay passes the TS's answer without its verified term and expects every golden/mac_arch
           recording unchanged. `STALE_SEED_CASES` names `mac_arch--seed-known-fix-verified-no-write`, whose verified
           `'64'`/`macho` before-state is the race's.
         - Give the RED messages.
         - The fresh-read replay (31 cases) and golden/poll_events (62) replay unchanged.
       - The pins: the seed refusal table, the seed-verdict race (both arms), the wire step and the property's seed arm.
         Give M2's failures and M1's five-run figure.
       - TS: no change. `seedMacArchFromKnownFix` applies the reply entry to its mirror, so a refusal leaves the verdict's
         arch there. `macArchKnownFix.ts` was read, not edited.
       - What remains: the two related `ready: blocked` mac-arch todos are unchanged. Name both by file name.
    2. The path is under `.planning`, which prettier ignores (`--file-info` reports `"ignored": true`), so this task has
       no prettier check. Match the wrap and tone of the neighbouring completed todos by hand. `completed/` is exempt
       from the frontmatter gate, but keep the three triage keys exactly as they are.
    3. If execution found anything new worth filing, put it in a new `.planning/todos/pending/` file carrying
       `severity:`, `platform:` and `ready:` (bare, lowercase, exact, in that order, after `area:`), and add its path to
       this commit and to the SUMMARY. Otherwise file nothing.
    4. Commit with exactly the moved todo staged. The rename shows as the pending deletion plus the completed addition.
       Message: `docs(quick-261204-bjv): close the known-fix seed todo`.
       - Do not touch `STATE.md`, `ROADMAP.md` or `BATCH.json`.
       - Stage no other path.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib && F=2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict.md && test ! -e .planning/todos/pending/$F && grep -q '^## Resolution (' .planning/todos/completed/$F && grep -q '^ready: code$' .planning/todos/completed/$F && pnpm -s planning-gates && L=$(git log --format= --name-only --grep='261204-bjv' d824a0ace..HEAD) && test -n "$L" && ! printf '%s\n' "$L" | grep -Eq 'boot_bounds|steamLoginPollLifecycle'   # EXPECT exit 0 (the git log list is captured before the grep, and an empty list fails, so a broken git cannot read as clean); no prettier check: the todo path is under .planning and prettier-ignored</automated>
  </verify>
  <done>
    - The todo is in `completed/` with its Resolution, and `pending/` no longer holds it.
    - The planning gates pass.
    - None of this plan's four commits names either of the user's dirty files.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| sidecar RPC (`steamlib_mac_arch` `seedKnownFix` op, `saysMac32` computed by the TS from its own metadata read) -> `Owner::seed_known_fix` | A TS answer that may be stale becomes a metadata write and an entry push. This plan changes whether a hint is accepted for an arch already verified. The wire args and their validation are unchanged |
| Mach-O probe -> verdict -> `Owner::apply_mac_arch_verdict` | Unchanged since 9na. The seed now takes the same lock, so the two serialize |

## STRIDE Threat Register (ASVS level 1, block on high)

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261204-bjv-01 | Tampering | `seed_known_fix(app, true)`: a stale TS hint writes `mac_arch: '32'` and `mac_arch_source: 'known-fix'` over a verified verdict, keeps `mac_arch_verified: true` and pushes `'32'`, so install routing sends a 64-bit game to the bottle and the gate never re-checks | low | mitigate | The op re-reads `mac_arch_verified` under `mac_arch_op` and refuses before any write. The stale-read golden replay (RED first), the refusal table and the wire step assert it |
| T-261204-bjv-02 | Tampering | A seed (hint or retraction) and a verdict for one app interleave between the seed's read and its write | low | mitigate | `seed_known_fix` holds `mac_arch_op` from before its read to its return, on both branches. The 64-round race pin asserts both arms always end on the verdict's arch. M1 records whether the window is hit on this host |
| T-261204-bjv-03 | Denial of service | The lock's second holder deadlocks or stalls the owner | low | mitigate | Same order as 9na: taken before `state`, never while it is held. No `OwnerHost` callback calls a Mac arch op (Task 1 re-runs the grep before committing). It is poison-tolerant, and held for one seed's metadata and entry writes only |
| T-261204-bjv-04 | Denial of service | A wanted hint is refused | low | accept | Only an arch the Mach-O check verified is refused, and the TS's own predicate already declines the hint there. The op now only agrees with a fresh read |
| T-261204-bjv-05 | Repudiation | A refused seed leaves no trace | low | mitigate | One log line per refusal, carrying the app id and the held arch word only (no path, no user data). The refusal table asserts it |
| T-261204-bjv-SC | Tampering | npm/pip/cargo installs | high | mitigate | Nothing is installed. `package.json`, `pnpm-lock.yaml` and `Cargo.lock` do not change |
</threat_model>

<verification>
- Whole crate, once at the end, from `src-tauri`: `cargo test -j 2 -p gamelib-steamlib --no-fail-fast`.
  - Expect 173 passed: the 170 at baseline plus the three new test functions (the stale-read replay, the seed refusal
    table and the seed-verdict race).
  - This run compiles the user's uncommitted `boot_bounds.rs` edit. If that target fails, compare with a baseline run,
    record it in the SUMMARY, and do not touch it.
- `git log --grep=261204-bjv d824a0ace..HEAD --name-only` lists only this plan's `files_modified` and `files_deleted`
  paths, across four commits, each staged by explicit path.
- `git log --grep=261204-bjv d824a0ace..HEAD --name-only -- src/` is empty, so no TS file changed in this plan's
  commits. Sibling items 261204-bjt and bjw change TS in their own commits.
- `git diff --name-only d824a0ace -- src-tauri/crates/gamelib-steamlib/tests/fixtures` is empty.
- Run `graphify update .` after the last code commit. Its output is gitignored. If the harness backgrounds it, say so.
- Not claimed: no live run on a Mac. The stale-read golden replay, the refusal table, the race pin, the property and
  the wire step are the evidence.
</verification>

<success_criteria>
- A known-fix hint for an arch already verified changes nothing, through the one production caller, and is logged once.
- The seed's check and its writes are one step under `mac_arch_op`, so a seed and a verdict released together always
  end on the verdict's arch.
- Every seed over an unverified arch, every verdict and every check answers exactly as recorded.
- The recordings are byte-identical. The golden case is the stale-read replay with its named case, committed RED before
  the fix.
- No TS file and no `boot_bounds.rs` change, and `dispatch.rs`'s production code is untouched (only its test file
  gains a step).
- The todo is in `completed/` with a Resolution.
</success_criteria>

<output>
Create `.planning/quick/261204-bjv-fix-todo-planning-todos-pending-2026-12-04-mac-arch-known-fi/261204-bjv-SUMMARY.md`
when done. Record:
- the baseline counts, the prettier `--file-info` probe and the HEAD hash at start;
- both RED results (the stale replay's message, and the property's message or its counter);
- the post-fix counts, including `compared 31 floor 31`, `compared 62 floor 62`, the stale line and the whole-crate
  total;
- M2's failures and M1's five-run figure;
- the four commit hashes;
- the no-reentry grep result;
- the statement that no TS file changed.
</output>

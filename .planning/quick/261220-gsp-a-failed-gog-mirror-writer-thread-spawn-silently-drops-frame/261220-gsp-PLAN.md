---
phase: quick-261220-gsp
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-gog/src/mirror.rs
  - src-tauri/crates/gamelib-gog/tests/mirror.rs
  - src-tauri/crates/gamelib-nile/src/mirror.rs
  - src-tauri/crates/gamelib-nile/tests/mirror.rs
  - src-tauri/crates/gamelib-legendary/src/mirror.rs
  - src-tauri/crates/gamelib-legendary/tests/mirror.rs
autonomous: true
requirements: [92-REVIEW-IN-04]

estimate:
  tokens: 70000
  raw_tokens: 70000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "After the GOG mirror writer thread fails to spawn, the next library write (or resend_full) spawns a writer and the UI receives exactly one frame, a full one, carrying the state at the current rev, so the sidecar mirror is repaired"
    - "A failed spawn holds no `gog-mirror` registrant: a shutdown drain right after it returns an empty list at once"
    - "While a writer is alive and a full frame is owed, a write still queues nothing (the existing past-the-cap test passes unchanged)"
    - "The Nile and Legendary mirrors behave the same way after a failed spawn (identical arm, identical fix, one test each)"
    - "The forced-spawn-failure seam exists only under each crate's `testing` feature, which the shell never enables"
    - "gamelib-gog, gamelib-nile and gamelib-legendary tests pass with 0 failed, and the six touched Rust files are rustfmt-clean"
  artifacts:
    - path: "src-tauri/crates/gamelib-gog/src/mirror.rs"
      provides: "spawn-failure arm that keeps a full frame owed; push falls through to the spawn when no writer is alive; testing-only fail_next_writer_spawn seam"
      contains: "fn fail_next_writer_spawn"
    - path: "src-tauri/crates/gamelib-gog/tests/mirror.rs"
      provides: "a test that forces one spawn failure and asserts the next write delivers one full frame; a test that the failed spawn holds no registrant"
      contains: "fail_next_writer_spawn"
    - path: "src-tauri/crates/gamelib-nile/src/mirror.rs"
      provides: "the same fix and seam"
      contains: "fn fail_next_writer_spawn"
    - path: "src-tauri/crates/gamelib-legendary/src/mirror.rs"
      provides: "the same fix and seam"
      contains: "fn fail_next_writer_spawn"
  key_links:
    - from: "src-tauri/crates/gamelib-gog/src/mirror.rs"
      to: "src-tauri/crates/gamelib-gog/tests/mirror.rs"
      via: "push's spawn-failure arm sets the resend-full flag; the next push sees no live writer, skips the early return, spawns, and run_writer builds full_frame; the test reads it through RecordingUi::library_frames"
      pattern: "fail_next_writer_spawn"
---

<objective>
Fix 92-REVIEW IN-04 (todo `.planning/todos/pending/2026-12-13-gog-mirror-writer-spawn-failure-drops-frames.md`):
when `std::thread::Builder::spawn` fails in the GOG mirror's `push`, the queued frames are dropped and the resend-full flag
is cleared, so the next write sends only its own delta and the sidecar mirror stays wrong. Verified still present at HEAD
(`src-tauri/crates/gamelib-gog/src/mirror.rs` lines 330-336; the early return at line 307).

The fix has two parts, per the todo: the spawn-failure arm keeps one full frame owed, and `push` stops returning early on
an owed full frame when no writer is alive, so the next call retries the spawn and the writer's full frame repairs the
mirror. The Nile and Legendary mirrors carry the identical arm, so Task 2 applies the same fix there (see Decision for user).

Purpose: a transient thread-spawn failure must not leave the library mirror silently stale until some unrelated full frame.
Output: the fixed `push` in three crates, a testing-only seam that forces one spawn failure, and a regression test per crate.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-12-13-gog-mirror-writer-spawn-failure-drops-frames.md
@src-tauri/crates/gamelib-gog/src/mirror.rs

Facts the executor needs (gathered at plan time, do not re-derive):

- GOG `push` is a free function in `mirror.rs` (around line 298). The queue struct is `Queue` (around line 244), built in
  `impl Default for MirrorState`. Module-level accessors `queued`, `full_pending`, `overflows`, `wait_idle`,
  `resend_full`, `snapshot` are `pub` and used by `tests/mirror.rs`.
- Nile: same shape, free `push` around line 280 of `gamelib-nile/src/mirror.rs`, `Queue` around line 222, built in
  `MirrorState`'s constructor.
- Legendary: `push` is a method on `MirrorShared` (around line 312 of `gamelib-legendary/src/mirror.rs`), `Queue` around
  line 263, built in `MirrorShared::new`; `ctx.mirror()` is `pub(crate)` and returns `&Arc<MirrorShared>`.
- Each crate has a `testing` feature and its dev-dependency on itself enables `testing`, so a
  `#[cfg(feature = "testing")] #[doc(hidden)] pub fn` is visible to `tests/mirror.rs` (the existing pattern:
  `gamelib-gog/src/runner.rs` `activity_records_live`).
- Test rigs to copy from: GOG `with_ui()`, `set_installed`, `installed_entry`, `library_entry`, `RecordingUi::library_frames`,
  and the past-the-cap test `past_the_cap_the_queue_collapses_to_one_full_frame_and_one_log_line`; Nile
  `observed()`, `seed`, `settle` and `a_stalled_reader_collapses_the_queue_to_one_full_frame`; Legendary `rig()`,
  `write_installed`, `settle` and `queued_frames_past_the_cap_collapse_to_one_resend_full_flag_and_the_next_send_is_full`.
- `Shutdown::drain(budget)` cancels the token and returns the names still held, so a registrant check must be the last
  thing a rig does.
- MSRV is 1.77.2: `std::io::Error::other` (1.74) and `std::mem::take` are fine.
- `npx prettier --file-info` on these `.rs` files reports `inferredParser: null` (prettier has no Rust parser), so the
  CLAUDE.md prettier check is omitted for them; `rustfmt --check` on the exact files is the formatter gate instead
  (all six files are rustfmt-clean at HEAD).
- Phase 98's worktree (`.claude/worktrees/phase-98`) has not touched any of the six files; no merge risk.
- Cargo: always `CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target`, manifest `src-tauri/Cargo.toml`,
  output filtered.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: GOG mirror retries a failed writer spawn and repairs the mirror with one full frame</name>
  <files>src-tauri/crates/gamelib-gog/src/mirror.rs, src-tauri/crates/gamelib-gog/tests/mirror.rs</files>
  <behavior>
    - Test A (repair): with a UI attached and library entry 1000000001 seeded, force the next writer spawn to fail, then
      write installed version 1.0 and refresh: no frame reaches the UI, `queued` is 0, `full_pending` is true, and
      `wait_idle` with a 100 ms bound returns false (a frame is owed, no writer). Then write version 2.0 and refresh:
      `wait_idle(BOUND)` is true, the UI holds exactly one `gogLibraryChanged` frame, it has `full == true`, its
      `installed[0].info.version` is "2.0", `games[0].is_installed` is true, its `rev` equals `snapshot(&ctx).rev`,
      `full_pending` is false afterwards, and exactly one `FULL_FRAME_LOG` line was logged.
    - Test B (nothing held): on a fresh rig, force the spawn to fail and make one changing write, then
      `ctx.shutdown().drain(Duration::from_millis(200))` returns an empty list.
    - Existing tests, especially the past-the-cap test (a write while the flag is set and a writer is alive queues
      nothing), pass unchanged.
  </behavior>
  <action>
    RED first. In `gamelib-gog/src/mirror.rs` add the seam: a `fail_next_spawn: bool` field on `Queue` under
    `#[cfg(feature = "testing")]` (initialised false in `MirrorState::default`, also under the cfg), and a
    `#[cfg(feature = "testing")] #[doc(hidden)] pub fn fail_next_writer_spawn(ctx: &GogCtx)` that sets it under the queue
    lock, laid out as `runner.rs` lays out `activity_records_live`: a one-line doc comment ("test seam, 92-REVIEW IN-04:
    the next writer spawn fails"), then the cfg attribute, then the doc(hidden) attribute, directly above the fn. In `push`, just before
    the spawn, take the flag with `std::mem::take` under the same cfg (false when the feature is off); when it was set,
    the spawn result is an `Err(std::io::Error::other(...))` instead of calling `std::thread::Builder::spawn` (the moved
    `ui`, `writer_ctx`, `log`, `token` are then simply dropped). Write Tests A and B from `<behavior>` in
    `gamelib-gog/tests/mirror.rs`, importing `fail_next_writer_spawn` alongside the existing `gamelib_gog::mirror` imports
    and reusing `with_ui`, `set_installed`, `installed_entry`, `library_entry`, `snapshot` and the `FULL_FRAME_LOG` counting
    pattern of the past-the-cap test. Name them so they read as behaviour, e.g.
    `a_failed_writer_spawn_owes_one_full_frame_and_the_next_write_sends_it` and
    `a_failed_writer_spawn_holds_no_registrant`. Run Test A and confirm it fails at HEAD logic (the second write currently
    sends an incremental frame).

    GREEN. Two changes in `push`, exactly as the todo's Solution says:
    (1) Split the `Some(_) if q.full_pending` arm: return early only when `q.running` (a live writer will build the owed
    full frame). When no writer is alive, queue nothing (the owed full frame says everything this frame would) and fall
    through to the registrant and spawn code below the match.
    (2) In the `spawned.is_err()` arm keep `running` false, clear `frames`, release the registrant (set it to None, so the
    exit drain is never held by a writer that does not exist, per the Rust shutdown contract), and set the resend-full
    flag to true instead of clearing it. Rewrite that arm's comment to say what now happens: no writer, nothing held, one
    full frame is owed and the next write or `resend_full` retries the spawn and sends it. Do not touch `overflows`
    (a spawn failure is not an overflow). Do not touch `run_writer`.
    Update the module doc's "# The writer queue" paragraph with one sentence: if the writer thread cannot be spawned,
    what was queued collapses to the resend-full flag, nothing is held, and the next write retries the spawn.
    Do not edit `src-tauri/crates/gamelib-gog/src/ctx.rs` or any other file.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-gog --test mirror 2>&1 | grep -E '^test .*(FAILED|failed_writer_spawn)|panicked|^error|test result' | tail -40</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && grep -A6 'spawned.is_err()' src-tauri/crates/gamelib-gog/src/mirror.rs | grep -c 'full_pending = true'</automated> [HEAD=0 EXPECT==1]
    <automated>cd /Users/graysonmitchell/Projects/GameLib && grep -c 'Some(_) if q.full_pending => return' src-tauri/crates/gamelib-gog/src/mirror.rs</automated> [HEAD=1 EXPECT==0]
    <automated>cd /Users/graysonmitchell/Projects/GameLib && grep -B2 'pub fn fail_next_writer_spawn' src-tauri/crates/gamelib-gog/src/mirror.rs | grep -cE 'doc\(hidden\)|feature = "testing"'</automated> [HEAD=0 EXPECT==2]
    <automated>cd /Users/graysonmitchell/Projects/GameLib && rustfmt --edition 2021 --check src-tauri/crates/gamelib-gog/src/mirror.rs src-tauri/crates/gamelib-gog/tests/mirror.rs && echo FMT-OK</automated> (exit-status guard, not a count gate: the files are rustfmt-clean at HEAD and must stay so)
    Prettier: omitted. `npx prettier --file-info` on both `.rs` paths gives `inferredParser: null`; rustfmt above is the formatter gate.
  </verify>
  <done>The mirror test target reports 0 failed, both new tests pass by name, the spawn-failure arm sets the resend-full flag, the unconditional early return is gone, the seam is testing-only, and both files are rustfmt-clean. Committed as one fix commit (test and fix may be two commits, RED then GREEN), staging only these two files.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The same retry for the Nile and Legendary mirrors</name>
  <files>src-tauri/crates/gamelib-nile/src/mirror.rs, src-tauri/crates/gamelib-nile/tests/mirror.rs, src-tauri/crates/gamelib-legendary/src/mirror.rs, src-tauri/crates/gamelib-legendary/tests/mirror.rs</files>
  <behavior>
    - Nile: after a forced spawn failure and one changing write, no frame is sent and `full_pending` is true; the next
      changing write delivers exactly one frame, `full == true`, at the snapshot's `rev`; a fresh rig's drain right after
      a failed spawn returns an empty list.
    - Legendary: the same three assertions on its rig.
    - Each crate's existing mirror tests pass unchanged (Nile's stalled-reader collapse test, Legendary's past-the-cap
      and registrant-within-budget tests).
  </behavior>
  <action>
    Apply Task 1's seam and two-part fix verbatim in shape to `gamelib-nile/src/mirror.rs` (free `push`, `NileCtx`, the
    `nile-mirror` thread) and `gamelib-legendary/src/mirror.rs` (`MirrorShared::push` method; the seam is a free
    `#[cfg(feature = "testing")] #[doc(hidden)] pub fn fail_next_writer_spawn(ctx: &LegendaryCtx)` that sets the field
    through `ctx.mirror()` under the queue lock; the field is initialised in `MirrorShared::new` under the cfg). Same
    rules: early return on an owed full frame only when a writer is alive; the spawn-failure arm keeps one full frame
    owed and releases the registrant; rewrite the arm comment; one sentence in each module doc's writer-queue paragraph;
    leave `overflows` and `run_writer` alone. RED first in each crate: add the seam and a test mirroring Task 1's
    Tests A and B, built from that file's own rig helpers (Nile: `observed`, `seed`, `settle`, the frames accessor on its
    wire UI; Legendary: `rig`, `write_installed`, `settle`, its frame UI), confirm the repair test fails, then apply the
    fix. Fixed per the fix-as-you-go preference (parity defects are fixed where found, not filed as todos).
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-nile --test mirror 2>&1 | grep -E '^test .*(FAILED|failed_writer_spawn)|panicked|^error|test result' | tail -40</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-legendary --test mirror 2>&1 | grep -E '^test .*(FAILED|failed_writer_spawn)|panicked|^error|test result' | tail -40</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri/crates && for f in gamelib-nile/src/mirror.rs gamelib-legendary/src/mirror.rs; do grep -A6 'spawned.is_err()' $f; done | grep -c 'full_pending = true'</automated> [HEAD=0 EXPECT==2]
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri/crates && cat gamelib-nile/src/mirror.rs gamelib-legendary/src/mirror.rs | grep -c 'Some(_) if q.full_pending => return'</automated> [HEAD=2 EXPECT==0]
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri/crates && cat gamelib-nile/tests/mirror.rs gamelib-legendary/tests/mirror.rs | grep -c 'fail_next_writer_spawn'</automated> [HEAD=0 EXPECT>=2]
    <automated>cd /Users/graysonmitchell/Projects/GameLib && rustfmt --edition 2021 --check src-tauri/crates/gamelib-nile/src/mirror.rs src-tauri/crates/gamelib-nile/tests/mirror.rs src-tauri/crates/gamelib-legendary/src/mirror.rs src-tauri/crates/gamelib-legendary/tests/mirror.rs && echo FMT-OK</automated> (exit-status guard, not a count gate: the files are rustfmt-clean at HEAD and must stay so)
    Prettier: omitted. All four paths are `.rs` with `inferredParser: null`; rustfmt above is the formatter gate.
  </verify>
  <done>Both mirror test targets report 0 failed with the new tests passing by name; both spawn-failure arms keep a full frame owed; both unconditional early returns are gone; all four files are rustfmt-clean. Committed staging only these four files.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Rust library owner to sidecar mirror | frames cross the sidecar pipe; a missed frame leaves the UI's library view wrong |
| Rust process exit | the shutdown drain waits on registrants; a held one delays exit up to the 5 s budget |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261220-gsp-01 | Tampering (integrity) | `push` spawn-failure arm, three crates | low | mitigate | keep one full frame owed and retry the spawn on the next write; Test A per crate proves the repair frame is full and at the current rev |
| T-261220-gsp-02 | Denial of service | exit drain / `gog-mirror`, `nile-mirror`, `legendary-mirror` registrants | low | mitigate | the spawn-failure arm releases the registrant; Test B per crate drains with a 200 ms budget and expects nothing held |
| T-261220-gsp-03 | Elevation of privilege | `fail_next_writer_spawn` seam | low | mitigate | compiled only under `cfg(feature = "testing")`, `#[doc(hidden)]`; the shell never enables `testing` |
| T-261220-gsp-SC | Tampering | npm/pip/cargo installs | low | accept | no package is added or upgraded by this plan |
</threat_model>

<verification>
- `cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-gog -p gamelib-nile -p gamelib-legendary 2>&1 | grep -E '^test .*FAILED|panicked|^error|test result: FAILED' | tail -40` prints nothing [EXPECT: empty output]: the three whole crates pass, not only the mirror targets (every library writer goes through `push`).
- `cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-gog -p gamelib-nile -p gamelib-legendary --all-targets 2>&1 | grep -A3 -E '^(warning|error)' | grep -c 'mirror.rs'` [EXPECT==0]: no clippy finding in the touched files, on the pinned toolchain the CI ratchet uses (`--all-targets` builds the tests, which enable `testing`, so the seam is linted too).
- `git status --short` shows none of the unrelated dirty files (92.3-HUMAN-UAT.md, .planning/debug/*, the .dmg) staged or committed.
</verification>

<success_criteria>
- A forced writer-spawn failure in each of the GOG, Nile and Legendary mirrors is followed, on the next write, by exactly one full frame at the current rev, and holds no registrant in the meantime.
- No behaviour change on the normal path: every pre-existing mirror test passes.
- Six files changed, all rustfmt-clean, no new clippy finding.
</success_criteria>

## Decision for user

Scope was extended beyond the GOG todo: `gamelib-nile` (Amazon) and `gamelib-legendary` (Epic) carry the identical
spawn-failure arm and early return, so Task 2 fixes them too, per the recorded preference to fix parity defects where
found rather than file todos. If you want this item GOG-only, drop Task 2; the identical defect then remains in both
crates with no todo filed for it.

<output>
Create `.planning/quick/261220-gsp-a-failed-gog-mirror-writer-thread-spawn-silently-drops-frame/261220-gsp-SUMMARY.md` when done
</output>

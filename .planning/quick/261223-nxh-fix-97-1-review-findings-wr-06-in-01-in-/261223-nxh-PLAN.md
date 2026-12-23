---
phase: quick-261223-nxh
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steambridge/src/shared_flight.rs
  - src-tauri/crates/gamelib-steambridge/src/lib.rs
  - src-tauri/crates/gamelib-steambridge/src/clone/flights.rs
  - src-tauri/crates/gamelib-steambridge/src/drm/setup.rs
  - src-tauri/crates/gamelib-steambridge/src/drm/valve_client.rs
  - src-tauri/crates/gamelib-steambridge/src/drm/component.rs
  - src-tauri/crates/gamelib-steambridge/src/drm/stage_log.rs
  - src-tauri/crates/gamelib-steambridge/src/drm/stage.rs
  - src-tauri/crates/gamelib-steambridge/src/drm/restore_originals.rs
autonomous: true
requirements: [97.1-REVIEW-WR-06, 97.1-REVIEW-IN-01, 97.1-REVIEW-IN-02, 97.1-REVIEW-IN-03]

estimate:
  tokens: 60000
  raw_tokens: 60000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "When the call that started a runner build, DRM setup, Valve fetch or component install is dropped while another call waits, the waiting call takes over and a third call joins it: never two at once for one key."
    - "in_flight_keys lists a key for as long as any caller waits on it unanswered, and forgets it when the last one leaves."
    - "A call that arrives after a flight settled starts its own, even while an earlier follower has not picked up its answer yet."
    - "A capped stage log is always valid UTF-8."
    - "Two files that both cannot be read are never taken for equal, so the stage never skips a file it could not compare."
    - "The bytes written as a .gamelib-orig backup are the bytes whose sha1 was checked."
  artifacts:
    - path: src-tauri/crates/gamelib-steambridge/src/shared_flight.rs
      provides: "SharedFlights<T>: the one async single-flight table, with every caller counted as a holder"
      contains: "struct SharedFlights"
    - path: src-tauri/crates/gamelib-steambridge/src/drm/stage_log.rs
      provides: "the cut at the cap backed off to a character boundary"
      contains: "is_char_boundary"
    - path: src-tauri/crates/gamelib-steambridge/src/drm/stage.rs
      provides: "same_content: two readable files with one hash"
      contains: "fn same_content"
    - path: src-tauri/crates/gamelib-steambridge/src/drm/restore_originals.rs
      provides: "one read of the staged file, hashed in memory"
      contains: "sha1_hex(&bytes)"
  key_links:
    - from: src-tauri/crates/gamelib-steambridge/src/clone/flights.rs
      to: src-tauri/crates/gamelib-steambridge/src/shared_flight.rs
      via: "RunnerFlights holds a SharedFlights<CloneOutcome>; share and in_flight_keys delegate to it"
      pattern: "SharedFlights<CloneOutcome>"
    - from: src-tauri/crates/gamelib-steambridge/src/drm/setup.rs
      to: src-tauri/crates/gamelib-steambridge/src/shared_flight.rs
      via: "SetupFlights holds a SharedFlights<DrmSetupResult>"
      pattern: "SharedFlights<DrmSetupResult>"
    - from: src-tauri/crates/gamelib-steambridge/src/drm/valve_client.rs
      to: src-tauri/crates/gamelib-steambridge/src/shared_flight.rs
      via: "ValveClientFlights holds a SharedFlights<Answer>"
      pattern: "SharedFlights<Answer>"
    - from: src-tauri/crates/gamelib-steambridge/src/drm/component.rs
      to: src-tauri/crates/gamelib-steambridge/src/shared_flight.rs
      via: "ComponentFlights holds a SharedFlights<Answer>"
      pattern: "SharedFlights<Answer>"
---

<objective>
Fix WR-06, IN-01, IN-02 and IN-03 of the 97.1 review in `gamelib-steambridge`. One commit each, so each ledger row can name
its own.

Purpose: two builds must never write the same runner directory at once, and the three small fixes close a broken log
character, a latent wrong skip and a check-then-reread race.
Output: four commits with their tests. No ledger, todo, STATE or ROADMAP change.

**Decisions (made at plan time; follow them, do not re-open them)**

| # | Decision | Why |
|---|---|---|
| 1 | One generic `SharedFlights<T>` in a new crate-private module replaces the four copies. The four public types stay as thin wrappers. | Four copies are why the bug exists four times. The wrappers keep each module's API, `Default` and existing tests as they are. |
| 2 | Holders are an explicit count beside the cell, changed only under the map lock. | With `Arc::strong_count` in `Drop`, two holders leaving together each still see the other's `Arc` and leak the entry. |
| 3 | An entry goes when a holder leaves and the cell has its answer, or when the last holder leaves without one. | The first half is today's rule for late callers. The second half is the fix. |
| 4 | `src/flight.rs`, `redist`'s `single_flight` and `orchestrate/joined.rs` stay as they are. They do not have this bug. | Their followers never run the leader's work inside its flight: they get its answer or its panic word, or go back through the table. |
| 5 | IN-03 gets no failing test. | It is a race between two reads in one synchronous function, with no seam between them. The existing restore tests and goldens hold the answers and their order; a small test holds the new hash helper. |
| 6 | IN-02's test is on a small helper that takes the comparison out of the stage loop. | Two missing files make it fail honestly on today's expression. |
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
Read only what each task names. These facts were checked at `0f2d9ed5bb`; do not rediscover them.

**Rules for this run**
- Paths are relative to the checkout root, and every command assumes that directory. You run in your own worktree.
- `STEAMBRIDGE` below means `src-tauri/crates/gamelib-steambridge`.
- Commit with explicit paths: `git add <paths>`, then `git commit`. Never `git add -A` or the gsd commit helper. Do not
  push. Do not commit PLAN or SUMMARY.
- Write each test first and see it fail for the reason given. Test and fix go in one commit. Put the failing lines in the
  SUMMARY.
- Undo an experiment with an edit, never with `git checkout -- <file>`: that fires `.husky/post-checkout`, which installs
  packages and downloads binaries.
- New log lines and causes are fixed words, never a path (T-28-04). This plan needs none.
- New tests use temp directories only. Never set `GAMELIB_REQUIRE_REAL_CROSSOVER`: it turns on real clone builds.
- Never edit a recording under `STEAMBRIDGE/tests/fixtures/golden`. If a golden goes red, the code changed an answer it
  must keep.
- Out of scope: IN-05, IN-06 and the 97.1 ledger.

**Build costs**
- The crate and its dependencies have no build script, so no sidecar or bridge build is needed.
- Leave `CARGO_TARGET_DIR` unset, so the worktree gets its own target. Run `df -h .` first and stop to report if less than
  20 GB is free.
- Two cargo commands on one target block each other: run one at a time. Other sessions run cargo in other checkouts; never
  stop a process you did not start.
- Prettier has no parser for `.rs`, so a prettier check here would prove nothing. The formatter check is `cargo fmt --check`.

**Known flake, not to be fixed here:** `golden_launch_flow`,
`a_deadline_that_fires_between_steps_ends_the_launch_and_a_tampered_recording_of_it_fails`. If it is the only failure of the
full run, run the full suite once more and report both runs.

**The shape of the new module** (names are fixed, bodies are yours):

```rust
// src/shared_flight.rs, declared in lib.rs as a private `mod shared_flight;`
pub(crate) struct SharedFlights<T> { /* Mutex<HashMap<String, Entry<T>>>; an Entry is the cell and its holder count */ }
impl<T> Default for SharedFlights<T>            // by hand: a derive would demand T: Default, which CloneOutcome is not
impl<T: Clone> SharedFlights<T> {
    pub(crate) async fn share<F, Fut>(&self, key: &str, run: F) -> T
    where F: FnOnce() -> Fut, Fut: Future<Output = T>;
}
impl<T> SharedFlights<T> { pub(crate) fn in_flight_keys(&self) -> Vec<String>; }
struct Holder<'a, T> { /* the table, the key, its own Arc of the cell */ }   // its Drop is the whole rule
```
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: One single-flight table whose every caller is a holder (WR-06)</name>
  <files>src-tauri/crates/gamelib-steambridge/src/shared_flight.rs, src-tauri/crates/gamelib-steambridge/src/lib.rs, src-tauri/crates/gamelib-steambridge/src/clone/flights.rs, src-tauri/crates/gamelib-steambridge/src/drm/setup.rs, src-tauri/crates/gamelib-steambridge/src/drm/valve_client.rs, src-tauri/crates/gamelib-steambridge/src/drm/component.rs</files>
  <read_first>
    - `STEAMBRIDGE/src/clone/flights.rs` (all)
    - `STEAMBRIDGE/src/drm/setup.rs` lines 40-50, 225-298, 928-962
    - `STEAMBRIDGE/src/drm/valve_client.rs` lines 34-50, 278-352, 835-842, 1045-1195
    - `STEAMBRIDGE/src/drm/component.rs` lines 41-60, 230-313, 870-880, 1027-1064
  </read_first>
  <behavior>
    Nothing sleeps and nothing depends on timing: box and pin each call, and poll it by hand with a small test-only `poll_once` helper (a `poll_fn` that answers the output or `None`). Put the helper in `shared_flight.rs` under `cfg(test)`, crate-visible.

    **One short test in each of the four modules**, written first, against today's code. Two calls of one key whose work never ends, each polled once. Drop the first: `in_flight_keys()` still lists the key. Drop the second: it is empty. Red today in all four: the key is gone after the first drop.

    **In `shared_flight.rs`:**
    - **The takeover is joined.** A leader whose work never ends; one follower that is polled and dropped again (the key stays); a second follower. Drop the leader. Poll the follower: it now runs its own work, two runs so far. A third caller stays pending and runs nothing. Release the follower's work: both get its answer, two runs in total, no key left. Red on today's mechanism: the third caller runs its own at once.
    - **A settled flight is over at once.** A leader and a follower are waiting. Release the work and poll only the leader: it answers and the key is gone. A new caller of the key starts its own work. Now poll the old follower: it gets the first answer, and the new flight's key is still listed after it left.
  </behavior>
  <action>
    **Order of work.** Create `shared_flight.rs` with only the poll helper, add the four short tests, and see all four fail. Then move today's mechanism from `clone/flights.rs` into the generic table unchanged, add its two tests, and see the takeover test fail there. Then fix the table and point the four modules at it.

    **The table.** `share` takes the map lock once: it finds the entry for the key or inserts a fresh one, adds one to its holder count, and takes a clone of the cell. Right after the lock is released, before any await, it builds the `Holder`, for every caller and not only the first. Then it awaits the cell's initialiser as today and answers a clone.

    **The holder's `Drop`.** Under the map lock, look the key up and go on only if the entry's cell is this holder's own (`Arc::ptr_eq`), so an old holder never touches a newer flight. Take one off the count. Remove the entry if the count is now zero or the cell has its answer. Lock poisoning is ignored as today. Say in the doc why the count is explicit (decision 2) and why an answered cell goes even while others still hold it (decision 3).

    **The four modules.** Each public type keeps its name, docs, `Default`, `new`, `in_flight_keys` and its `share` with today's visibility, and holds a `SharedFlights` of its own answer type. `share` and `in_flight_keys` delegate. `RunnerFlights` keeps its signer and its `Removals` untouched. Delete the four leader guards, the four cell aliases and the imports they leave unused.

    **Docs.** The last paragraph of `clone/flights.rs`'s module doc says the leader removes the entry; correct it to the new rule and point to `shared_flight`. In the new module's doc, say in one or two sentences why `flight.rs` is a different mechanism without this bug (decision 4).

    **Check the guard test.** The "settled flight" test is green from the start, so prove it can fail: once with the answered-cell condition taken out of `Drop`, once with the `ptr_eq` guard taken out. It must go red both times. Undo both with an edit and note the two failing lines in the SUMMARY.

    Commit as `fix(97.1): WR-06 keep a flight's key while any caller still holds it`.
  </action>
  <verify>
    <automated>bash -c 'set -o pipefail; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge --lib --test shutdown_clone --test shutdown_drm --test golden_clone --test golden_drm_setup --test golden_drm_component --test golden_drm_valve --test golden_overlay_prepare --no-fail-fast 2>&1 | grep -E "^test result|^error|FAILED|panicked"'</automated>
    <automated>test "$(grep -rl 'OnceCell' src-tauri/crates/gamelib-steambridge/src | grep -c .)" = 1 # files that hold a flight cell [HEAD=4 EXPECT==1 @0f2d9ed5bb]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge -- --check</automated>
  </verify>
  <done>One table holds the rule and all four modules use it. The four short tests and the takeover test pass and were seen red; the settled-flight test was seen red under both mutations. The existing flight and `Removals` tests pass unchanged, and no golden changed.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The log cut, the staged-file compare and the single read (IN-01, IN-02, IN-03)</name>
  <files>src-tauri/crates/gamelib-steambridge/src/drm/stage_log.rs, src-tauri/crates/gamelib-steambridge/src/drm/stage.rs, src-tauri/crates/gamelib-steambridge/src/drm/restore_originals.rs</files>
  <read_first>
    - `STEAMBRIDGE/src/drm/stage_log.rs` lines 192-225 and 340-356
    - `STEAMBRIDGE/src/prod.rs` lines 1137-1143 (the launch's wine log already backs off this way)
    - `STEAMBRIDGE/src/drm/stage.rs` lines 160-182, 316-350, 818-833
    - `STEAMBRIDGE/src/drm/restore_originals.rs` lines 15-32, 168-190, 378-423, 560-615
  </read_first>
  <behavior>
    - **IN-01.** Measure the length of the first line by opening a log with a large cap. Then for each cap from that length up to eight bytes more, open a log and write a text of two-, three- and four-byte characters longer than the room. The file must be valid UTF-8, end with the truncation line, and hold at most the cap before it. Red today for the caps that fall inside a character.
    - **IN-02.** `same_content` of two missing files is false; of one missing file, false either way round; of two equal files, true; of two different files, false. Write the helper with today's expression first: only the two-missing row is red.
    - **IN-03.** No failing test (decision 5). `sha1_hex` of `abc` is `a9993e364706816aba3e25717850c26c9cd0d89d`, and of no bytes `da39a3ee5e6b4b0d3255bfef95601890afd80709`.
  </behavior>
  <action>
    Three commits, in this order, each with its own test.

    **IN-01, `stage_log.rs`.** In `StageWineLog::write`, limit the room to the text's length, then step it back while it is not a character boundary of `text`. Use the loop from `prod.rs`: `floor_char_boundary` is newer than this crate's Rust 1.89. The marker, the counting and the end of the log stay as they are. Add the boundary to the method's doc. Commit as `fix(97.1): IN-01 cut a capped stage log at a character boundary`.

    **IN-02, `stage.rs`.** Move the hash comparison of the stage loop into a private `same_content(a, b)` that is true only when both hashes were read and match. The size check before it stays, so files of another size are still not hashed. When neither file can be read, the loop now goes on to the write, which fails with its existing words. Commit as `fix(97.1): IN-02 never take two unreadable files for equal`.

    **IN-03, `restore_originals.rs`.** In `restore_one`, read the staged file once, then hash those bytes, compare, run the shim-marker check on them and write them. Every refusal text stays, in today's order: unreadable, wrong sha1, shim markers, then the backup checks. Replace the streaming file hash with `sha1_hex(&[u8])`, keep the lowercasing where it is, and drop the reader import. The two existing tests that hash the staged file by path hash the same literal bytes instead. The function's doc says the bytes that were hashed are the bytes that are written, and why: the staging tree is inside the bottle, where another process can change it. Commit as `fix(97.1): IN-03 hash the bytes the restored backup is written from`.

    Then run the whole-crate checks below once, over all four commits.
  </action>
  <verify>
    <automated>bash -c 'set -o pipefail; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge --lib --test golden_drm_stage --test golden_drm_restore --test drm_log_contract --test drm_log_hygiene --no-fail-fast 2>&1 | grep -E "^test result|^error|FAILED|panicked"'</automated>
    <automated>test "$(grep -c 'sha1_hex(&bytes)' src-tauri/crates/gamelib-steambridge/src/drm/restore_originals.rs)" = 1 # [HEAD=0 EXPECT==1 @0f2d9ed5bb]</automated>
    <automated>bash -c 'set -o pipefail; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge --no-fail-fast 2>&1 | grep -E "^test result|^error|FAILED|panicked"'</automated>
    <automated>bash -c 'set -o pipefail; cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge --all-targets --no-deps -- -D warnings 2>&1 | tail -20'</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge -- --check</automated>
  </verify>
  <done>Three commits, one per finding. The IN-01 and IN-02 tests pass and were seen red. `restore_one` reads the staged file once and answers as before. The full crate suite, clippy and the format check are clean.</done>
</task>

</tasks>

<threat_model>
ASVS level 1; block on high.

## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| caller -> shared flight | Any caller can be dropped at any await, so the table must stay right without it. |
| bottle -> GameLib | Windows processes in the bottle can write the staging tree while GameLib reads it. |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-nxh-01 | Tampering | two concurrent builds of one runner, Valve client or component directory | medium | mitigate | Task 1: every caller holds the entry, so a third call joins the takeover |
| T-nxh-02 | Denial of service | a flight entry that is never removed | low | mitigate | Task 1: the count changes under the map lock only; the short tests assert an empty table after the last holder |
| T-nxh-03 | Tampering | a staged original swapped between its hash and its use as the backup | medium | mitigate | Task 2: one read, and those bytes are hashed, checked and written |
| T-nxh-04 | Tampering | an unreadable staged file taken for current | low | mitigate | Task 2: two read hashes that match, or the file is written again |
| T-nxh-05 | Denial of service | a huge file planted in the staging tree is read into memory before its hash is refused | low | accept | needs a process already running as the user, in the moments a restore runs; the matching case is read whole today |
| T-nxh-SC | Tampering | npm/pip/cargo installs | low | accept | no package is added |
</threat_model>

<verification>
- `git log --oneline` shows four new commits, in the order WR-06, IN-01, IN-02, IN-03, and `git status --short` shows no
  other change to a tracked file.
- The full crate suite passes in the worktree, with no golden recording changed.
- `graphify-out` is gitignored and absent from a worktree, so `graphify update .` is for the orchestrator after the merge.
</verification>

<success_criteria>
- Each finding has its own commit. WR-06, IN-01 and IN-02 each have a test that was seen failing without the fix; the SUMMARY
  says why IN-03 has none.
- One single-flight table is left where there were four, and no public item of the four modules changed.
- The full `gamelib-steambridge` suite, `cargo fmt --check` and clippy are clean.
</success_criteria>

<output>
Create `.planning/quick/261223-nxh-fix-97-1-review-findings-wr-06-in-01-in-/261223-nxh-SUMMARY.md` when done, with the four
commit hashes and the red run of each test. Do not commit it.
</output>

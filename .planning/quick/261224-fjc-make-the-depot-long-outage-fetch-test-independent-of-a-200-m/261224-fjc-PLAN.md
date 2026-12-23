---
phase: quick-261224-fjc
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-depot/tests/fetch.rs
  - src-tauri/crates/gamelib-depot/src/fetch.rs
autonomous: true
requirements:
  - TODO-2026-12-19-depot-long-outage-fetch-test-flakes-under-load

must_haves:
  truths:
    - "Both tests that use with_outage_quiet pass when every connection to the fake host stalls 250 ms, a stall that fails both of them today"
    - "a_long_outage_after_fetching_began_demotes_no_host fails when the outage rule is disabled"
    - "errors_before_any_success_still_demote_a_dead_host_after_a_late_start fails when the outage clock starts at construction"
    - "Every assertion in both tests is unchanged, and there is no retry loop"
    - "No production code changes: only one doc comment in src/fetch.rs"
  artifacts:
    - path: src-tauri/crates/gamelib-depot/tests/fetch.rs
      provides: "OUTAGE_QUIET (600 s) and skip_past_the_quiet_window(), used by both outage-window tests"
  key_links:
    - from: src-tauri/crates/gamelib-depot/tests/fetch.rs
      to: src-tauri/crates/gamelib-depot/src/fetch.rs
      via: "the outage rule reads tokio::time::Instant, so a tokio clock jump moves it"
---

<objective>
Make the two outage-window tests in the depot fetch suite independent of how fast a fetch runs.

Purpose: `a_long_outage_after_fetching_began_demotes_no_host` failed once under load (`left: 0, right: 1`).
Output: two reworked tests, one constant and one helper in `tests/fetch.rs`; one doc comment in `src/fetch.rs`.
</objective>

<cause>
Proven while planning, in a throwaway copy of the crate. Do not re-investigate.

- `Fetcher::run` sets `last_success` when the first fetch starts. A transport error counts as an outage, and is
  not recorded, once `last_success.elapsed() >= outage_quiet`. With one attempt and a 200 ms window, a first
  fetch of 200 ms or more therefore records 0 attempts. No other path gives 0 attempts and a `Failed` error here.
- With the fake host stalled 250 ms per connection, the test fails with exactly the todo's `left: 0, right: 1`.
- `errors_before_any_success_still_demote_a_dead_host_after_a_late_start` (the only other user of
  `with_outage_quiet`) is weaker still: all three attempts must finish inside 200 ms. The same stall gives
  `left: 0, right: 3`.
- CPU load alone did not reproduce it (60 runs of the old tests with 60 burners on 30 cores, 0 failures). The
  stall is the evidence that counts; the load run is only a backstop.

The fix: the rule uses `tokio::time::Instant`, and `test-util` is already a dev-dependency, so the test can jump
the tokio clock. Do NOT use `#[tokio::test(start_paused = true)]` or leave the clock paused during a fetch: with
real sockets the frozen clock auto-advances to the 15 s attempt timeout while the socket is pending, and the first
fetch then always looks like an outage (tried: `left: 0, right: 1` on an idle machine). No production seam is needed.
</cause>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
</execution_context>

<context>
@src-tauri/crates/gamelib-depot/tests/fetch.rs (lines 412-435 and 550-611 only)
@src-tauri/crates/gamelib-depot/src/fetch.rs (lines 580-600 and 786-793 only)

Build prep: none beyond a private target directory. `gamelib-depot` is Tauri-free, so no sidecar or vite build is
needed. Every command below sets `CARGO_TARGET_DIR=/tmp/gamelib-fjc-target`; shell variables do not persist
between calls, so set it again in any extra cargo command. Delete that directory when done.

Do not touch `.planning/`, `STATE.md`, `ROADMAP.md` or `.github/`, and do not push. The orchestrator closes the todo.
</context>

<tasks>

<task type="tracer">
  <name>Task 1: Jump the tokio clock past a 10-minute quiet window in both outage-window tests</name>
  <files>src-tauri/crates/gamelib-depot/tests/fetch.rs, src-tauri/crates/gamelib-depot/src/fetch.rs</files>
  <read_first>The two files at the line ranges named in the context block.</read_first>
  <behavior>
    - Long outage: first fetch records 1 attempt however slow it is; after the clock jump the second fetch leaves it at 1.
    - Late start: the clock jumps before the first fetch; its 3 attempts are all recorded (attempts 3, consecutive_failures 3).
  </behavior>
  <action>
In tests/fetch.rs, directly after `dropping_addr`, add:

1. A constant `OUTAGE_QUIET: Duration` of 600 seconds. Its doc comment says why: the fetches in these tests make
at most three attempts, each bounded at 15 s, so no slow machine can turn a fetch into an outage.

2. An async helper `skip_past_the_quiet_window()` that calls `tokio::time::pause()`, awaits
`tokio::time::advance` by `OUTAGE_QUIET` plus one second, then calls `tokio::time::resume()`. The jump survives
the resume. Its doc comment says that the outage rule reads the tokio clock, and that the clock is frozen only for
the jump because a frozen clock auto-advances to the attempt timeout while a real socket is still pending.

In both `errors_before_any_success_still_demote_a_dead_host_after_a_late_start` and
`a_long_outage_after_fetching_began_demotes_no_host`, pass `OUTAGE_QUIET` to `with_outage_quiet` and replace the
300 ms sleep with a call to the helper. Change nothing else in them: keep the attempt budgets, the 15 s attempt
timeout, the backoff, the zero transient budget and every assertion as they are.

Correct two comments the change makes false. In the `dropping_addr` doc comment, drop the sentence part about
200-300 ms outage windows and the three stale fetch.rs line numbers; keep the fact that a closed port takes about
a second to refuse on Windows, and that the tests needing fast transport errors use this host for that reason. In
src/fetch.rs, the doc comment on `with_outage_quiet` says tests keep real-time runs short; make it say that tests
move the tokio clock past it. No other edit in src/fetch.rs.

Leave `outage_exhaustion_reports_the_real_attempt_count` for Task 1b.

Run `cargo fmt -p gamelib-depot`, then commit the two files before running the verify command, which restores them
with git checkout. If the verify fails, fix and amend.
  </action>
  <verify>
    <automated>bash -c '
cd "$(git rev-parse --show-toplevel)/src-tauri" && export CARGO_TARGET_DIR=/tmp/gamelib-fjc-target || exit 1
S=crates/gamelib-depot/src/fetch.rs; T=crates/gamelib-depot/tests/fetch.rs; git diff --quiet -- $S $T || exit 1
two() { cargo test -p gamelib-depot --test fetch -- a_long_outage_after errors_before_any_success 2>&1 | grep -E "^test |left:|^error(\[|:)"; }
perl -pi -e "s/(?=drop\(conn\);)/std::thread::sleep(Duration::from_millis(250)); /" $T; git diff --quiet -- $T && exit 1; echo "== stall 250 ms: both ok"; two; git checkout -q -- $T
perl -pi -e "s/let in_outage = is_transient/let in_outage = false && is_transient/" $S; git diff --quiet -- $S && exit 1; echo "== rule off: a_long fails, left 2"; two; git checkout -q -- $S
perl -pi -e "s/last_success: Mutex::new\(None\)/last_success: Mutex::new(Some(Instant::now()))/" $S; git diff --quiet -- $S && exit 1; echo "== clock from construction: errors_before fails, left 0"; two; git checkout -q -- $S
git diff --exit-code -- $S $T && echo RESTORED'</automated>
  </verify>
  <done>
Read the three blocks of output; the command's exit status alone does not judge them. Stall: 2 passed. Rule off:
only a_long_outage fails, with left 2. Clock from construction: only errors_before fails, with left 0. The last
line is RESTORED. The commit holds only the two named files, and its diff changes no assertion.
  </done>
</task>

<task type="auto">
  <name>Task 1b (added by the orchestrator): the attempt-count test stops depending on 300 ms</name>
  <files>src-tauri/crates/gamelib-depot/tests/fetch.rs</files>
  <read_first>`outage_exhaustion_reports_the_real_attempt_count` and `dropping_addr` in tests/fetch.rs; src/fetch.rs around lines 495-640.</read_first>
  <action>
The test needs more than 3 attempts inside a 300 ms transient budget; a 250 ms stall makes it report 3. End the budget by an event
instead. Give the test its own dropping host that counts connections and, on the fifth, moves the tokio clock past the budget (pause,
advance, resume) before it drops that connection. Use a transient budget of 60 s, jump 61 s, and give each attempt a timeout well above
the jump (600 s) so the jump cannot expire the attempt in flight. Share the clock jump with the Task 1 helper by giving it a duration.
Keep the attempt budget of 3, the backoff and every assertion. If this approach does not hold when tried, stop and report why; do not
fall back to a longer real-time window. Commit separately as a second commit.
  </action>
  <verify>
With the 250 ms stall of Task 1 put into this test's own host, the test passes. With src/fetch.rs changed so the message carries the
configured budget instead of the real count, it fails. Restore both; `git diff --exit-code` is clean. Task 2's load loop then runs all
three tests (expect `ok. 3 passed`; add `outage_exhaustion_reports` to its filters).
  </verify>
  <done>The test passes under the stall, fails under the mutation, and no assertion changed.</done>
</task>

<task type="auto">
  <name>Task 2: Repeat under load, then the crate gates</name>
  <files>none (checks only)</files>
  <action>
Run the first verify command: 100 repeats of both tests with two CPU burners per core. It starts and stops its own
burners; kill no `yes` process it did not start, since other agents may be running theirs. Then run the second:
fmt, the crate suite once, and clippy on the toolchain CI pins (1.99.1). Run the two commands one after the other,
not together: the suite has other timing-sensitive tests, which this item does not cover. Both took about a minute in
total when tried, so there is nothing to gain from overlapping them.

Prettier has no parser for `.rs`, so its check is left out here on purpose.

If a test other than the two in this item fails, rerun it alone once and report it; do not fix it here.
Finish with `rm -rf /tmp/gamelib-fjc-target`.
  </action>
  <verify>
    <automated>bash -c '
cd "$(git rev-parse --show-toplevel)/src-tauri" && export CARGO_TARGET_DIR=/tmp/gamelib-fjc-target || exit 1
BIN=$(cargo test -p gamelib-depot --test fetch --no-run 2>&1 | sed -n "s/.*Executable.*(\(.*\))/\1/p"); test -x "$BIN" || exit 1
P=(); trap "kill \${P[*]} 2>/dev/null" EXIT; for _ in $(seq $(( $(getconf _NPROCESSORS_ONLN) * 2 ))); do yes >/dev/null & P+=($!); done
F=0; for _ in $(seq 100); do OUT=$("$BIN" a_long_outage_after errors_before_any_success 2>&1); echo "$OUT" | grep -q "ok. 2 passed" || { F=$((F+1)); echo "$OUT" | grep -E "panicked|left:|right:"; }; done
echo "loaded runs=100 failed=$F"; test $F -eq 0'</automated>
    <automated>bash -o pipefail -c '
cd "$(git rev-parse --show-toplevel)/src-tauri" && export CARGO_TARGET_DIR=/tmp/gamelib-fjc-target || exit 1
cargo fmt -p gamelib-depot -- --check || exit 1
cargo test -p gamelib-depot --no-fail-fast 2>&1 | grep -E "FAILED|panicked|left:|right:|^test result|^error"; R=${PIPESTATUS[0]}
cargo +1.99.1 clippy -p gamelib-depot --all-targets -- -D warnings 2>&1 | tail -20 || exit 1
exit $R'</automated>
  </verify>
  <done>100 loaded runs with 0 failures; the crate suite passes; fmt and clippy are clean; the working tree has no changes.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

None crossed: test code and one doc comment. No new input, dependency, network target or production path.

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-fjc-01 | Tampering | src/fetch.rs outage rule | low | mitigate | The mutations are applied after the commit and restored by git checkout; Task 1 ends on `git diff --exit-code` |
</threat_model>

<verification>
Both automated blocks of Task 2 pass, and the three blocks of Task 1 read as its done criteria say.
</verification>

<success_criteria>
- Neither outage-window test depends on a fetch finishing within a real-time window shorter than its own timeouts.
- Each test still fails when the behaviour it guards is removed.
- `git show --stat HEAD` lists only the two files in files_modified.
</success_criteria>

<output>
Report the commit hash and the verify output in the final message. The orchestrator writes the planning records.
</output>

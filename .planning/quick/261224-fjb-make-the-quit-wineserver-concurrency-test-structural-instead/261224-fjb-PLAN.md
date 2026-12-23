---
phase: quick-261224-fjb
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/src/steambridge_dispatch.rs
autonomous: true
requirements:
  - TODO-2026-12-17-steambridge-quit-wineserver-test-intermittent

must_haves:
  truths:
    - 'The concurrency test passes only if each stand-in wineserver was still running after the other had started'
    - 'With the kills run one after the other, the concurrency test fails'
    - 'The bound test passes only if the call returned at the bound it was handed, not when its child ended'
    - 'With the bound ignored, the bound test fails'
    - 'Neither test compares an elapsed time with a limit'
    - 'Production code is unchanged'
  artifacts:
    - path: src-tauri/src/steambridge_dispatch.rs
      provides: 'the two rewritten tests and their shared stand-in script helper, all in mod session_tests'
  key_links:
    - from: src-tauri/src/steambridge_dispatch.rs
      to: src-tauri/crates/gamelib-proc/src/spawn.rs
      via: 'ShellQuitWineserver.kill_all calls run_exit_helpers, which enforces the bound and ends the stand-in group'
---

<objective>
Rewrite two tests in `src-tauri/src/steambridge_dispatch.rs` so they prove an order of events instead of reading a clock:

- `steambridge_quit_wineserver_runs_every_bottle_at_once` (line 4781)
- `steambridge_quit_wineserver_stays_inside_its_bound` (line 4802)

Purpose: the first failed 1 of 4 shell suite runs on 2026-12-17 although the kills did run at once.
Output: one commit that changes test code in one file. Production code does not change.
</objective>

<context>
@src-tauri/src/steambridge_dispatch.rs (lines 1589-1626, 4611-4648 and 4778-4850 only)
@src-tauri/crates/gamelib-proc/src/spawn.rs (lines 109-228 only)

**Facts the tests rest on**

- `kill_all` counts every `Exited(_)`, whatever the exit code. A stand-in that gives up and exits 1 inside the bound still
  counts as run, so the count alone does not prove the two met. The `.met` marker below does.
- A command that could not be started also answers 0, the same as an overrun.
- `run_exit_helpers` ends an overrunning stand-in with its whole process group, so a normal run leaves no orphan. The script's
  own give-up covers the case where the test process itself is killed.
- Do not assert that a stand-in started inside a 400 ms bound. Under load it may be ended before its first line runs.

**The stand-in script**, shared by both tests. `MINE` and `THEIRS` are paths under the test's `FakeHome`:

```sh
: > 'MINE'
i=0
while [ ! -e 'THEIRS' ]; do
  i=$((i+1)); [ "$i" -gt 600 ] && exit 1
  sleep 0.05
done
: > 'MINE.met'
```

It gives up after at least 30 s, which must stay longer than the 20 s hang guard.

**Worktree setup, once.** `tauri-build` needs the git-ignored `build/` tree (renderer, locales, `bin/`) and
`src-tauri/binaries/gamelib-sidecar-*`. Clone both from the main checkout; no pnpm step is needed:

```bash
MAIN="$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")"
[ "$MAIN" = "$PWD" ] || { mkdir -p build src-tauri/binaries; cp -Rcn "$MAIN/build/." build/; cp -cn "$MAIN"/src-tauri/binaries/gamelib-sidecar-* src-tauri/binaries/; }
```

Run every command from the worktree root. Each one sets `CARGO_TARGET_DIR="$PWD/src-tauri/target"`, so no other checkout's
binary can be run by mistake.

**Load.** Measured on this Mac while planning (30 cores), with a script pair like the one above: 150 busy loops did not slow a
script's start (median 9 ms). 90 loops that keep starting processes did (median 37 ms, worst 121 ms). The load loop in Task 2
therefore starts processes.
</context>

<tasks>

<task type="auto">
  <name>Task 1: Prove both claims by order of events</name>
  <files>src-tauri/src/steambridge_dispatch.rs</files>
  <read_first>The two context ranges above. The tests live in `mod session_tests`, next to `script` and `quit_kill`.</read_first>
  <precondition>The worktree setup above has run and `git status --short` shows nothing new from it.</precondition>
  <action>
Before editing, run Task 2's load loop once on the old tests and note how many of the 50 runs failed and on which assertion. This is a baseline only. If none fail, report that; do not claim a reproduction.

In `mod session_tests`, beside `quit_kill` and under the same unix cfg, add:
- a small helper that returns the stand-in script body from the context section for a `mine` and a `theirs` path;
- a 20 s hang guard constant. Its comment says that no assertion depends on it, that a passing run returns as soon as the markers exist, and that it only limits how long a broken implementation takes to fail.

Rewrite `steambridge_quit_wineserver_runs_every_bottle_at_once`. Give two stand-ins each other's start marker to wait for, and pass both to one `kill_all` call with the hang guard. Assert that the count is 2 and that both `.met` markers exist. Drop the timing. The doc comment says why this is proof: each script finishes only after it has seen the other start, so run one after the other the first can never finish.

Rewrite `steambridge_quit_wineserver_stays_inside_its_bound` with one stand-in that waits for a `release` file, and run that same kill twice (`QuitKill` is `Clone`), so only the bound differs:
1. On a thread, call `kill_all` with the hang guard. Wait until the start marker exists or that thread has finished, sleeping 10 ms per turn.
2. On the test's own thread, call `kill_all` with a 400 ms bound.
3. When that returns, write `release`, then join the first thread. Do both before any assertion, so a failure leaves nothing waiting.
4. Assert that the 400 ms call answered 0, the long call answered 1, and the `.met` marker exists.

The doc comment says what this proves: the short call came back while the same stand-in was still waiting under a longer bound, so the bound it was handed ended it, not the child's own end. The long call's 1 also shows that the short call's 0 is not a failed start. Add that how tightly a call keeps to its bound is measured where the deadline is enforced, by `an_overrunning_exit_helper_is_ended_with_its_group_inside_the_bound` in gamelib-proc.

Keep both test names. Add no retry. Change nothing outside `mod session_tests`. Commit this file alone as `test(261224-fjb): prove the quit wineserver kills overlap by order, not by time`.
  </action>
  <verify>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="$PWD/src-tauri/target"; cargo test --manifest-path src-tauri/Cargo.toml --bin gamelib-shell steambridge_quit_wineserver 2>&1 | grep -E "^test |^test result|panicked|^error" | tail -20'</automated>
    <automated>bash -c 'F=src-tauri/src/steambridge_dispatch.rs; test "$(sed -n "/fn steambridge_quit_wineserver_runs_every_bottle_at_once/,/fn steambridge_quit_wineserver_is_installed_in_the_session_context/p" $F | grep -c "elapsed()")" = 0' # [HEAD=2 EXPECT==0]</automated>
    <automated>bash -c 'C=$(git log -1 --format=%H --fixed-strings --grep="test(261224-fjb): prove the quit wineserver"); test -n "$C" || exit 2; N=$(git diff --name-only "$C^" "$C") || exit 2; D=$(git diff -U0 "$C^" "$C") || exit 2; test "$N" = src-tauri/src/steambridge_dispatch.rs && sed -n "s/^@@ -\([0-9]*\).*/\1/p" <<<"$D" | awk "\$1 < 4516 { bad = 1 } END { exit bad }"' # every hunk is inside mod session_tests</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-shell -- --check</automated>
  </verify>
  <done>All `steambridge_quit_wineserver*` tests pass, neither rewritten test reads a clock, and one commit touches only `mod session_tests`. No prettier check: prettier has no parser for `.rs` files.</done>
</task>

<task type="auto">
  <name>Task 2: Show that the tests catch the defects, then that they hold under load</name>
  <files>src-tauri/src/steambridge_dispatch.rs (temporary edits, all undone)</files>
  <precondition>Task 1 is committed and the working tree is clean.</precondition>
  <action>
Mutation check. Make each edit below in the production `ShellQuitWineserver::kill_all`, run the two rewritten tests, note the result, then undo it with `git restore src-tauri/src/steambridge_dispatch.rs` before the next one. Never commit an edit.

| Edit | Must fail |
|---|---|
| A. One `run_exit_helpers` call per command, one after the other, each with `bound` | `runs_every_bottle_at_once` |
| B. A fixed 5 s in place of `bound` | `stays_inside_its_bound` (the long call answers 0) |
| C. A fixed 60 s in place of `bound` | `stays_inside_its_bound` (the short call answers 1) |

A takes about 20 s and C about 35 s. If a named test passes under its edit, the test is wrong: go back to Task 1.

Then run the load loop below. It must report 0 failed of 50. On any failure, read the panic and fix the cause. Do not raise a bound and do not retry.

Last, run the shell suite and clippy at the same time as two background commands, after the load loop has ended. If a test outside this change fails, run it alone, report it with its panic line and leave it.
  </action>
  <verify>
    <automated>git diff --quiet HEAD -- src-tauri/src/steambridge_dispatch.rs</automated>
    <automated>bash -c 'export CARGO_TARGET_DIR="$PWD/src-tauri/target"; B=$(cargo test --manifest-path src-tauri/Cargo.toml --bin gamelib-shell --no-run 2>&1 | sed -n "s/.*Executable.*(\(.*\))/\1/p"); case "$B" in /*) ;; *) B="$PWD/$B" ;; esac; test -x "$B" || exit 2; L=$(mktemp); trap "kill \$(jobs -p) 2>/dev/null" EXIT; for i in $(seq $(( $(getconf _NPROCESSORS_ONLN) * 2 ))); do ( end=$((SECONDS + 300)); while [ $SECONDS -lt $end ]; do /usr/bin/true; done ) & done; bad=0; for i in $(seq 50); do "$B" steambridge_quit_wineserver_runs_every_bottle_at_once steambridge_quit_wineserver_stays_inside_its_bound >"$L" 2>&1 && grep -q "2 passed" "$L" || { bad=$((bad + 1)); grep -E -A2 "panicked" "$L"; }; done; echo "$bad failed of 50"; test $bad = 0'</automated>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="$PWD/src-tauri/target"; cargo test --manifest-path src-tauri/Cargo.toml --bin gamelib-shell --no-fail-fast 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40'</automated>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="$PWD/src-tauri/target"; cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-shell --all-targets --no-deps -- -D warnings 2>&1 | grep -E "^(warning|error)|-->|Finished" | tail -20'</automated>
    <automated>bash -c '! pgrep -f "steambridge-quit-[pb]"' # no stand-in is left running</automated>
  </verify>
  <done>Edits A, B and C each fail the named test and are undone. The load loop reports 0 failed of 50, the shell suite and clippy are green, no stand-in is left, and the tree equals Task 1's commit.</done>
</task>

</tasks>

<threat_model>
Trust boundary: none. Test code only; the stand-ins read and write inside the test's own `FakeHome`.

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|---|---|---|---|---|---|
| T-fjb-01 | Tampering | a mutation edit left in `kill_all` | medium | mitigate | Task 1 commits first; Task 2 undoes each edit and ends on `git diff --quiet HEAD` |
| T-fjb-02 | Denial of Service | a stand-in outliving its test | low | mitigate | the group is ended at the bound, the script gives up by itself, and Task 2 ends with a `pgrep` check |
| T-fjb-SC | Tampering | npm/pip/cargo installs | low | accept | nothing is installed |
</threat_model>

<verification>
The proof is edits A to C failing. The load loop and the suite run show that the correct code still passes.
</verification>

<success_criteria>
- Both tests assert an order of events, with no elapsed-time limit and no retry.
- Edits A, B and C are each caught.
- 0 of 50 runs fail under load, and one full shell suite run is green.
- One commit, one file, test code only.
</success_criteria>

<output>
Do not touch `.planning/` or `.github/`, and do not push. Return in the final message: the commit, the baseline failures out of 50, the result of each edit, the load loop count, and the suite and clippy summary lines. The orchestrator writes the summary and closes the todo.
</output>

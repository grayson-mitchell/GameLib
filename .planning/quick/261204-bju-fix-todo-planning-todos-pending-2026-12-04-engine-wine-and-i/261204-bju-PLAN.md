---
phase: quick-261204-bju
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-info-cli/Cargo.toml
  - src-tauri/crates/gamelib-info-cli/src/lib.rs
  - src-tauri/crates/gamelib-info-cli/src/main.rs
  - src-tauri/crates/gamelib-engine-cli/Cargo.toml
  - src-tauri/crates/gamelib-engine-cli/src/lib.rs
  - src-tauri/crates/gamelib-engine-cli/src/main.rs
  - src-tauri/crates/gamelib-wine-cli/Cargo.toml
  - src-tauri/crates/gamelib-wine-cli/src/lib.rs
  - src-tauri/crates/gamelib-wine-cli/src/main.rs
  - src-tauri/crates/gamelib-wine/Cargo.toml
  - src-tauri/Cargo.lock
  - .planning/todos/pending/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md
  - .planning/todos/completed/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md
files_deleted:
  - .planning/todos/pending/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md
autonomous: true
requirements: ["quick:261204-bju"]

must_haves:
  truths:
    - "`cargo build -p gamelib-info-cli --locked`, `cargo build -p gamelib-engine-cli --locked` and `cargo build -p gamelib-wine-cli --locked`, each run alone, pass with no warnings, and none of the three CLIs' normal dependencies carries a `features` key. `cargo tree -p <cli> -e normal,build,features` shows 0 `feature \"testing\"` lines for each (1, 3 and 1 at HEAD d824a0ace)."
    - "`cargo tree --workspace -e normal,build,features --locked` shows 0 `feature \"testing\"` lines (5 at HEAD d824a0ace: gamelib-engine 3, gamelib-info 1, gamelib-wine 1). So `cargo build --workspace` no longer compiles gamelib-engine's, gamelib-wine's or gamelib-info's test doubles into the crates the shell links."
    - "`--replay` is each CLI's own opt-in `replay` feature. A default build refuses `--replay` with exit 2 and a message naming `--features replay`, before any op runs, so a run meant to replay never reaches the live network. A `--features replay` build reads the case as before. `cargo test -p <cli>` turns the feature on through the package's dev-dependency on itself, so cli.rs's replay tests still run: info-cli 21 unit and 11 cli, engine-cli 8, wine-cli 5, all passing."
    - "Neither library's `Replay` is ungated: gamelib-info http.rs keeps its 2 test cfg lines and gamelib-engine fetch.rs its 3. No library `.rs` file and no CLI `tests/` file is edited."
    - "engine-cli's and wine-cli's `--now-ms` clock is a private `FixedClock(u64)` on the public `gamelib_core::clock::Clock`, the same shape info-cli already has at main.rs:62-69. No CLI source line outside a comment imports a library test module."
    - "No regression on this Windows host. clippy 1.99.1 gives 0 warnings for each CLI both with and without `--all-targets`, and rustfmt is clean. gamelib-wine prints 14 `test result: ok` lines and no FAILED line. cargoFeatures.test.ts gives 12 passed. Cargo.lock differs from the base only by 3 added self-dependency lines."
    - "The todo is in `.planning/todos/completed/` with `## Resolution (2026-12-04)`. The Resolution records the Replay decision and the rejected options, and corrects the todo's premise: engine-cli and wine-cli also used gamelib-engine's gated `Replay`. `pnpm -s planning-gates` prints 12/12."
  artifacts:
    - path: "src-tauri/crates/gamelib-info-cli/Cargo.toml"
      provides: "a featureless gamelib-info dependency, the CLI's own `replay` feature and the self dev-dependency that turns it on under `cargo test`"
      contains: "replay = [\"gamelib-info/testing\"]"
    - path: "src-tauri/crates/gamelib-info-cli/src/lib.rs"
      provides: "the doc-only library target that makes the self dev-dependency valid"
      contains: "dev-dependency"
    - path: "src-tauri/crates/gamelib-engine-cli/src/main.rs"
      provides: "the CLI's own FixedClock and the replay-feature-gated `--replay`"
      contains: "impl Clock for FixedClock"
    - path: "src-tauri/crates/gamelib-wine-cli/src/main.rs"
      provides: "the CLI's own FixedClock and the replay-feature-gated `--replay`"
      contains: "impl Clock for FixedClock"
    - path: ".planning/todos/completed/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (2026-12-04)"
  key_links:
    - from: "src-tauri/crates/gamelib-*-cli/Cargo.toml [dev-dependencies]"
      to: "the same package's `replay` feature"
      via: "`<cli> = { path = \".\", features = [\"replay\"] }`, valid only because src/lib.rs exists. Cargo resolver 2 activates it for `cargo test` and never for `cargo build`."
      pattern: "path = \"\\.\", features = \\[\"replay\"\\]"
    - from: "src-tauri/crates/gamelib-*-cli/src/main.rs run_op"
      to: "gamelib_info::http::Replay / gamelib_engine::fetch::Replay"
      via: "`#[cfg(feature = \"replay\")]` on the import, the case load, the Http/Fetch swap and the finish check. `#[cfg(not(feature = \"replay\"))]` refuses the flag."
      pattern: "cfg\\(not\\(feature = \"replay\"\\)\\)"
---

<objective>
Fix the todo `.planning/todos/pending/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md`, filed by quick
261204-9n8. gamelib-engine-cli, gamelib-wine-cli and gamelib-info-cli each enable a library's `testing` feature on a
normal dependency. So any multi-package build that includes one of them (`cargo build --workspace`) unifies that
feature into every crate linking the library, the shell included. Drop the feature from every CLI normal dependency.
Each CLI must build with `cargo build -p <cli>` run alone.

**The todo's premise, corrected (measured at planning, HEAD d824a0ace).** The todo names only `FixedClock` for
engine-cli and wine-cli. Both also use gamelib-engine's `Replay` behind `--replay`: the import is at
engine-cli main.rs:25 and wine-cli main.rs:26, and the item is gated at fetch.rs:1034-1039. With only the `features`
keys dropped, the solo build of each fails with 5 errors:
- E0432 on the `Replay` import;
- E0432 on the test-module clock import;
- 3 follow-on E0277 errors.

info-cli fails with 1 error: E0432 on `gamelib_info::http::Replay` at main.rs:45:32. So the Replay decision the todo
asks for on info-cli applies to all three CLIs. wine-cli uses nothing from gamelib-wine's own test feature. That feature
only forwards to gamelib-engine's, so wine-cli drops it outright.

**Decision: move `--replay` out of the default build into a CLI-local opt-in `replay` feature.** `Replay` is not made
a non-test public item. The reasoning, recorded per the orchestrator's instruction:
- Ungating `Replay` was rejected. It would put a recorded-case fake `Http` (http.rs:298-749) and a fake `Fetch`
  (fetch.rs:1038-1586) into every build of the libraries the shell links. gamelib-engine's `url` dependency would also
  stop being optional. That puts a test double on the shipped surface, which is what the item exists to stop.
  (261204-9n8 ungated `inject_reading`, but that is a one-method seam on a production type.)
- Deleting `--replay` from the CLIs was rejected. It drops a working operator mode and the 7 cli.rs tests that
  exercise it: info-cli 2, engine-cli 3, wine-cli 2.
- Gating the replay tests on the feature and adding `--features` to rust-test.yml:143 was rejected. It touches CI,
  README.md:206 and the rustTestWorkflow pins, and a plain local `cargo test -p <cli>` would silently skip the tests.
- Chosen: a `replay` feature on each CLI (`replay` -> the library's `testing`). It is off in `cargo build`. It is on in
  `cargo test` through the package's dev-dependency on itself, the self-dev-dependency pattern the libraries already
  use for `testing` and gamelib-launch uses for `harness`.
  - Cargo ignores a dependency on a package with no library target, with a warning, so each CLI gets a doc-only
    `src/lib.rs`.
  - A default build refuses `--replay` with exit 2 rather than ignoring it.
  - No test file, CI file or library `.rs` file changes. This is the least churn that keeps the test doubles off the
    shipped surface.
- Reversibility: reversible. Dropping the feature and the self dev-dependency restores today's shape.

Pre-validated at planning in a hook-free scratch worktree of d824a0ace, since removed:
- the solo builds of all three CLIs: no warnings;
- `cargo tree`: per-CLI and workspace `testing` lines all 0;
- `cargo test`: 21+11, 8 and 5 passed;
- clippy 1.99.1: 0 warnings in both configurations;
- rustfmt: clean;
- the refusal: exit 2, before dispatch;
- `--features replay` builds: they load the case.

Purpose: the libraries' test doubles stay out of every non-test build, and every CLI proves it builds on the public
surface. Output: 3 code changes in 2 commits, a +3-line Cargo.lock change, and the todo closed with a Resolution.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md
@.planning/quick/261204-9n8-fix-todo-planning-todos-pending-2026-11-28-steampoll-cli-ena/261204-9n8-PLAN.md
@.planning/todos/completed/2026-11-28-steampoll-cli-enables-testing-feature.md
@src-tauri/crates/gamelib-info-cli/Cargo.toml
@src-tauri/crates/gamelib-info-cli/src/main.rs
@src-tauri/crates/gamelib-engine-cli/Cargo.toml
@src-tauri/crates/gamelib-engine-cli/src/main.rs
@src-tauri/crates/gamelib-wine-cli/Cargo.toml
@src-tauri/crates/gamelib-wine-cli/src/main.rs
@src-tauri/crates/gamelib-wine/Cargo.toml
@src-tauri/crates/gamelib-launch/Cargo.toml

The completed 9n8 todo is the pattern for the Resolution. gamelib-launch/Cargo.toml lines 53-71 are the in-repo
precedent for a feature that no shipped build carries and that tests turn on through a self dev-dependency.

Measured at planning (HEAD d824a0ace, this Windows host, cargo 1.98.1 stable plus the 1.99.1 toolchain):

Where the test surface is used (line numbers at HEAD):
- info-cli main.rs:
  - `Replay` import at :45;
  - its own `struct FixedClock(u64)` at :62-69;
  - the `--replay` load at :149-154, the Http choice at :155-158 and the finish check at :178-183;
  - the module doc for `op` at :12-18.
- drift.rs's `#[cfg(test)]` module uses `gamelib_info::http::Replay` (:656) and `MemorySecretSource` (:801, :822,
  :840, :930). With the self dev-dependency removed, the bin test target fails to compile with 5 errors (measured).
  So the self dev-dependency is load-bearing for those unit tests too.
- engine-cli main.rs:
  - imports at :25 (fetch `Fetch`, `Replay`) and :26 (the test-module clock);
  - the clock built at :82;
  - the replay comment at :92-93, then `let replay` at :94-98;
  - `let mut ctx` at :99, the `with_fetch` block at :112-115, and the two finish checks at :119 and :127;
  - the module doc at :6-14.
- wine-cli main.rs: the same code at :26, :27, :84, :97-101, :102 (`let mut engine`), :115-118, :123, :131, and the
  module doc at :6-15.
- The library test clock `FixedClock::new(ms)` is `stepping(ms, 0)`, and its `now_ms` is `fetch_add(0)`, so it is a
  constant clock. The CLI never calls `set` or `advance`. A private `FixedClock(u64)` whose `now_ms` returns `self.0`
  behaves the same.
- gamelib-wine's test items (`ScriptedScan` in tools/macho.rs, test modules) are not referenced by wine-cli.

Baselines:
- `cargo tree -p <cli> -e normal,build,features --locked`, counting `feature "testing"` lines: info-cli 1, engine-cli 1,
  wine-cli 3 (gamelib-wine 1, plus gamelib-engine once and once `(*)`).
- `cargo tree --workspace -e normal,build,features --locked`: 5 testing lines, from these CLIs only. The shell's own
  test-feature enables are dev-dependencies. Each tree takes under 2 s.
- Census `grep -n 'features = \[.*"testing"' src-tauri/crates/*-cli/Cargo.toml`: 4 lines (engine-cli:14,
  info-cli:14, wine-cli:14, wine-cli:15).
- Tests, all green on this host before any edit:
  - `cargo test -p gamelib-info-cli --locked --no-fail-fast`: `ok. 21 passed` (main.rs unit), `ok. 11 passed` (cli.rs);
  - gamelib-engine-cli: `ok. 0 passed`, `ok. 8 passed`;
  - gamelib-wine-cli: `ok. 0 passed`, `ok. 5 passed`;
  - gamelib-wine: 14 `test result: ok` lines, no FAILED (26 s).
  - After the change, each CLI prints two more `ok. 0 passed` lines: the new lib target's unit tests and its
    Doc-tests.
- `npx jest src/backend/__tests__/cargoFeatures.test.ts`: `Tests: 12 passed, 12 total`. It pins Cargo.lock package
  names, and the self dev-dependency adds no name.
- `pnpm -s planning-gates`: 12/12 (as of 9n8).

Guard measurements (dev-dependency on itself disabled, `cargo test -p <cli> --test cli`):
- info-cli `FAILED. 10 passed; 1 failed` (replay_failure_is_reported_even_when_the_op_is_unknown);
- engine-cli `FAILED. 5 passed; 3 failed` (the three replay tests);
- wine-cli `FAILED. 3 passed; 2 failed`.

The replay tests assert replay-specific stderr ("cannot read exchanges.json", "unconsumed recorded exchange(s)",
"unknown op", "unused"), so a refusal cannot pass them.

Cargo.lock: adding each self dev-dependency inserts exactly one line, `"gamelib-<x>-cli",`, in that CLI's own
`dependencies` list. `--locked` refuses until the lock is rewritten. Run `cargo metadata --format-version 1 --offline >/dev/null` once after
adding the dev-dependency. Dropping a `features` key alone does not change the lock.

Toy-workspace check (scratch):
- A bin-only package naming itself as a dev-dependency prints `warning: ... ignoring invalid dependency ... which is
  missing a lib target` on every `cargo test`. That warning is why each CLI gets `src/lib.rs`.
- With the lib target there is no warning. `cargo build` leaves the feature off and `cargo test` turns it on.

Formatting: prettier `--file-info` reports `{ "ignored": false, "inferredParser": null }` for every `.rs`,
`Cargo.toml` and `Cargo.lock` path here. prettier has no parser for them, so `--check` would error rather than check.
rustfmt is the formatter check for `.rs`. The repo has no TOML formatter: hand-match the surrounding comment wrap
(about 118 columns) in each Cargo.toml. cargo writes Cargo.lock. `.planning/` paths report `"ignored": true`.

Isolation: the scratch `cargo run` commands below pass a `mktemp -d` directory as `--user-data`. These CLIs derive
every directory from `--user-data` (module docs), and every probe exits before dispatch: on the refusal, a bad
`--now-ms`, an unknown op or a missing case. So nothing reads or writes the real profile. Delete the temp directory
afterwards.

Who relies on this:
- No TS, meta or CI file builds or spawns these CLIs. rust-test.yml:143 tests them in its multi-crate step, and the
  self dev-dependency keeps their replay tests on there.
- The CI clippy ratchet (`--workspace --all-targets`) lints the new lib targets. Per-crate clippy is 0 in both
  configurations, so no ceiling moves.

Batch and working tree:
- The other batch items touch none of these paths: 261204-bjt (gamelib-launch check_wine.rs, steampoll dispatch, TS),
  261204-bjv (gamelib-steamlib) and 261204-bjw (TS gog, locale). So `depends_on` is empty.
- Pre-existing unrelated changes must never be staged: `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs`,
  `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`, untracked
  `.planning/debug/*`, `.planning/quick-batches/*` and other `.planning/quick/*` directories.
- Stage only this plan's paths, by name. Never run `git add -A` or `git add .`.
- Never restore with `git checkout -- <file>`: the husky post-checkout hook runs `pnpm install`. Restore with `cp`
  from a scratchpad copy, or with `git show HEAD:<path> > <path>`.
- `gsd query commit` adds no Co-Authored-By trailer, so commit with `git commit` and end each message with the trailer.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: gamelib-info-cli builds alone without gamelib-info's test feature, and `--replay` lives behind the CLI's own `replay` feature</name>
  <files>src-tauri/crates/gamelib-info-cli/Cargo.toml, src-tauri/crates/gamelib-info-cli/src/lib.rs, src-tauri/crates/gamelib-info-cli/src/main.rs, src-tauri/Cargo.lock</files>
  <precondition>`rustup toolchain list` shows 1.99.1 (the pinned clippy toolchain rust-test.yml uses).</precondition>
  <behavior>
    - RED: with only the `features` key dropped from the gamelib-info dependency, `cargo build -p gamelib-info-cli --locked` fails with `error[E0432]: unresolved import gamelib_info::http::Replay` at main.rs:45:32. Record the line.
    - GREEN: the solo build passes with no warnings. `cargo tree` for the CLI shows no `feature "testing"` line.
    - Default build: `op info_nope [] --user-data <tmp> --replay <tmp>/case` prints the refusal naming `--features replay` and exits 2.
    - Feature build: the same command with `--features replay` and a missing case prints `cannot load the replay case: cannot read exchanges.json...` and exits 2.
    - `cargo test -p gamelib-info-cli`: 21 unit (drift.rs, including its Replay and MemorySecretSource tests) and 11 cli.rs pass, plus two `ok. 0 passed` lines for the new lib target.
    - Guard: with the self dev-dependency's feature list emptied, `cargo test -p gamelib-info-cli --test cli --locked` fails replay_failure_is_reported_even_when_the_op_is_unknown (10 passed, 1 failed).
  </behavior>
  <action>
This is the tracer. It carries the Replay decision recorded in `<objective>` end to end on one CLI.

Step 0 (baseline, before any edit). In one Git Bash shell, set `S` to your session scratchpad (absolute path) and
work from `src-tauri`.
- Write `git rev-parse HEAD` to `$S/bju-base.txt`. Every later `$BASE` means its contents.
- Run `cargo test -p gamelib-info-cli --locked --no-fail-fast`, `cargo test -p gamelib-engine-cli --locked --no-fail-fast`,
  `cargo test -p gamelib-wine-cli --locked --no-fail-fast` and `cargo test -p gamelib-wine --locked --no-fail-fast`.
- Record each run's sorted failing test names to `$S/bju-<crate>-before.txt`. The names are the 4-space-indented
  lines under `failures:`, so filter with `grep -E '^    [a-z_:0-9]+$'`. At planning all four were empty.
- If yours differ, your baseline is the oracle; note the difference in the SUMMARY.

Step 1 (RED). In `src-tauri/crates/gamelib-info-cli/Cargo.toml` line 14, remove the `features` key from the
gamelib-info dependency, so it reads `gamelib-info = { path = "../gamelib-info" }`. Run
`cargo build -p gamelib-info-cli --locked`. It must fail as in `<behavior>`. Record the error line for the SUMMARY.

Step 2 (GREEN, manifest and lib target).
- Above the gamelib-info dependency, add a comment. It says this dependency takes no feature: a test feature on a
  normal dependency would compile gamelib-info's test doubles into every build that includes this binary
  (`cargo build --workspace`, the shell's gamelib-info included). `--replay` takes them through this crate's own
  `replay` feature instead (quick 261204-bju).
- Add a `[features]` section between `[dependencies]` and `[dev-dependencies]` with `replay = ["gamelib-info/testing"]`.
  Its comment says:
  - `--replay` is gamelib-info's recorded-case `Replay`, one of its test doubles;
  - the feature is off in `cargo build` and on in `cargo test`, through the dev-dependency on this package;
  - by hand: `cargo build -p gamelib-info-cli --features replay`.
- First line of `[dev-dependencies]`: `gamelib-info-cli = { path = ".", features = ["replay"] }`. Its comment says:
  - this package with `replay` on, so the binary tests/cli.rs spawns has `--replay`;
  - drift.rs's `#[cfg(test)]` module gets `Replay` and `MemorySecretSource`;
  - src/lib.rs is what makes the dependency valid.
- Create `src-tauri/crates/gamelib-info-cli/src/lib.rs` holding only a `//!` doc comment of 2-3 lines. It says there
  is no library code. The target exists only so Cargo.toml can name this package as its own dev-dependency with
  `replay` on, because Cargo ignores, with a warning, a dependency on a package that has no library target. Cite quick
  261204-bju.
- Leave the `[[bin]]` section as it is. Cargo discovers the lib target by itself.
- Run `cargo metadata --format-version 1 --offline >/dev/null` once to rewrite Cargo.lock. From here every cargo
  command takes `--locked`.

Step 3 (GREEN, main.rs). In `src-tauri/crates/gamelib-info-cli/src/main.rs`:
- Split the import at :45. `Replay` gets its own `use` under `#[cfg(feature = "replay")]`; `Http` and `ReqwestHttp`
  stay unconditional.
- In `run_op`, at the point where `--replay` is read today (after the clock, before the context), add a refusal for
  the default build, under `#[cfg(not(feature = "replay"))]`. If `opt_flag(rest, "--replay")` is present, call `bad`
  (exit 2) with: `--replay needs a build with the replay feature: cargo build -p gamelib-info-cli --features replay`.
  Give it a two-line comment: `--replay` exists only in a build with the `replay` feature (quick 261204-bju), and a
  default build refuses the flag rather than ignoring it, so a run meant to replay never reaches the network.
- Put `#[cfg(feature = "replay")]` on three existing statements: the `let replay` statement (:149-154), the
  `let http` match (:155-158) and the post-dispatch `if let Some(r) = &replay` finish check (:178-183).
- After the gated `let http`, add `#[cfg(not(feature = "replay"))] let http: Arc<dyn Http> = Arc::new(ReqwestHttp::new());`.
- The feature build's statements must be unchanged otherwise.
- Use no `#[allow]` attribute. Both configurations must compile warning-free.
- Module doc (:12-18): add one sentence. `--replay` exists only in a build with the `replay` feature: on under
  `cargo test`, and by hand with `--features replay`. A default build refuses it with exit 2.
- Leave `USAGE` unchanged; cli.rs asserts on its text.

Step 4. Run `cargo fmt -p gamelib-info-cli`, then every `<verify>` line in order.

Step 5 (guard mutation).
- Copy the edited Cargo.toml to `$S/bju-info-cargo.bak`.
- Change the self dev-dependency's feature list to empty: `features = []`. The dependency edge stays, so Cargo.lock
  does not change and `--locked` still works.
- Run `cargo test -p gamelib-info-cli --test cli --locked`. It must report `FAILED. 10 passed; 1 failed`, naming
  replay_failure_is_reported_even_when_the_op_is_unknown. Record the result.
- Restore the file with `cp` from the backup, never git, and re-run the cli test: `ok. 11 passed`.

Step 6. Commit only the four paths with `git commit`:
`fix(quick-261204-bju): gamelib-info-cli builds without gamelib-info's test feature`. End the message with the
Co-Authored-By trailer. Record the hash for Task 3.
  </action>
  <verify>
    <automated>cd src-tauri && out=$(cargo build -p gamelib-info-cli --locked 2>&1) && echo "BUILT $(printf '%s\n' "$out" | grep -cE '^(warning|error)')"   # the todo's own check, run alone [after Step 1: error E0432 at main.rs:45:32; EXPECT: BUILT 0]</automated>
    <automated>cd src-tauri && out=$(cargo tree -p gamelib-info-cli -e normal,build,features --locked) && printf '%s\n' "$out" | grep -c 'gamelib-info feature "default"' && test "$(printf '%s\n' "$out" | grep -c 'feature "testing"')" = 0 && echo NO-TEST-FEATURE   # [HEAD: 1, then the test fails on 1 testing line; EXPECT: 1 then NO-TEST-FEATURE. The first count keeps the gate off an empty tree]</automated>
    <automated>cd src-tauri && d=$(mktemp -d) && cargo run -q -p gamelib-info-cli --locked -- op info_nope '[]' --user-data "$d" --replay "$d/case"; echo "default exit=$?"; cargo run -q -p gamelib-info-cli --locked --features replay -- op info_nope '[]' --user-data "$d" --replay "$d/no-such-case"; echo "replay exit=$?"; rm -rf "$d"   # [EXPECT: "--replay needs a build with the replay feature: cargo build -p gamelib-info-cli --features replay", default exit=2; then "cannot load the replay case: cannot read exchanges.json: ...", replay exit=2]</automated>
    <automated>cd src-tauri && S="<your session scratchpad, absolute>"; out=$(cargo test -p gamelib-info-cli --locked --no-fail-fast 2>&1); printf '%s\n' "$out" | grep -E '^test result:'; printf '%s\n' "$out" | grep -E '^    [a-z_:0-9]+$' | sort | diff - "$S/bju-gamelib-info-cli-before.txt" && echo SAME-FAILURES   # [HEAD: ok. 21 passed / ok. 11 passed; EXPECT 4 lines: ok. 0 passed (lib), ok. 21 passed, ok. 11 passed, ok. 0 passed (Doc-tests), then SAME-FAILURES]</automated>
    <automated>a=$(grep -v '^[[:space:]]*#' src-tauri/crates/gamelib-info-cli/Cargo.toml | grep -c 'features = \[.*"testing"'); b=$(grep -c 'feature = "testing"' src-tauri/crates/gamelib-info/src/http.rs); c=$(grep -v '^[[:space:]]*#' src-tauri/crates/gamelib-info-cli/Cargo.toml | grep -c 'path = "\.", features = \["replay"\]'); echo "$a $b $c"; test "$a $b $c" = "0 2 1"   # comment lines stripped [HEAD: 1 2 0; EXPECT: 0 2 1. The library's Replay stays gated (2 cfg lines in http.rs), and the self dev-dependency is present]</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-info-cli -- --check && a=$(cargo +1.99.1 clippy -p gamelib-info-cli --all-targets --locked --message-format=short 2>&1 | grep -cE '(^|: )(warning|error)(\[|:)'); b=$(cargo +1.99.1 clippy -p gamelib-info-cli --locked --message-format=short 2>&1 | grep -cE '(^|: )(warning|error)(\[|:)'); echo "$a $b"; test "$a$b" = 00 && echo CLEAN   # [planning: 0 0 CLEAN. --all-targets lints with replay on (dev-dependencies active); the second run lints the default build with replay off. prettier --file-info reports "inferredParser": null for the .rs, Cargo.toml and Cargo.lock paths (measured), so prettier --check is omitted; rustfmt is the .rs formatter check, and the Cargo.toml comments are hand-matched]</automated>
    <automated>S="<your session scratchpad, absolute>"; l=$(git diff -U0 "$(cat "$S/bju-base.txt")" -- src-tauri/Cargo.lock) && printf '%s\n' "$l" | grep -E '^[+-][^+-]'; out=$(npx jest src/backend/__tests__/cargoFeatures.test.ts 2>&1); printf '%s\n' "$out" | grep -aE '^Tests:'   # [EXPECT: exactly one line, `+ "gamelib-info-cli",`, then Tests: 12 passed, 12 total]</automated>
  </verify>
  <done>
- `cargo build -p gamelib-info-cli --locked` passes alone with no warnings, and `cargo tree` shows no test feature for
  the CLI.
- A default build refuses `--replay` with exit 2 before dispatch. A `--features replay` build loads the case.
- `cargo test` gives 21 unit and 11 cli passed, the same failing-name set as Step 0. The guard mutation failed the
  replay test, was restored, and is recorded.
- fmt and clippy 1.99.1 are clean in both configurations. Cargo.lock gains exactly one self line, and cargoFeatures
  gives 12 passed.
- The four paths are committed in one `fix(quick-261204-bju)` commit with the trailer.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: gamelib-engine-cli and gamelib-wine-cli build alone, on their own clock and the same `replay` feature</name>
  <files>src-tauri/crates/gamelib-engine-cli/Cargo.toml, src-tauri/crates/gamelib-engine-cli/src/lib.rs, src-tauri/crates/gamelib-engine-cli/src/main.rs, src-tauri/crates/gamelib-wine-cli/Cargo.toml, src-tauri/crates/gamelib-wine-cli/src/lib.rs, src-tauri/crates/gamelib-wine-cli/src/main.rs, src-tauri/crates/gamelib-wine/Cargo.toml, src-tauri/Cargo.lock</files>
  <behavior>
    - RED: with only the `features` keys dropped (engine-cli :14; wine-cli :14 and :15), the solo build of each CLI fails with 5 errors. They are E0432 on the `gamelib_engine::fetch::Replay` import, E0432 on the test-module clock import, and 3 follow-on E0277 (`the size for values of type str`). Record them.
    - GREEN: both solo builds pass with no warnings. `cargo tree` shows no test feature for either CLI, or for the workspace as a whole (5 at HEAD).
    - Default builds refuse `--replay` with exit 2. A bad `--now-ms` still exits 2 with `--now-ms must be a whole number of milliseconds`. `engine_pins` with `--now-ms 1` exits 0. A `--features replay` build loads the case (a missing one: `cannot read exchanges.json`, exit 2).
    - `cargo test`: engine-cli cli.rs 8 passed, wine-cli 5 passed, each plus two `ok. 0 passed` lib lines. gamelib-wine: 14 ok lines, no FAILED.
    - Guard: with each self dev-dependency's feature list emptied, `--test cli` fails the replay tests (engine-cli 5 passed, 3 failed; wine-cli 3 passed, 2 failed).
  </behavior>
  <action>
The same shape as Task 1, applied to the two CLIs over gamelib-engine. Their main.rs files are line-for-line twins,
so this task's 8 paths are two copies of one edit plus the lock and one stale manifest comment.

Step 1 (RED). Remove the `features` key from engine-cli Cargo.toml :14 (gamelib-engine), and from wine-cli Cargo.toml
:14 (gamelib-engine) and :15 (gamelib-wine). Run `cargo build -p gamelib-engine-cli --locked` and
`cargo build -p gamelib-wine-cli --locked`. Both must fail as in `<behavior>`. Record the codes and lines.

Step 2 (GREEN, manifests and lib targets). For each CLI, do what Task 1 Step 2 did, with the names changed:
- the no-feature comment above the gamelib-engine dependency. wine-cli adds that its gamelib-wine dependency takes no
  feature either, because the binary uses nothing from gamelib-wine's test surface;
- `[features]` with `replay = ["gamelib-engine/testing"]` and its comment, naming gamelib-engine's recorded-case
  `Replay`;
- the self dev-dependency `<cli> = { path = ".", features = ["replay"] }` with its comment;
- a doc-only `src/lib.rs` with the same text as info-cli's.

In `src-tauri/crates/gamelib-wine/Cargo.toml` (lines 41-44), edit the `[features]` comment:
- drop "and the CLI" from its first sentence, and keep the rest of that sentence's description of what the feature
  gates;
- add that gamelib-wine-cli no longer enables it, taking gamelib-engine's `Replay` through its own `replay` feature
  instead (quick 261204-bju).

Leave the `testing` entry itself unchanged. Then run `cargo metadata --format-version 1 --offline >/dev/null` once.

Step 3 (GREEN, main.rs, both CLIs). In each of `gamelib-engine-cli/src/main.rs` and `gamelib-wine-cli/src/main.rs`:
- Delete the import of the engine library's test-module clock (:26 engine, :27 wine). Put `#[cfg(feature = "replay")]`
  on the `gamelib_engine::fetch::{Fetch, Replay}` import.
- After the `USAGE` const, add the clock exactly as info-cli main.rs:62-69 has it: a private `struct FixedClock(u64)`
  with `impl Clock for FixedClock` whose `now_ms` returns `self.0`. Its doc comment says:
  - it is the clock `--now-ms` pins, always the same millisecond;
  - it is the CLI's own, on the public `Clock`, so the binary links none of gamelib-engine's test-only surface (quick
    261204-bju).
- Change the construction (:82 engine, :84 wine) from the library's `new` constructor to the tuple constructor
  `FixedClock(...)`, keeping the parse and its error message.
- Add the same default-build refusal as Task 1, naming this CLI in the `cargo build -p` hint. Place it, with its
  two-line comment, above the existing "`--replay`: every request is served..." comment, so that comment stays
  directly above `let replay`. Put `#[cfg(feature = "replay")]` on the `let replay` statement.
- Turn `let mut ctx` (engine :99) and `let mut engine` (wine :102) into plain `let`. Replace the `if let Some(replay)`
  `with_fetch` block (engine :112-115, wine :115-118) with a `#[cfg(feature = "replay")]` shadowing `let`:
  - it matches on `&replay`;
  - `Some` binds the `Arc<dyn Fetch>` clone exactly as today and returns `<ctx>.with_fetch(fetch)`;
  - `None` returns the context unchanged.

  This keeps the default build free of an unused `mut`.
- Put `#[cfg(feature = "replay")]` on both post-dispatch `if let Some(Err(drift))` statements (engine :119 and :127,
  wine :123 and :131). The `bad`, `eprintln!` and `println!` around them are unchanged.
- Module doc: add the same one sentence as Task 1 about `--replay` needing the `replay` feature. Leave `USAGE`
  unchanged.
- Use no `#[allow]`. Both configurations must compile warning-free.

Step 4. Run `cargo fmt -p gamelib-engine-cli -p gamelib-wine-cli`, then every `<verify>` line in order.

Step 5 (guard mutation). For each CLI in turn:
- back up its Cargo.toml to the scratchpad;
- set the self dev-dependency's feature list to empty;
- run `cargo test -p <cli> --test cli --locked`. Expect engine-cli `FAILED. 5 passed; 3 failed` (a_missing_replay_case_exits_two,
  replay_fails_the_run_on_an_exchange_the_op_never_requested,
  replay_passes_when_the_leftover_exchange_is_ts_only_and_home_is_accepted) and wine-cli `FAILED. 3 passed; 2 failed`
  (a_missing_replay_case_exits_two, home_and_replay_flags_are_accepted_ahead_of_the_op_error);
- restore with `cp`, never git, and re-run until it is green.

Record both results.

Step 6. Commit only the eight paths with `git commit`:
`fix(quick-261204-bju): gamelib-engine-cli and gamelib-wine-cli build without the libraries' test features`. End the
message with the Co-Authored-By trailer. Record the hash for Task 3.
  </action>
  <verify>
    <automated>cd src-tauri && for c in gamelib-engine-cli gamelib-wine-cli; do out=$(cargo build -p $c --locked 2>&1) && echo "$c BUILT $(printf '%s\n' "$out" | grep -cE '^(warning|error)')"; done   # each run alone [after Step 1: 5 errors each; EXPECT: gamelib-engine-cli BUILT 0, gamelib-wine-cli BUILT 0]</automated>
    <automated>cd src-tauri && for c in gamelib-engine-cli gamelib-wine-cli; do out=$(cargo tree -p $c -e normal,build,features --locked); echo "$c default=$(printf '%s\n' "$out" | grep -c 'gamelib-engine feature "default"') testing=$(printf '%s\n' "$out" | grep -c 'feature "testing"')"; done; out=$(cargo tree --workspace -e normal,build,features --locked); t=$(printf '%s\n' "$out" | grep -c 'feature "testing"'); echo "workspace default=$(printf '%s\n' "$out" | grep -c 'gamelib-info feature "default"') testing=$t"; test "$t" = 0 && echo WORKSPACE-CLEAN   # [HEAD: engine default=1 testing=1, wine default=2 testing=3, workspace testing=5 (4 after Task 1); EXPECT: engine default=1 testing=0, wine default=2 testing=0, workspace default>=1 testing=0, WORKSPACE-CLEAN]</automated>
    <automated>cd src-tauri && d=$(mktemp -d) && for c in gamelib-engine-cli gamelib-wine-cli; do cargo run -q -p $c --locked -- op nope '[]' --user-data "$d" --replay "$d/case"; echo "$c refuse exit=$?"; cargo run -q -p $c --locked -- op nope '[]' --user-data "$d" --now-ms soon; echo "$c bad-now exit=$?"; cargo run -q -p $c --locked --features replay -- op nope '[]' --user-data "$d" --now-ms 1 --replay "$d/no-such-case"; echo "$c replay exit=$?"; done; cargo run -q -p gamelib-engine-cli --locked -- op engine_pins '[]' --user-data "$d" --now-ms 1 | head -c 1; echo " pins exit=${PIPESTATUS[0]}"; rm -rf "$d"   # [EXPECT per CLI: the refusal naming `cargo build -p <cli> --features replay` (exit=2); "--now-ms must be a whole number of milliseconds" (exit=2); "cannot read exchanges.json: ..." (exit=2). Then `{ pins exit=0`: the CLI's own clock built from --now-ms and an op ran]</automated>
    <automated>cd src-tauri && S="<your session scratchpad, absolute>"; for c in gamelib-engine-cli gamelib-wine-cli gamelib-wine; do out=$(cargo test -p $c --locked --no-fail-fast 2>&1); echo "$c ok=$(printf '%s\n' "$out" | grep -c '^test result: ok') $(printf '%s\n' "$out" | grep -E '^test result: ok\. [1-9]' | sed 's/;.*//' | tr '\n' ' ')"; printf '%s\n' "$out" | grep -E '^    [a-z_:0-9]+$' | sort | diff - "$S/bju-$c-before.txt" && echo "$c SAME-FAILURES"; done   # [HEAD: engine-cli ok=2 (8 passed), wine-cli ok=2 (5 passed), gamelib-wine ok=14; EXPECT: engine-cli ok=4 with "ok. 8 passed", wine-cli ok=4 with "ok. 5 passed", gamelib-wine ok=14, each SAME-FAILURES]</automated>
    <automated>a=$(cat src-tauri/crates/*-cli/Cargo.toml | grep -v '^[[:space:]]*#' | grep -c 'features = \[.*"testing"'); b=$(cat src-tauri/crates/gamelib-engine-cli/src/*.rs src-tauri/crates/gamelib-wine-cli/src/*.rs | grep -v '^[[:space:]]*//' | grep -c 'gamelib_engine::testing'); c=$(grep -c 'feature = "testing"' src-tauri/crates/gamelib-engine/src/fetch.rs); d=$(cat src-tauri/crates/gamelib-engine-cli/src/main.rs src-tauri/crates/gamelib-wine-cli/src/main.rs | grep -c 'impl Clock for FixedClock'); echo "$a $b $c $d"; test "$a $b $c $d" = "0 0 3 2"   # comment lines stripped [HEAD: 4 2 3 0 (3 2 3 0 after Task 1); EXPECT: 0 0 3 2. No CLI manifest enables a test feature, no CLI source imports the engine's test module, the engine's Replay stays gated, and both CLIs own a clock]</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-engine-cli -p gamelib-wine-cli -- --check && a=$(cargo +1.99.1 clippy -p gamelib-engine-cli -p gamelib-wine-cli --all-targets --locked --message-format=short 2>&1 | grep -cE '(^|: )(warning|error)(\[|:)'); b=$(cargo +1.99.1 clippy -p gamelib-engine-cli --locked --message-format=short 2>&1 | grep -cE '(^|: )(warning|error)(\[|:)'); c=$(cargo +1.99.1 clippy -p gamelib-wine-cli --locked --message-format=short 2>&1 | grep -cE '(^|: )(warning|error)(\[|:)'); echo "$a $b $c"; test "$a$b$c" = 000 && echo CLEAN   # [planning: 0 0 0 CLEAN. The two default-build runs are separate so each lints with replay off. prettier --check omitted: every path reports "inferredParser": null (measured); rustfmt covers the .rs files, and the Cargo.toml comments are hand-matched]</automated>
    <automated>S="<your session scratchpad, absolute>"; B="$(cat "$S/bju-base.txt")"; l=$(git diff -U0 "$B" -- src-tauri/Cargo.lock) && printf '%s\n' "$l" | grep -E '^[+-][^+-]'; s=$(git diff --stat "$B" -- src-tauri/crates/gamelib-engine/src src-tauri/crates/gamelib-info/src src-tauri/crates/gamelib-wine/src src-tauri/crates/gamelib-engine-cli/tests src-tauri/crates/gamelib-wine-cli/tests src-tauri/crates/gamelib-info-cli/tests) && printf '%s' "$s" | grep -c .; out=$(npx jest src/backend/__tests__/cargoFeatures.test.ts 2>&1); printf '%s\n' "$out" | grep -aE '^Tests:'   # [EXPECT: exactly three lines, + "gamelib-engine-cli", + "gamelib-info-cli", + "gamelib-wine-cli" (each with its trailing comma); then 0 (no library source or CLI test edited); then Tests: 12 passed, 12 total]</automated>
  </verify>
  <done>
- Both CLIs build alone with no warnings. The workspace tree has 0 test-feature lines (5 at HEAD).
- The default builds refuse `--replay` with exit 2, and `--now-ms` still parses, refuses bad input and runs an op on
  the CLI's own clock. `--features replay` builds load the case.
- engine-cli 8 and wine-cli 5 cli tests pass, and gamelib-wine shows 14 ok lines, each with the Step 0 failing-name
  set. Both guard mutations failed the replay tests and were restored.
- fmt and clippy 1.99.1 are clean in both configurations. Cargo.lock differs from the base by the 3 self lines only,
  no library source or CLI test changed, and cargoFeatures gives 12 passed.
- The eight paths are committed in one `fix(quick-261204-bju)` commit with the trailer.
  </done>
</task>

<task type="auto">
  <name>Task 3: Close the todo with its Resolution</name>
  <files>.planning/todos/pending/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md, .planning/todos/completed/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md</files>
  <action>
Step 1. Move the todo with `git mv` from `pending/` to `completed/`, keeping its frontmatter and body. Append
`## Resolution (2026-12-04)`, shaped like the 261204-9n8 Resolution in
`.planning/todos/completed/2026-11-28-steampoll-cli-enables-testing-feature.md` (bullets, wrapped at about 118
columns). It covers:

- Closed by quick 261204-bju, with the Task 1 and Task 2 commit hashes.
- The premise corrected:
  - engine-cli and wine-cli also used gamelib-engine's gated `Replay` behind `--replay`, not only the test clock. The
    RED errors show both.
  - wine-cli used nothing from gamelib-wine's own test feature.
- The Replay decision. Moved out of the default build into each CLI's opt-in `replay` feature; not made a non-test
  public item. Give the four options and why three were rejected, as in this plan's `<objective>`:
  - ungating puts a fake `Http`/`Fetch` on the shipped surface;
  - deleting loses the operator mode and 7 tests;
  - a CI `--features` flag means churn plus silent local skips.
- What changed:
  - no CLI normal dependency takes a feature;
  - each CLI has a `replay` feature, turned on under `cargo test` by its dev-dependency on itself, and a doc-only
    `src/lib.rs`, which exists because Cargo ignores, with a warning, a dependency on a bin-only package (measured in a
    toy workspace);
  - a default build refuses `--replay` with exit 2;
  - engine-cli and wine-cli have their own `FixedClock(u64)`;
  - the gamelib-wine `[features]` comment no longer names the CLI;
  - Cargo.lock gained 3 self-dependency lines.
- RED evidence: the Task 1 and Task 2 Step 1 compile errors (codes and lines).
- Proof:
  - `cargo tree` testing lines: info-cli 1 to 0, engine-cli 1 to 0, wine-cli 3 to 0, workspace 5 to 0;
  - the census: 4 to 0;
  - the refusal and the `--features replay` probes;
  - the test counts;
  - the three guard mutations (info 1, engine 3, wine 2 replay tests failed without the feature).
- What ran on this host:
  - the solo builds, rustfmt, and clippy 1.99.1 per CLI with and without `--all-targets`: 0 warnings;
  - gamelib-wine: 14 ok lines;
  - cargoFeatures.test.ts: 12 passed;
  - any baseline difference from planning.
- Enforcement, honestly:
  - rust-test.yml:143 tests these crates in one invocation, and the CI clippy ratchet runs `--workspace --all-targets`.
    Both activate dev-dependencies, so the self dev-dependency turns `replay`, and with it the library's test feature,
    on there.
  - CI would not catch a CLI reaching for a test-only item again, or a test feature re-added to a normal dependency.
  - Only a solo `cargo build -p <cli>`, or `cargo tree --workspace -e normal,build,features` (now 0 testing lines),
    sees it. Nothing in CI runs either, and no gate was added.
- Residual: a default build's `USAGE` still lists `[--replay <case-dir>]`, unchanged so cli.rs's usage assertions
  hold. The refusal message names the feature.
- No `*-cli/Cargo.toml` now enables a library test feature, so the series 261204-9n8 started is closed.

Step 2. Run the census `<verify>` line and record its count in the Resolution. Run `pnpm -s planning-gates`. Run
`graphify update .`: its output is gitignored, so it changes no tracked file.

Step 3. Commit only the deleted pending path and the completed path with `git commit`:
`docs(quick-261204-bju): close the engine, wine and info CLI testing-feature todo`. End the message with the
Co-Authored-By trailer.
  </action>
  <verify>
    <automated>test ! -e .planning/todos/pending/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md && grep -c '^## Resolution (2026-12-04)' .planning/todos/completed/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md   # [HEAD: pending present, completed missing; EXPECT==1]</automated>
    <automated>grep -n 'features = \[.*"testing"' src-tauri/crates/*-cli/Cargo.toml | grep -v ':[[:space:]]*#' | grep -c .   # the todo's census, comment lines dropped [HEAD: 4 (engine-cli:14, info-cli:14, wine-cli:14, wine-cli:15); EXPECT 0. Record it in the Resolution]</automated>
    <automated>out=$(pnpm -s planning-gates 2>&1) && printf '%s\n' "$out" | grep -c '^12/12 planning gates passed.$'   # [HEAD=1 EXPECT==1]</automated>
    <automated>out=$(git status --porcelain -- .planning/todos/pending/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md .planning/todos/completed/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md) && printf '%s' "$out" | grep -c .   # [EXPECT==0 after the commit]. Both paths are under prettier-ignored `.planning/` (`"ignored": true`, measured), so no prettier check is carried, because it would match nothing</automated>
  </verify>
  <done>
- The todo is in `completed/` with a Resolution. It names both commits, the corrected premise, the Replay decision and
  the rejected options, the RED, tree, census, refusal and guard evidence, what ran on this host, the unenforced CI gap
  and the `USAGE` residual.
- planning-gates prints 12/12, and the move is committed.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| library test surface -> non-test builds | The point of the item: gamelib-engine's, gamelib-wine's and gamelib-info's test doubles (`Replay`, the scripted fakes, `MemorySecretSource`) must not compile into a build that is not a test. |
| operator command line -> live network | A default-build CLI given `--replay` must not quietly run the op against the real endpoints. |
| test evidence -> CI verdict | CI activates dev-dependencies everywhere, so a green CI cannot show this property. |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-bju-01 | Tampering | test doubles unified into the shell's libraries via `cargo build --workspace` | medium | mitigate | No CLI normal dependency enables a test feature (census 4 to 0). `cargo tree --workspace -e normal,build,features` goes from 5 testing lines to 0, gated in Task 2. Neither library's `Replay` is ungated (the cfg line counts in http.rs and fetch.rs are pinned at 2 and 3). |
| T-bju-02 | Information disclosure | a default build ignoring `--replay` and sending the op's requests live, with env-sourced keys for info-cli | medium | mitigate | Under `cfg(not(feature = "replay"))` the flag is refused with exit 2 at the point it is read, before the context, the key source or dispatch exist. Probed for all three CLIs in Tasks 1 and 2. |
| T-bju-03 | Repudiation | replay tests passing vacuously if the self dev-dependency stopped turning the feature on | medium | mitigate | The replay tests assert replay-only stderr. Guard mutations prove they fail without the feature (info 1, engine 3, wine 2, measured at planning and re-run in Tasks 1 and 2). For info-cli, drift.rs's test module also fails to compile without it. |
| T-bju-04 | Tampering | regression: a test feature re-added to a CLI normal dependency, or a test-only item used outside the `replay` cfg | low | accept | CI's multi-crate test step and the `--workspace --all-targets` clippy ratchet both activate dev-dependencies, so they cannot see it. Only a solo `cargo build -p <cli>` or the workspace `cargo tree` does. No gate is added, and the Resolution records this as unenforced. |
| T-bju-05 | Tampering | the doc-only lib target and self dev-dependency in each CLI | low | accept | They carry no code. The lib target exists so the dev-dependency is valid: without it Cargo warns "ignoring invalid dependency ... missing a lib target", measured in a toy workspace. This is the same self-dependency pattern as the libraries' `testing` and gamelib-launch's `harness`. |
| T-bju-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or added. Cargo.lock gains only 3 self-dependency lines, with no new package name (cargoFeatures.test.ts pin, 12 passed). Every cargo command after the one `cargo metadata --offline` lock rewrite runs `--locked`. package.json is untouched. |
</threat_model>

<verification>
- `cargo build -p gamelib-info-cli`, `-p gamelib-engine-cli` and `-p gamelib-wine-cli`, each `--locked` and run alone,
  pass with no warnings.
- `cargo tree` shows 0 test-feature lines per CLI (1/1/3 at HEAD) and workspace-wide (5 at HEAD). The census is 0.
- Default builds refuse `--replay` with exit 2. `--features replay` builds load a case. `--now-ms` parses, refuses bad
  input and runs.
- CLI tests: info 21 + 11, engine 8, wine 5 passed. gamelib-wine shows 14 ok lines. Every suite matches its Step 0
  failing-name set. The guard mutations failed and were restored.
- clippy 1.99.1 is 0 in both configurations and rustfmt is clean. Cargo.lock is +3 self lines only, cargoFeatures
  gives 12 passed, and no library source or CLI test is edited.
- `pnpm -s planning-gates` prints 12/12.
</verification>

<success_criteria>
- None of gamelib-engine-cli, gamelib-wine-cli or gamelib-info-cli enables a library's test feature on a normal
  dependency, and each builds alone against public items only. That includes the CLI's own clock.
- `--replay` survives as an opt-in, per-CLI `replay` feature: off in every `cargo build`, on in `cargo test`, and
  refused rather than ignored in a default build. The libraries' `Replay` stays a test-only item. The decision and the
  rejected options are recorded.
- The todo is closed with a Resolution that corrects its premise and states what is and is not enforced.
</success_criteria>

<output>
Create `.planning/quick/261204-bju-fix-todo-planning-todos-pending-2026-12-04-engine-wine-and-i/261204-bju-SUMMARY.md` when done.
</output>

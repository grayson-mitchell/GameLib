---
phase: quick-261208-ntb
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-legendary-cli/src/main.rs
  - src-tauri/crates/gamelib-legendary-cli/tests/cli.rs
  - src-tauri/crates/gamelib-legendary/src/lib.rs
  - src-tauri/crates/gamelib-legendary/tests/scaffold.rs
  - .planning/todos/pending/2026-12-08-legendary-app-context-never-loads-the-library.md
autonomous: true
requirements: ["quick:261208-ntb"]

estimate:
  tokens: 70000
  raw_tokens: 70000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "Every `op` invocation of gamelib-legendary-cli, except `legendary_library_init` itself, runs the `legendary_library_init` op over the same context before it dispatches the named op. That load reads only the legendary config tree under --user-data (the metadata file names, installed.json, third-party-installed.json): it runs no legendary, spawns nothing and opens no socket"
    - "With the init-two-games seed copied into a FakeHome profile, `op legendary_game_info [{\"appName\":\"OracleOne\"}] --user-data <dir> --offline` exits 0 and answers title \"Oracle One\", is_installed true and install.install_path \"/Games/Oracle/OracleOne\"; OracleTwo answers is_installed false; neither run's stderr carries the `was not found in library` warning (before this task both answered null)"
    - "gamelib_legendary exports RUNNER_HOST_OPS: sorted, unique, a subset of OPS + CLI_ONLY_OPS, and exactly the 20 ops whose `route` arm decodes a RunnerHost, so it includes legendary_move_install and the seven EOS ops eos_disable, eos_enable, eos_install, eos_is_enabled, eos_latest_version, eos_remove, eos_update_info, and excludes legendary_eos_status and legendary_launch_options"
    - "A scaffold test scans `route` in gamelib-legendary/src/lib.rs and fails when an arm that decodes a RunnerHost is missing from RUNNER_HOST_OPS, when a listed op's arm does not decode one, or when the scan finds a different set of arms than OPS + CLI_ONLY_OPS"
    - "The CLI appends the runner host for exactly gamelib_legendary::RUNNER_HOST_OPS and keeps no list of its own; `op legendary_eos_remove [{\"confirmed\":false}] --user-data <dir> --offline` exits 0 and prints false, where it used to exit 2 with legendary_eos_remove:bad-args"
    - "The main.rs module doc says each invocation loads the Epic library from disk first and that legendary_library_init skips the extra load, and names RUNNER_HOST_OPS as the list of ops that get the runner host"
    - "A pending todo with severity/platform/ready records that the shell's own LegendaryCtx (src-tauri/src/legendary_dispatch.rs `install()`) never loads the library either, and `pnpm planning-gates` passes"
    - "Every existing test in gamelib-legendary-cli (tests/cli.rs and the main.rs unit tests) and gamelib-legendary's tests/scaffold.rs keeps its assertions and passes; no test reaches the network or the real profile"
  artifacts:
    - path: "src-tauri/crates/gamelib-legendary-cli/src/main.rs"
      provides: "the library load before dispatch, the skip rule, the shared host list in use, the module doc"
      contains: "RUNNER_HOST_OPS"
    - path: "src-tauri/crates/gamelib-legendary-cli/tests/cli.rs"
      provides: "binary proofs: game_info finds a seeded title; eos_remove gets its host"
      contains: "init-two-games"
    - path: "src-tauri/crates/gamelib-legendary/src/lib.rs"
      provides: "pub const RUNNER_HOST_OPS next to OPS and CLI_ONLY_OPS"
      contains: "pub const RUNNER_HOST_OPS"
    - path: "src-tauri/crates/gamelib-legendary/tests/scaffold.rs"
      provides: "the route source scan that keeps RUNNER_HOST_OPS honest"
      contains: "RUNNER_HOST_OPS"
    - path: ".planning/todos/pending/2026-12-08-legendary-app-context-never-loads-the-library.md"
      provides: "the app-side twin of gap A, captured, not fixed"
      contains: "ready:"
  key_links:
    - from: "gamelib-legendary-cli run_op"
      to: "gamelib_legendary::dispatch_sync(\"legendary_library_init\", [], ctx) -> route arm -> library::init"
      via: "called after build_ctx and before the named op, unless the op is legendary_library_init"
      pattern: "legendary_library_init"
    - from: "gamelib-legendary-cli run_op"
      to: "gamelib_legendary::RUNNER_HOST_OPS"
      via: "membership decides whether runner_host(&options.home) is pushed onto the op's arguments"
      pattern: "RUNNER_HOST_OPS.contains"
    - from: "tests/scaffold.rs route scan"
      to: "src/lib.rs `async fn route` arms"
      via: "include_str! of ../src/lib.rs; per arm, the text before the first `(op, args)` names RunnerHost or not"
      pattern: "include_str!"
---

<objective>
Close the two gaps in `src-tauri/crates/gamelib-legendary-cli/src/main.rs` found live on Windows on 2026-12-08 during Phase 91 UAT test 5.

Gap A: every CLI invocation is a fresh process with an empty in-memory Epic library, and nothing loads it, so every op that looks a title up finds nothing (`legendary_move_install` answered `No install path found`; `legendary_install` logged `Requested game ... was not found in library` on every progress tick with an empty title). Fix: load the library from disk before every op.

Gap B: the CLI's host list (main.rs 44-59) lacks `legendary_move_install` and seven EOS ops, so they always answer `<op>:bad-args`. Fix: one list in the crate, `RUNNER_HOST_OPS`, that the CLI uses, plus a source scan of `route` that fails when the list drifts.

Purpose: the CLI is the operator's headless way to drive the legendary ops during Phase 91 UAT. Today half the ops cannot run through it at all, and the others run against an empty library.
Output: the CLI change, the crate constant, three new tests (two binary, one scan) plus a unit test, and a todo for the same library gap in the app shell (found at plan time, out of this task's scope).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md

Facts found at plan time (do not re-derive them; read only the line ranges named):

- `library::init` (`src-tauri/crates/gamelib-legendary/src/library.rs` 70-74) is `load_games_in_account` (lists `metadata/*.json` names into `all_games`) then `refresh_installed` (`disk::installed::read_installed`: `installed.json` then `third-party-installed.json`, `disk/installed.rs` 53-70, `disk/third_party.rs` 58-). It is disk-only: no legendary run, no spawn, no network. An absent file or folder is silent. A corrupt `installed.json` logs one `Corrupted installed.json file ...` error line. The library entries themselves load lazily, on the first `game_info` for a title.
- The `legendary_library_init` route arm (`gamelib-legendary/src/lib.rs` 123-129) is `decode::<NoArgs>` then `library::init(ctx)`, answering `null`.
- `legendary_game_info` (lib.rs 134-144) answers `null` with the warning `Requested game <app> was not found in library` when the app is not in `all_games`. Otherwise it loads the metadata file and merges the installed record: keys `title`, `is_installed`, `install.install_path` (`disk/metadata.rs` 304-321). It spawns nothing. This is the op the gap A test uses. `legendary_move_install` was not chosen: with a loaded library it goes on to start robocopy or rsync.
- Seed to reuse: `src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/seed/init-two-games/` holds `installed.json` (OracleOne, `install_path` `/Games/Oracle/OracleOne`) and `metadata/OracleOne.json` + `metadata/OracleTwo.json` (title "Oracle One"; OracleTwo is in the account but not installed). The seed is copied into the legendary config dir, which for the CLI is `<user-data>/legendaryConfig/legendary` (`LegendaryPaths::derive`, `gamelib-legendary/src/ctx.rs` 63-85; the CLI passes no snap home).
- Host-taking `route` arms (each decodes a tuple ending in `RunnerHost`), 20 of them: change_install_path, egl_sync, eos_disable, eos_enable, eos_install, eos_is_enabled, eos_latest_version, eos_remove, eos_update_info, force_uninstall, get_install_info, import, install, list_updateable, move_install, refresh, repair, sync_saves, uninstall, update (each with the `legendary_` prefix). The other 10 take no host: eos_status, extra_info, game_info, game_override, game_sdl, games_list, is_logged_in, launch_options, library_init, refresh_installed.
- `legendary_eos_remove` with `[{ "confirmed": false }, host]` logs a refusal warning and answers `false` without running anything (`gamelib-legendary/src/eos.rs` 298-309). This is the op the gap B binary test uses.
- The app shell does NOT run the library load either. `src-tauri/src/legendary_dispatch.rs` `install()` (78-94) builds the one context and stores it, and nothing in `src-tauri/src` production code calls `library::init` or `legendary_library_init` (the only shell hit, line 305, is inside a test). So the CLI doc must not say "as the app does at boot". It says "as the `legendary_library_init` op does". Task 3 files the app-side gap as a todo. It is not fixed here.
- Existing patterns: `src-tauri/crates/gamelib-legendary-cli/tests/cli.rs` (FakeHome, `cli()` with `env_clear`, run the built binary, assert exit code, stdout JSON and stderr); `src-tauri/crates/gamelib-legendary/tests/scaffold.rs` 77-130 (op-list assertions: sorted, unique, prefixed, disjoint). A source-scan test already exists in this crate (`src/parse/progress.rs`), so scans are an accepted pattern.

Formatter rule (CLAUDE.md `<verify>` convention): every code path this plan writes is `.rs`, which prettier has no parser for (`npx prettier --file-info` answers `inferredParser: null`, checked at plan time on main.rs). The prettier check is omitted for those paths and `cargo fmt -p <crate> -- --check` stands in for it. The todo path is under `.planning/`, which `.prettierignore` (line 29) ignores (`--file-info` answers `ignored: true`, checked at plan time), so it gets no formatter check.

Working tree (hard rule): never stage, revert, stash or format `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs`, `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`, `.planning/phases/91-epic-legendary-runner/91-UAT.md`, `.planning/state.json`, or any untracked `.planning/` path this task did not create. Another session commits to main concurrently: stage by explicit path only (never `git add -A` / `git add .`), and never run workspace-wide `cargo fmt` (only `-p gamelib-legendary-cli` / `-p gamelib-legendary`). Never `git checkout -- <file>` (husky post-checkout runs `pnpm install`). To undo your own edit, use `git show HEAD:<path> > <path>`.

Output discipline (CLAUDE.md token economy): run every cargo command with output filtered to failures plus summary lines, as the `<automated>` commands below do. Re-run unfiltered only on the one failing test.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Tracer: each CLI invocation loads the Epic library from disk before its op (gap A), proved end-to-end through the binary</name>
  <files>src-tauri/crates/gamelib-legendary-cli/src/main.rs, src-tauri/crates/gamelib-legendary-cli/tests/cli.rs</files>
  <read_first>src-tauri/crates/gamelib-legendary-cli/src/main.rs (whole file, 376 lines), src-tauri/crates/gamelib-legendary-cli/tests/cli.rs (whole file, 158 lines), src-tauri/crates/gamelib-legendary/src/lib.rs lines 123-144 and 715-729 (the library_init and game_info arms, dispatch_sync)</read_first>
  <behavior>
    - Binary test `game_info_finds_a_title_of_the_seeded_library`: copy the init-two-games seed into a FakeHome profile and run `op legendary_game_info` for OracleOne with `--offline`. Expect exit 0, and stdout parses as one JSON object with `title` "Oracle One", `is_installed` true and `install.install_path` "/Games/Oracle/OracleOne". The same run for OracleTwo answers `is_installed` false. Neither run's stderr contains `was not found in library`. RED before the change: both answer `null` and stderr carries the warning.
    - main.rs unit test `every_op_but_library_init_loads_the_library_first`: `loads_library_first("legendary_library_init")` is false, and it is true for every other name in `gamelib_legendary::OPS` chained with `CLI_ONLY_OPS`.
    - The existing cli.rs tests and main.rs unit tests pass unchanged. With an empty profile the load is silent, so the exact-stderr assertions of the unknown-op and bad-args tests still hold.
  </behavior>
  <action>
Test first (RED). In tests/cli.rs add a small std-only helper that copies the seed into `<user-data>/legendaryConfig/legendary`. The seed is `installed.json` plus every file of `metadata/`, from `Path::new(env!("CARGO_MANIFEST_DIR")).join("../gamelib-legendary/tests/fixtures/golden/library/seed/init-two-games")`. Use `std::fs::create_dir_all`, then `std::fs::copy` in a `read_dir` loop over `metadata/`. Add no new dependency, and do not enable the crate's `testing` feature. Then add `game_info_finds_a_title_of_the_seeded_library` exactly as `<behavior>` states. Use the existing `cli()` helper (it clears the environment) and a `FakeHome::new("legendary-cli-")` root with `userData` under it. Pass `--offline`. Assert on the parsed `serde_json::Value`, not on raw text. Run it and confirm it fails because the answer is `null`. Record that in the SUMMARY.

Fix (GREEN) in main.rs:
- Add a const for the op name `legendary_library_init` and a `fn loads_library_first(op: &str) -> bool` that is true for every op except that one. The rule stays deliberately simple, with one exception: `legendary_library_init` IS the load, so loading first would run it twice. Every other op loads, including the ones that never read the library (`legendary_is_logged_in`, `legendary_eos_status`, ...). The load is a folder listing and two small file reads, and a per-op skip list would be one more list to keep in step.
- In `run_op`, after `build_ctx(&options)` and before the existing `dispatch_sync(name, ...)`, when `loads_library_first(name)` holds, run `gamelib_legendary::dispatch_sync(<the const>, &[], &ctx)`. On `Err(e)`, call `bad(&e)` (stderr, exit 2) without running the named op. Route the load through the op rather than calling `library::init` directly, for three reasons. The CLI runs the exact body the op runs. It runs under the crate's `guarded` (the shutdown registrant, and a panic becomes the fixed `legendary_library_init:panic`, per the Rust shutdown convention in CLAUDE.md). And the CLI stays in step if that arm ever gains a step. Keep the existing order otherwise: parse options, parse `<json-args>` (a non-array still exits 2 before any load), push the host, build the context, load, dispatch.
- Module doc (top of main.rs): in the `op` paragraph, add that each invocation first loads the Epic library from disk, as the `legendary_library_init` op does (the TS `LegendaryLibraryManager.init` without its Mac arch sweep: the account's metadata names, then `installed.json` and the third-party list). Say why: each run is a fresh process with an empty library, so without the load an op that looks a title up finds nothing. Say that the load runs no legendary and opens no socket, that `legendary_library_init` itself skips the extra load, and that a corrupt `installed.json` is reported on stderr by every op. Do NOT write that the app does this at boot: the shell does not (see `<context>`).
- Add the unit test `every_op_but_library_init_loads_the_library_first` to the existing `#[cfg(test)] mod tests`.

This task adds no spawn, task, timer or exit work in Rust. The load is synchronous disk reads, bounded by the size of the metadata folder.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-legendary-cli 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20 && cargo fmt -p gamelib-legendary-cli -- --check && cd .. && grep -c "init-two-games" src-tauri/crates/gamelib-legendary-cli/tests/cli.rs && grep -v '^\s*//' src-tauri/crates/gamelib-legendary-cli/src/main.rs | grep -c "legendary_library_init"</automated>
    Prettier: omitted. Both paths are `.rs`, for which prettier has no parser (`inferredParser: null`); `cargo fmt -- --check` stands in for it.
  </verify>
  <done>Every `test result:` line reads `ok` with 0 failed. That covers the new binary test (OracleOne installed at `/Games/Oracle/OracleOne`, OracleTwo not installed, no `was not found in library` on stderr), the new unit test, and every pre-existing test. `cargo fmt --check` is clean. The RED run (answer `null`) is recorded in the SUMMARY. The module doc says each invocation loads the library from disk first and that `legendary_library_init` skips it. Committed with only these two paths staged.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: One host-taking op list in the crate, guarded by a route scan, and used by the CLI (gap B)</name>
  <files>src-tauri/crates/gamelib-legendary/src/lib.rs, src-tauri/crates/gamelib-legendary/tests/scaffold.rs, src-tauri/crates/gamelib-legendary-cli/src/main.rs, src-tauri/crates/gamelib-legendary-cli/tests/cli.rs</files>
  <read_first>src-tauri/crates/gamelib-legendary/src/lib.rs lines 40-76 and 110-117 (the op lists and the head of `route`); src-tauri/crates/gamelib-legendary/tests/scaffold.rs lines 1-20 and 77-130. Do not re-read main.rs or cli.rs: Task 1 already has them in context.</read_first>
  <behavior>
    - Scaffold test `runner_host_ops_are_exactly_the_route_arms_that_decode_a_host`. Scan the text of `async fn route(` in `include_str!("../src/lib.rs")`, from that line to the first `\n}\n` after it (the function's closing brace at column 0, so `test_route`'s arms are outside the slice). An arm header is a line that, trimmed, starts with `"legendary_` and ends with `" => {`. An arm's text runs to the next header. The arm takes a host iff its text before the first `(op, args)` contains `RunnerHost`, which survives rustfmt wrapping a long decode type. Assert: every arm has an `(op, args)` (otherwise panic naming the arm: the scan broke, not the list); the set of arm names equals OPS plus CLI_ONLY_OPS; the host-taking set equals the RUNNER_HOST_OPS set.
    - Scaffold test (extend the existing `op_lists_are_sorted_unique_disjoint_and_prefixed`, or add a sibling): RUNNER_HOST_OPS is strictly sorted, every entry is in OPS or CLI_ONLY_OPS, it contains `legendary_move_install` and `legendary_eos_enable`, and it does not contain `legendary_eos_status` or `legendary_launch_options`.
    - Mutation check, not committed: delete `legendary_eos_remove` from RUNNER_HOST_OPS and confirm the scan test fails naming it. Restore it and record the check in the SUMMARY.
    - Binary test in cli.rs, `an_eos_op_is_handed_the_runner_host`: `op legendary_eos_remove '[{"confirmed":false}]' --user-data <fake> --offline` exits 0 and its stdout parses as JSON `false`. RED before the CLI change: exit 2 with stderr `legendary_eos_remove:bad-args`. Nothing is spawned, because a refused removal never runs legendary.
  </behavior>
  <action>
Crate (`gamelib-legendary/src/lib.rs`): add `pub const RUNNER_HOST_OPS: &[&str]` right after `CLI_ONLY_OPS`, holding the 20 host-taking ops listed in `<context>`, with the `legendary_` prefix, in byte order. Doc comment: these are the ops whose arguments end in the runner host (`RunnerHost`); the shell appends it for its app channels and the CLI for every op listed here; keep it sorted and a subset of OPS plus CLI_ONLY_OPS; `tests/scaffold.rs` scans `route` and fails when an arm that decodes a `RunnerHost` is missing here or a listed op's arm does not decode one. Update the comment above `route` ("Each plan adds its arms here, in step with `OPS` and `CLI_ONLY_OPS`") to also name RUNNER_HOST_OPS for an arm that takes a host. Change nothing else in the crate: no `route` arm, no decode type.

Scaffold (`gamelib-legendary/tests/scaffold.rs`): add RUNNER_HOST_OPS to the existing `use gamelib_legendary::{...}` line and write the tests from `<behavior>` with std string handling. The crate's `regex` dependency is not needed. Leave the existing assertions as they are. Run the mutation check from `<behavior>`.

CLI (`gamelib-legendary-cli/src/main.rs`): delete the CLI's own runner-op const and its doc comment (lines 44-59), and make `run_op` decide on `gamelib_legendary::RUNNER_HOST_OPS.contains(&name.as_str())`. In the module doc, replace "An op that runs legendary (the runner ops)" with wording that names `gamelib_legendary::RUNNER_HOST_OPS` (the ops that run legendary, the move and the EOS ops). Keep "pass the op's own arguments only": a host passed by hand now makes the argument count wrong, which answers `<op>:bad-args`.

CLI test (`gamelib-legendary-cli/tests/cli.rs`): add `an_eos_op_is_handed_the_runner_host` per `<behavior>` (write it first and confirm RED against the unchanged CLI list, then GREEN after).

Finally run `graphify update .` from the repo root (graphify-out is gitignored, so nothing to stage) per CLAUDE.md.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-legendary --test scaffold 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20 && cargo test -p gamelib-legendary-cli 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20 && cargo fmt -p gamelib-legendary -- --check && cargo fmt -p gamelib-legendary-cli -- --check && cd .. && grep -v '^\s*//' src-tauri/crates/gamelib-legendary-cli/src/main.rs | grep -c "RUNNER_HOST_OPS.contains" && test "$(grep -v '^\s*//' src-tauri/crates/gamelib-legendary-cli/src/main.rs | grep -cw 'RUNNER_OPS')" = 0</automated>
    Then `cd src-tauri && cargo clippy -p gamelib-legendary -p gamelib-legendary-cli --all-targets 2>&1 | grep -E "^(warning|error)" -A5 | head -40`. Fix any warning that points at a line this task changed; pre-existing warnings elsewhere are not this task's.
    Prettier: omitted. All four paths are `.rs` (no prettier parser); `cargo fmt -- --check` stands in for it.
  </verify>
  <done>Every `test result:` line of both runs reads `ok` with 0 failed. RUNNER_HOST_OPS holds exactly the 20 ops, and the scan test proves it against `route`. The mutation check (eos_remove removed) failed the scan test and is recorded in the SUMMARY. The CLI has no host list of its own, and `legendary_eos_remove` with `confirmed: false` prints `false` (it was `bad-args`). Both crates are fmt-clean. No new clippy warning on changed lines. Committed with only the four paths staged.</done>
</task>

<task type="auto">
  <name>Task 3: File the app-side twin of gap A as a pending todo</name>
  <files>.planning/todos/pending/2026-12-08-legendary-app-context-never-loads-the-library.md</files>
  <read_first>.planning/todos/pending/2026-12-02-legendary-eos-overlay-has-no-game-info-so-every-progress-line-logs-an-error.md (frontmatter template only, first 12 lines)</read_first>
  <action>
Create the todo in the template's frontmatter shape: `created` (ISO time now), `title`, `area: legendary`, `files` (`src-tauri/src/legendary_dispatch.rs (install)`, `src-tauri/crates/gamelib-legendary/src/library.rs (init)`, `src-tauri/crates/gamelib-legendary/src/game/mod.rs (game_view)`), then the three triage keys, bare, lowercase, in this order: `severity: medium`, `platform: any`, `ready: code`. The vocabulary is closed (`.planning/todos/todo-frontmatter-gate.py` line 90). If a value fails the gate, change the value. Never change the gate. Title: the app's Rust legendary context never loads the library, so install and update progress finds no game info.

Body. Problem: `legendary_dispatch::install()` builds the one `LegendaryCtx` and stores it, and no production code in `src-tauri/src` runs `library::init` or the `legendary_library_init` op (`legendary_refresh`, which also reloads it, has no app channel). So `all_games` stays empty for the app's lifetime. Evidence: the same empty library in the CLI, seen live on Windows on 2026-12-08 (Phase 91 UAT test 5), showed `Requested game <app> was not found in library` on every `legendary_install` progress tick with an empty progress title; quick task 261208-ntb fixed it for the CLI only. Unverified: whether any app path beyond the progress log (update, uninstall, anything that reads `game_view`'s `is_installed` or `install_path`) misbehaves because of it. Suggested fix: run the library load on the installed context in `install()`. It is disk-only and bounded, so it fits the Rust boot-bound rule. Add a shell test that a seeded profile's title is found after `install()`. Related, different cause: `2026-12-02-legendary-eos-overlay-has-no-game-info-...` (the overlay is not a library title).

Stage and commit this one path only.
  </action>
  <verify>
    <automated>pnpm planning-gates 2>&1 | tail -15</automated>
    If `python3` is not on PATH on this machine, run `python meta/runPlanningGates.py 2>&1 | tail -15` instead. A failure that names only a file this task did not create (for example the untracked `2026-12-07-game-page-install-info-failure-shows-generic-error.md`) is not this task's. Say so in the SUMMARY, and do not edit that file.
    Prettier: omitted. The path is under `.planning/`, which `.prettierignore` ignores (`--file-info` answers `ignored: true`).
  </verify>
  <done>The todo exists with `severity: medium`, `platform: any`, `ready: code` in that order. The todo-frontmatter gate reports no failure for it. Committed with only this path staged.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| operator argv -> CLI | `<json-args>` and the flags are untrusted input; the crate's per-op decode and validators (`is_run_safe_app_name`, `is_bounded_path`, `is_rooted`, the literal-`true` EOS confirmation) are the gate and are unchanged |
| CLI -> legendary child | the runner host (environment and PATH) a legendary child inherits, built by `runner_host` with HOME/USERPROFILE pointed at the fake home |
| CLI -> profile files | the library load reads legendary's config tree under `--user-data` |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261208-ntb-01 | Information disclosure | Task 1 library load | low | mitigate | The load reads only `LegendaryPaths` derived from `--user-data` (no snap home is passed), so it never touches the real profile. Both new binary tests root in a `FakeHome` and run the binary with `env_clear` |
| T-261208-ntb-02 | Elevation of privilege | Task 2: the host now goes to 8 more ops (move_install, the EOS install/remove/enable/disable/info ops) | low | mitigate | It is the same fake-profile host the 12 existing runner ops get. Each op's own argument validation is untouched, and move_install's old-folder delete still goes through gamelib-safety (D-30). No test runs an op that spawns: the eos_remove test sends `confirmed: false`, which runs nothing |
| T-261208-ntb-03 | Tampering (contract drift) | RUNNER_HOST_OPS vs `route` | low | mitigate | The Task 2 scan fails when a host-taking arm is missing from the list or a listed arm takes no host, and when it does not see every op's arm. The mutation check proves it fails |
| T-261208-ntb-04 | Denial of service | Boot work on every CLI invocation | low | accept | Synchronous disk reads bounded by the metadata folder listing and two JSON files. No spawn, task, timer or socket. It runs under `guarded` (shutdown registrant, panic becomes a fixed text) |
| T-261208-ntb-SC | Tampering | cargo/npm installs | low | accept | No dependency changes in any task (std-only test helpers; no Cargo.toml edit). Nothing is [ASSUMED] or [SUS], so there is no blocking checkpoint |
</threat_model>

<verification>
- `cd src-tauri && cargo test -p gamelib-legendary-cli 2>&1 | grep -E "^test result|FAILED|panicked" | tail -20`: every `test result:` reads `ok`.
- `cd src-tauri && cargo test -p gamelib-legendary --test scaffold 2>&1 | grep -E "^test result|FAILED|panicked" | tail -20`: `ok`.
- `cargo fmt -p gamelib-legendary-cli -- --check` and `cargo fmt -p gamelib-legendary -- --check`: clean.
- `git status --short` shows none of the protected paths staged or modified by this task. `git log -3 --stat` shows only this plan's paths in its commits.
</verification>

<success_criteria>
- An operator can run any legendary op through the CLI against a profile that has installs, and the op sees the installed library (gap A closed, proved by the seeded game_info test).
- Every op whose route arm takes a runner host gets one from the CLI, including move_install and the seven EOS ops (gap B closed), and a test fails the day a new host-taking arm is left out.
- The app-side library gap is captured as a triaged todo, not lost.
</success_criteria>

<output>
Create `.planning/quick/261208-ntb-load-the-legendary-library-and-complete-/261208-ntb-SUMMARY.md` when done (record both RED runs, the mutation check, and the commit hashes).
</output>

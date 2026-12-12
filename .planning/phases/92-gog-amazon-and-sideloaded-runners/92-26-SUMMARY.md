---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 26
subsystem: rust-port
tags: [rust, gog, launch, hooks, manager-hooks, comet, golden, shutdown-contract, d-13, d-16, d-17, d-20]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-24 launch::{launch, LaunchRequest, GamelibLaunchSteps, LaunchHosts}, comet's gog-comet abort id and COMET_STOP_BOUND, the tests/launch_golden rig; 92-23 game::uninstall::force_uninstall; 92-22 saves::sync_saves::sync_saves; 92-20 presence::{hook_set_presence, hook_clear_presence}, playtime::update_gog_playtime; 92-10 golden/hooks (29 cases)"
provides:
  - "launch::hooks::{GogHooks, LaunchSource, launch_request}: ManagerHooks for gog; eight methods (game_title, force_uninstall, launch_facts, launch, sync_saves, set_presence, clear_presence, update_gog_playtime); persist_bottle_wine_version and wine_settings_write keep the trait default"
  - "launch::{game_title, launch_facts, LaunchFacts}: the two reads the funnel asks before a launch"
  - "tests/golden_hooks.rs: golden/hooks replayed whole (hooks compared 29 floor 29), a one-field edit fails naming the facet"
  - "golden/hooks/deltas.json: 3 keys (gog-hooks-wire-refusals-are-the-funnels, gog-hooks-sync-saves-failure-line-has-a-fixed-word, gog-hooks-force-uninstall-pushes-the-removed-game)"
  - "tests/launch_stub.rs: the GogHooks tracer, the comet-pid-gone cases (game exit, game error) and the abort case over real stub processes"
  - "tests/shutdown_comet_stub.rs: the exit proof (launch settles inside ExitBudget::DEFAULT.drain_budget(), registrants released, comet gone, game alive)"
affects: [92-25, 92.1, 92.2]

actuals:
  tokens: 22500   # chars/4 over the added lines of the net diff in src-tauri/crates/gamelib-gog (90179 chars)
  tasks: 3
  # MEASURED: git rev-list --count 7c0f3e90cd..HEAD is 3, all 92-26 commits. The docs commit follows.
  commits: 3
plan_head_before: 7c0f3e90cd07b3c413471690bc0379aa5f739a54
plan_head_after: cb1824311cedd363563b7e70c8588c216fc0a312

tech-stack:
  added: []
  patterns:
    - "A hook other than launch is guarded work: it holds a Shutdown registrant for its lifetime through crate::guarded and any non-answer is the fixed `failed`; launch is not wrapped, because the funnel races the whole launch against the token and the game must outlive that"
    - "A hook answer that is an Err is the TS `false`: the funnel treats every Err as a failed hook, so the replay compares `false` and a separate test pins the word (`failed` for a refused or failed hook, `unavailable` for another runner, no context and the two hooks gog does not define)"
    - "Two stores with no callback (syncStore, playtimeSyncQueue) are read back after the op and compared as store writes; the scripted runner notes a save timestamp's write on the timeline where the save-sync run that earned it ends, so the log lines between runs keep their step"
    - "One stub binary is two processes: the comet case rides the process env (the host) and the game's rides the game's settings env, a later source, each with its own spawn file for its pid"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/src/launch/hooks.rs
    - src-tauri/crates/gamelib-gog/tests/golden_hooks.rs
    - src-tauri/crates/gamelib-gog/tests/shutdown_comet_stub.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/launch/mod.rs
    - src-tauri/crates/gamelib-gog/tests/launch_stub.rs
    - src-tauri/crates/gamelib-gog/tests/launch_golden/mod.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/hooks/deltas.json

key-decisions:
  - "Assumption-delta 1 (Decision 1, guarded): as planned. Every hook but launch runs under crate::guarded with its own op word (gog_hook_*); a shutdown or a refusal is the fixed `failed`. launch is unwrapped: the funnel's lead task races it against the token (funnel/run.rs), and shutdown_comet_stub.rs races it the same way"
  - "Assumption-delta 2 (Decision 2, where things sit): as planned. hooks.rs holds LaunchSource, GogHooks and launch_request; game_title, launch_facts and LaunchFacts sit in launch/mod.rs. launch_facts returns the plain LaunchFacts struct (the seam's own type has no Serialize), converted field by field in the hook"
  - "Assumption-delta 3 (Decision 3, stub cases by env): as planned. The host env names comet's case and spawn file, the game's settings env (a later source) names gogdl's, so one stub binary is two processes with two pids. The credentials comet needs are seeded in the cache, so no gogdl auth runs under either case"
  - "A `-`-leading or empty app name is `failed` before launch_request runs (T-92-144). The check is `!name.is_empty() && !name.starts_with('-')`, the plan's wording plus the empty name; it is local to hooks.rs, because the crate's is_plain_app_name is for ops and is stricter (a GOG product id and gog-redist both pass either)"
  - "sync_saves with a gogSaves that is neither null nor a list of {name, location} is `failed` with no log line (nothing in the TS handler could be handed one); a null list is the op's own `gogSaves is undefined` answer"
  - "The sync failure line carries the op's fixed word (`gog_sync_saves:failed`) in the TS frames (`Error while downloading saves for <title>. <word>` and `Error uploading saves for <title>. Error: <word>`), as legendary's hook does; the TS wrote the JS error text (delta 2)"
  - "The recorded exception case (launch--darwin--exception) rejected in the launch's settings step; launch_settings answers a value and cannot fail, so the scripted steps stand the rejection at prepare_launch, the first step that can fail, before it records its call. The exception path itself is launch::launch's and golden/launch replays it"
  - "Another runner's hook is `unavailable`; update_gog_playtime has no runner argument and routes to gog unconditionally (the TS handler did)"

patterns-established:
  - "A wire refusal is the funnel's, not a hook's: GogHooks has a typed method per hook, so the two refusal-- cases replay as `the hook is never called` and the world is untouched (key gog-hooks-wire-refusals-are-the-funnels)"
  - "A test that holds a Game process kills it on drop (KillOnDrop), so a failing assertion leaves no stub running"

requirements-completed: [STO-02]

coverage:
  - id: D1
    description: "GogHooks (ManagerHooks for gog): GogHooks::launch composes 92-24's launch::launch from the funnel's frame and answers {launched, rotated}; a `-`-leading or empty app name is failed before any launch step, another runner is unavailable"
    requirement: "STO-02"
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-gog --test launch_stub (tracer gog hooks launch launched=true class=game; a_dash_name_is_failed_before_anything_runs_and_another_runner_is_unavailable)"
        status: pass
  - id: D2
    description: "The eight gog hooks answer golden/hooks whole: 29 of 29 cases, one-field edits fail naming the facet, three named deltas"
    requirement: "STO-02"
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-gog --test golden_hooks (hooks compared 29 floor 29)"
        status: pass
  - id: D3
    description: "Comet's process is gone when the game exits or errors and when an abort ends a held game; at the exit the launch settles inside the drain bound, registrants are released, comet is gone and the game is alive"
    requirement: "STO-02"
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-gog --test launch_stub (comet_pid_is_gone_when_the_game_exits, comet_pid_is_gone_when_the_game_errors, run_abort_ends_a_held_game_and_the_launch_answers_launched); --test shutdown_comet_stub"
        status: pass
---

# Phase 92 Plan 26: GOG launch hooks Summary

**`GogHooks` answers the eight gog funnel hooks from Rust over 92-24's launch and the 92-20/22/23 functions, `golden/hooks` replays at 29 of 29 with three named differences, and comet is proven by process to die with the game and at the exit while the game survives.**

## Accomplishments

- **`launch/hooks.rs`.** `LaunchSource` (context, hosts, `--no-gui`, steps defaulting to `GamelibLaunchSteps`), `GogHooks` and `launch_request`. `launch` maps the funnel's frame, awaits `launch::launch` and answers `{launched, rotated}`; the exception path is already inside 92-24's launch, so the hook adds none. The other seven are one call each into 92-20/22/23 or `launch/mod.rs`; no installed-list, saves, presence or playtime logic is in the hook. Every hook but `launch` is `crate::guarded`.
- **`launch/mod.rs`.** The `hooks` module line and re-export, `game_title` (the library's title, the app name on a miss) and `launch_facts` (info, settings, native, the four global flags, `cliNoGui`), in the shape of legendary's.
- **`golden/hooks` at parity** (`tests/golden_hooks.rs`): all 29 cases replay through `GogHooks` over the 92-24 world, with a `Replay` over each case's recorded GOG exchanges for presence and playtime. Compared: the answer, each gogdl call and what it settled with, every request (a left-over or unrecorded one fails), the launcher calls, the Rust channels, status pushes, dialogs, general and per-game log lines, store writes (the two callback-less stores read back) and the order of all of it. Seven further tests: the manifest guard, the one-field edits, the delta tests, the fixed words, the dash name.
- **Comet and the exit** (`launch_stub.rs`, `shutdown_comet_stub.rs`): real stub processes. Comet's pid is gone after the game exits, after the game errors and after `abort_run` ends a held game (the launch answers `launched: true`). At the exit, the held launch is raced against the token as the funnel races it, `global().drain(ExitBudget::DEFAULT.drain_budget())` returns nothing held, the launch settled inside the bound, comet's pid is gone and the game's is alive (killed by the test afterwards).

## Counts and floors

`hooks compared 29 floor 29` (MANIFEST count 29, floor 29, untouched), `launch compared 56 floor 56` (untouched), every other family at its own floor. Full `cargo test -p gamelib-gog -p gamelib-gog-cli`, once, with output: 41 test binaries, 453 passed, 0 failed, exit 0. `cargo clippy -p gamelib-gog -p gamelib-gog-cli --all-targets --all-features --no-deps -- -D warnings` and `cargo fmt --check` are clean. `gogFixtureRedaction` (jest), run on its own: 20 passed, `FILES_FLOOR` 725 unchanged (no fixture file was added; `deltas.json` was already one).

## Delta keys (`golden/hooks/deltas.json`)

| Key | Cases | What |
|---|---|---|
| `gog-hooks-wire-refusals-are-the-funnels` | `refusal--darwin--forged-payload`, `refusal--darwin--unknown-op` | The TS funnel decoded the frame and threw on an unknown op and on an unknown member. `GogHooks` is typed, so the hook is never called; the replay asserts the world is untouched and the throw is the funnel's. |
| `gog-hooks-sync-saves-failure-line-has-a-fixed-word` | `sync_saves--darwin--throws-download`, `...-throws-upload` | The TS logged the JS error text; the line carries `gog_sync_saves:failed` (T-92-145). |
| `gog-hooks-force-uninstall-pushes-the-removed-game` | `force_uninstall--darwin--installed` | The recorded push carried the game as still installed after its record left `installed.json`; Rust pushes it as the library holds it after the removal (`is_installed: false`), as `golden/install`'s uninstall cases record theirs. |

`persist_bottle_wine_version` (gog has none) is parity, not a delta: the TS answered `false`, and `unavailable` is a failed hook to the funnel.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `launch_stub.rs` carries Task 3's comet cases in Task 1's commit**
- **Found during:** Task 1
- **Issue:** The comet and abort cases of Task 3 need the world helper Task 1's tracer needs (one `world_with`, a hold case, a spawn file per process), in the same file.
- **Fix:** Task 1's commit (`2156cf0f26`) holds the tracer and the comet cases together; Task 3's commit (`cb1824311c`) holds `shutdown_comet_stub.rs` and a kill-on-drop guard added to the abort test.
- **Files modified:** `src-tauri/crates/gamelib-gog/tests/launch_stub.rs`
- **Commit:** 2156cf0f26

**2. [Rule 1 - Bug] Ending a held game goes through `abort_run`, not the helper abort table**
- **Found during:** Task 1 (the abort test)
- **Issue:** The plan's `run_abort(app)` reaches helpers only; a Game-class run is in the tracked registry, so the test's first form (`ctx.runner().abort_run`) found nothing registered.
- **Fix:** The test calls `gamelib_launch::runner::call_runner::abort_run` (async, either class), which ends the game's tree through its own handle (`kill_game_tree`). The first failing runs left three held stubs running; they were killed and the test now kills its processes on drop.
- **Files modified:** `src-tauri/crates/gamelib-gog/tests/launch_stub.rs`
- **Commit:** 2156cf0f26

**3. [Rule 2 - Missing] A third delta key**
- **Found during:** Task 2
- **Issue:** `force_uninstall--darwin--installed` pushes the game as installed in the TS recording; Rust pushes it refreshed. The plan named the wire-refusal key and "other non-parity answers keyed in the same commit".
- **Fix:** `gog-hooks-force-uninstall-pushes-the-removed-game` and `gog-hooks-sync-saves-failure-line-has-a-fixed-word`, one function each in the replay, both in the Task 2 commit.
- **Files modified:** `golden_hooks.rs`, `fixtures/golden/hooks/deltas.json`
- **Commit:** 83318d083d

The rig was extended in two small ways beyond what the plan listed (`tests/launch_golden/mod.rs` is in the plan's files): the scripted runner notes the write of a save timestamp on the timeline, and a `sync_saves--*--throws-*` case breaks the bundled gogdl after `auth` answered (the way quirk (c) already does), so the save-sync run is the rejected one.

## Auth gates

None.

## Known Stubs

None. `wine_settings_write` and `persist_bottle_wine_version` answer the trait default `unavailable` on purpose (a gog method the TS manager does not define, and the Phase 98 write-back); both are pinned by `words_are_fixed` and a unit test.

## Threat Flags

None: no new endpoint, auth path or file access; the hooks call functions the earlier plans' threat models cover.

## Owed forward

- "92.1: adds the `RoutedHooks` gog arm in `src-tauri/src/legendary_hooks.rs` over `GogHooks` (shell `LaunchSource`) and updates its static side-table test in the same commit; presence and playtime move from the sidecar to gog; `wine_settings_write` stays on the sidecar until 98."
- "92.2: deletes `SidecarManagerHooks` and the TS `ManagerHooks` channel; the `refusal--` hooks cases go with it."

Also owed, from this plan's own findings:

- **92-25:** the three delta keys above belong in the phase's delta ledger; `golden_hooks.rs` holds them in `DELTAS` and `golden/hooks/deltas.json` holds their reasons.
- **92.1:** the shell's `LaunchSource` returns `Option<Arc<GogCtx>>`, the process hosts (`LaunchHosts { runner, prepare, tools }`, read at the call) and `--no-gui`; `hooks()` for the GOG arm must be handed the same `GogCtx` the cut-over ops use, because presence, the library and the installed list are state on it. Another runner's name, no context and the two undefined hooks answer `unavailable`.
- **92.1:** a hook's `Err` is any non-answer, `failed` or `unavailable`; the funnel treats both as a failed hook, so nothing in the shell may branch on the word for gog beyond logging it.
- **Phase 99 (the first run on a machine):** nothing here ran a real gogdl, comet or Galaxy; the process proofs are over the stub binary. Comet's real exit and a real `Galaxy` session at GameLib's exit are the live gate's.

## Self-Check: PASSED

The seven files named in the frontmatter exist; the three 92-26 commits (`2156cf0f26`, `83318d083d`, `cb1824311c`) are ancestors of HEAD; `golden/launch/MANIFEST.json` and `golden/hooks/MANIFEST.json` are untouched (`56/56`, `29/29`); no 92-24 or 92-26 commit touches `lib.rs`, `ctx.rs`, `Cargo.toml`, `testing.rs`, the stub, the shell, `src/` or a MANIFEST (the guard counts 0). The acceptance greps hold (one `impl ManagerHooks for GogHooks`, one `mod hooks;`, eight hook fns, no `wine_settings_write` fn, the wire-refusal key present once, no spawn, kill, env or comet-Galaxy call in `launch/*.rs`). `prettier` is omitted: every path written is Rust or a prettier-ignored fixture.

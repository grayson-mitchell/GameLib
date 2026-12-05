---
created: 2026-12-04T00:00:00.000Z
title: 'gamelib-engine-cli, gamelib-wine-cli and gamelib-info-cli enable a library testing feature'
area: build
severity: minor
platform: any
ready: code
found_by: 'quick 261204-9n8 planning census'
files:
  - src-tauri/crates/gamelib-engine-cli/Cargo.toml
  - src-tauri/crates/gamelib-wine-cli/Cargo.toml
  - src-tauri/crates/gamelib-info-cli/Cargo.toml
---

## Problem

The census `grep -n 'features = \[.*"testing"' src-tauri/crates/*-cli/Cargo.toml` prints 4 lines after quick
261204-9n8 (it printed 5 before; gamelib-steampoll-cli is gone):

- gamelib-engine-cli/Cargo.toml:14 enables gamelib-engine's `testing` feature for `gamelib_engine::testing::FixedClock`
  (main.rs:26, :82).
- gamelib-wine-cli/Cargo.toml:14-15 enables gamelib-engine's and gamelib-wine's for the same `FixedClock` (main.rs:27,
  :84).
- gamelib-info-cli/Cargo.toml:14 enables gamelib-info's for `gamelib_info::http::Replay` behind `--replay` (main.rs:151;
  gated at http.rs:294-299). Its `MemorySecretSource` is used only in drift.rs `#[cfg(test)]`.

The effect is the one 261204-9n8 removed for steampoll: in a multi-package build that includes any of these CLIs
(`cargo build --workspace`), Cargo feature unification compiles the library's test doubles into every crate that links
that library, the shell included.

## Why it is minor

None of these CLIs ships. tauri.conf.json `externalBin` lists only `binaries/gamelib-sidecar`, and release-tauri.yml's
tauri-action builds gamelib-shell alone, so no release binary links the test surface.

## Fix

The 261204-9n8 shape. Each of engine-cli and wine-cli gets its own clock on the public `gamelib_core::clock::Clock` in
place of `FixedClock`, and drops the feature. For info-cli, decide whether `Replay` becomes a non-test public item or
the `--replay` mode moves out of the binary. Check each with `cargo build -p <cli>` run alone: a multi-package
invocation turns the feature on through the library's own dev-dependency and hides a regression.

Not done in 261204-9n8 because that item was scoped to gamelib-steampoll-cli.

## Resolution (2026-12-04)

Closed by quick 261204-bju (commits 64ffff292 for gamelib-info-cli, 13fe901eb for gamelib-engine-cli and
gamelib-wine-cli).

- The premise corrected:
  - engine-cli and wine-cli used more than the test clock. Both also used gamelib-engine's gated `Replay` behind
    `--replay` (the `gamelib_engine::fetch::{Fetch, Replay}` import, gated at fetch.rs:1034-1039). The RED errors below
    show both. So the Replay decision this todo asked for on info-cli applied to all three CLIs.
  - wine-cli used nothing from gamelib-wine's own `testing` feature, which only forwards to gamelib-engine's. It drops
    that feature outright.
- The Replay decision: `--replay` moved out of the default build into each CLI's own opt-in `replay` feature. `Replay`
  was not made a non-test public item. The four options:
  - Ungating `Replay` (rejected). It would put a recorded-case fake `Http` (gamelib-info http.rs) and a fake `Fetch`
    (gamelib-engine fetch.rs) into every build of the libraries the shell links, and gamelib-engine's `url` dependency
    would stop being optional: a test double on the shipped surface, which is what this item exists to stop.
  - Deleting `--replay` from the CLIs (rejected). It loses a working operator mode and the 7 cli.rs tests that exercise
    it (info-cli 2, engine-cli 3, wine-cli 2).
  - Gating the replay tests on the feature and adding `--features` to rust-test.yml:143 (rejected). It is churn in CI,
    README.md and the rustTestWorkflow pins, and a plain local `cargo test -p <cli>` would silently skip the tests.
  - Chosen: a `replay` feature per CLI (`replay` -> the library's `testing`), off in `cargo build`, on in `cargo test`
    through the package's dev-dependency on itself. That is the self-dev-dependency pattern the libraries already use
    for `testing` and gamelib-launch uses for `harness`. Reversible: drop the feature and the self dev-dependency.
- What changed:
  - No CLI normal dependency takes a feature. Each carries a comment saying why.
  - Each CLI has a `replay` feature and a dev-dependency `<cli> = { path = ".", features = ["replay"] }`, plus a doc-only
    `src/lib.rs`. The lib target exists because Cargo ignores, with a warning ("ignoring invalid dependency ... missing
    a lib target"), a dependency on a bin-only package (measured in a toy workspace at planning).
  - Every use of `Replay` in each main.rs sits under `#[cfg(feature = "replay")]`. A default build refuses `--replay`
    with exit 2 under `#[cfg(not(feature = "replay"))]`, before the context or dispatch exist, so a run meant to replay
    never reaches the live network (for info-cli, never with the env-sourced keys either).
  - engine-cli and wine-cli have their own private `FixedClock(u64)` on the public `gamelib_core::clock::Clock`, the
    shape info-cli already had. The library's `FixedClock::new(ms)` was a constant clock (`stepping(ms, 0)`), so the
    behaviour is the same.
  - gamelib-wine/Cargo.toml's `[features]` comment no longer names the CLI and says why it stopped enabling it.
  - Cargo.lock gained 3 self-dependency lines (`"gamelib-engine-cli"`, `"gamelib-info-cli"`, `"gamelib-wine-cli"`),
    no new package. No library `.rs` file and no CLI `tests/` file changed.
- RED: with only the `features` keys dropped,
  - `cargo build -p gamelib-info-cli --locked` failed with `error[E0432]: unresolved import gamelib_info::http::Replay`
    at main.rs:45:32;
  - `cargo build -p gamelib-engine-cli --locked` failed with 5 errors: E0432 `gamelib_engine::fetch::Replay` at
    main.rs:25:36, E0432 `gamelib_engine::testing` at main.rs:26:21, and 3 follow-on E0277 (`the size for values of
    type str cannot be known`) at :97:17, :97:13 and :119:25;
  - `cargo build -p gamelib-wine-cli --locked` failed the same 5 ways at main.rs:26:36, :27:21, :100:17, :100:13 and
    :123:25.
- Proof:
  - `cargo tree -p <cli> -e normal,build,features --locked`, `feature "testing"` lines: info-cli 1 to 0, engine-cli 1
    to 0, wine-cli 3 to 0. `cargo tree --workspace -e normal,build,features --locked`: 5 to 0.
  - The census `grep -n 'features = \[.*"testing"' src-tauri/crates/*-cli/Cargo.toml` (comment lines dropped): 4 to 0.
  - Each solo `cargo build -p <cli> --locked`: no warnings.
  - Default builds print `--replay needs a build with the replay feature: cargo build -p <cli> --features replay` and
    exit 2. `--features replay` builds load the case (a missing one: `cannot read exchanges.json: entity not found`,
    exit 2). engine-cli and wine-cli still refuse a bad `--now-ms` with exit 2, and `engine_pins` with `--now-ms 1`
    exits 0 on the CLI's own clock.
  - `cargo test`: info-cli 21 unit (drift.rs, including its `Replay` and `MemorySecretSource` tests) and 11 cli passed;
    engine-cli 8 cli passed; wine-cli 5 cli passed. Each also prints two `ok. 0 passed` lines for the new lib target.
  - Guard mutations, each self dev-dependency's feature list emptied, `cargo test -p <cli> --test cli`: info-cli
    `FAILED. 10 passed; 1 failed` (replay_failure_is_reported_even_when_the_op_is_unknown); engine-cli `FAILED. 5
    passed; 3 failed` (a_missing_replay_case_exits_two, replay_fails_the_run_on_an_exchange_the_op_never_requested,
    replay_passes_when_the_leftover_exchange_is_ts_only_and_home_is_accepted); wine-cli `FAILED. 3 passed; 2 failed`
    (a_missing_replay_case_exits_two, home_and_replay_flags_are_accepted_ahead_of_the_op_error). Each was restored from
    a scratchpad copy and re-ran green.
- What ran on this Windows host:
  - the solo builds, rustfmt, and clippy 1.99.1 per CLI with and without `--all-targets` (replay on through the
    dev-dependency, and off as a default build has it): 0 warnings either way;
  - gamelib-wine: 14 `test result: ok` lines, no FAILED;
  - cargoFeatures.test.ts: 12 passed;
  - the baseline before any edit (HEAD ab527bf0c) matched planning's: every suite green, no failing names.
- Enforcement, honestly:
  - rust-test.yml:143 tests these crates in one invocation, and the CI clippy ratchet runs `--workspace
    --all-targets`. Both activate dev-dependencies, so the self dev-dependency turns `replay`, and with it the
    library's test feature, on there.
  - CI would not catch a CLI reaching for a test-only item again, or a test feature re-added to a normal dependency.
    Only a solo `cargo build -p <cli>`, or `cargo tree --workspace -e normal,build,features` (now 0 testing lines),
    sees it. Nothing in CI runs either, and no gate was added.
- Residual: a default build's `USAGE` still lists `[--replay <case-dir>]`, unchanged so cli.rs's usage assertions hold.
  The refusal message names the feature.
- No `*-cli/Cargo.toml` now enables a library test feature, so the series 261204-9n8 started is closed.

---
created: 2026-11-28T00:00:00.000Z
title: 'gamelib-steampoll-cli depends on gamelib-steampoll with the testing feature enabled'
area: steam
severity: minor
platform: any
ready: code
found_by: 'Phase 80 re-review (80-REVIEW.md A-IN-05), carried by Phase 89 D-09'
files:
  - src-tauri/crates/gamelib-steampoll-cli/Cargo.toml
---

## Problem

80-REVIEW.md lists A-IN-05 as "Not fixed": `gamelib-steampoll-cli/Cargo.toml:13` still enables the `testing` feature on
`gamelib-steampoll`, so a binary the shell ships links the test-only surface (and Cargo feature unification can turn it on
for the whole workspace build).

## Fix

Drop `features = ["testing"]` from the dependency and move whatever the CLI needs from it behind a non-test public item,
or make the CLI a dev-only tool that is not part of a release build. Check `cargo build -p gamelib-steampoll-cli`.

## Resolution (2026-12-04)

Closed by quick 261204-9n8 (commit 3dc1fb844).

- What changed:
  - The CLI's gamelib-steampoll dependency takes no feature (`gamelib-steampoll = { path = "../gamelib-steampoll" }`).
  - replay.rs's clock is its own `ReplayClock` on the public `host::Clock` (`new`, `set`, `now_ms`). The library's
    test clock stays test-only, because its `on_next_read` hook is test machinery.
  - `DownloadMonitor::inject_reading`, its `injected` map and the check in `read` are no longer gated. This is the one
    non-test public item the CLI needed, the same kind of seam as `with_windows_source`. In the app the map is empty
    and `read` falls through to the nettop monitors. The cost is one uncontended lock per read.
  - The `testing` feature's comment in gamelib-steampoll/Cargo.toml now names what it gates (the `testing` module,
    `runtime::TokioRunner`, `Facade::install_for_test` / `reset_for_test`) and who enables it (dev-dependencies only).
- The premise corrected: the CLI is not shipped.
  - tauri.conf.json `externalBin` lists only `binaries/gamelib-sidecar`, and release-tauri.yml's tauri-action builds
    gamelib-shell alone, so no release binary linked the test surface.
  - The real effect was feature unification in a multi-package build that includes the CLI (`cargo build
    --workspace`), which compiled the test doubles into the shell's gamelib-steampoll.
- RED: with only the `features` key dropped, `cargo build -p gamelib-steampoll-cli --locked` failed with
  `error[E0432]: unresolved import gamelib_steampoll::testing` at replay.rs:28:24 and `error[E0599]: no method named
  inject_reading found for reference &DownloadMonitor` at replay.rs:488:17.
- Proof:
  - `cargo tree -p gamelib-steampoll-cli -e normal,build,features`: 1 `gamelib-steampoll feature "testing"` line
    before, 0 after (the `"default"` line stays at 1).
  - All 29 timelines under gamelib-steampoll/tests/fixtures/timelines replay with exit 0, byte-identical to the HEAD
    binary's stdout (`diff -r` empty).
  - Guard mutation: with `inject_reading`'s body made `let _ = (app_id, reading);`, install-progress-nettop.json
    differed from the HEAD snapshot (`cmp`: byte 331, line 20) and its `"downSpeed"` count fell from 3 to 0. Restored
    from a scratchpad copy; the 29-timeline diff was identical again.
  - The planning probe: a clock frozen at the epoch changes 4 timelines (install-max-ticks,
    install-native-handoff-upgrade, install-steam-paused-stall, running-claim-drain-20s), so the identical diff also
    covers the clock swap.
- What ran on this Windows host:
  - the solo build, the tree, the replay diff, rustfmt, and clippy 1.99.1 over both crates with and without
    `--all-targets` (feature on through the dev-dependency, and off as the shell builds it): 0 warnings either way;
  - the steampoll suite: 23 ok lines and the same 2 Windows-local failures as before the edit
    (`on_windows_a_changed_steam_pid_is_never_adopted`, `uninstall_and_running_ops`); `--test monitor` 15 passed,
    `--test contracts` 10 passed;
  - the CLI suite: the same 5 failures as before, which are 83 deferred-items.md:8 (`env_clear` sends the replay's
    tempdir to `C:\Windows` on a non-elevated user);
  - steamPollsPortComplete.test.ts: 32 passed. Cargo.lock unchanged.
- Owed, not observed here: cli.rs and frozen_parity.rs. They run on the rust-test.yml legs; windows-latest is
  elevated.
- Enforcement, honestly:
  - rust-test.yml:143 tests gamelib-steampoll and the CLI in one invocation. The library's own dev-dependency turns
    the feature on there, so CI would not catch the CLI reaching for a test-only item again.
  - Only `cargo build -p gamelib-steampoll-cli` run alone (or `cargo test -p gamelib-steampoll-cli` alone) sees it, and
    nothing in CI runs it alone. No gate was added.
- Residual: the CLI still enables tokio's `test-util`. The replay's paused runtime (`start_paused`,
  `tokio::time::advance`) needs it. It unifies the same way into a multi-package build, never into the release shell.
  Unchanged.
- The three sibling CLIs that still enable a library's `testing` feature (gamelib-engine-cli, gamelib-wine-cli,
  gamelib-info-cli) are filed as `2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md`.

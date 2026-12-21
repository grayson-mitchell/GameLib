# Phase 98.5 deferred items

## From 98.5-01

- **Flaky shell test.** `steambridge_dispatch::tests::a_launch_after_a_timed_out_one_shares_the_resolve_still_in_flight`
  failed once in a full `cargo test --bin gamelib-shell` run on 2026-12-21 (with `steam api pin: finished after the wait` in
  its output), then passed 3 of 3 alone and 3 full runs. Timing-dependent; not caused by 98.5-01, not fixed.
- **Verify-command false positive.** A `<verify>` that fails on any line containing `panicked` fails on a passing shell test
  run, because a native-router test prints `[shell] native send handler panicked (slice panic-test)` to stderr. Filter that
  line, or match `panicked at`.

## From 98.5-05

- **Release-profile warning.** `cargo build --release --bin gamelib-shell` warns `unused import: devtools::*` at
  `src-tauri/src/login_window.rs:12`. Present in the release profile only; not one of the three secrets modules; not fixed.

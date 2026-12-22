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

## Orchestrator, wave 3 gate (2026-12-22)

- Load-sensitive, pass alone: `gamelib-depot --test fetch` `a_long_outage_after_fetching_began_demotes_no_host` / `errors_before_any_success_still_demote_a_dead_host_after_a_late_start`; jest `bridge/__tests__/helperIntegration.test.ts` REPORT_VERSION case. No 98.5 plan touches either subject.
- A cargo target directory shared between worktrees keeps binaries with `CARGO_MANIFEST_DIR` of removed worktrees (seen as `gamelib-i18n` NotFound failures). `cargo clean` fixes it.

## From 98.5-09

- **Load-sensitive Rust test.** `gamelib-steambridge --test golden_launch_flow`
  `a_deadline_that_fires_between_steps_ends_the_launch_and_a_tampered_recording_of_it_fails` failed once in a full
  workspace run with jest running beside it, then passed 15 of 15 alone. Not touched by 98.5-09.
- **Fixtures orphaned before this plan.** `src/backend/__tests__/test_data/custom_titlebar.css`,
  `.../test_data/github-api-heroic-test-data.json`, `storeManagers/steam/__tests__/fixtures/poolTestWorkerNative.js`
  and `storeManagers/steam/bridge/__tests__/fixtures/steamworksNetContextVersions.json` have no reader. Left in place.

## From 98.5-10

- **`src-tauri/crates/README.md` section 3 ("App path") is obsolete.** It tells a reader to add a `RUST_*` const,
  a zod tuple in `rustInvoke.ts`, a generated `*Args` struct and an arm in `rust_dispatch.rs`; none of the four
  exists. Not in this plan's files.
- **Stale shell comments.** About 65 comment lines in `src-tauri/src/*_dispatch.rs` still say "generated decode" or
  "generated Args" of channels that have no generated decoder.
- **`*_library_snapshot` ops.** The gog, nile and legendary ops look unused by the app since 98.5-08. This plan only
  removed their generated-contract items (the gog and nile decoders moved beside their dispatch). Phase 99.
- **Argument decoders with no sender.** The decoders moved in 98.5-10 still decode JSON built in process. Some have
  members no caller reads (`#[allow(dead_code)]`). Phase 99 can replace them with typed arguments.

## From 98.5-12, packaged build and launch smoke

- **Launch smoke skipped: Keychain prompt.** The release package reads the real Keychain (no dev vault), and a
  `SecurityAgent` process appeared while the parked app was up. Nobody was at the Mac, so the prompt was not answered and
  the app was ended with SIGTERM. The normal quit and the 5 s exit budget are unproved. Owner: the 98.5 live gate
  (98.5-14 / 98.5-15). The process list taken before the stop showed one child of the shell, its own reaper, and no
  `node` or `gamelib-sidecar`.
- The release-profile warning recorded under 98.5-05 (`unused import: devtools::*`) also shows in the packaged build.

## From 98.5-12, whole-suite run

- **One red, load-sensitive, pre-existing.** `gamelib-steambridge --test golden_launch_flow`
  `a_deadline_that_fires_between_steps_ends_the_launch_and_a_tampered_recording_of_it_fails` failed in the workspace run,
  then passed 15 of 15 on three solo runs. Owner:
  `.planning/todos/pending/2026-12-13-golden-launch-flow-deadline-fires-before-first-match-is-flaky.md`.
- The two `gamelib-depot --test fetch` demote tests recorded above passed in this run. Owner:
  `.planning/todos/pending/2026-12-19-depot-long-outage-fetch-test-flakes-under-load.md`.
- **win32 clippy ratchet not re-measured.** `meta/clippyRatchet.cjs` holds `win32: { dead_code: 5 }`, and it can only be
  measured on Windows. This phase deleted much Rust, so the count may have moved; the Windows CI leg is its measurement.
  Owner: `.planning/todos/pending/2026-12-20-clippy-ratchet-fails-on-macos-and-windows.md`, which recorded 25 before this
  phase's deletions. Its darwin half (`too_many_arguments` in `build_ctx`) no longer reproduces: darwin passes at 0.

## From 98.5-32

- **Two `gamelib-shell` tests red on the tree, unrelated to the quit.** `sidecar_absent_proof::tests::every_link_source_dispatches_in_rust`
  ("OS deep link worker: no `links_native::dispatch_from_app(` labelled \"OS deep link\"") and
  `tests::shell_source_files_names_every_shell_module_file` (`deep_link_diag.rs` and `deep_link_intake.rs` missing from
  `SHELL_SOURCE_FILES`). Found in the full `cargo test --bin gamelib-shell` run (2098 passed, 2 failed); nothing 98.5-32 touched is
  involved. Owner: whoever lands the deep-link intake files, or the 98.5 close-out run.

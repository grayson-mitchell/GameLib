---
phase: 89-steam-library-state
plan: 14
subsystem: steam-library-state
tags: [rust, steampoll, state-sink, shell, outbox-removal, run-ledger, steam]
status: complete

requires:
  - phase: 89-02
    provides: the poll crate's seams and the recorded timelines
  - phase: 89-11
    provides: StateSink, ApplyOutcome and PollRun in gamelib-steampoll, and impl StateSink for Owner
  - phase: 89-13
    provides: the owner installed in the shell before the poll host, and the steamlib facade
provides:
  - "gamelib-steampoll effects.rs: apply_effects and apply_effects_with over a StateSink and an optional PollRun, Continuation::resolve(&ApplyOutcome), emit_frontend"
  - "gamelib-steampoll testing.rs: RecordingSink (scripted ApplyOutcome per kind, records into the host's stream, hold_applies/release_applies, native_in_flight from a settable set, the statuses it was given with their runs)"
  - "PollGuard::id and positive registration ids: a poll's run generation, one counter across every kind of poll"
  - "facade::install and install_for_test take sink: Arc<dyn StateSink>; Facade.sink replaces Facade.outbox"
  - "src/steampoll_dispatch.rs: install_polls_over (the owner is the polls' sink; no owner, no facade, one log line)"
affects: [89-15, 89-18, 89-19, 89-20, 89-21]

actuals:
  tokens: 10000
  tasks: 3
  commits: 3
plan_head_before: 7f597ab1e0e8e1e056133b4a1f2eaaa9cca9bdb3
plan_head_after: 2baff198fa6b8d18a03dc45261402763b30985b7

tech-stack:
  added: []
  patterns:
    - "a poll's run generation is its Registry registration id, so one monotonic counter orders the runs of every kind of poll for the run ledger"
    - "a RecordingSink shares the RecordingHost's stream, so a timeline records state events and gameStatusUpdate in call order exactly as before"
    - "a parked apply (hold_applies) is how a test makes a poll wait between apply and its continuation, replacing the ack that never came"

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steampoll/src/effects.rs
    - src-tauri/crates/gamelib-steampoll/src/events.rs
    - src-tauri/crates/gamelib-steampoll/src/host.rs
    - src-tauri/crates/gamelib-steampoll/src/install_loop.rs
    - src-tauri/crates/gamelib-steampoll/src/install_once.rs
    - src-tauri/crates/gamelib-steampoll/src/uninstall.rs
    - src-tauri/crates/gamelib-steampoll/src/update.rs
    - src-tauri/crates/gamelib-steampoll/src/adoption.rs
    - src-tauri/crates/gamelib-steampoll/src/registry.rs
    - src-tauri/crates/gamelib-steampoll/src/dispatch.rs
    - src-tauri/crates/gamelib-steampoll/src/constants.rs
    - src-tauri/crates/gamelib-steampoll/src/testing.rs
    - src-tauri/crates/gamelib-steampoll/src/lib.rs
    - src-tauri/crates/gamelib-steampoll-cli/src/replay.rs
    - src-tauri/src/steampoll_dispatch.rs
    - src-tauri/src/main.rs
    - src-tauri/src/sidecar.rs
    - src-tauri/src/shell_state.rs
    - src-tauri/Cargo.toml
    - src/backend/__tests__/tauriShellSource.test.ts
  deleted:
    - src-tauri/crates/gamelib-steampoll/src/outbox.rs
    - src-tauri/crates/gamelib-steampoll/tests/outbox.rs
    - src-tauri/crates/gamelib-steampoll/tests/fixtures/timelines/ack-timeout-emits-anyway.json
    - src-tauri/crates/gamelib-steampoll/tests/fixtures/timelines/sidecar-not-ready-latest-wins.json
    - src-tauri/crates/gamelib-steampoll/tests/fixtures/expected-ts/ack-timeout-emits-anyway.json
    - src-tauri/crates/gamelib-steampoll/tests/fixtures/expected-ts/sidecar-not-ready-latest-wins.json

key-decisions:
  - "A poll's run generation is its Registry registration id (PollGuard::id, now positive), and the install loop takes its Slot.gen from it. Two counters (the install loop's own and the registry's) would let the ledger judge a newer run of one kind older than a run of another and drop a legitimate status"
  - "An install poll's run kind is fixed when it starts (Update when it starts watching an update, else Install). An install poll upgraded into an update keeps its kind: the ledger ranks a status only within its own kind and passes the rest, so the run is never replaced mid-way and none of its statuses is dropped"
  - "The running poll keeps host.emit_frontend: it holds no run token (RESEARCH D-09)"
  - "The polls still read native-in-flight and bridge-finalized from the TS-pushed mirrors; 89-18 switches the first to StateSink::native_in_flight, so RecordingSink carries the method but no poll calls it yet"
  - "No owner means no steampoll facade: install_polls_over takes Option<Owner> and installs nothing on None, so the rule is testable without an AppHandle"

patterns-established:
  - "The poll crate holds no transport: a state event is applied by awaiting a ready future, so there is nothing to time out, queue, replay or sequence"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "The polls apply every state event in process through StateSink::apply; Continuation::resolve reads the ApplyOutcome; the D-05 order (state applied and entry pushed before the poll's own status and notification) holds"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steampoll --test install_loop; cargo test -p gamelib-steampoll-cli --test frozen_parity (29 timelines replay equal to the frozen TS streams, ledger empty)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every poll gameStatusUpdate goes through StateSink::emit_status keyed by the poll's own run (install, update, uninstall); the running poll stays on the host"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "tests/install_loop.rs#an_install_polls_statuses_all_carry_its_run, #update_polls_are_update_runs_and_generations_only_rise; tests/contracts.rs#registration_ids_are_positive_and_rise_across_kinds"
        status: pass
    human_judgment: false
  - id: D3
    description: "outbox.rs, AckReply, StateEvent::seq, ACK_TIMEOUT_MS, RETRY_FLUSH_INTERVAL_MS, next_event_seq, PollHost::state_event and the shell's ack plumbing are gone and stay gone"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "git grep gate over crates/gamelib-steampoll, crates/gamelib-steampoll-cli and src-tauri/src (exit 1); tauriShellSource.test.ts (303 passed)"
        status: pass
    human_judgment: false
  - id: D4
    description: "With no owner installed the steampoll facade is not installed and the steampoll channels answer not-configured"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "cargo test --bin gamelib-shell steampoll_dispatch::tests::no_owner_means_no_poll_facade, #the_installed_owner_is_the_polls_sink"
        status: pass
    human_judgment: false
  - id: D5
    description: "Live behaviour of the polls over the owner (a real install, update, uninstall) is not exercised: the no-live-run window (A11) is still open and D-14 has no live gate in phase 89"
    requirement: STM-01
    verification: []
    human_judgment: true
    rationale: "No live run until 89-20 closes the window; the proof here is the 29 recorded timelines and the crate and shell tests"

duration: not recorded
completed: 2026-11-29
---

# Phase 89 Plan 14: The polls switch to the owner Summary

**The Phase 80 polls apply every library-state event in process through `StateSink` on the Rust owner: the ack, the outbox, the retry loop and `seq` are deleted from the poll crate and the shell, a poll's own statuses go through the run ledger keyed by its registration id, and the 29 recorded timelines replay unchanged.**

## Performance

- **Duration:** not recorded (the start time was not captured at the start of the run)
- **Tasks:** 3 of 3 (a tracer and two auto tasks)
- **Files:** 41 changed across the three code commits (6 deleted)

## Accomplishments

- **Tracer (Task 1).** `apply_effects` and `apply_effects_with` moved into effects.rs over `&dyn StateSink`: a `Transition` awaits `sink.apply`, refreshes the title cache from the outcome (empty keeps the cache), re-reads the bridge-finalized marker, and resolves its continuation with the `ApplyOutcome`. A `gameStatusUpdate` of a poll that holds a run goes to `sink.emit_status`, everything else to the host. `AckReply`, `StateEvent::seq` (and the `seq` fields of the three observation structs and of `update_done`, `complete`, `end_quietly`, `mac_arch_verdict_effect`, `run_mac_arch_followup`), `ACK_TIMEOUT_MS`, `RETRY_FLUSH_INTERVAL_MS`, `Registry::next_event_seq`, `PollHost::state_event` and `outbox.rs` are gone. `testing::RecordingSink` records into the host's own stream, so the `install-installed-mac-arch-32` timeline (and the 28 others) keep their record order.
- **Every poll over the sink (Task 2).** The install, update (an install poll that starts watching an update), uninstall and adoption polls hold `Arc<dyn StateSink>`; install, update and uninstall polls pass their own `PollRun`. `facade::install` and `install_for_test` take the sink and the facade holds it as `Facade.sink`; `facade::outbox()` is gone. Thirteen test files, the replay CLI and its two floor assertions (31 to 29) migrated; `tests/outbox.rs`, the two ack-only timelines with their expected-ts streams, and every divergence row they carried are deleted. lib.rs marks R1, R2 and R6 "superseded by Phase 89 (gamelib-steamlib)".
- **The shell (Task 3).** `install_polls_over` installs the steampoll facade over the owner `install_steamlib_owner` opened; with no owner it installs nothing and logs one line. Deleted from the shell: `SIDECAR_READY`, `mark_sidecar_ready`, the outbox retry loop with its slot, `STEAMPOLL_SIDECAR`, `STATE_EVENT_INVOKE_BOUND`, `STATE_EVENT_MIN_WRITE_LEFT`, `ack_from_invoke`, `ShellPollHost::state_event`, the `steamPollStateEvent` invoke branch, `set_steampoll_sidecar_state`, the READY and EOF poll hooks and their sidecar.rs calls. tauriShellSource.test.ts now asserts the identifiers' absence and the owner-as-sink install, and keeps 89-13's drain list and install-order pins.

## Verification

| Check | Result |
| --- | --- |
| `cargo test -p gamelib-steampoll` | every suite green (install_loop 50 passed with the two new run-token tests; contracts gains the registration-id test) |
| `cargo test -p gamelib-steampoll-cli` | 9 cli tests and `frozen_parity` pass: 29 timelines equal the frozen TS streams with an empty divergence ledger |
| `cargo test -p gamelib-steamlib` | all suites green |
| `cargo test --bin gamelib-shell` | 1067 passed, 0 failed, 2 ignored (1072 before: the retry-loop, outbox and ack tests are gone, two owner-as-sink tests added) |
| `cargo clippy -p gamelib-steampoll -p gamelib-steampoll-cli --all-targets -- -D warnings` | clean |
| `cargo clippy --bin gamelib-shell -- -D warnings` | the 12 pre-existing errors only (login_window/*, store_embed/state.rs, native_gamepad_shape.rs, shell_state.rs:14); none in steampoll_dispatch.rs, main.rs, sidecar.rs or in my shell_state.rs change; `--tests` adds no new finding in those files |
| `cargo fmt -p gamelib-steampoll -p gamelib-steampoll-cli --check`; `rustfmt --check` on steampoll_dispatch.rs, shell_state.rs, sidecar.rs and main.rs | clean (the generated ipc_contract.rs still differs and was left alone) |
| `jest tauriShellSource.test.ts` | 303 passed |
| `pnpm check:ipc-contract` | up to date |
| `prettier --check tauriShellSource.test.ts` and the timeline README | clean (`--file-info` reported typescript and markdown parsers) |
| code-line `git grep` gates (ack identifiers in the crates; `STATE_EVENT_INVOKE_BOUND`, `SIDECAR_READY`, `run_outbox_retry_loop`, `steamPollStateEvent` in `src-tauri/src`) | exit 1 (no match) |

Acceptance: `outbox.rs` and `tests/outbox.rs` absent; the two timelines and their expected-ts streams absent; divergences.json is `[]` (HEAD had 5 rows); `git grep 'AckReply\|fn state_event'` over the crate src returns nothing; no shell source names `steamPollStateEvent` or `STATE_EVENT_INVOKE_BOUND`; the tracer timeline's stream equals its frozen stream.

## No-live-run window (A11)

Still open, closes in 89-20. From here Rust applies and persists every poll result through the owner while the TS writers not yet converted still write the TS map and its store cell. The app is not live-run and no build is shipped (D-14). The TS `steamPollStateEvent` handler is no longer reachable from the shell; 89-15 deletes it.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] One run counter for every kind of poll**
- **Found during:** Task 1
- **Issue:** the plan keys runs by `Slot.gen` (install loop's own counter, from 0) and `PollGuard.id` (registry counter, from 0). `emit_status` adopts a run only when its generation is newer than the app's current one, and the ledger drops a status of any run that is not current. With two counters an install after an uninstall could carry a smaller number and be dropped. Generation 0 is also ignored as a token (89-10).
- **Fix:** registry ids start at 1 and are exposed as `PollGuard::id()`; the install loop registers first and takes `Slot.gen` from the guard (the lock order polls, then registry is unchanged), and `InstallPolls` lost its own `next_gen`. A test pins positive, rising ids across kinds and a status test pins the run on every poll status.
- **Files modified:** registry.rs, install_loop.rs, uninstall.rs, tests/contracts.rs, tests/install_loop.rs
- **Commit:** 6b6d5f823

**2. [Rule 3 - Blocking] The tracer's gate needs every crate test to compile**
- **Found during:** Task 1
- **Issue:** Task 1's verify runs `cargo clippy -p gamelib-steampoll --all-targets`, which compiles every test file, so the migration of all the crate's tests cannot wait for Task 2.
- **Fix:** all the crate's test migrations are in the Task 1 commit (6b6d5f823). Task 2's commit (ea1250d6f) holds the replay CLI, the fixtures and the README.
- **Commit:** 6b6d5f823, ea1250d6f

**3. [Rule 3 - Blocking] Five divergence rows, not two**
- **Found during:** Task 2
- **Issue:** the plan names the DV-80-01 rows (2). `sidecar-not-ready-latest-wins` carried three DV-80-02 rows, and `frozen_parity` fails a ledger entry whose scenario no longer exists.
- **Fix:** all five rows go; the ledger is `[]`. The timeline floor assertions in `cli.rs` and `frozen_parity.rs` drop from 31 to 29, and the timeline README loses the `sidecarReadyAtTick` and `ack` fields and the baseline-limits paragraph about the two timelines.
- **Files modified:** tests/fixtures/divergences.json, timelines/README.md, gamelib-steampoll-cli/tests/cli.rs, tests/frozen_parity.rs
- **Commit:** ea1250d6f

**4. [Rule 3 - Blocking] Dead ack code in shell_state.rs and a dev-dependency feature**
- **Found during:** Task 3
- **Issue:** with the state-event invoke gone, `SidecarState::invoke_until` and `time_left_to_write` (outside the plan's file list) had no caller and would be dead code. The new shell tests also need the steampoll crate's `facade::reset_for_test`, which is gated on the `testing` feature.
- **Fix:** deleted both from shell_state.rs (and updated the `await_reply` doc comment); added `gamelib-steampoll` with `features = ["testing"]` under the shell's `[dev-dependencies]` (no lockfile change). The `timeout_for("steamPollStateEvent")` assertions in main.rs went with the deleted branch, because the plan's final grep gate rejects the identifier on a code line.
- **Files modified:** src-tauri/src/shell_state.rs, src-tauri/src/main.rs, src-tauri/Cargo.toml
- **Commit:** 2baff198f

**Total deviations:** 4 (1 Rule 1, 3 Rule 3). **Impact:** none on behaviour beyond deviation 1, which makes the run ledger correct across poll kinds.

## Issues Encountered

None open. A failed apply cannot occur in process (`apply` returns an `ApplyOutcome`, not a `Result`), so the plan's "log once per (appId, kind) and drop" for a failed apply has nothing to act on: there is no failure channel, and nothing retries.

## Known Stubs

None.

## Threat Flags

None. No new endpoint, auth path or file access; the cross-process ack frame and its invoke branch are removed.

## Threat model

- **T-89-22** (poison event retried forever): mitigated. No retry loop, outbox or queue exists; the source gate in tauriShellSource.test.ts pins the absence of the old identifiers.
- **T-89-39** (polls with no applier, or a silent fallback to the TS handler): mitigated. No owner means no steampoll facade (`no_owner_means_no_poll_facade`), the handler invoke branch is deleted, and the installed owner is the facade's sink (`the_installed_owner_is_the_polls_sink`).
- **T-89-SC**: no package installed.

## Next Phase Readiness

89-15 deletes the TS handler (`steamPollEventRegistration.ts`, its schema, the oracle-held fixtures) and may now delete `state-events.json` with it (the Rust test is gone). 89-18 switches the install poll's native-in-flight read to `StateSink::native_in_flight` and deletes `steampoll_native_in_flight`.

## Self-Check: PASSED

- Modified files exist: effects.rs, install_loop.rs, testing.rs, registry.rs, dispatch.rs, replay.rs, steampoll_dispatch.rs, tauriShellSource.test.ts: FOUND
- Deleted files absent: outbox.rs, tests/outbox.rs, the two timelines and their expected-ts streams: CONFIRMED
- Commits 6b6d5f823, ea1250d6f, 2baff198f: FOUND (3 commits since 7f597ab1e)

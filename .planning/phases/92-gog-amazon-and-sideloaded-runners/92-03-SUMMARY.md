---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 03
subsystem: infra
tags: [rust, gamelib-gog, gogdl, op-slices, dispatch, harness, three-os-ci]

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-01 (the 92 / 92.1 / 92.2 split and the 92.2 gate contract)"
provides:
  - "gamelib-gog: OpSlice, RouteFuture, SLICES (eight slices), ops(), cli_only_ops(), runner_host_ops(), dispatch, guarded (registrant gog, D-17), dispatch_sync, TEST_OPS"
  - "gamelib-gog ctx: GogCtx, GogPaths::derive (equals the TS deriveGogPaths), Platform, KnownInstalls, runner/http/login-window port slots with with_* builders, launch accessors, four state cells"
  - "gamelib-gog runner (GogRunner, CallRunnerSeam, SeamFuture), http (gamelib-info's Http re-exported), testing helpers and the gamelib-gog-stub harness binary"
  - "gamelib-gog-cli: headless `ops` / `op <name> <json-args> --user-data <dir>` over dispatch_sync"
  - "both crates on the three-OS multi-crate rust-test step, every pin moved in one commit"
affects: [92-13, 92-14, 92-15, 92-16, 92-17, 92-18, 92-19, 92-20, 92-21, 92-22, 92-23, 92-24, 92-26, 92-25, 92.1]

actuals:
  tokens: 36000   # chars/4 over the three task commits' diffs (39869 + 87495 + 17377 chars)
  tasks: 3
  # MEASURED: git rev-list --count plan_head_before..plan_head_after. 3 of the 6 are this plan's task commits
  # (7e67bdb5f9, 7a3bc205bc, 8d13c2f4fb); the other 3 are the concurrent 91.2 session's docs commits that landed
  # on main between them (e5fd93db68, 5dc1f23c4d, 6673ff64c8).
  commits: 6
plan_head_before: 0f9e431a33f1b2b6157f36b9866254c242898a16
plan_head_after: 8d13c2f4fb3bf87451afdedf197ef5d46e8c89af

tech-stack:
  added: []
  patterns:
    - "Op slices: each op module exports `pub const SLICE: OpSlice` and a `route`; lib.rs merges them in SLICES and names no op outside TEST_OPS"
    - "Route-arm scan over comment-stripped slice sources, proved able to fail on planted text"
    - "Port slots on the context with with_* builders; defaults are the launch ones (CallRunnerSeam, launch.info.http, NoLoginWindow)"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/Cargo.toml
    - src-tauri/crates/gamelib-gog/src/lib.rs
    - src-tauri/crates/gamelib-gog/src/ctx.rs
    - src-tauri/crates/gamelib-gog/src/runner.rs
    - src-tauri/crates/gamelib-gog/src/http.rs
    - src-tauri/crates/gamelib-gog/src/testing.rs
    - src-tauri/crates/gamelib-gog/src/bin/gogdl_stub.rs
    - src-tauri/crates/gamelib-gog/tests/scaffold.rs
    - src-tauri/crates/gamelib-gog-cli/Cargo.toml
    - src-tauri/crates/gamelib-gog-cli/src/main.rs
    - src-tauri/crates/gamelib-gog-cli/tests/cli.rs
  modified:
    - src-tauri/Cargo.toml
    - src-tauri/Cargo.lock
    - src/backend/__tests__/cargoFeatures.test.ts
    - .github/workflows/rust-test.yml
    - meta/__tests__/rustTestWorkflow.test.ts
    - src-tauri/crates/README.md

key-decisions:
  - "decode and decode_one are pub in lib.rs, so a slice module (and the slices' later plans) reaches them as crate::decode without lib.rs growing"
  - "route_arms panics when an arm has no `(op, args)` call, as legendary's scan does: a later plan's arm that decodes some other way fails loudly instead of being skipped"
  - "ROADMAP gets only the `- [x] 92-03-PLAN.md` line; the 2/26 count and the collective `92-02..92-26` line stay with the orchestrator (concurrent 91.2 session)"

patterns-established:
  - "A later 92 Rust plan adds ops to its own slice module only"
  - "Fixtures-free helper tests: golden_cases_in(dir) takes a directory, so the helper contract is proved over a tempdir"

requirements-completed: []  # STO-02 spans the whole phase; this plan lays its scaffold, so the requirement is not closed here

duration: ~2h
completed: 2026-12-12
status: complete
---

# Phase 92 Plan 03: gamelib-gog and gamelib-gog-cli scaffold Summary

**Tauri-free `gamelib-gog` and `gamelib-gog-cli` in the gamelib-legendary shape: eight merged op slices (all CLI-only, D-20), port slots and state cells declared once on `GogCtx`, a transcript-replaying `gamelib-gog-stub`, a 30-test scaffold contract, and both crates on the three-OS CI step.**

## Performance

- **Tasks:** 3 of 3 (Task 1 a tracer)
- **Files modified:** 28 created and 6 modified (plus this SUMMARY and one ROADMAP line)

## Accomplishments

- The tracer: `op gog_test_echo '[{"n":7}]'` prints `7` from the CLI through `dispatch_sync`, `dispatch` and `guarded`. Re-run end to end after Task 1 (`cargo run -q -p gamelib-gog-cli --features testing -- op gog_test_echo ...` printed `7`), then expanded.
- The module tree, owners and `OpSlice` shape are fixed: `auth`, `boot`, `game`, `launch`, `library`, `presence`, `saves` and `setup` each export `SLICE` and `route`; `command`, `parse`, `runner`, `http`, `stores`, `elevation`, `redist`, `mirror`, `achievements`, `playtime` and `progress_sink` are plain modules. The four state cells (`AuthState`, `LibraryState`, `MirrorState`, `PresenceState`) sit in their own modules, field-less.
- `GogCtx` carries the runner, http and login-window slots (each with a `with_*`), accessors over the launch context (`emitter`, `ui`, `dialogs`, `clock`, `shutdown`) and `KnownInstalls`. `GogPaths::derive` equals the TS layout.
- `guarded` is the one place the D-17 shutdown contract is met: registrant `gog`, token raced, panic caught, a cancelled token starts no work.
- Scaffold results: `cargo test -p gamelib-gog -p gamelib-gog-cli` is green: **30 scaffold tests**, 7 CLI integration tests, 4 CLI unit tests. Clippy `--all-targets --all-features --no-deps -D warnings` is clean and `cargo fmt --check` passes for both crates.
- Dependency proofs: `cargo tree -p gamelib-gog -e normal` lists no `shlex`, `keyring` or `tauri` (0); `cargo tree -i gamelib-gog --workspace` lists only the two gog crates (0 others).
- **Lockfile diff: two names** (`gamelib-gog`, `gamelib-gog-cli`), no third-party package. The `cargoFeatures.test.ts` pin and header were updated; jest passes (63 tests with `rustTestWorkflow.test.ts`).
- CI: the multi-crate step name now ends `gamelib-shortcuts, gamelib-legendary and gamelib-gog crates)`, the `-p` list gains `-p gamelib-gog -p gamelib-gog-cli`, both pinned literals in `rustTestWorkflow.test.ts` moved, and `multiCrateStepTestsGog` plus an anti-vacuity test were added. `pnpm codecheck` and prettier are clean. `graphify update .` ran.

## Task Commits

1. **Task 1: Tracer, gog_test_echo from the CLI to JSON on stdout** - `7e67bdb5f9` (feat)
2. **Task 2: Module tree, op slices, port slots, state cells, golden helpers, the gogdl stub and tests/scaffold.rs** - `7a3bc205bc` (feat)
3. **Task 3: three-OS rust-test step, every pin, in one commit** - `8d13c2f4fb` (ci)

**Plan metadata:** the docs commit that carries this SUMMARY and the ROADMAP line.

## Decisions Made

See `key-decisions` above. Nothing architectural was decided beyond the plan.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The `[[bin]]` for `gamelib-gog-stub` is added in Task 2, not Task 1**
- **Found during:** Task 1
- **Issue:** The plan has Task 1 write `gamelib-gog/Cargo.toml` "declaring the whole dependency set now", but the `[[bin]]` entry points at `src/bin/gogdl_stub.rs`, which Task 2 creates. A `[[bin]]` whose path is missing fails every cargo command, and the Task 1 verify runs cargo.
- **Fix:** Task 1's `Cargo.toml` holds everything else; the `[[bin]]` block went in with the stub in Task 2. No later plan edits `Cargo.toml` either way.
- **Files modified:** `src-tauri/crates/gamelib-gog/Cargo.toml`
- **Committed in:** `7a3bc205bc`

**2. [Rule 2 - Missing critical] Small helpers the scaffold needs to prove its own contract**
- `testing::golden_cases_in(dir)` (with `golden_cases(slice)` calling it) lets the "sorted, skips MANIFEST.json and deltas.json" behaviour be proved over a tempdir without committing a fixture the plan does not list. `Transcript::gogdl_version()` reads the D-05 meta key. `OpSlice` derives `Clone, Copy`, `decode` and `decode_one` are `pub` (see key-decisions). All within `src/testing.rs` and `src/lib.rs`, files this plan owns.
- **Committed in:** `7e67bdb5f9`, `7a3bc205bc`

**3. [Rule 1 - Bug in my own first run] Source-file count threshold**
- The "scan walked the tree" guard in `nothing_under_src_reads_the_environment_except_the_stub` first demanded 25 files; the crate has 23. Lowered to 23 (the real count), still proving the walk is not vacuous.
- **Committed in:** `7a3bc205bc`

### Notes on reading the plan

- The README's CI sentence (`... are in the list above`) was updated beside the two edits the plan names.
- Wherever the plan quotes line numbers for the CI pins (`:140`, `:143`, `:228`, `:229`), the step name in the repo ended `gamelib-humble, gamelib-shortcuts and gamelib-legendary crates)`; it now ends `gamelib-shortcuts, gamelib-legendary and gamelib-gog crates)` as the plan's grep checks require.

---

**Total deviations:** 3 auto-fixed (1 Rule 3, 1 Rule 2, 1 Rule 1). **Impact on plan:** none on scope or on the later plans' contract.

## Issues Encountered

- `cargo` runs here sit behind another session's `clippy --workspace` on the shared target directory, so each build exceeded the foreground limit and was run in the background. No test failed for that reason.
- The concurrent 91.2 session's dirty files (`gamelib-i18n/src/lib.rs`, `gamelib-steaminstall/src/errors.rs`, `gamelib-steamlib/tests/persist_window.rs`, `.planning/state.json`, spike logs) were never staged; every commit used explicit paths. `src-tauri/Cargo.lock` was clean before this plan and carries only the two names.

## Known Stubs

Intentional scaffolding, each filled by the plan that owns it (no data reaches a UI):

- Every slice `route` answers the fixed `<op>:unrouted`, and every slice's `ops`, `cli_only_ops` and `runner_host_ops` are empty: `auth`, `boot`, `game`, `launch`, `library`, `presence`, `saves`, `setup` (owners in `92-PLAN-OUTLINE.md`; the Design table in the plan).
- The plain modules `command`, `parse`, `stores`, `elevation`, `redist`, `mirror`, `achievements`, `playtime`, `progress_sink` hold only a module doc (92-13, 92-14, 92-16, 92-18, 92-20, 92-21), and the four state cells have no fields yet.
- These were not appended to `.planning/WINDOWS.md`: they are the planned layout, not defects, and a dozen open entries would block `/gsd-ship` for work the next plans already own.

## Threat Flags

None. The two harness-only surfaces the threat model names (`gamelib-gog-stub` behind `required-features = ["harness"]`, and `TEST_OPS` behind `testing`) are as planned; `tests/scaffold.rs` keeps `TEST_OPS` out of the slices and scans `src/` for environment reads (the stub is the one reader).

## Owed forward

Every Rust plan (92-13 … 92-24, 92-26): adds its ops only to its own module's SLICE (`cli_only_ops`) and `route`, never edits lib.rs, ctx.rs or Cargo.toml unless it runs alone in its wave, and keeps tests/scaffold.rs green.

92.1: moves each op that gains a channel from its slice's `cli_only_ops` to `ops`, and relaxes the scaffold's empty-`ops` assertion in the same commit.

## Self-Check: PASSED

Created files exist (`gamelib-gog` and `gamelib-gog-cli` sources, `tests/scaffold.rs`, `tests/cli.rs`), and commits `7e67bdb5f9`, `7a3bc205bc` and `8d13c2f4fb` are ancestors of HEAD.

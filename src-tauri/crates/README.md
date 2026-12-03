# Moving sidecar code to Rust: the pattern

Worked example: Phase 63, the executable scanners (`gamelib-scan`, `gamelib-scan-cli`). Second
application: the Steam depot pipeline (`gamelib-depot`, Phase 73). History lives in
`.planning/phases/63-rust-migration-pattern-and-executable-scanners/`; this file is the recipe, not
the record.

## 1. Layout

The app crate (`src-tauri`) stays the workspace root. Each port adds:

| Path                          | What                                                          |
| ----------------------------- | ------------------------------------------------------------- |
| `src-tauri/crates/<name>`     | Tauri-free library. No `tauri` dependency, ever.              |
| `src-tauri/crates/<name>-cli` | Optional bin, only if `meta/` tools need the code headlessly. |

Current crates: `gamelib-scan`, `gamelib-depot`, `gamelib-steamfiles`, `gamelib-steampoll` and `gamelib-steamcm`, each with a `-cli`, and `gamelib-steamlib` (the Steam library state owner, Phase 89, no `-cli`; see the Phase 89 paragraph below), `gamelib-steamsvc` (the Steam services, Phase 90, no `-cli`; see the Phase 90 paragraph below), `gamelib-steaminstall` (Steam install, update, uninstall, verify and the depot path, Phase 90.1, no `-cli`; see the Phase 90.1 paragraph below), and the library-only `gamelib-i18n`, `gamelib-core` (traits and the shutdown budget), `gamelib-proc` (process spawning, tracking and killing), `gamelib-safety` (destructive-path guards), `gamelib-log` (the native log writer, Phase 84: format, rotation, frame contract and the renderer sanitiser, byte-equal to the TS golden), `gamelib-store` with a `gamelib-store-cli` (the native store owner, Phase 85: ordered JSON with JS number text and key order, dot-prop 6 paths and the atomic write, byte-equal to the TS golden), `gamelib-info` with a `gamelib-info-cli` (the leaf information and cache services, Phase 86: the TS `CacheStore` semantics over the store host, an `Http` seam with a request-pinning replay, and the op dispatcher) `gamelib-engine` with a `gamelib-engine-cli` (the engine services, Phase 87: the pinned fallback engine table read from `src/common/enginePins.json`, engine selection and the tool resolvers, behind the same op dispatcher), `gamelib-wine` with a `gamelib-wine-cli` (the wine, bottle and runtime services, Phase 87; may depend on `gamelib-engine`, never the reverse), `gamelib-knownfix` with a `gamelib-knownfix-cli` (the known-fix services, Phase 88: the overlay catalogue read from `src/common/knownFixOverlayCatalogue.json`, the file the TS reads too; may depend on `gamelib-engine` and `gamelib-wine`, never the reverse), `gamelib-launch` with a `gamelib-launch-cli` (the launch services, Phase 88: the dispatch skeleton and an empty op list until 88.1; may depend on the engine, wine and known-fix crates, never the reverse), `gamelib-humble` (the Humble Bundle session, library sync and key redeem, Phase 94), `gamelib-shortcuts` (the `.app`, Desktop and Steam `shortcuts.vdf` shortcut writes and icon generation, Phase 94; its own `rust-version` is 1.87 for `icns`), neither of those two depending on the other, `tauri` or `keyring`, and `gamelib-testutil` (test fixtures such as `FakeHome`). Section 2c covers core and proc.

Phase 80 is complete: `gamelib-steampoll` (with `gamelib-steampoll-cli`) is the only implementation of the Steam install, uninstall, update and running polls, the restart hold and the download monitor, and `gamelib-i18n` translates their notification text in Rust. The TS poll loops and the `GAMELIB_STEAM_POLLS` flag are deleted.

Phase 89 is complete: `gamelib-steamlib` is the one owner of the Steam library, installed state, game sessions and update state (`steamlib_*` ops over `gamelib-store`, the run ledger and the read-only mirror frames to the sidecar). It depends on `gamelib-steampoll` and nothing depends on it but the shell; `gamelib-steampoll` reaches it only through the `StateSink` trait, so the dependency is one-way. The Phase 80 state-event handler, outbox and ack are deleted.

Phase 90 adds `gamelib-steamsvc` (no `-cli`): the Steam services above the 89 owner and the CM client, that is the refresh-token source, the auth trigger and boot probe, configure and the session lifecycle, sign-in and sign-out, redeem, the Refresh inputs and the Refresh, and the guided client install. It has no `tauri` and no `keyring` dependency and reads no environment variable: the secret store, the config document, the emitter and the process spawner are the ports in `src/ports.rs`, which the shell implements. It calls `gamelib-steamcm` (through `gamelib_steamcm::asyncapi`, so a native handler on a tokio thread never meets the sync facade's `steamcm:nested-runtime` refusal) and `gamelib-steamlib`; neither calls it and nothing depends on it but the shell. Its goldens are recorded from the TypeScript under `tests/fixtures/golden/<family>/` and replayed through the one loader and scripted ports in `tests/common/mod.rs`. It sets `rust-version = "1.89"`, the same exception as `gamelib-steamcm` (steam-vent needs 1.88).

Phase 90.1 adds `gamelib-steaminstall` (no `-cli`): the Steam install, update, uninstall and verify orchestration and the depot path, above the Phase 90 services, the CM client, the depot crate, the 89 owner and the poll crate. It has no `tauri` and no `keyring` dependency and reads no environment variable: the frontend emitter, the URL opener, the helper runner, the update-prompt ack document and the install paths are the ports in `src/ports.rs`, which the shell implements; `src/prod.rs` holds the Tauri-free rest. Its op entry points are synchronous and never run inside an async task: a CM or services future goes through `gamelib_steamcm::asyncapi::call_blocking` (legal from a plain thread and from a `spawn_blocking` worker, where the sync facade and `asyncapi::block_on` refuse with `steamcm:nested-runtime`), and a depot job through `gamelib_depot::dispatch`. Nothing depends on it but the shell, and none of the crates it calls calls it. Its goldens are recorded from the TypeScript under `tests/fixtures/golden/<family>/` and replayed through the one loader and scripted ports in `tests/common/mod.rs`. It sets `rust-version = "1.89"`, the same exception as `gamelib-steamcm` and `gamelib-steamsvc`.

Every crate sets `rust-version = "1.77.2"` and the two `[lints.clippy]` deny lines
(`dbg_macro`, `todo`). Exception: `gamelib-depot`, `gamelib-depot-cli`, `gamelib-steamsvc` and `gamelib-steaminstall` set `rust-version = "1.89"`
because their dependencies need it (aes 0.9: 1.89; cbc, sha1, prost: 1.85). Adding a crate or dependency changes `Cargo.lock`: update
`EXPECTED_LOCKFILE_CRATE_NAMES` in the same commit (`cargoFeatures.test.ts` fails otherwise).

## 2. Library contract

`gamelib-scan/src/lib.rs` is the model.

- `dispatch(op: &str, args: &[Value]) -> Result<Value, String>`; `OPS` (sorted) lists the ops that
  have an app channel, `CLI_ONLY_OPS` those reachable only from the CLI.
- `dispatch` wraps the op in `catch_unwind`; a panic becomes `Err`, never a dead sidecar.
- Args are structs with `#[serde(deny_unknown_fields, rename_all = "camelCase")]`.
- Results, not errors: an unreadable file or malformed input is a normal result value
  (`readError`, `parsed: false`). `Err` is only for bad args, an unknown op or a panic. Callers
  then decide fail-open or fail-closed in one place.
- All args are strings (paths). No bytes cross the pipe.

## 2b. Destructive-path rules (Phase 82)

Anything that deletes user files goes through `gamelib-safety` (a Tauri-free crate; ops
`safety_check_removal` and `safety_remove_tree`). These rules apply to every crate that guards a
destructive operation. `gamelib-safety` stays its own crate (its CI step runs first, section 8); it
was not re-homed into `gamelib-core` in Phase 83.

Destructive guards refuse on Unknown. Readers return a tri-state (Yes | No | Unknown) or a Probe that distinguishes absent from could-not-read; a transport failure is Unknown, never the permissive answer.

One shared safe_path (gamelib-safety). Never derive a trust root from the data being validated (a manifest, a library entry, an executable path).

- Only `Yes` deletes. `Tri::and` is the Kleene AND (`No` beats `Unknown`), and `remove_tree`
  re-runs every check itself for every target in the request, so a pre-flight verdict never
  authorises a later delete. Nothing is deleted unless every target passes (D-14).
- Symlinks and junctions are unlinked, never followed (D-15): a symlinked target is removed as a
  link and its referent survives; a link inside a deleted tree is unlinked, not recursed through.
  This differs on purpose from `gamelib-steampoll`'s `guard_install_root`, which keeps
  REFUSING a symlinked install root: `gamelib-safety` unlinks it, `guard_install_root` refuses
  it, and both leave the data behind the link intact. Do not "align" one to the other.
- Comparisons use the canonical on-disk real path and compare component vectors, never string
  prefixes. On a case-insensitive volume components are NFC-normalised and case-folded. A
  canonicalisation failure other than "not found" is `Unknown`, so the op refuses (D-17).
- A trust root that exists is canonicalised with links followed. An absent trust root is placed at
  its nearest existing ancestor plus the missing names, so it can only ever admit absent targets,
  which are never deleted. A trust root that exists but cannot be resolved is `Unknown`, and so is
  an empty trust-root string.
- Another store's known install nested under, equal to, or containing the target refuses (D-16);
  a sideload folder holding a second executable or app bundle refuses as shared (D-22). Both
  over-refuse on purpose.
- The crate reads no env and no home directory: every root is a parameter. It logs nothing.
- Tests build every fixture inside `gamelib_testutil::FakeHome`, whose root is 0700 (`tempfile`'s
  default directory mode is not). Link-creating tests go through `make_dir_link` + `require_link`,
  which panics when `CI` is set and only skips locally; never early-return when a link cannot be
  made (`gamelib-steampoll/tests/acf_copies_security.rs` does, and silently passes).
- Windows expected paths are built segment by segment (`a.join("b").join("c")`), never
  `join("a/b")`. A Windows junction is made with `cmd /C mklink /J` (no privilege, no extra crate);
  a directory symlink needs `SeCreateSymbolicLinkPrivilege`.
- `cargo test -p gamelib-safety -p gamelib-testutil` is its own first step in `rust-test.yml` on
  all three OS legs, so a red crate further down cannot mask the adversarial table.

## 2c. Process lifetime and shutdown (Phase 83)

Two crates, split by what they hold:

- `gamelib-core` holds the **traits and the composition-root types**: `Clock`, `ProcessRunner`
  (with `RunOutput` and `StreamingChild`), `FrontendEmitter`, the profile path maths, and the
  `shutdown` module (`Shutdown`, `Registrant`, `ExitBudget`, `run_exit`, `global()`). It has no
  tokio runtime of its own and no Tauri.
- `gamelib-proc` **implements** them: `ProcRunner` (core's `ProcessRunner` over real children),
  the spawn classes, the `ChildSet`, the unix reaper and the per-helper Windows Job.

A domain crate (`gamelib-steampoll`, `gamelib-steamcm`, `gamelib-depot`) depends on `gamelib-core`
and never on another domain crate except through a trait. The shell wires the implementations in at
startup.

**Spawn classes.** Spawn through `gamelib-proc`, never `Command::spawn` in a domain crate.

- `SpawnClass::Helper` is something GameLib runs for itself and must clean up: its own process
  group on unix, its own kill-on-close Job on Windows, registered in `gamelib_proc::children::global()`
  so the exit path can terminate it (`ProcRunner::helper("<label>")`, `spawn_helper_tokio`).
- `SpawnClass::Game` is the user's: its own session on unix, no Job, never registered, so it
  outlives GameLib. Use it only for what must survive a quit. (Interim, D-15: games launched from
  TS still share the sidecar's fate until Phase 88 moves launch into Rust.)

**The reaper.** SIGKILL skips every exit path, so on unix GameLib re-execs its own binary with
`--gamelib-reaper` in a separate process group and keeps the write end of a pipe to it. Every
helper group is registered with it; when the pipe closes (GameLib died, however it died) the reaper
SIGTERMs the registered groups, SIGKILLs the stragglers after `REAPER_GRACE` (2 s) and exits. A
graceful quit calls `reaper::disarm()` first, so the reaper signals nothing. Windows needs no
reaper: closing the last handle to a helper's Job kills its whole tree. Never use `PR_SET_PDEATHSIG`
and never hand-roll a kill: both skip the one implementation (`kill_tree::terminate_group`, which
refuses pgid <= 1).

**The exit budget.** `handle_exit` runs `gamelib_core::shutdown::run_exit` with
`ExitBudget::DEFAULT`: 5 s in total, 1.5 s of it kept for children. Stage 1 runs every drain
concurrently with the 3.5 s drain budget (each holds a `Registrant` while it works). Stage 2 kills
the children (the sidecar group, then the `ChildSet`) with the time left, at most 1.5 s. Stage 3 is
`finish`: reaper disarm, wake-lock release, socket cleanup, then the two exit lines, then the
writer flush. Drains run on detached threads, so an overrunning one cannot hold exit past the
deadline; it is named in `still running at exit deadline: <names> (<count>)`, and `exit finished in
<ms> ms` is always logged, both through `shell_log` inside the finish stage (stderr, and
`gamelib.log` as `[Shell]` lines); `finish` is handed a `FinishContext` and ends with
`gamelib_log::flush(ctx.remaining_now())` (a deadline, so the time finish's own steps took is not
spent twice), so the writer flushes last within the one budget and holds no
`Registrant` of its own. Names and counts only, never job detail. New exit work either becomes a drain in
`handle_exit` or holds a `gamelib_core::shutdown::global()` `Registrant` while work is in flight,
and must fit that one budget. Bound boot work too: nothing at startup may wait without a limit.

**Proof.** `cargo test -p gamelib-proc` runs the orphan harness (`tests/orphans.rs`: a stand-in
parent, a SIGKILL or graceful quit, then probes that helpers and grandchildren are gone and the
`Game` tree survives) on all three OS legs as its own CI step (section 8). It proves the mechanism.
That a new call site uses `gamelib-proc` at all is discipline; nothing checks it.

## 3. App path

1. A `RUST_*` const in `src/common/types/sidecarTransport.ts` and an entry in
   `RUST_INVOKE_CHANNELS`, plus the zod args tuple for the channel in
   `src/common/types/ipc/rustInvoke.ts`.
2. `pnpm gen:ipc-contract` regenerates `src-tauri/src/ipc_contract.rs` (the `RustInvokeChannel`
   variant, its wire names and the `*Args` structs with `from_args`); `pnpm check:ipc-contract`
   is the CI gate. Commit the regenerated file.
3. A `<crate>_dispatch.rs` file in `src-tauri/src` with one `rpc_<op>` handler per channel: it
   validates through the generated `*Args::from_args` then calls `<crate>::dispatch`
   (see `scan_dispatch.rs`). Declare it next to `mod scan_dispatch;` in `main.rs`.
4. A one-line arm in `src-tauri/src/rust_dispatch.rs`:
   `RustInvokeChannel::<Op> => rpc_<op>(args),`.
5. A static parity test in the style of `src/backend/scanners/__tests__/scanChannelParity.test.ts`
   (or `steamPollChannelParity.test.ts`): `OPS` == the channel constants == the match arms, with
   an anti-vacuity check on the extractor.
6. A typed helper (`invokeScan` in `src/backend/scanners/rustScan.ts`) over `requestRustInvoke`.
7. Thin per-caller wrappers (`peScan.ts`, `importScan.ts`, `shimGenerate.ts`, `drmScanExe.ts`,
   `machoExports.ts`) each with an explicit fail-closed `catch` mapping and unchanged log text.
8. Caller tests mock `requestRustInvoke` (see `bridge/__tests__/fixtures/stubRustScan.ts`); parser
   behaviour is tested in Rust only.
9. A new crate changes `Cargo.lock`: add the new names to `EXPECTED_LOCKFILE_CRATE_NAMES` in
   `src/backend/__tests__/cargoFeatures.test.ts` in the same commit.

## 4. Headless path

- `gamelib-scan-cli`: `<op> <json-object>`, `--list`, `--ndjson` (one `{op,args}` per stdin line,
  one `{ok,...}` per line out). Exit 64 on usage errors.
- `meta/gamelibScanCli.ts` spawns it argv-form (never a shell) with a fresh
  `createFakeHomeProfile({ prefix })` per spawn; the CLI reads no profile.
- `cargo build` never runs from `meta/`: a fake HOME hides `~/.cargo`. The `scan-cli:build`
  `package.json` script builds in the real environment and is a prefix of every script needing the
  binary (`bridge-census`). A missing binary fails with that command in the message.

## 5. Fallback flag during migration

Each unit had `GAMELIB_SCANNER_<NAME>=rust|ts` and a `SCANNER_DEFAULTS` table. Defaults started at
`ts`, flipped to `rust` per unit after a clean sweep, and the whole mechanism was deleted in 63-13.
It was env-only, not AppSettings: it is a developer rollback lever with a short life, and a
persisted user setting would have needed UI, migration and a removal path.

## 6. Parity harness

- **Tier 1 (permanent).** TS-builder fixtures, a generator that ran the TS oracle to produce
  `gamelib-scan/tests/fixtures/expected.json`, Jest asserting TS == golden and
  `cargo test -p gamelib-scan --test golden` asserting Rust == golden. A deliberate divergence is a
  per-case `rustOverride` and must carry a `divergenceNote` (D-07). The normaliser (port of the old
  `scanNormalize.ts`) is the exhaustive list of what parity ignores. After the oracle was deleted
  the fixtures and `expected.json` stay; new cases are written by hand with a Rust-verified value
  and a note naming the source of truth.
- **Tier 2 (local, deleted).** A sweep diffed oracle against Rust over the real bottles with
  redacted output (hash + basename) and exit 0 clean / 1 diff / 3 no inputs. Zero inputs must fail.

## 7. Verification and deletion

- The live gate is a UAT contract authored by one plan and run by a different one, following the
  live-gate-contract-authoring standard: each item names the log line that proves the Rust path ran.
- Deletion checklist: precondition (every UAT item resolved, every default flipped, divergences
  accepted); remove call-site flag reads; `git rm` modules, oracle, generator, sweep and their tests;
  `pnpm find-deadcode` and delete fixture builders only the deleted tests used; remove package.json
  scripts and knip entries; baseline lines may only be removed.
- Deletion gate: `src/backend/__tests__/scannerPortComplete.test.ts` asserts the paths stay
  deleted, forbidden symbols are absent (comments stripped), the intended exemptions still exist,
  `expected.json` still exists, and the walk saw at least 500 files.

## 8. CI

`.github/workflows/rust-test.yml` runs, in order: `cargo test -p gamelib-safety -p gamelib-testutil`
(Phase 82, first so a red crate further down cannot mask the adversarial table), `cargo test -p gamelib-proc`
(Phase 83, the process-lifetime harness, its own step for the same reason), then an explicit
`cargo test -p gamelib-scan -p gamelib-scan-cli -p gamelib-depot -p gamelib-depot-cli -p gamelib-steamfiles -p gamelib-steamfiles-cli -p gamelib-steamcm -p gamelib-steamcm-cli -p gamelib-steampoll -p gamelib-steampoll-cli -p gamelib-i18n -p gamelib-core -p gamelib-log -p gamelib-store -p gamelib-store-cli -p gamelib-info -p gamelib-info-cli -p gamelib-engine -p gamelib-engine-cli -p gamelib-wine -p gamelib-wine-cli -p gamelib-knownfix -p gamelib-knownfix-cli -p gamelib-launch -p gamelib-launch-cli -p gamelib-humble -p gamelib-shortcuts`,
`cargo test --bin gamelib-shell` on all three legs (Windows, macOS, Linux) and `clippy --workspace` on the Windows and macOS legs. Workspace crates are not default members, so a plain
`cargo test` in `src-tauri` silently skips them. A new crate needs its own `-p` entry.

## 9. Lessons from the scanner port

- **Divergences found (D-07).** One, in `scan_steam_api_imports`: four Fallout 2 executables are
  Watcom-linked PEs whose section VirtualSize is 0. `objdump` fails ("RVA for import table not
  found") and the TS oracle reported an error; the Rust reader follows the loader rule (raw size
  spans the section) and returns ok with no imports. Rust is right; pinned by the unit test
  `zero_virtual_size_section_spans_raw_size`. The user accepted it. 103 inputs, 4 diffs, the other
  scanners 0.
- **A5 (ordinal-only static imports).** No sweep diff was attributable to it; treated as holding on
  the real corpus and still pinned by the synthetic golden `import-ordinal-mixed`.
- **Live gate passed 7 of 8.** Item 3 first failed, then passed on retest: a tier-1 known-fix
  (`CX_GRAPHICS_BACKEND`) short-circuited the code path under test. A UAT title must not be
  pre-empted by a fixes or known-fix layer that skips the path being verified; check the title's
  config before choosing it. Item 6 (the `dxmtBootUpdate` caller) was blocked and accepted: no -DXMT
  copy can be made on Wine-11.21, so that caller is covered by unit tests only.
- **Keep the exemptions explicit.** `bridgeScan.ts`, `importParse.ts` and the census objdump arm
  were deliberately kept (outside the port list); the deletion gate asserts they still exist so the
  exemption is real, not forgotten.
- **Caller-test oracles.** Deleting the oracle broke tests that used it as a mock backend; replace
  with a small stub (`stubRustScan.ts`), not a parser.

## 10. Second worked example: the depot pipeline (Phase 73)

`gamelib-depot` and `gamelib-depot-cli` replaced about 21k lines of TypeScript (manifest fetch and
parse, chunk download, decrypt and decompress, file post-processing, reconcile, ACF finalize) and a
`worker_threads` decompress pool. History lives in
`.planning/phases/73-steam-depot-download-pipeline-in-rust/`. What it added to the recipe above:

- **The `JobHost` seam.** A long job needs to call back into Node (CDN auth tokens, request codes)
  and push events (progress, warnings). The crate stays Tauri-free by taking a `JobHost` trait
  (`emit`, token and request-code calls); `src-tauri/src/depot_dispatch.rs` implements it as
  `ShellJobHost` over the two primitives the shell already had, `SidecarState::invoke` for
  request/response and `write_frame` with `kind: "send"` for events. No new transport. The event
  queue is bounded and non-blocking. `finish()` drops the sender and joins the writer, so every
  queued event reaches the pipe before the outcome response. Tests use `events::test_support`'s
  `NullHost`.
- **One unbounded run channel, cancel on EOF (D-06, D-08).** `depot_job_run` is a single
  rustInvoke on `UNBOUNDED_RUST_CHANNELS` whose response is the final outcome. There is no
  start-then-poll, so a lost event cannot strand the caller, and the sidecar keeps
  `await downloadSteamDepots(...)`. A pending Promise is not a handle, so the sidecar exit contract
  still holds. The shell owns job lifetime. When its reader hits sidecar stdout EOF it calls
  `cancel_all()` and logs `[shell] depot jobs cancelled on sidecar EOF: <n>`. At app exit the
  depot cancel-and-finalize is one of the three concurrent drains of the single 5 s exit budget
  (3.5 s drain stage, section 2c), still ahead of any kill. On the TS side, stdin-EOF abort fires the cancel and does not wait for it.
- **Capture the TS oracle before you delete it.** 73-08 ran the real TS pipeline over the
  synthetic corpus, serving chunks from a local HTTP server, and committed the result as
  `gamelib-depot/tests/fixtures/expected.json`. The Rust golden test asserts against that file. The
  oracle went in 73-19 and the golden file stays (asserted by the deletion gate). 73-10 met it with
  no `rustOverride` and no `divergenceNote`.
- **A codec-coverage corpus, not a title list (D-14).** Seven deterministic synthetic cases
  (192 KiB, built by an in-repo Rust generator and pinned by a determinism test) cover every codec
  and wrapper (VZ/LZMA, VSZa/zstd, PK zip), encrypted and plain manifests, filename collisions and
  manifest gids above 2^53. Five live titles plus a shared-redist job (73-16) then had to give
  identical file trees, SHA1s, modes and BSD flags under both pipelines.
- **Measure the research before you pin it.** CONTEXT carried spike 067b's `--cfg aes_armv8`
  rustflag, which was measured on aes 0.8.4. aes 0.9 turns on the ARMv8 backend by default, measured
  at 15.3 GiB/s AES-256-CBC with no flag. So there is no `src-tauri/.cargo/config.toml` rustflag,
  which would otherwise have leaked into the whole Tauri build.
- **MSRV is per crate, decided up front (73-01).** aes 0.9 needs Rust 1.89, and cbc, sha1 and prost
  need 1.85. The operator chose `rust-version = "1.89"` on the two depot crates only (section 1's
  exception line) over pinning older crate versions or raising the whole workspace.
- **The flag's life (D-16).** `GAMELIB_DEPOT_PIPELINE=rust|ts` was env-only, like section 5. It
  arrived in 73-13 defaulting to `ts`, was honoured by every depot entry point in 73-14, flipped
  to `rust` in 73-17 after the operator approved parity, and was deleted with every TS branch in
  73-19 after the live gate. One flag for the whole pipeline rather than one per unit: the stages
  share a job and cannot be mixed.
- **CI finds what macOS cannot.** Four CI runs were needed. One caught a real Windows defect: the
  lexical path resolver dropped the drive prefix, which could have written depot files outside the
  library. Run the crate tests on all three legs before the delete gate.
- **Retire the packaging too.** After the code went, `lzma-native` stayed behind with its SEA asset
  embedding, win32 `liblzma.dll` side-load, prebuild gate and typedef. 73-21 removed those, but
  kept `lzma`, `zstddec` and their patches, because steam-user requires both at import. Before
  deleting a dependency, check what third-party code still loads, not only first-party imports.
- **Deletion gate:** `src/backend/__tests__/depotPortComplete.test.ts`, modelled on the scanner
  gate. It also asserts the packages and patches that must stay.

## 11. Third worked example: Steam local file formats (Phase 75)

`gamelib-steamfiles` and `gamelib-steamfiles-cli` replaced the TypeScript readers and writers of
Steam's local files (`libraryfolders.vdf`, `appmanifest_*.acf`, `registry.vdf`, `localconfig.vdf`,
`installscript.vdf`, `shortcuts.vdf`), `@node-steam/vdf` and `steam-shortcut-editor`. History lives
in `.planning/phases/75-steam-local-file-formats-in-rust/`. What it added to the recipe above:

- **One lossless text-KV tree.** A single tree type that keeps ordering and formatting replaces
  three separate TS parsers; callers read it through merged and ordered views (duplicate blocks
  merge the way Steam does).
- **Lossless binary KV.** `shortcuts.vdf` round-trips byte-identically, and writes are described
  mutations (add, update, remove an entry) applied to the tree, never a re-serialise of values
  the caller did not touch.
- **Jest parity without cargo.** The TS wrappers are tested by replaying recorded Rust results
  (`tests/fixtures/rust-results.json`) against the kept goldens (`expected.json`,
  `invocations.json`), so Jest needs no Rust toolchain. `meta/gamelibSteamfilesCli.ts` re-records them.
- **Discovery by env at spawn.** The shell computes Steam directories and passes them to the
  sidecar at spawn, because settings construction runs before the RPC server exists.
- **Divergences.** The sweep and goldens found 16 divergences from the old parsers (for
  example numeric coercion, truncated manifests, duplicate blocks); each was judged against Valve KeyValues behaviour and
  operator-accepted (`75-PARITY.md`).
- **Live gate.** CI was green on all three OSes and the live macOS UAT passed 8 of 8, after which
  both D-08 flags, the oracle and the sweep were deleted; `steamFilesPortComplete.test.ts` pins that.

## 12. Fourth worked example: the Steam CM client (Phase 79)

`gamelib-steamcm` and `gamelib-steamcm-cli` (on steam-vent) replaced the `steam-user` and
`steam-session` npm packages (plus `lzma` and `zstddec`): the CM session, sign-in, Refresh,
enrichment and depot keys. History lives in
`.planning/phases/79-rust-cm-client-replacing-steam-user-and-steam-session/`. Unlike the earlier
crates, this one is **stateful**, so the recipe grew in these ways:

- **A session actor behind a backend trait.** One task owns the CM connection, logon state and
  reconnect; callers send it operations and get answers. The steam-vent calls sit behind a trait,
  so the actor is tested against a fake backend and the crate can be swapped without touching
  callers.
- **A global runtime and `block_on_guarded`.** The facade functions are synchronous for the shell.
  They run on one global tokio runtime, and `block_on_guarded` returns `steamcm:nested-runtime`
  as an error instead of panicking when it is called from inside a runtime.
- **Lifecycle hooks.** The shell must release the session at stdin EOF and at exit, and any
  owed-record restore (`RestoreOnlyWrap` on macOS) must be paid from the boot and shutdown
  paths. The host trait (`WrapHost`) is set before `steamcm_configure`, or configure fails with
  `steamcm:wrap-host-missing`.
- **A stateful ndjson CLI.** `gamelib-steamcm-cli` keeps a session across lines, so sweeps drive a
  real logon, Refresh or redeem and record the replies. `meta/gamelibSteamcmCli.ts` re-records.
- **Tier 1 goldens with recorded raw buffers.** The Jest parity fixtures replay recorded Rust
  results (`rust-results.json`) against the kept goldens (`expected.json`, `invocations.json`),
  with the raw PICS and CM buffers stored under `tests/fixtures`, so Jest needs no Rust toolchain
  and no network.

Lessons:

- Each `rustInvoke` runs on its own shell thread, so two fire-and-forget calls are not processed
  in order. Chain on the earlier answer; never assume ordering.
- steam-vent does not recover from a dead socket by itself (spike 085); the actor rebuilds the
  connection with the stored refresh token.
- Install the rustls ring provider explicitly in `main()`; with steam-vent in the build, the
  first TLS use otherwise panics (spike 082).
- A Rust reply that is `Ok` can still carry a failing `eresult` (redeem); the TS adapter must
  reject on it.
- Parity found real divergences between steam-user and the Rust client (`79-PARITY.md`); each was
  judged and accepted before the TS side was deleted. `steamCmPortComplete.test.ts` pins the
  deletion.

## 13. Fifth worked example: the logger (Phase 84)

`gamelib-log` is the one writer of `gamelib.log`, the per-game launch and runner logs and the
sidecar-forwarded log lines; the TypeScript log writer is deleted, and no TypeScript code appends to
a log file or computes a log path any more. History lives in `.planning/phases/84-logger/`. The
crate is Tauri-free and reads no environment: the log directory, user-data directory, clock and
timezone source come in through `LogConfig`. The recipe grew in these ways:

- **One writer thread, with the rules in one place.** `gamelib-log` owns the line format (byte for
  byte what the TS formatter produced), rotation, mode 0600 on new files, the per-chunk rule for raw
  game output, a rate limiter that applies to `gamelib.log` only (transcripts are never limited),
  and the tracing and `log` bridges that carry crate diagnostics (steam-vent, reqwest) into
  `gamelib.log` through one process-wide subscriber. The writer thread marks itself, so an event it
  raises is dropped instead of fed back.
- **Paths live in `gamelib-core`.** `gamelib_core::paths` (`log_dir`, `log_file`, the `LogTarget`
  set) is the only place a log path is computed; the shell, the writer and the log commands all go
  through it, and `meta/` tools mirror it rather than import it.
- **The sidecar sends frames, not files.** Sidecar `logInfo`, `logWarning` and `logError`, and every
  per-target writer, queue a bounded drop-oldest batch and send `kind:"log"` frames on the RPC
  stdout. The Rust reader validates each frame against the shared frame vectors that Jest and cargo
  both read, so the two sides cannot drift.
- **Renderer channels are native.** `logError`, `logInfo`, `showLogFileInFolder`, `getLogContent`,
  `uploadLogFile`, `getUploadedLogFiles` and `deleteUploadedLogFile` are served by the Rust native
  router on the `logger` slice; the sidecar serves none of them.
- **A minimal `StoreHost` for one store.** `uploadedLogs` needed the native logger to read and write
  its list, so `gamelib_core::store` carries the minimal core (open, atomic write, change event)
  for that one store, and phase 85 widens the same owner. The row of the phase 82 ownership table
  flips at 84.
- **A Tier 1 golden with the oracle deleted.** The committed fixtures (`cases.json`,
  `entries.json`, `expected/`) were generated from the unmodified TS writer; the TS oracle is
  deleted and the Rust golden keeps asserting against the fixtures. `loggerPortComplete.test.ts`
  pins the deletion on both halves.
- **The exit flush is explicit, not a registrant.** A permanent `Shutdown` registrant would make
  every exit report `still running at exit deadline: logger`. `run_exit` hands `finish` a
  `FinishContext`; `finish` writes the two exit lines through `shell_log` and ends with
  `gamelib_log::flush(ctx.remaining_now())` (`remaining_now` reads a deadline, not a duration taken
  at finish entry, so the flush gets only what finish's own steps left), so the writer flushes
  last, inside the one 5 s budget, with no wait of its own.

- **What reaches the uploaded file.** `gamelib.log` is posted to a public paste service, so its
  text has a boundary. The shell's own diagnostics (`shell_log`, `shell_log_detail`) and the steamcm
  crate's `diag(` lines are category-only, and `shellLogCategoryOnly.test.ts` gates both sources.
  The tracing and `log` bridges are different: their text is authored by steam-vent, reqwest and
  the other crates, WARN and above (DEBUG only under `GAMELIB_LOG_LEVEL=debug`), and is uploaded as
  is. Only CR and LF are escaped there (`Logger::log` does it), and nothing redacts a peer or URL a
  crate puts in a message. Treat a new crate dependency's WARN text as published.

Deliberate deviations from the TS writer:

- New log files are created 0600; the TS writer never set a mode.
- `gamelib.log` rotates to `.old` once per app launch (on the first write), not per write.
- The `exit finished in <ms> ms` figure is measured when `finish` starts, so it excludes the final
  flush, which is bounded by what is left of the budget.

Lessons:

- A sink partition is part of a test's contract: shell lines reach the transcript as `[shell]` and
  `gamelib.log` as `[Shell]`; crate diagnostics and sidecar log frames reach `gamelib.log` only.
  Ask a gate for a line only from a sink that carries it.
- A bridge that feeds a writer must not be able to be fed by the writer: guard the writer thread.

## 14. Sixth worked example: the Steam services (Phase 90)

`gamelib-steamsvc` is the Tauri-free home of the Steam services that sat on top of the CM client: the
session policy, the token cache, the auth trigger, the sign-in (QR, credentials, SteamGuard) and
sign-out, redeem, the guided Steam-client setup and the Refresh. The shell installs it in-process
(`steamsvc_dispatch.rs`); the TypeScript `user*`, `authTrigger`, `tokenStore`, `rustSession`,
`logonVerdict`, `anonymousClient`, `clientSetup`, `cm/` and the Refresh code are deleted by name.
History lives in `.planning/phases/90-steam-services-and-typescript-depot-path/`. Phase 90 is the
first third of STM-02: the install, update, uninstall and depot path is 90.1, launch and Mac Steam
adoption is 90.2, and 90 has no live gate of its own (its live proof rides 90.2's gate). The recipe
grew in these ways:

- **Ports, not dependencies.** The crate has no `tauri` and no `keyring` dependency and reads no
  environment variable. `ports.rs` names the seams (`CmPort`, `TokenSource`, `ConfigPort`,
  `SignInSink`, `Emitter`, `OwnerPort`, `SpawnPort`); the shell implements the token source over the
  Keychain (`steam_secrets.rs`), the config over the `steam_store` document, the sign-in sink over a
  frame, and the spawner over `gamelib-proc`. The tests run scripted ports from `tests/common`.
- **Async entry points only (P-06).** Every CM call goes through `gamelib_steamcm::asyncapi`, which
  runs on the steamcm runtime. The synchronous facade is never called from a tokio thread; the
  shell's rustInvoke handlers are plain worker threads and drive a services future with the
  facade's thread-side driver.
- **The token cache (85 SC3).** `token.rs` holds one cached read of the refresh token, a failure memo
  and an epoch: a read in flight when the epoch moves is dropped, and a successful clear caches the
  slot as empty. The Keychain source is the one the TypeScript slot store used, so there is no new
  Keychain prompt, and the keyring log line still names the trigger word beside each real round trip.
  No channel, frame, log line or `Debug` impl carries the token.
- **The configure gate.** `configure.rs` is the in-process `steamcm_configure` gate: idempotent, the
  first folder wins, and bounded (10 s configure, 5 s restore, on a spawned thread, so exit adds a
  flag and nothing more). The `WrapHost` stays set before configure, as in section 12.
- **The sign-in frame (P-10).** Rust owns the Steam sign-in epoch, so a verdict from before a
  sign-out cannot land after it. Until Phase 94 ports the sign-in probe owner, the shell's
  `ShellSignInSink` sends the labels-only `steamSignInChanged` frame and the sidecar's listener
  (`session/signInFrames.ts`, `deletedBy` 94) applies it. The frame carries nothing to re-decide.
- **Refresh is one op (P-02, P-04).** `steamsvc_refresh` runs the whole Steam Refresh in Rust: the
  token read, the logon, owned apps, PICS enrichment, the allowlist (by `include_str!`), the Mac
  32-bit known fixes (from `gamelib-knownfix`) and the apply. The facts only TypeScript holds (the
  bottle and bridge roots, the in-flight install set) are passed in by the shim. A trigger-arming
  op (`steamsvc_note_refresh_trigger`) is awaited before the cross-store fan-out, so a Refresh the
  other stores' TypeScript managers start still reaches Rust in order. The metadata apply uses
  `Store::set_if_unchanged` (P-05), so a TypeScript write between the read and the apply skips the
  apply instead of being overwritten; the residual window has a todo.
- **A scheduled TypeScript shim layer (P-01).** TypeScript that 90.1, 90.2 and Phases 94 to 98 still
  call reaches Rust through `src/backend/storeManagers/steam/session/` (`steamsvcShims.ts`,
  `sessionShim.ts`, `authTriggerShim.ts`, `refreshShim.ts`, `leaseClient.ts`, `signInFrames.ts` and the
  type files). Each shim is exactly one returned `requestRustInvoke` call, takes or returns no token,
  and is a row in `steamServicesShimSchedule.test.ts` with a `deletedBy` set to the phase of its last
  TypeScript caller (90.1 to 98). The dependency-injection slot names `steamUser`, `anonymousClient`
  and `steamSession.authTrigger` were kept and retyped, because many call sites use them and
  renaming them is expensive to undo. A new survivor needs a schedule row or the gate fails.
- **Timeouts (P-08).** A native invoke has no shell timeout, so `steamsvc_session_acquire` and
  `steamsvc_refresh` use the long rustInvoke ceiling (10 minutes); the Keychain read and the CM
  logon are bounded in Rust.
- **The retired channels (P-11).** The twenty `steamcm_*` channels that carried a token or a session
  policy decision, plus `steamlib_apply_refresh`, are unregistered: the constants, the zod entries,
  the generated contract, the router arms and the handlers are gone (226 channels). The eight kept
  `steamcm_*` channels (the lease release and the lease-bound and anonymous reads that the scheduled shims still call) and
  the seven `steamsvc_*` channels remain. The crate ops stay, for the CLI and the in-process callers.
  `ipc_contract.rs` names no refresh token, and a test says so.
- **Goldens recorded from the TypeScript.** Ten families (`token`, `trigger`, `probe`, `session`,
  `signin_qr`, `signin_credentials`, `signout`, `redeem`, `refresh`, `client_setup`) under
  `tests/fixtures/golden`, each with a `MANIFEST.json` count and floor. The TypeScript oracles are
  retired (compare mode only) and `steamServicesPortComplete.test.ts` pins the deletion. The crate
  doc maps each 90.2 live-gate item to the families and cases to check first.
- **The deletion gate.** `steamServicesPortComplete.test.ts` asserts every SC3 path is gone, the
  forbidden symbols and the retired channel constants are absent from non-test source, the crate,
  the golden manifests and the shim files are kept, the walk is at or above its floor, and a planted
  empty walk fails. `pnpm find-deadcode` and `backend-di-ceilings` stay green.

Planning decisions (recorded here so 90.1, 90.2 and the later phases read them):

| ID   | Decision                                                                                                                                                                                                                                                     |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| P-01 | SC3 holds by name; survivors in `steam/session/` are scheduled in `steamServicesShimSchedule.test.ts`; the DI slot names are kept and retyped.                                                                                                               |
| P-02 | Refresh is one rustInvoke op behind the `refreshLibrary` manager shim (`deletedBy` 98) plus the awaited trigger arm; the cross-store fan-out is TypeScript until 98. Sign-off: user-approved 2026-12-02 as D-24 (90-CONTEXT); the wording stands as planned. |
| P-03 | The bridge launch-target backfill runs after the Refresh apply, on an open-session lease, fail-soft (todo filed in 90-13).                                                                                                                                   |
| P-04 | Refresh inputs: the allowlist by `include_str!`, the Mac 32-bit fixes via `gamelib-knownfix`; the bottle and bridge roots and in-flight set are passed by the shim.                                                                                          |
| P-05 | `Store::set_if_unchanged` guards the metadata apply; the residual window is a todo.                                                                                                                                                                          |
| P-06 | `gamelib_steamcm::asyncapi` for every CM call; never the sync facade on a tokio thread.                                                                                                                                                                      |
| P-07 | `clientSetup` is ported; `setupDownloads.ts` stays for `provisionBottle.ts` and leaves in 96 (90.1's planner takes it off 90.1's list).                                                                                                                      |
| P-08 | Native invokes have no shell timeout; `steamsvc_session_acquire` and `steamsvc_refresh` use the long rustInvoke timeout.                                                                                                                                     |
| P-09 | Humble reads `isLoggedIn` from the shim (Phase 94's lane).                                                                                                                                                                                                   |
| P-10 | Rust owns the Steam sign-in epoch; the `steamSignInChanged` frame carries it to the TypeScript probe; the listener's `deletedBy` is 94.                                                                                                                      |
| P-11 | The 21 retired rustInvoke channels (twenty `steamcm_*` and `steamlib_apply_refresh`); the kept ones are scheduled.                                                                                                                                           |
| P-12 | The D-07 reassignment table (90-03): the 89 survivor rows re-scheduled to the phase of each last TypeScript caller, the store mirrors, the 82 ownership table.                                                                                               |
| P-13 | The no-live-run window from 90-15 to 90-18: sign-in was native while the sidecar still ran its own session policy; closed in code by 90-18, first live proof in 90.2's gate.                                                                                 |

Lessons:

- Re-schedule a survivor's `deletedBy` to the phase of its last caller at the time you read it, not
  the phase that created it. A census that pins an older number (the 89 `steamLibPortComplete` D-30
  rows) goes red the moment a later plan moves one.
- A type-only relocation is a `member: true` relocated schedule row; a channel retired from the
  transport keeps its crate op, and the parity test names the kept and the retired ops separately.
- Prove a token channel is gone from the generated contract, not from the TypeScript that no longer
  calls it.

# Moving sidecar code to Rust: the pattern

Worked example: Phase 63, the executable scanners (`gamelib-scan`, `gamelib-scan-cli`). Second
application: the Steam depot pipeline (`gamelib-depot`, Phase 73). History lives in
`.planning/phases/63-rust-migration-pattern-and-executable-scanners/`; this file is the recipe, not
the record.

The `*PortComplete.test.ts` deletion gates named below were removed in Phase 99 (99-12), once the
TypeScript tree they guarded was gone. The source rules from them that still apply are enforced by
`meta/__tests__/rustSourceRules.test.ts`.

## 1. Layout

The app crate (`src-tauri`) stays the workspace root. Each port adds:

| Path                          | What                                                          |
| ----------------------------- | ------------------------------------------------------------- |
| `src-tauri/crates/<name>`     | Tauri-free library. No `tauri` dependency, ever.              |
| `src-tauri/crates/<name>-cli` | Optional bin, only if `meta/` tools need the code headlessly. |

Current crates: `gamelib-scan`, `gamelib-depot`, `gamelib-steamfiles`, `gamelib-steampoll` and `gamelib-steamcm`, each with a `-cli`, and `gamelib-steamlib` (the Steam library state owner, Phase 89, no `-cli`; see the Phase 89 paragraph below), `gamelib-steamsvc` (the Steam services, Phase 90, no `-cli`; see the Phase 90 paragraph below), `gamelib-steaminstall` (Steam install, update, uninstall, verify and the depot path, Phase 90.1, no `-cli`; see the Phase 90.1 paragraph below), `gamelib-steamlaunch` (Steam launch, stop, the launch watch, the Mac-native direct launch, Mac Steam adoption and the route verdict, Phase 90.2, no `-cli`; see the Phase 90.2 paragraph below), `gamelib-steambridge` with a `gamelib-steambridge-cli` (the Steam bridge install, Phase 95; see the Phase 95 paragraph below), and the library-only `gamelib-i18n`, `gamelib-core` (traits and the shutdown budget), `gamelib-proc` (process spawning, tracking and killing), `gamelib-safety` (destructive-path guards), `gamelib-log` (the native log writer, Phase 84: format, rotation, frame contract and the renderer sanitiser, byte-equal to the TS golden), `gamelib-store` with a `gamelib-store-cli` (the native store owner, Phase 85: ordered JSON with JS number text and key order, dot-prop 6 paths and the atomic write, byte-equal to the TS golden), `gamelib-info` with a `gamelib-info-cli` (the leaf information and cache services, Phase 86: the TS `CacheStore` semantics over the store host, an `Http` seam with a request-pinning replay, and the op dispatcher) `gamelib-engine` with a `gamelib-engine-cli` (the engine services, Phase 87: the pinned fallback engine table read from `src/common/enginePins.json`, engine selection and the tool resolvers, behind the same op dispatcher), `gamelib-wine` with a `gamelib-wine-cli` (the wine, bottle and runtime services, Phase 87; may depend on `gamelib-engine`, never the reverse), `gamelib-knownfix` with a `gamelib-knownfix-cli` (the known-fix services, Phase 88: the overlay catalogue read from `src/common/knownFixOverlayCatalogue.json`, the file the TS reads too; may depend on `gamelib-engine` and `gamelib-wine`, never the reverse), `gamelib-launch` with a `gamelib-launch-cli` (the launch services, Phase 88: the dispatch skeleton and an empty op list until 88.1; may depend on the engine, wine and known-fix crates, never the reverse), `gamelib-humble` (the Humble Bundle session, library sync and key redeem, Phase 94), `gamelib-shortcuts` (the `.app`, Desktop and Steam `shortcuts.vdf` shortcut writes and icon generation, Phase 94; its own `rust-version` is 1.87 for `icns`), neither of those two depending on the other, `tauri` or `keyring`, `gamelib-legendary` with a `gamelib-legendary-cli` (the Epic Games services over the legendary runner, Phase 91: `OPS` for the ops with an app channel and `CLI_ONLY_OPS` for the rest, a `harness`-only `gamelib-legendary-stub` that replays recorded transcripts; `OPS` is all 27 ops that have an app channel (every channel the TS router and the native handlers use) and `CLI_ONLY_OPS` the other 12, held to the `RUST_LEGENDARY_*` constants and the shell arms by `legendaryChannelParity.test.ts`; the TS Epic manager is a thin router over `rustInvoke` shims and the Rust-fed mirror (deletedBy 98), the Epic TypeScript it replaced was deleted in 91.2 (D-42, `292424bafc`), and the goldens under `gamelib-legendary/tests/fixtures/golden` with their `deltas.json` are the behaviour record; may depend on `gamelib-launch`, `gamelib-proc`, `gamelib-store`, `gamelib-core`, `gamelib-engine`, `gamelib-info`, `gamelib-wine`, `gamelib-knownfix` and `gamelib-safety` (the census source, 92.2-21), never the reverse), `gamelib-gog` with a `gamelib-gog-cli` (GOG over gogdl and comet, Phase 92: its op slices merge in `SLICES`, every op is CLI-only until 92.1, and `gamelib-gog-stub` is harness-only; may depend on `gamelib-launch`, `gamelib-proc`, `gamelib-store`, `gamelib-core`, `gamelib-engine`, `gamelib-info`, `gamelib-wine`, `gamelib-knownfix`, `gamelib-log` and `gamelib-safety`, never the reverse), `gamelib-nile` with a `gamelib-nile-cli` (Amazon services over nile, Phase 92.2: Tauri-free, CLI-only until 92.3 adds its shell arms, and `gamelib-nile-stub` is harness-only; the same dependency allowance as `gamelib-gog`, never the reverse), `gamelib-signin` (the sign-in probe's epochs, verdict, outcomes and pass; a leaf on `gamelib-core`, serde, serde_json, tokio and futures-util only, no store crate; the pass creates bounded per-probe timers and two token-bounded tasks and holds a shutdown Registrant; wired in 92.3), `gamelib-sideload` (the sideloaded-game library, uninstall through `gamelib-safety`, `launchGame` and the `ManagerHooks` implementation, Phase 92.2: Tauri-free, no binary and no CLI, wired in 92.3; the same dependency allowance as `gamelib-nile`, never the reverse), `gamelib-downloads` (the download manager, Phase 93, no `-cli`; see the Phase 93 paragraph below), `gamelib-app` (the shell's pure app logic, Phase 98: state machines and functions the Node sidecar used to run, each pinned to goldens recorded from the real TypeScript, starting with the connectivity monitor; a leaf on serde and serde_json only, no `tauri`, no clock, no network and no task, timer or child process of its own, so the shell owns every spawn and timer and feeds results back in as events; wired in 98-09), and `gamelib-testutil` (test fixtures such as `FakeHome`). Section 2c covers core and proc.

Phase 80 is complete: `gamelib-steampoll` (with `gamelib-steampoll-cli`) is the only implementation of the Steam install, uninstall, update and running polls, the restart hold and the download monitor, and `gamelib-i18n` translates their notification text in Rust. The TS poll loops and the `GAMELIB_STEAM_POLLS` flag are deleted.

Phase 89 is complete: `gamelib-steamlib` is the one owner of the Steam library, installed state, game sessions and update state (`steamlib_*` ops over `gamelib-store`, the run ledger and the read-only mirror frames to the sidecar). It depends on `gamelib-steampoll` and `gamelib-safety` (its census source, 92.2-21) and nothing depends on it but the shell; `gamelib-steampoll` reaches it only through the `StateSink` trait, so the dependency is one-way. The Phase 80 state-event handler, outbox and ack are deleted.

Phase 90 adds `gamelib-steamsvc` (no `-cli`): the Steam services above the 89 owner and the CM client, that is the refresh-token source, the auth trigger and boot probe, configure and the session lifecycle, sign-in and sign-out, redeem, the Refresh inputs and the Refresh, and the guided client install. It has no `tauri` and no `keyring` dependency and reads no environment variable: the secret store, the config document, the emitter and the process spawner are the ports in `src/ports.rs`, which the shell implements. It calls `gamelib-steamcm` (through `gamelib_steamcm::asyncapi`, so a native handler on a tokio thread never meets the sync facade's `steamcm:nested-runtime` refusal) and `gamelib-steamlib`; neither calls it and nothing depends on it but the shell. Its goldens are recorded from the TypeScript under `tests/fixtures/golden/<family>/` and replayed through the one loader and scripted ports in `tests/common/mod.rs`. It sets `rust-version = "1.89"`, the same exception as `gamelib-steamcm` (steam-vent needs 1.88).

Phase 90.1 adds `gamelib-steaminstall` (no `-cli`): the Steam install, update, uninstall and verify orchestration and the depot path, above the Phase 90 services, the CM client, the depot crate, the 89 owner and the poll crate. It has no `tauri` and no `keyring` dependency and reads no environment variable: the frontend emitter, the URL opener, the helper runner, the update-prompt ack document and the install paths are the ports in `src/ports.rs`, which the shell implements; `src/prod.rs` holds the Tauri-free rest. Its op entry points are synchronous and never run inside an async task: a CM or services future goes through `gamelib_steamcm::asyncapi::call_blocking` (legal from a plain thread and from a `spawn_blocking` worker, where the sync facade and `asyncapi::block_on` refuse with `steamcm:nested-runtime`), and a depot job through `gamelib_depot::dispatch`. Nothing depends on it but the shell, and none of the crates it calls calls it. Its goldens are recorded from the TypeScript under `tests/fixtures/golden/<family>/` and replayed through the one loader and scripted ports in `tests/common/mod.rs`. It sets `rust-version = "1.89"`, the same exception as `gamelib-steamcm` and `gamelib-steamsvc`.

Phase 90.2 adds `gamelib-steamlaunch` (no `-cli`): the Steam launch path above the 89 owner, the Phase 90.1 install crate, the launch funnel's flights (`gamelib-launch`), the poll crate and the CM client, that is the route verdict, metadata and platform capture, Play and its single flight, the per-launch watch, Stop for Steam-launched games, the Mac-native direct launch and Mac Steam adoption with restart-on-Play. It has no `tauri` and no `keyring` dependency: the shell builds its ports and per-boot hosts once (`ctx::production`) and calls it through nine `steamlaunch_*` channels. It calls the crates above directly, none of them calls it, and nothing depends on it but the shell. Its goldens are recorded from the TypeScript under `tests/fixtures/golden/<family>/` and replayed through the one loader and scripted ports in `tests/common/mod.rs`. It sets `rust-version = "1.89"`, the same exception as `gamelib-steaminstall`.

Phase 95 adds `gamelib-steambridge` (with `gamelib-steambridge-cli`): the Steam bridge install path (a Windows Steam game run in a per-game CrossOver bottle with GameLib's own `steam_api` shim), moved from TypeScript across Phases 95 to 97. It is Tauri-free and sits above `gamelib-steaminstall` (bottle facts and the installdir rules) and the `gamelib-steamlib` owner (and, from 95-03, `gamelib-scan`), plus `gamelib-store` and `gamelib-core`. The `.bridge` verdict schema (`steam_metadata.<appId>.bridge`, its shape and zod rules) and, from 95-07, the generated shim tables live here; `gamelib-steamlaunch` is the one crate that depends on it (it reads the verdict schema from `gamelib_steambridge::verdict`, with no re-export), and nothing this crate calls calls it back. It never calls TS: there is no reverse channel from the crate or the shell into the sidecar for bridge work. Its one persisted write path goes through the `BridgeStore` port and touches only the `.bridge` sub-record of the entry. The shell builds the context once at boot (`steambridge_dispatch.rs`) and calls it in process through its `steambridge_*` ops (`gamelib_steambridge::ops::OPS`; since 98.4-12 no `rustInvoke` channel names one). Its goldens are recorded from the TypeScript under `tests/fixtures/golden/<family>/`. It sets `rust-version = "1.89"`, the same exception as `gamelib-steaminstall`.

Phase 93 adds `gamelib-downloads` (no `-cli`): the download manager, that is the persisted queue and finished list, the queue rules, the stall watchdog and the actor that runs them. It has no `tauri` dependency and depends on no runner crate: it reaches a runner, the shell, the renderer and the clock only through the traits in `src/ports.rs`, which the shell implements (`src-tauri/src/downloads_*.rs`), and it persists only through `gamelib-store`. Its workspace dependencies are `gamelib-core`, `gamelib-store`, `gamelib-i18n` and `gamelib-log`. Its goldens were recorded from the TypeScript under `tests/fixtures/golden/<family>/`.

Every crate sets `rust-version = "1.77.2"` and the two `[lints.clippy]` deny lines
(`dbg_macro`, `todo`). Exception: `gamelib-depot`, `gamelib-depot-cli`, `gamelib-steamsvc`, `gamelib-steaminstall`, `gamelib-steambridge`, `gamelib-steambridge-cli` and `gamelib-steamlaunch` set `rust-version = "1.89"`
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
- `gamelib-steambridge-cli`: `<op> <json-object>` and `--list` (no `--ndjson`); its one op, `verdict_parse`, reads a raw
  `.bridge` record through `parse_bridge_verdict` and prints it or `null`. Exit 2 on a bad argument, 64 on usage errors.
  `pnpm steambridge-cli:build` builds it.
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
`cargo test -p gamelib-scan -p gamelib-scan-cli -p gamelib-depot -p gamelib-depot-cli -p gamelib-steamfiles -p gamelib-steamfiles-cli -p gamelib-steamcm -p gamelib-steamcm-cli -p gamelib-steampoll -p gamelib-steampoll-cli -p gamelib-steamlib -p gamelib-steamsvc -p gamelib-steaminstall -p gamelib-steambridge -p gamelib-steambridge-cli -p gamelib-steamlaunch -p gamelib-i18n -p gamelib-core -p gamelib-log -p gamelib-store -p gamelib-store-cli -p gamelib-info -p gamelib-info-cli -p gamelib-engine -p gamelib-engine-cli -p gamelib-wine -p gamelib-wine-cli -p gamelib-knownfix -p gamelib-knownfix-cli -p gamelib-launch -p gamelib-launch-cli -p gamelib-humble -p gamelib-shortcuts -p gamelib-legendary -p gamelib-legendary-cli -p gamelib-gog -p gamelib-gog-cli -p gamelib-nile -p gamelib-nile-cli -p gamelib-signin -p gamelib-sideload -p gamelib-downloads -p gamelib-app --no-fail-fast`,
`cargo test --bin gamelib-shell` on all three legs (Windows, macOS, Linux) and `clippy --workspace` on the Windows and macOS legs. Workspace crates are not default members, so a plain
`cargo test` in `src-tauri` silently skips them. A new crate needs its own `-p` entry (`gamelib-legendary`, `gamelib-legendary-cli`, `gamelib-gog`, `gamelib-gog-cli`, `gamelib-nile`, `gamelib-nile-cli`, `gamelib-signin`, `gamelib-sideload` and `gamelib-app` are in the list above).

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
  apply instead of being overwritten; the apply first waits, bounded, for every store frame the shell
  has already received, so a TypeScript write queued but not yet applied also wins, and only a frame
  still in the sidecar's pipe can land after the apply.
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
| P-05 | `Store::set_if_unchanged` guards the metadata apply, which first waits for received store frames; residual: a frame still in the pipe.                                                                                                                       |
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

## 15. Seventh worked example: Steam install, update, uninstall and the depot path (Phase 90.1)

`gamelib-steaminstall` is the Tauri-free home of the Steam install path that ran in the sidecar: native depot install,
the setting-OFF hand-off to Steam, resume and cancel-delete, update detection, the update itself and its estimate, the
pre-launch update prompt's decision, uninstall, verify, the redistributables (including the 228980 shared-redist
download, D-09) and the bridge's depot jobs. The shell installs it in-process (`steaminstall_dispatch.rs`); the
TypeScript `depot/`, `depotRust/`, the install, update and uninstall flows and the sixteen named helper files are
deleted by name with their sidecar registrations. History lives in
`.planning/phases/90.1-steam-install-update-uninstall-and-the-depot-path/`. Phase 90.1 is the second third of STM-02;
like 90 it has no live gate of its own (D-03), and its live proof rides 90.2's gate. The recipe grew in these ways:

- **Ports, and a narrow CM port of its own.** The crate calls `gamelib-steamcm`, `gamelib-steamsvc`,
  `gamelib-steamlib`, `gamelib-depot`, `gamelib-steamfiles`, `gamelib-steampoll`, `gamelib-safety`, `gamelib-store`,
  `gamelib-i18n` and `gamelib-core`, and none of them calls back; nothing
  but the shell depends on it (D-04, D-17). `ports.rs` names the seams (`InstallCm`, `LibOwner`, `PollOps`,
  `SafetyOps`, `HelperRun`, `Frontend`, `Opener`, `PromptAcks`, `Sleeper` and the job runner) and `InstallCtx`
  bundles them; `prod.rs` holds the Tauri-free production implementations. Phase 90's `CmPort` was not extended: the
  crate owns `InstallCm`, which takes leases through the services' session policy and reads through
  `gamelib_steamcm::asyncapi`, so the four existing `CmPort` impls were left alone.
- **The sync-entry rule and `call_blocking`.** Every op entry point is synchronous and runs on its own plain thread or
  a `spawn_blocking` worker, never inside an async context. A CM or services future goes through
  `asyncapi::call_blocking`, which spawns it on the steamcm runtime and waits off-runtime on a oneshot (measured: a
  tokio `blocking_recv` is accepted on another runtime's `spawn_blocking` worker, where `asyncapi::block_on` refuses
  with `steamcm:nested-runtime`). `tests/call_blocking.rs` pins it.
- **The in-process depot host.** `host.rs`'s `InProcessJobHost` implements `gamelib-depot`'s `JobHost` with no Node
  round trip: progress goes to the crate's sink and the manifest request code is asked of the CM in-process, for each
  depot's owner app on the plan's branch (a `CodeScope`), with the TS reply mapping (EResult 40 blocked,
  `transient:<kind>` otherwise). The install-root guard runs before a job starts. `ShellJobHost` and its four
  `rpc_depot_*` handlers are deleted (SC2).
- **The progress mapper and the install observer.** `progress.rs` turns depot events into the renderer's
  `progressUpdate` payload (percent, bytes, rate, ETA, with the TS caps and the unchanged-counter resend) and emits
  it to the renderer. The shell's `ShellFrontend::bus` hands the bus copy to the download queue's install observer
  (`gamelib_engine::install_observer`); nothing is framed to the sidecar (93-22). The `gameStatusUpdate` bus mirror
  is not sent: it had no consumer.
- **Errors through the catalog.** `errors.rs` ports the depot error classifier (EResult, code, stall and text
  precedence) and the outcome mapping, and renders the user copy through `gamelib-i18n`'s catalog: the shell builds a
  default catalog at boot with no I/O and swaps in the profile language's catalog per op. Errors carry fixed codes; no
  depot key, refresh token, request code or CDN URL is logged or formatted into one (T-28-04).
- **The shell channels and their timeouts.** Twenty-three strict `steaminstall_*` rustInvoke channels. The strict
  re-decode bounds every string in UTF-16 units (65,536 for paths, 64 for ids) and every list; an id is bounded text,
  not a digit pattern, so a bad id still gets the crate op's own refusal. Ten long ops (install, resume, the native
  update, the native uninstall, validate, the helper request, the depot download, verify, select files and the shared
  redist) have no shell timeout and five take the 10-minute ceiling. The helper port spawns through `gamelib-proc`
  (Helper class) and admits only the guarded bundled helper and exact fixed probe argvs. Sidecar EOF and app exit
  cancel every install run and every tracked cancellable op inside the existing depot drain, with no added wait.
- **A scheduled TypeScript shim layer.** TS that 90.2 and Phases 93 to 101 still call reaches Rust through
  `session/installShims.ts` (23 shims, one returned `requestRustInvoke` call each) and `session/installReplies.ts`
  (narrowers that fail closed to a fixed answer). Each is a row in `steamServicesShimSchedule.test.ts` with its
  `deletedBy` at the phase of its last TS caller.
- **The interim route shells (user ruling 1).** `install()`'s routing (bridge, bottle or native, the bridge prescreen,
  the native-install setting) and the Mac Steam adoption tail are lifted unchanged into `installRouteShell.ts`; the
  uninstall routing and the adoption-dependent native branch into `uninstallRouteShell.ts`. Both are new scheduled
  files deleted in 90.2, not a renamed `games.ts` (D-08). The bridge and bottle halves moved unchanged into
  `uninstallBridge.ts` (95) and `uninstallBottle.ts` (96), and the native install in flight into `installFlight.ts`
  (95). The native terminals they call are Rust.
- **The update-prompt split (user ruling 2).** Rust decides (`update_prompt_plan`: abort notice, launch or ask) from
  the queue facts the TS caller passes in, and records the answer (`update_prompt_answer`, the ack only for "don't ask
  again"). The dialog and the queue add stay TS in `launchUpdateGate.ts`, split from `gameLaunch.ts` because that file
  sits at the steam/ 1,000-line ceiling; it goes with `gameLaunch.ts` in 90.2. Rust never calls the queue.
- **The retired channels.** The four `depot_*` job channels (`depot_job_run`, `depot_job_cancel`, `depot_finalize`,
  `depot_manifest_summary`) and the three Node callback channels are gone at every layer: the constants, the
  channel lists, the zod entries, the generated contract and the router arms. `depot_dispatch.rs` keeps the
  `steam_api` pin resolve and the EOF job cancel. The renderer's two Steam-only install reads (`getSteamUpdateInfo`,
  `getSteamOptInDlc`) are native channels.
- **Goldens recorded from the TypeScript.** Sixteen families under `tests/fixtures/golden` (`install_location`,
  `plan_select`, `plan_build`, `install_job`, `bridge_job`, `install_flow`, `resume_cancel`, `progress`, `errors`,
  `helper`, `update_detect`, `update_estimate`, `update_native`, `uninstall`, `validate`, `redist`), 437 cases, each
  family with a `MANIFEST.json` count and floor and a `golden_<family>.rs` replay. Every case carries a gate-item tag;
  `tests/gate_tags.rs` holds each 90.2 gate item 90.1 localises at five cases or more, and the crate doc maps the
  items to families and case ids.
- **The deletion gates.** `steamInstallPortComplete.test.ts` asserts every deleted path is gone, resolves every import,
  require, dynamic import and mock specifier against the importing file so a deleted module cannot return however it
  is spelled, scans the shell's Rust for `ShellJobHost`, keeps the crate, the manifests, the shim layer, the route
  shells and the scheduled stragglers, and fails a planted empty walk. `depotPortComplete.test.ts` and
  `depotChannelParity.test.ts` pin the depot side. `pnpm find-deadcode` and `backend-di-ceilings` stay green.

Planning decisions (recorded here so 90.2 and the later phases read them; the same list is the dated amendment at the
end of `90-CONTEXT.md`):

| ID         | Decision                                                                                                                                                                                                                                                                                                                                                       |
| ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Ruling 1   | User-approved. `install()` and `uninstall()` routing and the Mac Steam adoption tail stay TS in the interim route shells `installRouteShell.ts` and `uninstallRouteShell.ts` (`deletedBy` 90.2), a user-ruled exception to D-04, D-05 and D-22 for 90.1; the ROADMAP Phase 90.1 SC4 and the Phase 90.2 SC4 sentence say so.                                    |
| Ruling 2   | User-approved. The update prompt is split: Rust plans and records the answer, the TS caller keeps the dialog and the queue add (`launchUpdateGate.ts`, 90.2). `steam_update_prompt_ack`'s TS mirror went in 90.1 with its last readers.                                                                                                                        |
| CmPort     | Surfaced. `gamelib-steamsvc`'s `CmPort` is not extended; the crate owns the narrow `InstallCm` port.                                                                                                                                                                                                                                                           |
| Reads      | Surfaced. The three verdict-coupled renderer reads (`listSteamLibraryTargets`, `getSteamInstallAppTargets`, `getSteamDeleteRoute`) stay sidecar-registered until 90.2 ports the bottle verdict (D-05); `steamRemoveAllCopies` stays TS, relocated into `uninstallBottle.ts` (96), because its sweep removes the per-game bridge bottle.                        |
| D-09       | Surfaced. The 228980 download is a Rust op (`steaminstall_shared_redist`), but the TS `withSharedRedistLock` (keyed on the resolved cache dir) stays around that one call until 95; `bridge/sharedRedistLocks.ts` moved unchanged. The crate takes no cross-call lock (a coarser serialisation, filed as a todo).                                              |
| Twin       | Surfaced. `sanitizeInstalldir`, `fallbackInstalldirFor` and `UnsafeInstalldirError` stay as a sync pure TS twin in `installdirShape.ts` (87 D-24 precedent) for `bridge/launchTarget.ts` (95) and `steamLaunchedDeps.ts` (90.2), parity-tested against every `install_location` sanitize and fallback case; an async shim would change synchronous call sites. |
| Stragglers | Scheduled by last caller (D-07): `installFormIpc.ts` 90.2 (the route verdict), `setupDownloads.ts` and `safeSteamRemove.ts` 96, `autoUpdateAttempts.ts` 98 (a sync per-boot map `library/index.ts` reads), and `steamInstallRuntime.ts` shrunk to the redist locks, the auto-update marker, the notice seq and the adoption push state.                        |
| isNative   | Surfaced. `getSteamOptInDlc` needs the registered copy's `isNative` (bottle eligibility, still TS): the shell computes a second copy from the steamlib metadata entry with the TS rule until 90.2 ports the verdict (todo filed).                                                                                                                              |
| Helper     | Surfaced. The helper port's allowlist was widened by exact argv only: `/bin/ps` (empty environment), the two `pgrep` probes, `tasklist`, the PowerShell free-space read and `df -P -k <one absolute dir>`.                                                                                                                                                     |
| Cancel     | Surfaced. A cancellable-op registry in `ops.rs` (validate, helper requests, bridge depot jobs, verify, select files, prescreen, estimate, shared redist), so `steaminstall_cancel`, sidecar EOF and exit reach every long op, not only the install run.                                                                                                        |
| Deferred   | Logged in `deferred-items.md`, not swept in 90.1: the four steamlib channels whose shims left in 90.1-26, `steamsvcEnsureClientReady` (no caller), `getClient` (re-scheduled to 97), and the dead `no-depot-parent-back-edge` dependency-cruiser rule. Swept in 90.2-26, bar `getClient`, which stays 97.                                                      |

Lessons:

- A sync, pure, throwing helper with synchronous callers does not become an async shim: keep a parity-tested twin and
  schedule it with its last caller.
- Measure a deletion gate's list from the phase's own deletion commits, and resolve import specifiers against the
  importing file, or a re-import under another spelling slips past.
- A port's argument list grows with what only TypeScript knows (settings, the known installs, `isNative`): pass those
  in per op and name the TS owner, rather than reading them in Rust before their owner is ported.

## 16. Eighth worked example: Steam launch, Mac Steam adoption and the router (Phase 90.2)

`gamelib-steamlaunch` is the Tauri-free home of the Steam launch path that ran in the sidecar: the route verdict
(install, uninstall, launch and the bridge route), metadata and platform capture, Play with its single flight, the
per-launch watch, Stop for Steam-launched games, the Mac-native "Launch without Steam" and its v4 verdict cache, and
Mac Steam adoption with restart-on-Play. The shell installs it in-process (`steamlaunch_dispatch.rs`) behind nine
`steamlaunch_*` channels (`route`, `enrich`, `install`, `uninstall`, `update`, `play`,
`launch_without_steam_once`, `direct_launch_verdict`, `stop`). The TypeScript `games.ts`, `gameLaunch.ts`,
`launchDispatch.ts`, the launch watch, `directLaunch/`, the five adoption files, the two interim route shells,
`gameEligibility.ts`, `gameMetadata.ts`, `bridgeRouteVerdict.ts` and `installFormIpc.ts` are deleted by name.
History lives in `.planning/phases/90.2-steam-launch-mac-steam-adoption-and-the-router/`. Phase 90.2 is the last third
of STM-02 and carries the live gate that 90 and 90.1 deferred to it (D-03, `90.2-HUMAN-UAT.md`). The recipe grew in
these ways:

- **Ports frozen early, hosts built once.** `ports.rs` was written first (90.2-05) and frozen, so every later module
  that needed more declared a narrow trait of its own (`MetadataWrite`, `KnownFixMacArch`, `LaunchPics`,
  `KnownFixDrm`, `SteamBottle`, `AcfParse`, `RunningClaims`, `PlayTerminals`) and takes a per-boot host beside the
  `LaunchCtx`: `Enricher`, `StopHost`, `WatchHost`, `DirectHost`, `AdoptionHost`, `RouteHost`, `InstallHost` and
  `PlayHost`. `ctx::production` builds each exactly once and `Hosts::assemble` wires the sharing (one watch registry
  for Stop and the watch, one notice seq, one flights table for Play and the funnel); a shell test pins every share.
- **The router seam (D-04).** `router/steamRouter.ts` (`SteamRouterGame`) replaces `games.ts`. Each routed member is
  one Rust call and one branch: Rust answers, and a bridge, bottle or CrossOver-required answer goes to the TS half
  that is still scheduled (95, 96, 97). Stop is split at the bridge point: Rust's before-bridge phase (which also
  cancels a delegated install), the TS `stopBridgeSession` (96), then Rust's after-bridge phase. A source-shape gate
  in `steamLaunchShimSchedule.test.ts` refuses a loop, a `try`, module state or a second Rust call in a member, and
  checks that every branch the router calls is a scheduled row. The non-routed `Game` members read the mirrors with
  the Rust rule (`router/memberReads.ts`, ruling 4) and replay the recorded `route` goldens to prove it (Pitfall 6).
- **The stamped kill (D-19).** Stopping a game Steam launched cannot signal its process group (it may be Steam's), and
  the convention forbids a hand-rolled kill, so `gamelib-proc` gained `terminate_stamped_pids`: per pid, refusing
  `pid <= 1`, re-checking the start stamp before each signal, SIGTERM then a grace then SIGKILL, and the stamped
  TerminateProcess on Windows after the caller's polite `taskkill`. The process scan returns `(pid, start_time)`.
  The Mac-native direct launch is a `SpawnClass::Game` spawn tracked in the funnel's table, so Stop ends it with the
  game-tree kill and a user Stop never reads as "needs Steam".
- **The adopted flight (D-16).** Play leads or joins the one Rust single-flight table in process. A bridge route
  answers a hand-off (`{ route, flightId }`): Rust adopts the flight's guard, the TS bridge branch runs, and the TS
  ends the flight through `launch_flight_end` (97) with `{ rejected: true }` if it threw. A joiner waits the leader's
  whole dispatch, so `steamlaunch_play` and the one-shot are unbounded channels.
- **Ops on a per-session Shutdown.** Each op runs against a Shutdown bound to the current sidecar session, so sidecar
  EOF cancels a parked Play, a watch or an adoption wait without cancelling the app; each op also holds a
  `steamlaunch-op` registrant on `global()`, and the exit drain closes the registry within its bound.
- **Opener or Helper, as recorded.** Restart Steam now, the 1026 edge and Open Steam reopen Steam through the Rust
  opener; only the macOS `steam://exit` and the Play gate's `steam://rungameid` are `open -g` Helper spawns, and the
  goldens bound the spawns exactly.
- **Goldens recorded from the TypeScript.** Eight families under `tests/fixtures/golden` (`route` 105, `launch` 30,
  `launch_watch` 23, `stop` 35, `direct_launch` 43, `adoption` 59, `enrich` 25, `update_route` 19; 339 cases), each
  with a `MANIFEST.json` count and floor and a `golden_<family>.rs` replay, plus `golden_install_route.rs` over the
  install and uninstall steps end to end. `tests/gate_tags.rs` holds `refresh-during-install` (13 cases) and
  `mac-steam-managed` (66) at five or more, and the crate doc maps every family to its floor and its replaying test.
- **The deletion gate.** `steamLaunchPortComplete.test.ts` lists each deleted source with its paired tests and
  recorders, resolves every import form against the deleted set, refuses an empty list, walk or relocation census,
  requires `getGame` to answer a `SteamRouterGame`, and finds no 90.2 row left in seven schedule tables. The goldens
  stay as Rust fixtures (`KEPT_GOLDENS`).

Planning decisions (recorded here so Phases 95 to 101 read them; the same list is the dated amendment at the end of
`90-CONTEXT.md`):

| ID          | Decision                                                                                                                                                                                                                                                                                                              |
| ----------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Ruling 3    | User-approved. The shim export tables are twinned in Rust (`shim_tables.rs`, generated by `meta/gen_vtables`), held by `shimTablesRustParity.test.ts`; the whole route verdict is Rust and TS passes no `scanCovered`.                                                                                                |
| Ruling 4    | User-approved. The non-routed `Game` members are mirror reads (`router/memberReads.ts`, 97 and 98) or one-call shims (98), replayed against the recorded `route` cases.                                                                                                                                               |
| Ruling 5    | User-approved. A steamlib `bridge_running` owner flag, set and cleared by bridge TS through one shim pair (96). Restart-on-Play reads it first and fails closed: a non-zero answer or an owner error refuses before any poll.                                                                                         |
| Ruling 6    | User-approved. Only the Mac-native direct-launch arm is Rust; the bridge arm lives in `bridge/directLaunchBridge.ts` (97) and the `steam_direct_launch_verdict` mirror row moved to 97.                                                                                                                               |
| Ruling 7    | User-approved. Move (`moveNative.ts`) and its rows go to Phase 101.                                                                                                                                                                                                                                                   |
| Ruling 8    | User-approved. The native route never prompted for an update before launch (`launch--native-update-pending-no-prompt` records no plan call and no dialog), so the Rust Play op answers none; the bridge keeps its TS dialog in `bridge/bridgeLaunchUpdateGate.ts` (96), with the prompt plan and answer shims (96).   |
| Reschedules | D-07 per last caller, each with its dated `82-STATE-OWNERSHIP.md` row: `steamlibReconcile` 101 (not H7's 98), `launchFlightEnd` 97 (not 96), `steaminstallValidate` and `parseExecReply` 101, `invokeSteamCm` 98, `installDepotDownload` (`installFlight.ts`) 95 -> 96, the Move rows 101, the update-prompt rows 96. |
| Update      | The update leg is Rust (`update_route.rs`): the native update and the route; a bridge answer goes to the TS `updateBridgeGame` (95), and the auto-update attempt marker stays TS (98).                                                                                                                                |
| Boot        | `adoption::boot_migrate` runs in Rust boot before `boot_rewatch`; the TS `steam-adoption-resume` step is deleted.                                                                                                                                                                                                     |
| Monitors    | The bottle and bridge launch monitors are sidecar state with no Rust source: `NoLiveBottleMonitors` answers none, and the router checks its own monitor phase before a handed route.                                                                                                                                  |
| Channels    | At 90.2 close `launch_flight_begin` and `launch_flight_wait` stayed registered. Retired since: those two in 96.4-06, `launch_flight_end` and the owned-flight table in 97.3. `gamelib-steamlaunch` keeps its own `Flights` port and goldens naming `launch_flight_*`.                                                 |
| D-18        | 54 recorded quirks are kept and filed as todos, never fixed here; the divergences the port made (u32 appIds in launch URLs, the opt-in DLC id parse and the smaller ones) are listed in the `90-CONTEXT.md` amendment.                                                                                                |

Lessons:

- Freeze the port file early, and let each module declare the narrow trait it needs: the per-boot hosts then say
  exactly what is shared, and a shell test can prove each share.
- Record the bridge half as a named hand-off in the goldens, not as a stub that returns: the replay then plays the TS
  tail and proves the flight is ended once, by the id Rust adopted.
- A close-out plan proves the head; it should not land an IPC contract change of its own right before the signed
  build. File it.

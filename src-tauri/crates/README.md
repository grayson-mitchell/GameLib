# The Rust crates: a guide

What the crates under `src-tauri/crates/` are, the rules they follow and what each larger slice
taught. The first is `gamelib-scan` (Phase 63). Most of them replaced TypeScript; the record of each
move is in its phase folder under `.planning/phases/`.

Section numbers are cited from code and tests, so they do not move. Section 5 described the rollback
flags used while code was moving, and is gone.

## 1. Layout

The app crate (`src-tauri`) is the workspace root. A slice of work is:

| Path                          | What                                                          |
| ----------------------------- | ------------------------------------------------------------- |
| `src-tauri/crates/<name>`     | Tauri-free library. No `tauri` dependency, ever.              |
| `src-tauri/crates/<name>-cli` | Optional bin, only if `meta/` tools need the code headlessly. |

Current crates: `gamelib-scan`, `gamelib-depot`, `gamelib-steamfiles`, `gamelib-steampoll` and `gamelib-steamcm`, each with a `-cli`, and `gamelib-steamlib` (the Steam library state owner, Phase 89, no `-cli`; see the Phase 89 paragraph below), `gamelib-steamsvc` (the Steam services, Phase 90, no `-cli`; see the Phase 90 paragraph below), `gamelib-steaminstall` (Steam install, update, uninstall, verify and the depot path, Phase 90.1, no `-cli`; see the Phase 90.1 paragraph below), `gamelib-steamlaunch` (Steam launch, stop, the launch watch, the Mac-native direct launch, Mac Steam adoption and the route verdict, Phase 90.2, no `-cli`; see the Phase 90.2 paragraph below), `gamelib-steambridge` with a `gamelib-steambridge-cli` (the Steam bridge install, Phase 95; see the Phase 95 paragraph below), and the library-only `gamelib-i18n`, `gamelib-core` (traits and the shutdown budget), `gamelib-proc` (process spawning, tracking and killing), `gamelib-safety` (destructive-path guards), `gamelib-log` (the native log writer, Phase 84: format, rotation, frame contract and the renderer sanitiser, byte-equal to its recorded golden), `gamelib-store` with a `gamelib-store-cli` (the native store owner, Phase 85: ordered JSON with JS number text and key order, dot-prop 6 paths and the atomic write, byte-equal to its recorded golden), `gamelib-info` with a `gamelib-info-cli` (the leaf information and cache services, Phase 86: the cache semantics over the store host, an `Http` seam with a request-pinning replay, and the op dispatcher) `gamelib-engine` with a `gamelib-engine-cli` (the engine services, Phase 87: the pinned fallback engine table read from `src/common/enginePins.json`, engine selection and the tool resolvers, behind the same op dispatcher), `gamelib-wine` with a `gamelib-wine-cli` (the wine, bottle and runtime services, Phase 87; may depend on `gamelib-engine`, never the reverse), `gamelib-knownfix` with a `gamelib-knownfix-cli` (the known-fix services, Phase 88: the overlay catalogue read from `src/common/knownFixOverlayCatalogue.json`, a file `src/common` reads too; may depend on `gamelib-engine` and `gamelib-wine`, never the reverse), `gamelib-launch` with a `gamelib-launch-cli` (the launch services, Phase 88; may depend on the engine, wine and known-fix crates, never the reverse), `gamelib-humble` (the Humble Bundle session, library sync and key redeem, Phase 94), `gamelib-shortcuts` (the `.app`, Desktop and Steam `shortcuts.vdf` shortcut writes and icon generation, Phase 94; its own `rust-version` is 1.87 for `icns`), neither of those two depending on the other, `tauri` or `keyring`, `gamelib-legendary` with a `gamelib-legendary-cli` (the Epic Games services over the legendary runner, Phase 91: `OPS` for the ops with an app channel and `CLI_ONLY_OPS` for the rest, a `harness`-only `gamelib-legendary-stub` that replays recorded transcripts; the goldens under `gamelib-legendary/tests/fixtures/golden` with their `deltas.json` are the behaviour record; may depend on `gamelib-launch`, `gamelib-proc`, `gamelib-store`, `gamelib-core`, `gamelib-engine`, `gamelib-info`, `gamelib-wine`, `gamelib-knownfix` and `gamelib-safety` (the census source, 92.2-21), never the reverse), `gamelib-gog` with a `gamelib-gog-cli` (GOG over gogdl and comet, Phase 92: its op slices merge in `SLICES`, and `gamelib-gog-stub` is harness-only; may depend on `gamelib-launch`, `gamelib-proc`, `gamelib-store`, `gamelib-core`, `gamelib-engine`, `gamelib-info`, `gamelib-wine`, `gamelib-knownfix`, `gamelib-log` and `gamelib-safety`, never the reverse), `gamelib-nile` with a `gamelib-nile-cli` (Amazon services over nile, Phase 92.2: Tauri-free, and `gamelib-nile-stub` is harness-only; the same dependency allowance as `gamelib-gog`, never the reverse), `gamelib-signin` (the sign-in probe's epochs, verdict, outcomes and pass; a leaf on `gamelib-core`, serde, serde_json, tokio and futures-util only, no store crate; the pass creates bounded per-probe timers and two token-bounded tasks and holds a shutdown Registrant), `gamelib-sideload` (the sideloaded-game library, uninstall through `gamelib-safety`, `launchGame` and the `ManagerHooks` implementation, Phase 92.2: Tauri-free, no binary and no CLI; the same dependency allowance as `gamelib-nile`, never the reverse), `gamelib-downloads` (the download manager, Phase 93, no `-cli`; see the Phase 93 paragraph below), `gamelib-app` (the shell's pure app logic, Phase 98: state machines and pure functions, each pinned to goldens, starting with the connectivity monitor; a leaf on serde and serde_json that also uses `gamelib-core` for the store helpers' lines (the core crate has no clock, network or process of its own that this crate uses), with no `tauri`, no clock, no network and no task, timer or child process of its own, so the shell owns every spawn and timer and feeds results back in as events), and `gamelib-testutil` (test fixtures such as `FakeHome`). Section 2c covers core and proc.

Phase 80 is complete: `gamelib-steampoll` (with `gamelib-steampoll-cli`) is the only implementation of the Steam install, uninstall, update and running polls, the restart hold and the download monitor, and `gamelib-i18n` translates their notification text in Rust.

Phase 89 is complete: `gamelib-steamlib` is the one owner of the Steam library, installed state, game sessions and update state (`steamlib_*` ops over `gamelib-store` and the run ledger). It depends on `gamelib-steampoll` and `gamelib-safety` (its census source, 92.2-21); `gamelib-steampoll` reaches it only through the `StateSink` trait, so the dependency is one-way.

Phase 90 adds `gamelib-steamsvc` (no `-cli`): the Steam services above the 89 owner and the CM client, that is the refresh-token source, the auth trigger and boot probe, configure and the session lifecycle, sign-in and sign-out, redeem, the Refresh inputs and the Refresh, and the guided client install. It has no `tauri` and no `keyring` dependency and reads no environment variable: the secret store, the config document, the emitter and the process spawner are the ports in `src/ports.rs`, which the shell implements. It calls `gamelib-steamcm` (through `gamelib_steamcm::asyncapi`, so a native handler on a tokio thread never meets the sync facade's `steamcm:nested-runtime` refusal) and `gamelib-steamlib`; neither calls it. Its goldens are under `tests/fixtures/golden/<family>/` and are replayed through the one loader and scripted ports in `tests/common/mod.rs`. It sets `rust-version = "1.89"`, the same exception as `gamelib-steamcm` (steam-vent needs 1.88).

Phase 90.1 adds `gamelib-steaminstall` (no `-cli`): the Steam install, update, uninstall and verify orchestration and the depot path, above the Phase 90 services, the CM client, the depot crate, the 89 owner and the poll crate. It has no `tauri` and no `keyring` dependency and reads no environment variable: the frontend emitter, the URL opener, the helper runner, the update-prompt ack document and the install paths are the ports in `src/ports.rs`, which the shell implements; `src/prod.rs` holds the Tauri-free rest. Its op entry points are synchronous and never run inside an async task: a CM or services future goes through `gamelib_steamcm::asyncapi::call_blocking` (legal from a plain thread and from a `spawn_blocking` worker, where the sync facade and `asyncapi::block_on` refuse with `steamcm:nested-runtime`), and a depot job through `gamelib_depot::dispatch`. None of the crates it calls calls it. Its goldens are under `tests/fixtures/golden/<family>/` and are replayed through the one loader and scripted ports in `tests/common/mod.rs`. It sets `rust-version = "1.89"`, the same exception as `gamelib-steamcm` and `gamelib-steamsvc`.

Phase 90.2 adds `gamelib-steamlaunch` (no `-cli`): the Steam launch path above the 89 owner, the Phase 90.1 install crate, the launch funnel's flights (`gamelib-launch`), the poll crate and the CM client, that is the route verdict, metadata and platform capture, Play and its single flight, the per-launch watch, Stop for Steam-launched games, the Mac-native direct launch and Mac Steam adoption with restart-on-Play. It has no `tauri` and no `keyring` dependency: the shell builds its ports and per-boot hosts once (`ctx::production`) and calls it through its `steamlaunch_*` ops. It calls the crates above directly, none of them calls it, and nothing depends on it but the shell. Its goldens are under `tests/fixtures/golden/<family>/` and are replayed through the one loader and scripted ports in `tests/common/mod.rs`. It sets `rust-version = "1.89"`, the same exception as `gamelib-steaminstall`.

Phase 95 adds `gamelib-steambridge` (with `gamelib-steambridge-cli`): the Steam bridge install path (a Windows Steam game run in a per-game CrossOver bottle with GameLib's own `steam_api` shim), completed across Phases 95 to 97. It is Tauri-free and sits above `gamelib-steaminstall` (bottle facts and the installdir rules) and the `gamelib-steamlib` owner (and, from 95-03, `gamelib-scan`), plus `gamelib-store` and `gamelib-core`. The `.bridge` verdict schema (`steam_metadata.<appId>.bridge`, its shape and zod rules) and, from 95-07, the generated shim tables live here; `gamelib-steamlaunch` is the one crate that depends on it (it reads the verdict schema from `gamelib_steambridge::verdict`, with no re-export), and nothing this crate calls calls it back. Its one persisted write path goes through the `BridgeStore` port and touches only the `.bridge` sub-record of the entry. The shell builds the context once at boot (`steambridge_dispatch.rs`) and calls it in process through its `steambridge_*` ops (`gamelib_steambridge::ops::OPS`). Its goldens are under `tests/fixtures/golden/<family>/`. It sets `rust-version = "1.89"`, the same exception as `gamelib-steaminstall`.

Phase 93 adds `gamelib-downloads` (no `-cli`): the download manager, that is the persisted queue and finished list, the queue rules, the stall watchdog and the actor that runs them. It has no `tauri` dependency and depends on no runner crate: it reaches a runner, the shell, the renderer and the clock only through the traits in `src/ports.rs`, which the shell implements (`src-tauri/src/downloads_*.rs`), and it persists only through `gamelib-store`. Its workspace dependencies are `gamelib-core`, `gamelib-store`, `gamelib-i18n` and `gamelib-log`. Its goldens are under `tests/fixtures/golden/<family>/`.

Every crate sets `rust-version = "1.77.2"` and the two `[lints.clippy]` deny lines
(`dbg_macro`, `todo`). Exception: `gamelib-depot`, `gamelib-depot-cli`, `gamelib-steamsvc`, `gamelib-steaminstall`, `gamelib-steambridge`, `gamelib-steambridge-cli`, `gamelib-steamlaunch`, `gamelib-legendary` and `gamelib-nile` set `rust-version = "1.89"`
because their dependencies need it (aes 0.9: 1.89; cbc, sha1, prost: 1.85). Adding a crate or dependency changes `Cargo.lock`: update
`EXPECTED_LOCKFILE_CRATE_NAMES` in the same commit (`cargoFeatures.test.ts` fails otherwise).

## 2. Library contract

`gamelib-scan/src/lib.rs` is the model.

- `dispatch(op: &str, args: &[Value]) -> Result<Value, String>`; `OPS` (sorted) lists the ops that
  have an app channel, `CLI_ONLY_OPS` those reachable only from the CLI.
- `dispatch` wraps the op in `catch_unwind`; a panic becomes `Err`, never a dead app.
- Args are structs with `#[serde(deny_unknown_fields, rename_all = "camelCase")]`.
- Results, not errors: an unreadable file or malformed input is a normal result value
  (`readError`, `parsed: false`). `Err` is only for bad args, an unknown op or a panic. Callers
  then decide fail-open or fail-closed in one place.
- The scanners' args are strings (paths). No file bytes are passed in or out.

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
  outlives GameLib. Use it only for what must survive a quit.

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
the helpers in the `ChildSet` with the time left, at most 1.5 s. Stage 3 is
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

The renderer reaches Rust through a named channel; `doc/ipc.md` says how one is declared,
generated and answered. The handler in the shell calls the crate in process, either a typed function
or `<crate>::dispatch(op, args)`, from a `<crate>_dispatch.rs` or `<slice>_native.rs` file in
`src-tauri/src`. A handler that waits on a file or the network moves that work to `spawn_blocking`
or an async client. A new crate changes `Cargo.lock`: add the new names to
`EXPECTED_LOCKFILE_CRATE_NAMES` in `meta/__tests__/cargoFeatures.test.ts` in the same commit.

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

## 6. Goldens

Most crates replaced TypeScript, and their goldens (`tests/fixtures/`) were recorded from that code
before it was deleted. Nothing can record them again, so they are the behaviour record: do not
regenerate or reformat them to make a test pass. A new case is written by hand, with a Rust-verified
value and a note naming the source of truth. A deliberate difference from the recorded behaviour is a
per-case override with a written reason (`rustOverride` and `divergenceNote` in the scanner, depot
and file-format goldens, `deltas.json` in the runner goldens).

## 7. Live gates

The live gate is a UAT contract authored by one plan and run by a different one, following the
live-gate-contract-authoring standard: each item names the log line that proves the path under test
ran. A UAT title must not be pre-empted by a fixes or known-fix layer that skips the path being
verified: check the title's config before choosing it.

## 8. CI

`.github/workflows/rust-test.yml` runs, in order: `cargo test -p gamelib-safety -p gamelib-testutil`
(Phase 82, first so a red crate further down cannot mask the adversarial table), `cargo test -p gamelib-proc`
(Phase 83, the process-lifetime harness, its own step for the same reason), then an explicit
`cargo test -p gamelib-scan -p gamelib-scan-cli -p gamelib-depot -p gamelib-depot-cli -p gamelib-steamfiles -p gamelib-steamfiles-cli -p gamelib-steamcm -p gamelib-steamcm-cli -p gamelib-steampoll -p gamelib-steampoll-cli -p gamelib-steamlib -p gamelib-steamsvc -p gamelib-steaminstall -p gamelib-steambridge -p gamelib-steambridge-cli -p gamelib-steamlaunch -p gamelib-i18n -p gamelib-core -p gamelib-log -p gamelib-store -p gamelib-store-cli -p gamelib-info -p gamelib-info-cli -p gamelib-engine -p gamelib-engine-cli -p gamelib-wine -p gamelib-wine-cli -p gamelib-knownfix -p gamelib-knownfix-cli -p gamelib-launch -p gamelib-launch-cli -p gamelib-humble -p gamelib-shortcuts -p gamelib-legendary -p gamelib-legendary-cli -p gamelib-gog -p gamelib-gog-cli -p gamelib-nile -p gamelib-nile-cli -p gamelib-signin -p gamelib-sideload -p gamelib-downloads -p gamelib-app --no-fail-fast`,
`cargo test --bin gamelib-shell` on all three legs (Windows, macOS, Linux) and `clippy --workspace` on the Windows and macOS legs. Workspace crates are not default members, so a plain
`cargo test` in `src-tauri` silently skips them. A new crate needs its own `-p` entry (`gamelib-legendary`, `gamelib-legendary-cli`, `gamelib-gog`, `gamelib-gog-cli`, `gamelib-nile`, `gamelib-nile-cli`, `gamelib-signin`, `gamelib-sideload` and `gamelib-app` are in the list above).

## 9. The scanners (Phase 63)

- A PE section whose VirtualSize is 0 spans its raw size, as the Windows loader reads it (seen on
  Watcom-linked executables). Pinned by `zero_virtual_size_section_spans_raw_size`.

## 10. The depot pipeline (Phase 73)

`gamelib-depot` and `gamelib-depot-cli`: manifest fetch and parse, chunk download, decrypt and
decompress, file post-processing, reconcile and ACF finalize.

- **The `JobHost` seam.** A long job needs things the crate cannot do itself (events, the CDN token,
  the manifest request code), so it takes a `JobHost` trait and stays Tauri-free.
  `gamelib-steaminstall/src/host.rs` implements it in process. Its event queue is bounded and drops
  progress instead of blocking the job, and `finish()` drops the sender and joins the writer.
- **The shell owns job lifetime.** At exit the depot cancel-and-finalize is one of the drains of the
  single 5 s budget (section 2c), ahead of any kill.
- **A codec-coverage corpus, not a title list.** Deterministic synthetic cases, built by an in-repo
  generator (`tests/fixtures_gen.rs`), cover each codec and wrapper.
- **Measure the research before you pin it.** A rustflag carried over from a spike on aes 0.8.4 was
  not needed on aes 0.9, which turns the ARMv8 backend on by default.
- **MSRV is per crate, decided up front** (section 1's exception line).
- **CI finds what macOS cannot.** A Windows leg caught a path resolver that dropped the drive prefix,
  which could have written depot files outside the library. Run the crate tests on all three legs.

## 11. Steam local file formats (Phase 75)

`gamelib-steamfiles` and `gamelib-steamfiles-cli` read and write Steam's local files
(`libraryfolders.vdf`, `appmanifest_*.acf`, `registry.vdf`, `localconfig.vdf`, `installscript.vdf`,
`shortcuts.vdf`).

- **One lossless text-KV tree** (`src/kv_text.rs`) that keeps order and duplicate keys. Callers read
  it through merged and ordered views.
- **Lossless binary KV** (`src/kv_bin.rs`). `shortcuts.vdf` round-trips byte-identically, and a write
  is a described change (add, update, remove an entry), never a re-serialisation of values the caller
  did not touch.
- A file that cannot be fully understood is a typed error, never a partial tree, so it is never
  rewritten.

## 12. The Steam CM client (Phase 79)

`gamelib-steamcm` and `gamelib-steamcm-cli` (on steam-vent): the CM session, sign-in, Refresh,
enrichment and depot keys. Unlike the earlier crates this one is stateful.

- **A session actor behind a backend trait.** One task owns the connection, the logon state and
  reconnect. The steam-vent calls sit behind a trait, so the actor is tested against a fake backend.
- **One global runtime.** The synchronous facade runs on it, and `block_on_guarded` answers
  `steamcm:nested-runtime` instead of panicking inside a runtime. Async callers use `asyncapi`.
- **Lifecycle hooks.** The `WrapHost` is set before `steamcm_configure`, or configure fails with
  `steamcm:wrap-host-missing`. An owed-record restore (`RestoreOnlyWrap` on macOS) is paid from the
  boot and exit paths.
- **A stateful ndjson CLI** keeps a session across lines, for live sweeps.
- steam-vent does not recover from a dead socket by itself (spike 085); the actor rebuilds the
  connection with the stored refresh token.
- Install the rustls ring provider before the first TLS use, or it panics (spike 082).
- An `Ok` reply can still carry a failing `eresult` (redeem): the caller must reject on it.

## 13. The logger (Phase 84)

`gamelib-log` is the one writer of `gamelib.log` and the per-game launch and runner logs. It is
Tauri-free and reads no environment: the log directory, user-data directory, clock and timezone
source come in through `LogConfig`.

- **One writer thread, with the rules in one place:** the line format, rotation, mode 0600 on new
  files, the per-chunk rule for raw game output, a rate limiter that applies to `gamelib.log` only
  (transcripts are never limited), and the tracing and `log` bridges that carry crate diagnostics
  into `gamelib.log`. The writer thread marks itself, so an event it raises is dropped instead of fed
  back. A bridge that feeds a writer must not be able to be fed by the writer.
- **Paths live in `gamelib-core`** (`gamelib_core::paths`), the only place a log path is computed.
- **Renderer log channels are native**, on the `logger` slice.
- `gamelib.log` rotates to `.old` once per app launch, on the first write.
- **The exit flush is explicit, not a registrant.** A permanent `Shutdown` registrant would make
  every exit report `still running at exit deadline: logger`. `finish` writes the two exit lines and
  then calls `gamelib_log::flush(ctx.remaining_now())`, inside the one budget. The
  `exit finished in <ms> ms` figure is measured when `finish` starts, so it excludes that flush.
- **What reaches the uploaded file.** `gamelib.log` is posted to a public paste service, so its text
  has a boundary. The shell's own diagnostics (`shell_log`, `shell_log_detail`) and the steamcm
  crate's `diag(` lines are category-only, and `shellLogCategoryOnly.test.ts` gates both sources. The
  tracing and `log` bridges are different: their text is authored by steam-vent, reqwest and the
  other crates, WARN and above (DEBUG only under `GAMELIB_LOG_LEVEL=debug`), and is uploaded as is.
  Only CR and LF are escaped there (`Logger::log` does it), and nothing redacts a peer or URL a crate
  puts in a message. Treat a new crate dependency's WARN text as published.

## 14. The Steam services (Phase 90)

`gamelib-steamsvc` holds the session policy, the token cache, the auth trigger, sign-in and sign-out,
redeem, the guided Steam client setup and the Refresh.

- **Ports, not dependencies.** `src/ports.rs` names the seams (the CM, the token source, config, the
  sign-in sink, the emitter, the library owner, the spawner). The shell implements them; the tests run
  scripted ports from `tests/common`.
- **Async entry points only.** Every CM call goes through `gamelib_steamcm::asyncapi`. The
  synchronous facade is never called from a tokio thread.
- **The token cache** (`src/token.rs`) holds one cached read of the refresh token, a failure memo and
  an epoch: a read in flight when the epoch moves is dropped. No channel, log line or `Debug` impl
  carries the token.
- **The configure gate** (`src/configure.rs`) is idempotent and bounded.
- A metadata apply uses `Store::set_if_unchanged`, so a write made between the read and the apply is
  not overwritten.

## 15. Steam install, update, uninstall and the depot path (Phase 90.1)

`gamelib-steaminstall` sits above the services, the CM client, the depot crate, the library owner and
the poll crate. None of them calls back, and only the shell and the higher Steam crates depend on it.

- **Ports, and a narrow CM port of its own** (`InstallCm` in `src/ports.rs`). `src/prod.rs` holds the
  Tauri-free production implementations.
- **The sync-entry rule.** Every op entry point is synchronous and runs on a plain thread or a
  `spawn_blocking` worker, never inside an async context. A CM or services future goes through
  `asyncapi::call_blocking`. `tests/call_blocking.rs` pins it.
- **Errors through the catalog.** Errors carry fixed codes and the user copy is rendered through
  `gamelib-i18n`. No depot key, refresh token, request code or CDN URL is logged or put in one.
- **The helper port** spawns through `gamelib-proc` (Helper class) and admits only the guarded bundled
  helper and exact fixed probe argvs.
- **Cancel reaches every long op.** A registry in `src/ops.rs` lets a cancel and app exit reach each
  one, not only the install run.

## 16. Steam launch, Mac Steam adoption and the router (Phase 90.2)

`gamelib-steamlaunch` holds the route verdict, Play with its single flight, the per-launch watch, Stop
for Steam-launched games, the Mac-native direct launch and Mac Steam adoption.

- **Ports frozen early, hosts built once.** A module that needs more than `ports.rs` gives declares a
  narrow trait of its own. `ctx::production` builds each host once, `Hosts::assemble` wires the
  sharing, and a shell test pins every share.
- **The stamped kill.** Stopping a game Steam launched must not signal its process group, which may be
  Steam's. `gamelib-proc`'s `terminate_stamped_pids` works pid by pid, refuses `pid <= 1` and
  re-checks the start stamp before each signal.
- **Ops on a session `Shutdown`.** Each op runs against the op registry's session, holds a
  `steamlaunch-op` registrant on `global()`, and the exit drain closes the registry within its bound.
- **Opener or Helper.** Reopening Steam goes through the Rust opener; the macOS `steam://exit` and the
  Play gate's `steam://rungameid` are `open -g` Helper spawns.

---
phase: 92-gog-amazon-and-sideloaded-runners
reviewed: 2026-12-13T00:00:00Z
depth: standard
files_reviewed: 86
files_reviewed_list:
  - .github/workflows/rust-test.yml
  - meta/__tests__/rustTestWorkflow.test.ts
  - src-tauri/Cargo.toml
  - src-tauri/crates/gamelib-gog-cli/Cargo.toml
  - src-tauri/crates/gamelib-gog-cli/src/main.rs
  - src-tauri/crates/gamelib-gog-cli/tests/cli.rs
  - src-tauri/crates/gamelib-gog/Cargo.toml
  - src-tauri/crates/gamelib-gog/src/achievements.rs
  - src-tauri/crates/gamelib-gog/src/auth/credentials.rs
  - src-tauri/crates/gamelib-gog/src/auth/mod.rs
  - src-tauri/crates/gamelib-gog/src/auth/probe.rs
  - src-tauri/crates/gamelib-gog/src/auth/user.rs
  - src-tauri/crates/gamelib-gog/src/bin/gogdl_stub.rs
  - src-tauri/crates/gamelib-gog/src/boot/mod.rs
  - src-tauri/crates/gamelib-gog/src/command.rs
  - src-tauri/crates/gamelib-gog/src/ctx.rs
  - src-tauri/crates/gamelib-gog/src/elevation.rs
  - src-tauri/crates/gamelib-gog/src/game/mod.rs
  - src-tauri/crates/gamelib-gog/src/http.rs
  - src-tauri/crates/gamelib-gog/src/launch/mod.rs
  - src-tauri/crates/gamelib-gog/src/lib.rs
  - src-tauri/crates/gamelib-gog/src/library/mod.rs
  - src-tauri/crates/gamelib-gog/src/mirror.rs
  - src-tauri/crates/gamelib-gog/src/parse/mod.rs
  - src-tauri/crates/gamelib-gog/src/playtime.rs
  - src-tauri/crates/gamelib-gog/src/presence.rs
  - src-tauri/crates/gamelib-gog/src/progress_sink.rs
  - src-tauri/crates/gamelib-gog/src/redist.rs
  - src-tauri/crates/gamelib-gog/src/runner.rs
  - src-tauri/crates/gamelib-gog/src/saves/mod.rs
  - src-tauri/crates/gamelib-gog/src/setup.rs
  - src-tauri/crates/gamelib-gog/src/stores.rs
  - src-tauri/crates/gamelib-gog/src/testing.rs
  - src-tauri/crates/gamelib-gog/tests/credentials_shutdown.rs
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
  - src-tauri/crates/gamelib-launch/tests/powershell_literal.rs
  - src/backend/testUtils/gogOracle/harness.ts
  - src/backend/testUtils/gogOracle/scriptedHttp.ts
findings:
  critical: 0
  warning: 7
  info: 5
  total: 12
  necessity: 1
status: issues_found
---

# Phase 92: Code Review Report

**Reviewed:** 2026-12-13
**Depth:** standard
**Files Reviewed:** 86 in scope (37 source and test files read in full or in the relevant part; the 49 golden and fixture JSON files, `Cargo.lock` and `crates/README.md` were skipped as generated or non-logic)
**Status:** issues_found

## Summary

The Rust GOG port is careful: single-flight credentials with an epoch fence, a registrant on every spawned task, secrets behind a redacting `Secret`, and a mirror writer that holds no library lock while it writes. I traced the shutdown contract (`guarded`, `fetch`, the keep-alive, the mirror writer), the lock order (library, then queue; flight, then cache) and the elevation quoting, and found no deadlock and no PowerShell or argv injection.

The defects are about consistency and edge behaviour. An aborted redist update is reported `done`, which the crate already fixed for game updates. The playtime queue has a lost-update window. The `Running elevated` line puts install paths in the general log, which the phase's own delta forbids elsewhere. The bundled-binary lookup falls back to the current directory when there is no `public_dir`. `gog_setup` is the one op that does not validate its app name before using it as a path segment. The activity registry in `runner.rs` copies secret argv text into a process static. The TS oracle harness leaks fake timers and axios adapters if its setup throws.

The external reviewer evidence block was not provided, so nothing here is marked external. No file was modified.

## Warnings

### WR-01: An aborted `gogdl redist` run is reported as `done`

**File:** `src-tauri/crates/gamelib-gog/src/redist.rs:320-322`, caller `src-tauri/crates/gamelib-gog/src/game/update.rs:497-501`
**Issue:** `update_redist` matches `Ok(result) if result.error.is_none() => RedistStatus::Done`. A run that the user (or `launch_runner_abort`) ended is `ExecResult { error: None, abort: Some(true) }` (`call_runner.rs` `classify_failure` and the shutdown arm), so it falls into the `Done` arm. `update_redist_entry` then answers `Status::done()`. The download manager records the `gog-redist` update as finished although `gogdl` was killed part-way, and the redistributables stay half-downloaded. The same crate already fixed this for game updates and installs (`update.rs:328-332`, delta `gog-update-abort-answers-abort`: "so the download manager does not mark an update it never finished as done"). The redist entry was left on the TS behaviour.
**Fix:** Add an abort status and map it through.
```rust
pub enum RedistStatus { Done, Error, Abort }
...
Ok(result) if result.abort == Some(true) => RedistStatus::Abort,
Ok(result) if result.error.is_none() => RedistStatus::Done,
```
In `update_redist_entry`, map `RedistStatus::Abort` to `Status::abort()`, and record the difference in `golden/install/deltas.json`.

### WR-02: Playtime queue loses a session appended while a drain runs, and the drain's lock check is not atomic

**File:** `src-tauri/crates/gamelib-gog/src/playtime.rs:102-109, 238-296`
**Issue:** `drain` reads the queue (`sessions`, line 254), then awaits an HTTP post per session, then overwrites the whole key with `queue.set(&galaxy, failed)` (line 287). `append_to_queue` (used by `update_gog_playtime` when a post fails or the app is offline) never looks at the `lock` entry and does its own read-modify-write. A session queued after line 254 and before line 287 is dropped when the drain stores `failed`. That is a lost playtime record. The window is the length of the drain (one network round trip per queued session), and a drain is owed at the online transition, exactly when a game that ran offline may be closing.
`lock_held` followed by `queue.set("lock", ..)` (lines 242-260) is also a check-then-act across two cache operations. `drain` can be entered concurrently from `on_online`, `drain_when_online` and the `gog_playtime_drain` op on different workers, and both can pass the check and post the same sessions twice.
**Fix:** Keep sessions that arrive during a drain. Re-read the queue just before the final write and keep any entry not in the snapshot:
```rust
let current = read_queue(&queue, &galaxy);
let late: Vec<Json> = current.into_iter().filter(|s| !sessions.contains(s)).collect();
failed.extend(late);
let _ = queue.set(&galaxy, Json::Arr(failed));
```
For the lock, hold a process-local `AtomicBool` or `tokio::sync::Mutex` guard in `PresenceState` for the drain's span, and keep the persisted `lock` entry only for crash detection.

### WR-03: `Running elevated` log line writes install paths into the general log

**File:** `src-tauri/crates/gamelib-gog/src/elevation.rs:298-308`
**Issue:** `run_elevated_steps` logs `format!("Running elevated {} {}", step.file_path, step.args.join(" "))` at Info under `Prefix::Gog`, which goes to `gamelib.log` (the uploadable log). For a setup step that is the full installer path plus `/DIR=<install folder>` and `/supportDir=<config path>`. For an uninstall it is the uninstaller path and `/dir=<install folder>`. The phase's own delta `gog-uninstall-logs-name-no-path` says "A line in `gamelib.log` names no path (Prohibition 1), and a user's folder is a place on their machine" and rewrites five uninstall lines to `<path>`. It then leaves this line "recorded and replayed as it is", so the one line that carries the most paths is the exception. `runner.rs`, `setup.rs` ("a path is not logged here") and `launch/mod.rs` all follow the no-path rule. The goldens pin the current text, for example `golden/install/setup--win32--try-again-twice-then-cancel.json`.
**Fix:** Log the program's file name and the step count only, for example `Running elevated {file_name} ({n} arguments)`. Re-record the elevated-line expectation in the install and setup goldens and add a `deltas.json` key such as `gog-elevated-log-names-no-path`.

### WR-04: Bundled gogdl and comet are looked up relative to the current directory when `public_dir` is unset

**File:** `src-tauri/crates/gamelib-gog/src/runner.rs:209-217`
**Issue:** `resolve_bin` does `ctx.launch.info.paths.public_dir.clone().unwrap_or_default()`, so `None` becomes an empty path. `resolve_runner_bin` then builds `bin/<arch>/<os>/gogdl` (`gamelib-info/src/sysinfo/versions.rs:121`) and tests `p.exists()` against the process's working directory. `gamelib-gog-cli` builds its context with `public_dir: None` (`gamelib-gog-cli/src/main.rs:223-228`), so the headless CLI executes `./bin/<arch>/<os>/gogdl` from whatever directory it is run in. The sibling `resolve_runner_bins` in the same info crate treats `None` as "no bundled binaries, alt only" (`versions.rs:163-173`), which is the safe reading. This is a planted-binary vector for a developer tool run from an untrusted checkout, and it is inconsistent with the CLI's "never read the real profile" stance.
**Fix:** Fail closed when there is no public directory:
```rust
let Some(public_dir) = ctx.launch.info.paths.public_dir.clone() else {
    return match alt.as_deref().filter(|a| !a.is_empty()) {
        Some(alt) => Ok(split_path_and_name(Path::new(alt))),
        None => Err(RunError::Binary("runner binary not found".to_string())),
    };
};
```

### WR-05: `gog_setup` uses its app name as a path segment without `is_plain_app_name`

**File:** `src-tauri/crates/gamelib-gog/src/setup.rs:1495-1506, 1066, 1095, 1143, 1243`
**Issue:** Every other op that turns an app name into a path, URL or argv word validates it first with `is_plain_app_name` (`decode_install`, `decode_update`, `decode_app_host`, the library and presence ops). `gog_setup` decodes `SetupArgs.app_name` and passes it straight through. `collect_gog_setup_steps` then joins it onto the manifests and gog-support folders (`self.join(&manifests, app)`, `self.join(&support, app)`) and reads that file. On Windows the executables found through the manifest are launched elevated. A name such as `..\..\x` or an absolute segment selects an arbitrary JSON file as the manifest. The op is CLI-only in 92, but 92.1 moves it to an app channel, and the doc comment on `route` says a bad argument is the fixed `bad-args`.
**Fix:** Validate in the `gog_setup` arm:
```rust
let (args, host) = decode::<(SetupArgs, RunnerHost)>(op, args)?;
if !crate::library::reads::is_plain_app_name(&args.app_name) {
    return Err(format!("{op}:bad-args"));
}
```

### WR-06: The run-activity registry copies secret argv text into a process static and can mark a live run finished

**File:** `src-tauri/crates/gamelib-gog/src/runner.rs:349-381, 401-408, 471-472`
**Issue:** Two problems, both on the always-on path, not only when `idle_timeout` is set:
1. `activity_for` builds `key = parts.join("\u{1}")` from the full `command_parts` for every unobserved run and stores it in the static `ACTIVITY` table. `command_parts` holds the exposed `--code <auth code>` (`login` runs with `observe: false`) and `--password <branch password>`, which `Secret` and the `Debug`, log and redaction work exist to keep out of long-lived memory and diagnostics. A dead `Weak` entry, and so its key string, stays until the next unobserved run prunes it, so an idle app holds the sign-in code after sign-in.
2. `FinishOnDrop` is created for every caller of `run_gogdl`, including one that only joined another caller's in-flight run (`found` from `activity_for`). Its doc says it marks the record finished "when the call that spawned it returns". If a joined caller is dropped early (cancelled op), `finished` becomes true while the spawner still runs. The next identical call then gets a fresh `RunActivity` that the spawner's `StampingSink` never stamps, so with an idle bound it would measure silence from its own start and abort a busy run.
**Fix:** Create the activity, `StampingSink` and `FinishOnDrop` only when `idle.is_some()`; this also removes the secret retention on every other path. If the registry stays on for all runs, key it by a hash of the argv or exclude secret values, and set `finished` only from the call that created the record (`Arc::ptr_eq` against the record `activity_for` just inserted).

### WR-07: The GOG oracle harness leaks fake timers, the platform stub and axios adapters when its setup throws

**File:** `src/backend/testUtils/gogOracle/harness.ts:285-296, 336-436`
**Issue:** In `withGogOracleProfile`, `pinDate`, `injectPlatform` and `createFakeHomeProfile` run before the `try`. If `injectPlatform` or `createFakeHomeProfile` throws, `jest.useFakeTimers` stays installed and the platform stays injected for every later test in the file, because the `finally` that restores them is never reached. Likewise in `runCase`, `installScriptedHttp` (line 336, which `jest.replaceProperty`s the adapter on both `axios` and `axiosClient`) is called well before the `try ... finally { http.restore() }` at line 431. A throw from `createTestManagerDeps`, `new GOGLibraryManager(deps)` or `createRunnerAdapter` leaves the scripted adapters in place, so later suites get `unscripted http request` errors or silently scripted responses far from the cause.
**Fix:** Move the acquisitions inside the `try`, or release in reverse order as each is acquired. For `runCase`, wrap everything after `installScriptedHttp` in `try { ... } finally { http.restore() }`. For `withGogOracleProfile`, create `fake` first and guard the three restores individually.

## Info

### IN-01: Generality without instantiation — the idle-timeout machinery has no production caller

**File:** `src-tauri/crates/gamelib-gog/src/runner.rs:109-110, 312-427, 462-523`
**Category:** necessity
**Issue:** `RunOptions::idle_timeout` is set only to `None` in production (`launch/mod.rs:447`) and to `Some(..)` only in `tests/idle_bound.rs`. The doc comment says the same: "No op sets a bound in 92-14". About 150 lines (`RunActivity`, `ActivityTable`, `StampingSink`, `FinishOnDrop`, `IDLE_ABORT_SEQ`, the `select!` watch loop) therefore run on every unobserved gogdl call and defend against a hang no current op can have. The repository does not prove the seam will never be used, because it is owed to a later op (D-13), so this is a judgment call and not a defect.
**Fix:** Either keep the seam but build the registry only when `idle.is_some()` (see WR-06), or remove it until an op sets a bound.

### IN-02: Op-table documentation still says every 92 op is CLI-only after `gog_library_snapshot` moved to `ops`

**File:** `src-tauri/crates/gamelib-gog/src/lib.rs:10-11, 90-93`; `src-tauri/crates/gamelib-gog/src/library/mod.rs:1-2`
**Issue:** The working-tree change moves `gog_library_snapshot` into `library::SLICE.ops` and relaxes the scaffold test, but the crate docs still say "In 92 every op is CLI-only (D-20): each slice's `ops` stays empty" and `ops()` is documented "Empty in 92". A reader (and `ops()`'s callers) is told the opposite of the code.
**Fix:** Reword both comments, for example "only `gog_library_snapshot` has an app channel in 92; 92.1 moves the rest".

### IN-03: A failing Wine setup step counts as a finished setup

**File:** `src-tauri/crates/gamelib-gog/src/setup.rs:376-378`
**Issue:** `run_wine_command(&self.ctx.launch.wine, args, &self.wine_host).await;` discards the `WineCommandResult` (`code`, `ran`). On macOS and Linux a refused or failing redistributable or script-interpreter run therefore returns `Ok(())`, the setup logs `Setup: Finished`, and `failed_elevated_steps` stays 0, so the install is left marked installed. The comment records this as the TS behaviour. The project's decision on parity quirks is to fix them as you go.
**Fix:** Treat `ran == false` or a non-zero `code` as `StepFailed`, or at least log a fixed warning line with the exit code, and record a delta.

### IN-04: A failed mirror-writer thread spawn silently drops frames with no resend

**File:** `src-tauri/crates/gamelib-gog/src/mirror.rs:327-336`
**Issue:** When `std::thread::Builder::spawn` fails, `push` clears `frames`, sets `full_pending = false` and releases the registrant, so the frame just queued and any earlier ones are lost. The comment says "the next write tries again", but that write carries only its own delta, so the sidecar mirror stays wrong until some other full frame. Setting `full_pending = true` would make the next `push` return early at `Some(_) if q.full_pending` before it tries to spawn, so the fix needs both changes.
**Fix:** On spawn failure keep `full_pending = true` and let `push` fall through to the spawn when `!q.running`, so the next call retries the thread and the resulting full frame repairs the mirror.

### IN-05: Some request builders interpolate identifiers into URLs without encoding

**File:** `src-tauri/crates/gamelib-gog/src/http.rs:235, 256, 276, 291, 345, 369, 378, 394, 436, 449`
**Issue:** `users_request` runs the user id through `encode_uri_component`, but `galaxy_releases_request`, `achievements_request`, the two playtime session builders and both presence builders put `user_id` or `galaxy_user_id` into the path raw. `games_v2_request` writes `lang` into the query raw, and `gamesdb_request` and `builds_request` do the same for the store, id and platform. Most callers validate the app name with `is_plain_app_name`, and the user ids come from GOG's credentials, so this is not exploitable today. A `lang` such as `en-US&expand=x` or a stored `galaxyUserId` containing `/` would still alter the request, and a bearer token is attached to it.
**Fix:** Encode every interpolated segment with `encode_uri_component` and the query values with `search_param`. If the unencoded `games_v2_request` locale is a recorded golden quirk, keep that one and encode the rest.

---

_Reviewed: 2026-12-13_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

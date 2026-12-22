---
phase: 98-shell-cutover
reviewed: 2026-12-18T00:00:00Z
depth: standard
files_reviewed: 84
files_reviewed_list:
  - src-tauri/crates/gamelib-app/src/connectivity.rs
  - src-tauri/crates/gamelib-app/src/files.rs
  - src-tauri/crates/gamelib-app/src/game.rs
  - src-tauri/crates/gamelib-app/src/lib.rs
  - src-tauri/crates/gamelib-app/src/store_embed.rs
  - src-tauri/crates/gamelib-i18n/src/lib.rs
  - src-tauri/src/app_lifecycle.rs
  - src-tauri/src/app_shell_native.rs
  - src-tauri/src/connectivity_native.rs
  - src-tauri/src/dialogs.rs
  - src-tauri/src/downloads_host.rs
  - src-tauri/src/engine_dispatch.rs
  - src-tauri/src/files_native.rs
  - src-tauri/src/game_native.rs
  - src-tauri/src/gog_dispatch.rs
  - src-tauri/src/in_app_dialog.rs
  - src-tauri/src/info_dispatch.rs
  - src-tauri/src/inprocess_args.rs
  - src-tauri/src/legendary_dispatch.rs
  - src-tauri/src/main.rs
  - src-tauri/src/native_router.rs
  - src-tauri/src/nile_dispatch.rs
  - src-tauri/src/rust_dispatch.rs
  - src-tauri/src/shortcuts_dispatch.rs
  - src-tauri/src/sidecar.rs
  - src-tauri/src/sidecar_served_ledger.rs
  - src-tauri/src/signin_dispatch.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src-tauri/src/steamsvc_dispatch.rs
  - src-tauri/src/store_embed_native.rs
  - src/backend/dialog/dialog.ts
  - src/backend/enginewine/launch.ts
  - src/backend/gamedetails/dispatch.ts
  - src/backend/gogrust/libraryShims.ts
  - src/backend/host/appState.ts
  - src/backend/host/dialogs.ts
  - src/backend/jest.setupContainment.ts
  - src/backend/launchrust/launchUtils.ts
  - src/backend/legendaryrust/libraryShims.ts
  - src/backend/miscRuntime.ts
  - src/backend/nilerust/libraryShims.ts
  - src/backend/online_monitor.ts
  - src/backend/services/types.ts
  - src/backend/sidecar/appShellFlowRegistration.ts
  - src/backend/sidecar/bootstrap.ts
  - src/backend/sidecar/gameDetailsFlowRegistration.ts
  - src/backend/sidecar/handlers.ts
  - src/backend/sidecar/runnerMiscFlowRegistration.ts
  - src/backend/sidecar/settingsFlowRegistration.ts
  - src/backend/sidecar/shellFilesFlowRegistration.ts
  - src/backend/sidecar/sidecarRpc.ts
  - src/backend/storeManagers/gog/router/gogRouterGame.ts
  - src/backend/storeManagers/gog/router/gogRouterLibrary.ts
  - src/backend/storeManagers/legendary/router/legendaryRouterGame.ts
  - src/backend/storeManagers/legendary/router/legendaryRouterLibrary.ts
  - src/backend/storeManagers/nile/router/nileRouterGame.ts
  - src/backend/storeManagers/nile/router/nileRouterLibrary.ts
  - src/backend/storeManagers/sideload/router/sideloadRouterGame.ts
  - src/backend/storeManagers/sideload/router/sideloadRouterLibrary.ts
  - src/backend/storeManagers/steam/library/index.ts
  - src/backend/storeManagers/steam/router/memberReads.ts
  - src/backend/storeManagers/steam/router/steamRouter.ts
  - src/backend/storeManagers/steam/session/bridgeShims.ts
  - src/backend/utils.ts
  - src/backend/utils/helperBinaries/index.ts
  - src/common/types.ts
  - src/common/types/game_manager.ts
  - src/common/types/ipc/appShell.ts
  - src/common/types/ipc/gameDetails.ts
  - src/common/types/ipc/install.ts
  - src/common/types/ipc/native.ts
  - src/common/types/ipc/runnerMisc.ts
  - src/common/types/ipc/rustInvoke.ts
  - src/common/types/ipc/settings.ts
  - src/common/types/ipc/shellFiles.ts
  - src/common/types/ipc/sidecarInternal.ts
  - src/common/types/ipc/storeEmbed.ts
  - src/common/types/ipc/testStubs.ts
  - src/common/types/sidecarTransport.ts
  - src/frontend/index.tsx
  - src/preload/api/helpers.ts
  - src/preload/api/misc.ts
  - src/preload/api/settings.ts
  - src/preload/api/storeEmbed.ts
findings:
  critical: 1
  warning: 1
  info: 1
  total: 3
  necessity: 0
status: issues_found
---

# Phase 98: Code Review Report

**Reviewed:** 2026-12-18
**Depth:** standard
**Files Reviewed:** 84
**Status:** issues_found

## Summary

Reviewed the phase's diff (`cd96e12963..HEAD`) for the 84 listed files, concentrating on the new Rust modules (`files`, `files_native`, `store_embed_native`, `app_shell_native`, `game_native`, `connectivity_native`, `app_lifecycle`, `in_app_dialog`, `inprocess_args`) and on the live TypeScript that survives (`online_monitor.ts`, the registrations, `bootstrap.ts`).

Necessity review: `necessity-review.md` was read and applied; no necessity finding stands (the one piece of unused wiring found is unreachable code, so it is filed as dead code under WR-01).

What held up under adversarial reading:

- **Path handling (`files.rs`, `files_native.rs`).** `contained_path` is segment-based on both flavours, rejects drive-relative and UNC escapes, and its `&str` slicing in `parse_win32` only ever cuts at ASCII separator or drive-letter boundaries, so there is no char-boundary panic. `classify_folder_target` resolves the real path before the bundle test. `df` is always given an absolute target (`has_root` runs first), so no option injection. A refusal names a category, never the path.
- **Store embed (`store_embed_native.rs`).** The shape checks match the old zod schema, the embed's own URL policy still gates `open` and `navigate`, and the blocking calls run on `spawn_blocking`.
- **Renderer-facing validators.** `absolutePathArg`, `runnerArg`, `installPlatform`, `nonEmptyString` and the notify, lock and clipboard shapes were compared against the deleted zod schemas and match, including the 4096 and 8192 UTF-16 bounds.
- **Logging.** The `gamelib-log` writer escapes CR and LF for native entries, so the renderer-supplied app names that reach log lines (`Could not get game info for {app_name}`) cannot forge lines. The notify path logs fixed text plus the backend label and error only.
- **Shutdown contract.** Spawned threads and tasks either hold a `global()` Registrant or watch the token. The relaunch thread deliberately holds none, for the reason its doc gives.

One blocker was found: the new connectivity owner calls a function that refuses to run inside a tokio runtime from tasks that are always inside one (CR-01).

## Critical Issues

### CR-01: Connectivity owner calls `rpc_engine_set_online` from tokio tasks, so the engine's online flag is never updated after boot

**File:** `src-tauri/src/connectivity_native.rs:425-438` (called from `run_effect` at `:303`, reached from tasks at `:191-201`, `:264-276`, `:282-302`, `:309-331`)
**Issue:** `ShellSinks::status_changed` calls `crate::engine_dispatch::rpc_engine_set_online(&[word])` inline. That function drives `gamelib_engine::dispatch_sync` (`engine_dispatch.rs:712`), and `dispatch_sync` answers `engine_set_online:wrong-thread` without doing anything when `Handle::try_current().is_ok()` (`crates/gamelib-engine/src/lib.rs:1463-1466`). The comment on `on_plain_thread` (`native_router.rs:131-134`) and on `run_info_op` (`info_dispatch.rs:392-394`) record the same rule.

`ConnectivityOwner::handle` runs `StatusChanged` synchronously, and every probe-driven transition reaches `handle` from a task on the Tauri tokio runtime. `run_round` calls `self.handle(RoundAnswered/RoundFailed)`. The retry countdown task calls `this.handle(RetryTick)`. The watch loop calls `this.handle(WatchTick)`. The fresh-check task calls `this.handle(FreshCheck*)`. So:

- Only the first `check-online` (from `start()` on the setup thread) and renderer-sent statuses (handled on the plain slice-worker thread) reach the engine.
- The transition that matters most, `check-online` to `online` after the first probe round answers, and every later `online` to `check-online` from the offline watch, returns `Err("engine_set_online:wrong-thread")`. It is logged as "the engine's online flag could not be set" and dropped.
- `downloads_dispatch::on_online_changed` and `gog_dispatch::on_online_transition` run only after `dispatch_sync` succeeds, so they are skipped too.

Failure scenario: the app boots online and the probe round answers. The renderer shows Online, but `EngineCtx::is_online()` stays false and `connectivity()` stays `Unknown`. The download queue never receives `Command::Online(true)` after an offline pause. The GOG online legs never run. Rust's own network work gated on the flag (the DXMT boot update and fetch) is skipped. The mirror and the sign-in owner see the correct status, so the fault is silent from the UI. The old sidecar-driven path ran on the dispatcher's plain thread, which is why it worked before. The tests use fake `Sinks` and never exercise the real sink inside a runtime.

**Fix:** Do not call the `dispatch_sync` wrapper from the owner's async side. Either:

1. Do the `status_changed` work on one dedicated plain thread fed by an `mpsc` channel (a single consumer keeps change ordering). Started in `start_connectivity`, it holds `global().register("connectivity-engine-edge")` per item and stops on the token:

```rust
fn status_changed(&self, status: ConnectivityStatus) {
    // ordered hand-off to the plain thread; never runs the engine edge on a tokio worker
    let _ = self.edge_tx.send(status);
}
// edge thread: for status in rx { observe_connectivity(..); rpc_engine_set_online(..) }
```

2. Or follow `run_info_op`'s pattern: `spawn_blocking` plus `tauri::async_runtime::block_on(gamelib_engine::dispatch("engine_set_online", ..))`, then call the two edge hooks (this loses ordering unless serialised).

Add a test that builds the real `ShellSinks` (or a sink that asserts `Handle::try_current().is_err()`) and drives a `RoundAnswered` through a spawned task.

## Warnings

### WR-01: The sidecar's connectivity "recheck" path has no production caller (dead wiring across TS and Rust), and its length bound disagrees across the boundary

**File:** `src/backend/online_monitor.ts:148-161`, `src/backend/connectivityNow.ts:82-130`, `src-tauri/src/connectivity_native.rs:531-552`, `src/common/types/ipc/rustInvoke.ts:395-397`
**Category:** dead code (not necessity)
**Issue:** 98-09 keeps `OnlineMonitor.recheckConnectivity`, `RUST_CONNECTIVITY_RECHECK`, `rpc_connectivity_recheck`, `Event::Recheck` and the `connectivityNow.ts` module on the premise that "the TypeScript `connectivityNow` found the machine offline while the monitor said online". `checkConnectivityNow` had exactly one production caller at the base commit, the `'periodic watch'` closure in `bootstrap.ts:1365`, and the phase deleted it (the watch is Rust's now). `git grep checkConnectivityNow` at HEAD finds only its definition and its own test. So `recheckConnectivity` is never reached outside tests, and the Rust recheck arm, its rustInvoke schema entry, the `Event::Recheck` state-machine branch and its goldens all serve no caller. The code runs only under test, so it adds sidecar-to-Rust surface (an extra dispatcher arm and generated contract entry) for nothing.

There is also a latent contract mismatch. The TS refine counts UTF-16 units (`v.length <= 128`) and is labelled "1 to 128 bytes". Rust enforces `reason.len() <= 128`, which is bytes. A non-ASCII reason or finding of 43 to 128 UTF-16 units passes TS and is refused by Rust with `connectivity_recheck:bad-args`. Nothing calls it today, but the first caller would silently lose the recheck (the call is swallowed after one log line).

**Fix:** Delete the unused path now, or in the 98.5 sweep with a ledger row: `connectivityNow.ts` (and its test), `recheckConnectivity` on `OnlineMonitor`/`OnlineMonitorSlice`/`testOnlineMonitor`, `RUST_CONNECTIVITY_RECHECK`, `rpc_connectivity_recheck`, the `ConnectivityRecheck` arm in `rust_dispatch.rs`, and `Event::Recheck`. If it is kept, make the two bounds agree (count `.chars()`/UTF-16 units in Rust, or use `new TextEncoder().encode(v).length` in TS).

## Info

### IN-01: A single failed boot seed leaves the sidecar mirror at `check-online` for the whole session

**File:** `src/backend/online_monitor.ts:113-128`
**Issue:** The mirror learns state from the one seed call at `start()` plus `connectivityMirror` frames that Rust sends only on a publish. If the seed rejects (a boot-time rustInvoke timeout or dispatcher hiccup), it is logged and never retried. When Rust is then stably `online`, it publishes nothing further until the status changes, so the mirror stays at `check-online`. That reads as "not online" to every TypeScript consumer for the session (`runOnceWhenOnline` never fires, a Play falls through to the OS check). The file's own comment calls this "the honest unknown", but it is not self-correcting the way a replayed frame would be.
**Fix:** Retry the seed (once after a short delay, or lazily on the first `isOnline()`/`getConnectivityStatus()` call while `epoch === undefined`), or have Rust re-send the current snapshot as a `connectivityMirror` frame when the sidecar signals READY, as other owners do (`on_sidecar_ready_*`). The seed's retry must stay timer-free to honour the sidecar exit contract, so the lazy variant is the safer one.

---

_Reviewed: 2026-12-18_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

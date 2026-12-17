---
phase: 93-download-manager
reviewed: 2026-12-17T00:00:00Z
depth: standard
files_reviewed: 111
files_reviewed_list:
  - .github/workflows/rust-test.yml
  - .prettierignore
  - meta/backendDiCeilings.cjs
  - meta/genI18nGolden.ts
  - meta/genStoreTable.ts
  - src-tauri/Cargo.toml
  - src-tauri/crates/README.md
  - src-tauri/crates/gamelib-downloads/Cargo.toml
  - src-tauri/crates/gamelib-downloads/src/actor.rs
  - src-tauri/crates/gamelib-downloads/src/element.rs
  - src-tauri/crates/gamelib-downloads/src/finished.rs
  - src-tauri/crates/gamelib-downloads/src/handle.rs
  - src-tauri/crates/gamelib-downloads/src/lib.rs
  - src-tauri/crates/gamelib-downloads/src/notify.rs
  - src-tauri/crates/gamelib-downloads/src/ports.rs
  - src-tauri/crates/gamelib-downloads/src/run.rs
  - src-tauri/crates/gamelib-downloads/src/store.rs
  - src-tauri/crates/gamelib-downloads/src/watchdog.rs
  - src-tauri/crates/gamelib-engine/src/install_observer.rs
  - src-tauri/crates/gamelib-engine/src/lib.rs
  - src-tauri/crates/gamelib-engine/src/testing.rs
  - src-tauri/crates/gamelib-gog/src/boot/mac_arch.rs
  - src-tauri/crates/gamelib-gog/src/progress_sink.rs
  - src-tauri/crates/gamelib-gog/src/setup.rs
  - src-tauri/crates/gamelib-i18n/src/lib.rs
  - src-tauri/crates/gamelib-i18n/src/plural.rs
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
  - src-tauri/crates/gamelib-legendary/src/game/mod.rs
  - src-tauri/crates/gamelib-legendary/src/lib.rs
  - src-tauri/crates/gamelib-legendary/src/progress_sink.rs
  - src-tauri/crates/gamelib-nile/src/game/progress_sink.rs
  - src-tauri/crates/gamelib-nile/src/setup.rs
  - src-tauri/crates/gamelib-steaminstall/src/errors.rs
  - src-tauri/crates/gamelib-steaminstall/src/install.rs
  - src-tauri/crates/gamelib-steaminstall/src/job.rs
  - src-tauri/crates/gamelib-steamlaunch/src/install_route.rs
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs
  - src-tauri/crates/gamelib-steamlaunch/src/update_route.rs
  - src-tauri/crates/gamelib-steamlib/src/session.rs
  - src-tauri/src/downloads_dispatch.rs
  - src-tauri/src/downloads_handoff.rs
  - src-tauri/src/downloads_host.rs
  - src-tauri/src/downloads_launch_gate.rs
  - src-tauri/src/downloads_native.rs
  - src-tauri/src/downloads_runners.rs
  - src-tauri/src/downloads_runners/post_run.rs
  - src-tauri/src/downloads_steam.rs
  - src-tauri/src/engine_dispatch.rs
  - src-tauri/src/gog_dispatch.rs
  - src-tauri/src/ipc_contract.rs
  - src-tauri/src/legendary_dispatch.rs
  - src-tauri/src/main.rs
  - src-tauri/src/native_router.rs
  - src-tauri/src/nile_dispatch.rs
  - src-tauri/src/relay_commands.rs
  - src-tauri/src/rust_dispatch.rs
  - src-tauri/src/sidecar.rs
  - src-tauri/src/sideload_dispatch.rs
  - src-tauri/src/steaminstall_dispatch.rs
  - src-tauri/src/steamlaunch_dispatch.rs
  - src/backend/backend_events.ts
  - src/backend/downloads/queueClient.ts
  - src/backend/gogrust/libraryShims.ts
  - src/backend/macArch/recovery.ts
  - src/backend/quitHandler.ts
  - src/backend/services/managerDeps.ts
  - src/backend/services/types.ts
  - src/backend/sidecar/appShellFlowRegistration.ts
  - src/backend/sidecar/bootstrap.ts
  - src/backend/sidecar/gameDetailsFlowRegistration.ts
  - src/backend/sidecar/handlers.ts
  - src/backend/sidecar/installFlowRegistration.ts
  - src/backend/sidecar/rendererPathGuard.ts
  - src/backend/sidecar/stdinEofRelease.ts
  - src/backend/storeManagers/gog/mirror/oneWayFrames.ts
  - src/backend/storeManagers/gog/router/gogRouterGame.ts
  - src/backend/storeManagers/index.ts
  - src/backend/storeManagers/legendary/router/legendaryRouterGame.ts
  - src/backend/storeManagers/nile/mirror/oneWayFrames.ts
  - src/backend/storeManagers/nile/router/nileRouterGame.ts
  - src/backend/storeManagers/sideload/router/sideloadRouterGame.ts
  - src/backend/storeManagers/steam/downloadHandOff.ts
  - src/backend/storeManagers/steam/gameRequirements.ts
  - src/backend/storeManagers/steam/gameSessionState.ts
  - src/backend/storeManagers/steam/router/steamRouter.ts
  - src/backend/storeManagers/steam/session/installReplies.ts
  - src/backend/storeManagers/steam/session/installShims.ts
  - src/backend/storeManagers/steam/session/launchReplies.ts
  - src/backend/storeManagers/steam/session/launchShims.ts
  - src/backend/stores/createStores.ts
  - src/backend/testUtils/engineWineOracle/recorder.ts
  - src/backend/testUtils/gameInfoFixtures.ts
  - src/backend/testUtils/goldenIo.ts
  - src/backend/testUtils/portSliceGate.ts
  - src/backend/testUtils/rawRecursiveDeletes.ts
  - src/backend/testUtils/testServices.ts
  - src/backend/utils.ts
  - src/backend/utils/gameTitle.ts
  - src/common/types.ts
  - src/common/types/game_manager.ts
  - src/common/types/ipc/channelSchemas.ts
  - src/common/types/ipc/downloadQueue.ts
  - src/common/types/ipc/index.ts
  - src/common/types/ipc/install.ts
  - src/common/types/ipc/native.ts
  - src/common/types/ipc/rustInvoke.ts
  - src/common/types/ipc/sidecarInternal.ts
  - src/common/types/sidecarTransport.ts
  - src/common/utils.ts
  - src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx
  - src/frontend/state/downloadsState.ts
findings:
  critical: 4
  warning: 6
  info: 3
  total: 13
  necessity: 0
status: issues_found
---

# Phase 93: Code Review Report

**Reviewed:** 2026-12-17
**Depth:** standard
**Files Reviewed:** 111
**Status:** issues_found

## Summary

Scope was the changes since `a201f166eb`, weighted towards `gamelib-downloads` and the `downloads_*.rs` shell
adapters, with the replaced TypeScript queue read at the base commit for comparison. All findings come from reading
source. No test, build or app run was made, so none has been reproduced at runtime.

Four defects should be fixed before this ships:

- the launch prompt's "Update now" sends its element in a shape `downloads_enqueue` always refuses (CR-01);
- "Delete Files" deletes whatever `current` names when the click lands, which can be a game that has just finished
  installing or a different game (CR-02);
- "Delete Files" on a cancelled update deletes `<install_path>/<folder_name>`, a path inside the installed game (CR-03);
- an enqueue in the first seconds after boot starts a persisted Steam head unattended, against D-03 (CR-04).

CR-02, CR-03 and parts of WR-01 and WR-04 behave the same way in the TypeScript queue at the base commit. They are
reported because the phase reimplements them; being faithful to the old queue does not make them safe.

Disposition of the three items the executors left open:

- **93-18** (enqueue ahead of the startup resume): confirmed for a persisted Steam head, see CR-04. An offline boot head
  is held by the `unresumed` check (`actor.rs` `start_or_defer`), and a user-paused head is safe because the actor spawns
  in `Paused` with `current` seeded.
- **93-17** (boot-time notification language): confirmed, see WR-06.
- **93-22 / 93-21** (one-off jest failures): not reproduced or run here. Neither test file is in this phase's diff. Each
  has a concrete race that fits a single non-reproducing failure, see IN-02 and IN-03.

## Narrative Findings (AI reviewer)

## Critical Issues

### CR-01: "Update now" in the pre-launch prompt never queues the update; the game launches on the old build

**Classification:** BLOCKER
**File:** `src-tauri/src/downloads_launch_gate.rs:349`
**Issue:** `ShellPorts::enqueue` calls

```rust
downloads_dispatch::rpc_downloads_enqueue(&[json!({ "element": element })])
```

but `DownloadsEnqueueArgs::from_args` (`ipc_contract.rs:7059`) takes `args[0]` itself as the element; `element` is only
the name of the decoded struct field. `acceptable_element` therefore validates `{"element": {...}}`, which has no `type`,
and `enqueue_in` returns `downloads_enqueue:bad-args` every time. `decide` propagates the error with `?` (line 179), and a
gate error answers `Launch` (module doc, line 11). The user picks "Update now", nothing is queued, and the game starts
unpatched. The gate's unit tests use a scripted `GatePorts`, so this adapter line is never exercised.

**Fix:**

```rust
fn enqueue(&self, element: Value) -> Result<(), String> {
    downloads_dispatch::rpc_downloads_enqueue(&[element]).map(|_| ())
}
```

Add a test that passes a `build_update_element` result for a real Steam library entry through `enqueue_in`. That also
proves the strict `gameInfo` validator accepts what the owner's `entry()` returns.

### CR-02: "Delete Files" targets whatever `current` is when the command arrives, including a game that just finished installing

**Classification:** BLOCKER
**File:** `src-tauri/crates/gamelib-downloads/src/actor.rs:939-956` (with `739-789`, `594-605`, `src/frontend/helpers/library.ts:105-148`)
**Issue:** `cancelDownload(removeDownloaded)` carries no app name or runner. `Actor::cancel` acts on `self.current`, and
`settled` never clears `current` when a run completes. The confirmation dialog stays open for as long as the user takes
to answer, so:

1. A is at 99%. The user clicks Stop and the dialog says "A is partly downloaded". A completes while the dialog is open.
   `current` is still A. "Delete Files" reaches `delete_cancelled(A)` and recursively deletes the completed install.
2. Same, with B queued behind A. A completes and B starts. "Delete Files" on A's dialog now cancels B and deletes B's
   folder.
3. Same, with B a Steam install still in `check_head`. `current` is not set to B until `start_or_defer`, so the delete
   hits the completed A while B is the head.

Steam has its own "was installed when the job started" guards. GOG, Epic and Amazon have nothing between this and
`remove_tree`.

**Fix:** Bind the cancel to the download the user was asked about, and do not keep a finished element as `current`.

```rust
// channel: cancelDownload(removeDownloaded, appName, runner)
fn cancel(&mut self, app: &str, runner: &str, remove_downloaded: bool) {
    let Some(current) = self.current.clone() else { return };
    if element::app_name(&current) != Some(app) || element::runner(&current) != Some(runner) {
        return;
    }
    if !self.queue.iter().any(|e| element::same_entry(e, &current)) {
        return; // it already left the queue: nothing to cancel, nothing to delete
    }
    // ...existing body
}
```

In `settled`, set `self.current = None` when `current` is the same entry as the element being removed. Add regressions
for "complete, then cancel(true)" and "A completes, B starts, cancel(A, true)".

### CR-03: "Delete Files" on a cancelled update recursively deletes a folder inside the installed game

**Classification:** BLOCKER
**File:** `src-tauri/src/downloads_host.rs:503-545` (with `src-tauri/crates/gamelib-downloads/src/element.rs:183`, `src/frontend/screens/DownloadManager/components/DownloadHero/index.tsx:177-192`)
**Issue:** `delete_cancelled` does not look at the element's `type`. For an install, `params.path` is the parent library
directory, so `path + folder_name` is the game folder. For an update, `build_update_element` sets `params.path` to
`install.install_path`, which is the game folder itself, so the target becomes `<game dir>/<folder_name>`, inside the
existing install. Many games contain a subdirectory named like their own root (the usual Unreal layout is
`Foo/Foo/{Binaries,Content,Saved}`). The hero and the queue row offer the same "partly downloaded ... Delete Files"
dialog for updates, so cancelling such an update with Delete Files removes the game's content and possibly local saves.
The trust root is the game folder, so the safety check allows it.

**Fix:** Never remove a tree for an update.

```rust
if element::kind(element) == Some(Kind::Update) {
    self.line(Level::Info, "Cancelled update: the installed game's files are kept");
    return CancelDelete::Done;
}
```

Put it ahead of the Steam branch or confirm the Steam guards cover it, and hide the Delete Files button for
`type === 'update'`. Add a test with `install_path = <tmp>/Foo`, `folder_name = Foo` and a `<tmp>/Foo/Foo/keep` file.

### CR-04: An enqueue before the startup resume starts a persisted Steam download unattended (93-18)

**Classification:** BLOCKER
**File:** `src-tauri/crates/gamelib-downloads/src/actor.rs:453-455` (with `618-631`)
**Issue:** `add` calls `advance(false)` whenever the state is `Idle`. At boot, a persisted head that is not user-paused
leaves the state `Idle` until `Command::Startup` arrives at `frontendReady` + 5 s. Any enqueue in that window (a held GOG
redist element released during setup, a boot auto-update) advances the persisted head with `startup = false`. The D-03
deferral is gated on `startup && is_steam_managed_externally(&head)`, so a persisted Steam install is stamped and started
with no user action. `Startup` then sees `Running` and does nothing. The same early path also runs the head before
`prune_unknown_runners`. Only the offline case is covered, by `unresumed`; the online case is not.

**Fix:** Before the startup resume, let an enqueue add to the queue without advancing a persisted head.

```rust
if self.state == QueueState::Idle || self.current.is_none() {
    let boot_head_waiting = !self.started_up
        && match (&self.boot_head, self.queue.first()) {
            (Some(boot), Some(head)) => element::same_entry(boot, head),
            _ => false,
        };
    if !boot_head_waiting {
        self.advance(false).await;
    }
}
```

`Startup` then advances it with `startup = true`. An explicit Resume still goes through `resume(false)`. Add a regression:
persisted Steam head, online, enqueue a GOG element before `Startup`, assert no run started and the head is deferred.

## Warnings

### WR-01: A Pause that lands while a Steam head is being checked is overridden

**Classification:** WARNING
**File:** `src-tauri/crates/gamelib-downloads/src/actor.rs:594-605, 618-656`
**Issue:** `check_head` answers asynchronously and the actor keeps serving commands meanwhile. If the user presses Pause
(or the app goes offline after a previous element left the state `Running`) before `HeadChecked` arrives, `pause` stops
the old `current`, marks `queue[0]` as `userPaused` and sets `Paused`. `head_checked` then calls `start_or_defer`, which
never looks at the state: it sets `Running` at line 653 and starts the download the user just paused.
**Fix:** Re-check the pause after the wait.

```rust
if !installed {
    if self.state == QueueState::Paused {
        return self.end_loop();
    }
    return self.start_or_defer(startup, head).await;
}
```

`resume` must clear `Paused` before it calls `advance`, otherwise a resumed Steam head would be dropped by this check.

### WR-02: After a watchdog trip, the old run keeps aborting any retry of the same game

**Classification:** WARNING
**File:** `src-tauri/crates/gamelib-downloads/src/run.rs:163-164, 383-389` (with `src-tauri/src/downloads_runners.rs:47-73`)
**Issue:** On a trip the run token is cancelled, the element is settled, and the runner future is moved into `unwind`.
That future is still inside `cancel_until_settled`, which calls `abort` every 100 ms, keyed only by app name, until the
runner answers. The actor has already removed the run from `runs`, so `in_flight(app)` is false and a Retry or re-queue of
the game starts at once. The old loop then aborts the new run. A runner that tripped because it is wedged may never
answer, which makes that game uninstallable until GameLib restarts.
**Fix:** Keep the app marked in flight until the unwind completes (have `unwind` report back to the actor, and let
`start_or_defer` use the existing `queued` path until it does), or key the reissued abort to the run's own abort id so it
cannot match a later run.

### WR-03: A queue removal deletes the persisted queue before it writes the new one

**Classification:** WARNING
**File:** `src-tauri/crates/gamelib-downloads/src/store.rs:98-104`
**Issue:** `clear_then_save_queue` performs `store.remove(QUEUE)` and then `save_queue(elements)` as two separate store
changes. A crash or kill between them, or a failure of the second write, leaves no `queue` key on disk, so every queued
download (not just the removed one) is gone on the next launch. On the error path the actor keeps its old in-memory queue,
so memory and disk also disagree. This runs on every completed or cancelled download.
**Fix:** Write once. If listeners need the delete-then-set event sequence, emit both observer events after the single
atomic write.

```rust
pub fn clear_then_save_queue(&self, elements: &[Json]) -> io::Result<()> {
    self.save_queue(elements)
}
```

### WR-04: A run that finishes `Done` while the queue is paused is neither recorded nor removed

**Classification:** WARNING
**File:** `src-tauri/crates/gamelib-downloads/src/actor.rs:775-779`
**Issue:** `if paused { return self.end_loop(); }` does not look at `outcome.status`. When Pause or an offline auto-pause
races the last moments of a download and the runner still answers `Done`, the completed game stays at the head of the
queue, gets no history row, and is installed or updated again on Resume. For a user pause it also persists as
`userPaused` across restarts.
**Fix:**

```rust
if paused && outcome.status != DmStatus::Done {
    return self.end_loop();
}
```

With `Done` while paused, record and remove the element, then return through `end_loop()` without calling `advance`.

### WR-05: Queue removal matches on app name only, while queue identity is app name plus runner

**Classification:** WARNING
**File:** `src-tauri/crates/gamelib-downloads/src/actor.rs:461-468`
**Issue:** `add` deduplicates with `same_entry` (appName and runner), so two stores can each hold an element with the same
app name (GOG and Steam both use numeric ids). `remove_from_queue` removes the first element whose app name matches. When
the second one settles, is cancelled or is dropped by `head_checked`, the other store's element is removed and the real
one stays at the head and runs again.
**Fix:** Pass the element (or `(app, runner)`) from `settled`, `cancel` and `head_checked`, and match with `same_entry`.
Keep name-only matching only for the renderer's `removeFromDMQueue`, or add the runner to that channel as well.

### WR-06: Queue notifications stay in the boot-time language until relaunch (93-17)

**Classification:** WARNING
**File:** `src-tauri/src/downloads_dispatch.rs:100-105`
**Issue:** `install()` reads the profile language once and loads one `catalog` into `DownloadsCtx` for the life of the
process. After the user changes the language in Settings, install/update finished, failed, paused and cancelled
notifications and the Steam cancel-delete notices keep the old language. The TypeScript queue used the live `i18next`
instance.
**Fix:** Hold a catalog provider in `DownloadsCtx` instead of a catalog, resolving the current language per notification
(cache by language code), or swap the catalog from the existing language-change path.

## Info

### IN-01: The GOG redistributables element is appended without checking whether one is already queued

**File:** `src-tauri/crates/gamelib-downloads/src/actor.rs:439-442`
**Issue:** `queue.extend(redist)` bypasses the `same_entry` dedupe applied to the game element, so two GOG Windows
installs queued back to back add two `gog-redist` updates with the same identity. The GOG crate already has
`redist::is_queued` for this purpose.
**Fix:** If a `gog-redist` element is already queued, merge `params.dependencies` into it (unless it is the running head)
instead of appending another.

### IN-02: `depotPortComplete` can fail if another test touches `src/` or `meta/` during the run (93-22 flake)

**File:** `src/backend/__tests__/depotPortComplete.test.ts:98-140`
**Issue:** The file list is collected in the `describe` body and the files are read later, inside an `it`. A file created
and removed under `src/` or `meta/` by a concurrent jest worker in between makes `readFileSync` throw `ENOENT`. This fits
a one-off, non-reproducing failure, but it was not reproduced here.
**Fix:** Walk and read in one step, or treat `ENOENT` for a file listed earlier as "no longer present" and skip it.

### IN-03: `helperIntegration` asserts on stderr after fixed 100 ms sleeps (93-21 flake)

**File:** `src/backend/storeManagers/steam/bridge/__tests__/helperIntegration.test.ts:785, 797, 868`
**Issue:** Log assertions follow `setTimeout(r, 100)`. Under full-suite load the helper's stderr can arrive later than
that, failing a positive match. The file already has a helper that waits for a matching stderr line with a deadline
(lines 371-389). This was not reproduced here.
**Fix:** Replace the sleep before each positive assertion with the existing wait-for-line helper. For negative
assertions, wait for a later sentinel line before asserting absence.

---

_Reviewed: 2026-12-17_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

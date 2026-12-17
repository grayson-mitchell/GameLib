# Phase 93: Download manager - Research

**Researched:** 2026-12-17 (HEAD `0ad126d879`, clean tree)
**Domain:** TypeScript-to-Rust port of a stateful job queue inside a Tauri v2 shell with a transitional Node sidecar
**Confidence:** HIGH for the codebase inventory; MEDIUM for the recommended cutover design (not prototyped)

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Resume on relaunch
- **D-01:** **A pause the user pressed is persisted, and a paused download stays paused after a
  relaunch.** This is a deliberate change from the TS, where queue state is not persisted and the
  startup `initQueue(true)` restarts the GOG/Epic/Amazon head even if the user had paused it.
  Recorded as a `deltas.json` entry on the queue golden, landing as its own commit after the
  golden is recorded from the TS. The persisted shape must load the existing `download-manager.json`
  unchanged (FND-06: unknown keys kept, no reset). — **Reversibility:** costly — the persisted
  pause flag becomes part of `download-manager.json`; undoing it means reading and ignoring that
  key and re-recording the delta.
- **D-02:** **Only an explicit user pause is persisted. The pause that quitting performs and the
  offline auto-pause are interruptions**, so on relaunch an interrupted GOG/Epic/Amazon head
  resumes (once the app is online). The Rust queue therefore has to tell a user pause apart from
  the quit pause (the TS `stdinEofRelease.ts` pauses first so the element stays queued; that
  ordering is kept, 2026-10-26 live gate) and from the `onConnectivity` auto-pause (`autoPaused`).
- **D-03:** **A Steam queue head after a restart is still surfaced as resumable, never
  auto-started (parity).** The `isStartup` rule in `initQueue` (`debug/steam-install-slow-start`
  Thread B) is ported as it is: `installManagedExternally` runners are deferred on the startup
  call only; the Resume button, a fresh enqueue while idle and the online reconnect process it
  normally. The `steamQueueHeadAlreadyInstalled` drop (todo 2026-11-09) is ported too.
- **D-04:** **The startup auto-resume keeps its 5 s delay after `frontendReady` (parity).** It is
  boot work and must be bounded and cancellable under the Rust shutdown contract. The persisted
  queue head is cancellable before the queue starts, as the TS `currentElement` seed guarantees
  (`steam-dm-queue-wedge` fix #1).

#### Stall recovery
- **D-05:** **On a stall the install is stopped and recorded as an error, and the queue moves on
  to the next item (parity).** The error reason keeps the i18n key `gamelib:box.error.install.stalled`,
  and the log line keeps its stable English text (`install stalled — no progress observed for Ns
  (no-progress bound Mm)`), which a live gate greps. The stall trip aborts through the abort
  registry keyed by `appName`, gated on a registered controller (no false `Aborting not possible`
  error for sideload or a CLI gap).
- **D-06:** **The no-progress window stays 8 minutes for every runner (parity).** It sits above
  the Steam depot layer's own 180 s stall bound and the Steam plan-building time.
- **D-07:** **Only an observed advance re-arms the watchdog (percent up, or the bytes value
  changed), never the arrival of a progress event.** A runner that never reports progress
  (sideload) keeps the fixed 8-minute ceiling. A Rust test fails if a Steam-style heartbeat with
  no progress ever re-arms it.

#### Gate
- **D-08:** **93 closes on goldens, the regression-scenario tests and three-OS CI, with no
  signed build or operator gate of its own** (the 92 / 88.1 shape). The regression scenarios
  are tests, each shown red against a reverted fix where practical:
  - `steam-dm-queue-wedge`: a persisted queue head can be cancelled and paused before the
    startup resume runs, and the cancel removes it from the persisted queue; a cancel during the
    Steam pre-download and plan-building steps takes effect promptly and resolves `cancelled`,
    not `error`.
  - `gog-download-resume-from-zero`: the queue does not reset progress that the runner (the 92
    `resumeProgress` port) reports across a pause and resume.
  - The quit pause keeps the element in the queue (not recorded as finished).
  - D-01/D-02: a user pause survives restart; a quit or offline pause resumes.
  - The stall watchdog (D-05..D-07) on a controllable clock.
- **D-09:** **93 hands four live checks to the Phase 98 shell-cutover gate as owed items**,
  written as a pending todo with the three triage keys (`severity:`, `platform:`, `ready:`) and
  named in 93's verification:
  1. **Pause stays paused.** Pause a GOG or Epic download, quit, reopen: it is still paused; Resume
     continues from where it was.
  2. **Quit mid-download resumes.** Quit during a running GOG or Epic download, reopen: it restarts
     by itself within about 5 s and does not restart from 0%; a Steam head shows as resumable.
  3. **Live stall trip.** Freeze the gogdl child with `SIGSTOP` (network stays on, so the offline
     auto-pause does not fire); after 8 minutes the item shows the stall error and the next item
     starts.
  4. **Finished list survives.** After an upgrade over the previous signed build, the finished
     entries and the queue look the same.

#### Carried forward (already decided, not re-asked)
- **D-10:** Event names and payloads stay the same (`changedDMQueueInformation`, `progressUpdate`,
  the five queue channels `removeFromDMQueue`, `pauseCurrentDownload`, `resumeCurrentDownload`,
  `cancelDownload`, `getDMQueueInformation`, and the `install` / `updateGame` enqueue), so the
  renderer is untouched (86 D-08, 88 D-23). The channels become native Rust handlers with no
  sidecar fallback; the zod entries are deleted and the IPC snapshot regenerated (83
  D-04/D-06/D-07). Any send/invoke transport split is kept exactly (the Phase 31 Pitfall 2
  silent-failure risk).
- **D-11:** Goldens are recorded from the TS before porting (88 D-11 shape, Phase 82 D-05
  vacuous-pass guards). The TS is deleted once its goldens pass, with no flag; a failure is fixed
  in Rust, never by bringing the TS back (87 D-06, 88 D-18). A quirk found while porting is copied
  for parity so its golden passes, then fixed right away in its own commit after that golden has
  landed, so a golden diff still never mixes a port with a fix. A todo (with the three triage keys)
  is filed only when the fix is large, risky, or needs a human or live check (superseded origin:
  86 D-03, 88 D-20). Apart from those quirk fixes, the only deliberate deltas are D-01/D-02.
  *(Amended 2026-12-06, quick 261206-cz5: was "each quirk is filed as a todo"; fix-as-you-go
  per user decision.)*
- **D-12:** The shims scheduled for deletion in 93 (90 D-06 router calls for Steam install and
  update, 91 D-12 legendary, 92 D-12 gogdl and nile) are removed: the Rust queue calls the Rust
  install and update entry points directly. Their schedule-test rows close in 93.
- **D-13:** The `downloadManager` store moves to Rust ownership through StoreHost (85), keeping
  `queue` and `finished` readable by the renderer mirror and by a rollback to the previous build.
  `pruneUnknownRunnerElements` (unknown-runner elements such as `zoom`) is ported.
- **D-14:** macOS is the live platform; Windows and Linux are proven by golden replay on the
  three-OS CI matrix (88 D-16).
- **D-15:** Rust shutdown contract: the queue's in-flight install holds a `gamelib_core::shutdown`
  Registrant; quit pauses the queue then aborts in-flight work within `ExitBudget::DEFAULT`; the
  startup resume is bounded boot work; any download spawn goes through `gamelib-proc`
  (`SpawnClass::Helper`). Load `Skill("gamelib-conventions")` before planning. The TS golden
  harness uses `createFakeHomeProfile()`.
- **D-16:** v0.11 rule: the phase's last plan leaves no TS or sidecar registration for the queue,
  and `easydl` is removed from `package.json` and the lockfile. Rebase onto main before the
  deletion plan (channel manifest, `relay_commands.rs`, `Cargo.lock`,
  `EXPECTED_LOCKFILE_CRATE_NAMES`).

### Claude's Discretion
- Where the queue lives (a `gamelib-downloads` crate, or inside an existing crate), as long as
  dependencies point at the runner crates, `gamelib-store` and `gamelib-proc`, never the reverse.
- The queue as a state actor (one owner, persist then emit; SUMMARY "State actors").
- How the persisted pause flag is stored (on the queue element or a queue-level key), within D-01.
- Whether anything still calls `downloadFile` by 93. Steam's `setupDownloads.ts` (90.1) and
  legendary's EOS overlay downloads (91) are its last TS callers today; if a caller survives, the
  replacement is reqwest with Range resume (SUMMARY item 93), otherwise just the deletion.
- The test clock and fake runners used for the stall and regression tests; the plan and wave
  breakdown.

### Deferred Ideas (OUT OF SCOPE)
- The four live checks → the Phase 98 gate (D-09).
- Retry-once on a stall, a shorter stall window for the CLI runners, and auto-resuming Steam on
  relaunch were all considered and declined (parity kept).

#### Reviewed Todos (not folded)
`todo.match-phase 93` matched 71 pending todos, all on generic keywords (runner, log sanitizer,
Humble, shortcut, launch quirks). None concerns the download queue; each belongs to its recording
phase.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| STO-04 | "The download queue keeps pause/resume, resume after quit and stall recovery" [VERIFIED: .planning/REQUIREMENTS-v0.11.md:44] | Queue state machine and its quirks (Patterns 1-3), quit-ordering analysis (Pitfall 1), watchdog semantics incl. the awaiting-user suspension (Pattern 4), runner entry-point map (Pattern 5), caller inventory, Validation Architecture test map |
</phase_requirements>

## Summary

The queue itself is small and well bounded (`downloadqueue.ts` 779 lines, `utils.ts` 615, `installStallWatchdog.ts` 233). All four runners' native install and update work is already Rust, their progress is already parsed in Rust, the GOG resume-percent fold is already Rust, and the store row is already owned by `gamelib-store`. The port is mostly: one state actor, four runner adapters called in-process, a clock-driven watchdog fed by the existing Rust progress sinks, native channel handlers, and re-pointing the TS code that still enqueues.

CONTEXT.md is three weeks old and four things it implies are no longer true. (1) `downloadFile` has **zero production callers**; it and `easydl` are a pure deletion, no reqwest work. (2) **Steam installs and updates that route to the macOS bridge are still driven by TypeScript**, and those drivers are scheduled for deletion in Phase 98, so D-12 ("the Rust queue calls the Rust install and update entry points directly") cannot hold for that route without either pulling Phase 98 work forward or adding a bounded TS hand-off. This is the one item that needs a decision before plans are written. (3) Phase 97 re-dated the **bridge launch update gate** (`prepareBridgeLaunch` and the two update-prompt ops, plus parsers) to `deletedBy: 93`, which is scope CONTEXT.md does not mention. (4) The watchdog gained an **awaiting-user suspension** (quick 261205-cdu) that the port must keep or GOG/Amazon installs that wait on a user dialog will trip after 8 minutes.

The highest-risk design point is quit ordering. The TS quit handler's "Yes" path kills runner children and aborts in-flight work **without pausing the queue first**; only the stdin-EOF path pauses. A naive port inherits this, and the Rust exit drains would add a second way to hit it: a killed run returns abort/error and the loop records the head as finished and drops it. The Rust actor needs a synchronous "quitting" flag that is set before any child is killed, on both the confirm path and `handle_exit`.

**Primary recommendation:** A new Tauri-free crate `gamelib-downloads` holding a single-owner state actor with port traits (runner, store, emitter, clock, host effects), wired in the shell; record TS goldens first, build and test the crate dark, then flip channels + store ownership + delete the TS queue in one cutover, because two owners of `download-manager.json` cannot coexist.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Queue state machine, pause/resume/cancel | Rust backend (`gamelib-downloads` actor) | — | Single owner; runners and store are already Rust |
| Persisted queue + finished list | Database / Storage (`gamelib-store` StoreHost) | Renderer mirror (read-only) | 82-STATE-OWNERSHIP flips this row in 93 |
| Queue channels and `install` / `updateGame` | Rust shell native router | — | D-10: native handlers, no sidecar fallback |
| Running an install/update | Rust runner crates (gog, legendary, nile, steamlaunch) | Sidecar (Steam bridge route only, until 98) | Entry points exist in Rust except the bridge drivers |
| Progress parsing and `progressUpdate` emit | Rust runner crates | Queue (watchdog tap) | Already emitted by the crates; the queue only observes |
| Stall watchdog | Rust queue actor | Runner abort tables | Needs the clock, progress tap and cancel in one place |
| Offline auto-pause | Rust shell (`engine_set_online` transition) | Sidecar online monitor (source of truth until 98) | TS monitor already pushes connectivity to Rust |
| Startup resume trigger | Rust shell (observes `frontendReady`) | — | D-04; no sidecar registration may remain (D-16) |
| Quit confirm dialog | Sidecar `quitHandler` (until 98) | Rust queue (is-running read, mark-quitting op) | Dialog stays TS; queue state moves |
| Post-install shortcuts, GOG mac-arch prompt | Sidecar (one-way post-step) or Rust | Rust queue | Explicitly "left in TS" by 92.1 |
| Queue UI | Renderer | — | Untouched (D-10) |

## Standard Stack

### Core
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| in-repo `gamelib-store` | path | StoreHost row `store/download-manager` | D-13; row already registered |
| in-repo `gamelib-core` | path | `shutdown::global()` Registrant and token | D-15 |
| in-repo `gamelib-gog`, `gamelib-legendary`, `gamelib-nile`, `gamelib-steamlaunch`, `gamelib-steaminstall` | path | install/update entry points, progress sinks, cancel | D-12 |
| in-repo `gamelib-launch` | path | runner abort table (`abort_run`, `claim_abort_id`) | gog and legendary cancels |
| in-repo `gamelib-safety` | path | guarded recursive delete for cancel-with-delete | TS uses `removeFolder` with a folder-name guard |
| in-repo `gamelib-log`, `gamelib-i18n`, `gamelib-testutil` | path | log lines, catalogue strings, FakeHome in tests | README recipe |
| `tokio`, `serde`, `serde_json` | already in workspace | actor, timers, JSON | Already used by every runner crate |

### Supporting
| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| `gamelib-shortcuts` | path | post-install shortcuts | Only if the post-install step is ported rather than left as a sidecar frame |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| New crate `gamelib-downloads` | Module in `src-tauri/src/` | A shell module cannot be unit-tested without Tauri; the README recipe and CI matrix assume Tauri-free crates |
| Port traits wired in the shell | Direct crate dependencies on all runners | Direct deps pull steamcm/steaminstall (and their higher `rust-version`) into the queue crate and make fake runners harder; traits keep the queue crate at rust-version 1.77.2 |

**Installation:** none. This phase adds no external packages and removes one (`easydl`, `package.json:123` `"easydl": "^1.2.0"`) [VERIFIED: package.json:123]. New workspace member: add `-p gamelib-downloads` to `.github/workflows/rust-test.yml:149` and the name to `EXPECTED_LOCKFILE_CRATE_NAMES` at `src/backend/__tests__/cargoFeatures.test.ts:226`.

## Package Legitimacy Audit

Not applicable: the phase installs no external packages from any registry. It removes `easydl`.

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Staleness check of CONTEXT.md against HEAD

| CONTEXT.md says | At HEAD `0ad126d879` | Consequence for planning |
|-----------------|----------------------|--------------------------|
| `downloadFile` last callers are Steam `setupDownloads.ts` and legendary EOS | Both ported. Only the definition remains at `src/backend/utils.ts:1268`, plus a recorder stand-in (`testUtils/engineWineOracle/recorder.ts:625`) and jest mocks in `bridgeBottle.test.ts`, `bridgeBottleLifecycle.test.ts`, `downloadmanager/__tests__/utils.test.ts` [VERIFIED: grep of src/ and meta/, definition read] | Delete function, mocks and `easydl`. No reqwest/Range task. |
| Line counts 679 / 570 / 166 | 779 / 615 / 233 | Watchdog grew by the awaiting-user suspension (Pattern 4) |
| Depends on 92.2 | ROADMAP now says 90.1 and 92.3 (92.3 done) | No blocker |
| "the install and update shims ... left with deleting phase 93" | The set is larger: progress listeners, awaiting-user listeners, GOG redist frame, `runnerAbort`, `fetchRemoteKnownFixes`, Steam queue-head/cancel-delete ops **and the bridge launch update gate** | Full row list below |
| D-12: Rust queue calls Rust install/update entry points directly | True for gog, legendary, nile and native Steam. **False for the Steam bridge route**: `steamlaunch_install` / `steamlaunch_update` answer "route to bridge" and TS drivers do the work, with rows `deletedBy: 98` | Open Question 1 |
| No pending todo concerns the queue | Still no todo hands work to 93 by name. One related: `2026-12-04-steam-cancel-before-op-registers-is-lost-in-rust` (blocked) is the cancel window the Rust queue will own. 92.3's deferred items (WR-06, WR-07) went to 98 | Close or re-scope that todo if the actor's generation token fixes it |
| Code context says nothing on post-install steps | 92.1 left `addShortcuts` and `checkInstalledMacArch` in TS, run by the router after a Rust install | Needs an owner when the router is bypassed (Pattern 6) |

### Schedule rows with `deletedBy: 93` (complete)

[VERIFIED: grep of `deletedBy: 93` across `src/backend/__tests__/*.test.ts`, line numbers below]

| Test file | Line | Row |
|-----------|------|-----|
| `engineWineShimSchedule.test.ts` | 778 | `fetchRemoteKnownFixes` |
| | 824 | `runnerAbort` (used by the bootstrap abort forward) |
| `gogShimSchedule.test.ts` | 179, 187 | `gogInstall`, `gogUpdate` |
| | 294 | `gogRedistQueueElement` |
| | 398, 407, 417 | `registerGogInstallAwaitingUserListener`, `registerGogProgressListener`, `registerGogRedistQueuedListener` |
| `legendaryShimSchedule.test.ts` | 128, 137 | `legendaryInstall` (with `registerLegendaryProgressListener` wiring), `legendaryUpdate` |
| `nileShimSchedule.test.ts` | 136, 144 | `nileInstall`, `nileUpdate` |
| | 234, 242 | `registerNileInstallAwaitingUserListener`, `registerNileProgressListener` |
| `steamLaunchShimSchedule.test.ts` | 277, 904 | `prepareBridgeLaunch` and its router branch |
| `steamServicesShimSchedule.test.ts` | 175 | `registerSteamInstallProgressListener` |
| | 227, 236 | `steaminstallDeleteCancelled`, `steaminstallQueueHeadInstalled` |
| | 261, 275 | `steaminstallUpdatePromptPlan`, `steaminstallUpdatePromptAnswer` |
| | 330, 338, 358, 370 | `parseBooleanReply`, `parseCancelDeleteReply`, `parseUpdatePromptPlan`, `parseUpdatePromptAnswer` |
| `storeMirrorSchedule.test.ts` | 272 | `downloadManager: 93` |

The schedule tests also use `deletedBy: 93` as a sample value inside their own self-test fixtures (nile 586/789/843, gog 790/1025/1088, legendary 525/789, and the union type at steamLaunch 883). Once 93 closes, check whether any self-test compares against a "current/completed phase" rule and re-point those samples.

`fetchRemoteKnownFixes` is scheduled here because `installQueueElement` calls `downloadFixesFor`; a Rust op `knownfix_fetch_remote` already exists for the queue to call.

## Caller inventory (what must move or be re-pointed before the deletion plan)

### TypeScript, production code

| Caller | What it uses | Disposition in 93 |
|--------|--------------|-------------------|
| `sidecar/installFlowRegistration.ts` `install`, `updateGame` handlers | builds element, `addToQueue` | Native Rust handlers. `updateGame` derives `path = install_path`, `platformToInstall = platform` from game info: needs a Rust game-info read per runner. Other handlers in the file (uninstall, move, import, checkGameUpdates) stay |
| `installFlowRegistration.ts:125` | imports `resolveGameTitle` from `downloadmanager/utils` | Re-point to `backend/utils/gameTitle` |
| `sidecar/downloadQueueFlowRegistration.ts` | 4 `on` + 1 `handle` | Delete; 4 send + 1 invoke native channels |
| `sidecar/appShellFlowRegistration.ts:708` | `initQueue(true)` 5 s after `frontendReady` | Move trigger to Rust |
| `sidecar/stdinEofRelease.ts` | `isRunning()` + pause before `abortAll()` | Delete the queue half |
| `sidecar/bootstrap.ts:~1271` | quit handler `isRunning` | New TS-to-Rust read op (deleted in 98 with the quit handler) |
| `sidecar/bootstrap.ts:~1304` + `quitHandler.ts:255-273` | quit "Yes" path kills, then `abortAll` | New TS-to-Rust `mark quitting` op awaited **before** `teardownAll` (Pitfall 1) |
| `sidecar/bootstrap.ts:~1541-1590`, `sidecar/handlers.ts:226,250,425-453,~1866` | queue construction, deps, progress-frame listeners | Delete |
| `services/managerDeps.ts:53`, `services/types.ts:258` | `getDownloadQueue` accessor in manager deps | Replace with a narrow `enqueue` / `queueInfo` client or delete |
| `storeManagers/index.ts:~176-205` auto-update | `getQueueInformation` + `addToQueue` with `unattended` element | TS-to-Rust enqueue op (dedupe by appName+runner is already inside `addToQueue`) |
| `macArch/recovery.ts:231` | `addToQueue` of a Windows reinstall | TS-to-Rust enqueue op |
| `storeManagers/steam/bridge/bridgeLaunchUpdateGate.ts:44,103` | queue facts + `addToQueue` | Rows say delete in 93: move the gate into Rust ahead of `steamlaunch_play` |
| `storeManagers/gog/router/gogRouterGame.ts:224,228` | import path queues redist | Rust-side enqueue or TS-to-Rust op |
| `storeManagers/gog/mirror/oneWayFrames.ts:109,112` | `gogRedistQueued` frame -> `addToQueue` | Becomes an in-process Rust call; frame deleted (`src-tauri/src/gog_dispatch.rs:201` is the sender) |
| `storeManagers/steam/session/installProgressFrames.ts`, `gogrust/`, `legendaryrust/`, `nilerust/progressFrames.ts` and awaiting-user listeners | bus events for the TS watchdog | Delete with the frames' senders; watchdog taps Rust in-process. Check for other `progressUpdate-*` subscribers first (only the watchdog was found) |
| `storeManagers/steam/gameRequirements.ts` `getSteamInstallSize` | enqueue-time size | Stays for the `getSteamInstallSize` channel (`steamAuthFlowRegistration.ts:139`); the queue needs its own Rust call to `steamcm_store_appdetails` |
| `services/createStores.ts:8,20`, `testServices` store factory, `downloadmanager/stores.ts` | TS store mirror | Delete |
| `meta/gameInfoNarrowingBaseline.json:16,56` | baseline entries for `downloadqueue.ts` | Remove |

### Non-queue users named in the task

| Suspect | Finding |
|---------|---------|
| Steam setup downloads | Do not use the queue or `downloadFile`; rendered from Rust events |
| EOS overlay | Ported to `gamelib-legendary` (`eos.rs`); no `downloadFile` caller |
| Tray | No queue reads found |
| Quit guard | Yes: `quitHandler.ts:206` `deps.isRunning()`, plus the legacy `lock` file read |
| Online monitor | Yes: TS monitor drives `onConnectivity` and already pushes to Rust through `engine_set_online` (`src-tauri/src/engine_dispatch.rs:706`) |
| Frontend | Uses only the preload API and the store mirror; untouched |

### Rust, today

No Rust code reads or drives the queue. References are: the store row and migration chain (`gamelib-store/src/migrate/mod.rs:74,107`), generated channel names in `ipc_contract.rs`, the GOG redist element builder and frame sender (`gamelib-gog/src/setup.rs`, `src-tauri/src/gog_dispatch.rs:201`), and `gamelib-steaminstall` ops that take queue facts from TS (`queue_head.rs`, update-prompt plan in `update.rs:660-670`).

## Architecture Patterns

### System Architecture Diagram

```
 renderer (unchanged)                 TS sidecar (until 98)
   |  install / updateGame (invoke)     | autoUpdate, macArch reinstall,
   |  pause/resume/cancel/remove (send) | GOG import redist
   |  getDMQueueInformation (invoke)    |  -> enqueue op (TS -> Rust)
   v                                    | quit Yes -> mark_quitting op
 native router (slice: downloads) <-----+
   |
   v
 +---------------- DownloadQueue actor (one owner) ----------------+
 | commands: Enqueue, Pause(User), Resume, Cancel{delete}, Remove, |
 |           Startup, Online(bool), MarkQuitting, RunSettled{gen}  |
 |                                                                 |
 |  every mutation: persist (StoreHost) -> emit                    |
 |  changedDMQueueInformation(queue, state)                        |
 +-----------------------------------------------------------------+
   |  start run (generation N, holds shutdown Registrant)
   v
 pre-checks: online? epic outage? --fail--> error -> finished -> next
   |
   v
 watchdog (8 min, clock trait)  <---- progress tap: percent / bytes
   |        ^                   <---- awaiting-user tap: suspend / re-arm
   |        | trip: abort, record error, next
   v
 RunnerPort.install / update
   +--> gogdl       gamelib-gog        cancel: launch abort table
   +--> legendary   gamelib-legendary  cancel: launch abort table
   +--> nile        gamelib-nile       cancel: nile_stop
   +--> steam       gamelib-steamlaunch cancel: steaminstall_cancel / steamlaunch_stop
                     |
                     +-- answer {route: bridge} --> see Open Question 1
   |
   v
 RunSettled{gen, status}
   |-- gen is stale ---------------> drop
   |-- quitting / paused ----------> keep head in queue, do not record finished
   |-- done/error/abort -----------> finished list (unless deferredToSetup),
                                     remove head, notification, post-install step, next
```

### Recommended Project Structure
```
src-tauri/crates/gamelib-downloads/
├── src/
│   ├── lib.rs          # public handle + dispatch(op, args)
│   ├── actor.rs        # state machine, generation token
│   ├── element.rs      # DMQueueElement as ordered JSON (unknown keys kept)
│   ├── store.rs        # queue/finished over StoreHost, prune unknown runners
│   ├── finished.rs     # upsert_finished, keyed by appName
│   ├── run.rs          # installQueueElement / updateQueueElement logic
│   ├── watchdog.rs     # clock trait, advance detection, awaiting-user depth
│   ├── notify.rs       # processNotification keys
│   └── ports.rs        # Runner, Host, Emitter, Clock, Store traits
└── tests/
    ├── golden_queue.rs
    ├── regressions.rs
    └── fixtures/golden/  # recorded from the TS + deltas.json
src-tauri/src/downloads_dispatch.rs   # shell wiring: ports, taps, native channels
```

### Pattern 1: Parity rules the goldens must pin

All from `src/backend/downloadmanager/downloadqueue.ts`, read in full this session.

- `initQueue(isStartup)` (line 298): on startup prune unknown runners; a Steam install head that is already installed is dropped with `removeFromQueue(name, true)`; on startup only, a head whose runner has `installManagedExternally` is set as `currentElement`, emitted, and the loop breaks (lines 312-329).
- A settled run is added to finished and removed only when the state is not `paused`; `deferredToSetup` skips the finished entry.
- `addToQueue` (391): sends a `queued` status; an element with the same appName+runner is replaced in place; otherwise size is resolved (Legendary EA/Ubisoft-managed -> `'?? MB'`, Steam -> store appdetails, else install info); a GOG Windows element with dependencies or a missing redist path pushes a redist element ahead of the game; ends with `if (isIdle()) initQueue()`.
- `removeFromQueue(appName, force)`: emits `done` status unless the runner is `installManagedExternally` (bypassed by `force`); the persist and the event are unconditional.
- `cancelCurrentDownload` (553): also removes queued elements for the head's `installDlcs`; delete-files branch differs for Steam (census + protected roots + two toast keys) and the others (guarded folder removal).
- `pauseCurrentDownload` (610) sets `paused`, clears `autoPaused`; `resumeCurrentDownload` (623) clears `autoPaused` and calls `initQueue()`.
- `onConnectivity` (204): offline while running -> pause then `autoPaused = true`; online while `autoPaused` -> resume.
- Notifications: `gog-redist` is silent; a Steam "finished" is suppressed; a Steam update handed to Steam uses `notify.update.handedToSteam`.
- From `utils.ts`: the install path has the stall watchdog, **the update path has none** (parity); the Epic outage dialog applies to legendary only; GOG install deletes `<gogdlConfig>/manifests/<appName>` first; the final status is `done` unless it is a Steam install still being tracked externally; a Steam error shows a dialog with an optional `steamSignIn` action.
- `install` / `updateGame` invokes resolve when the element is queued, not when the install ends.

### Pattern 2: Single-owner actor with a generation token

The TS has no re-entrancy guard. Each of the following is reachable from reading the code (tag: by inspection, not reproduced) and is a D-11 candidate: copy for the golden, then fix in its own commit.

1. Resume before the aborted run has settled starts a second loop on the same head, and the first run's `abort` result is then processed with state `running`, recording the head as finished.
2. An `addToQueue` inside the 5 s startup window starts the loop; the timer's `initQueue(true)` then enters while it is running.
3. `pause` with a stale `currentElement` after the queue drained sets `paused`, after which `isIdle()` is false and a later `addToQueue` does not start.

In Rust, give each started run a generation number; pause, cancel, stall trip and quit bump it; `RunSettled{gen}` from an older generation cannot mutate the queue. Do not start a new run for an appName until the previous run's abort id has been released (`claim_abort_id` in the runner crates refuses a second claim with an already-running error [VERIFIED: gamelib-gog/src/game/install.rs:82, gamelib-legendary/src/game/install.rs:168, gamelib-nile/src/game/install.rs:101]), otherwise a fast pause-resume surfaces as a spurious install error.

### Pattern 3: Persisted pause flag (D-01/D-02)

Use an element-level boolean on the head element (for example `userPaused: true`). Rationale: cancel and remove clear it for free, a rollback build ignores it, and the store migration only strips unknown keys inside `params.gameInfo`. Rules: only the `pauseCurrentDownload` channel sets it; quit and offline pause never do; resume clears it; `addToFinished` strips it. On boot, a flagged head means `queueState = paused`, otherwise `addToQueue` of another game would auto-start the paused head (and so would an online transition). Add a test for both.

### Pattern 4: Watchdog, fed in-process

`INSTALL_NO_PROGRESS_TIMEOUT_MS = 8 * 60 * 1000` [VERIFIED: src/backend/downloadmanager/installStallWatchdog.ts:57]. Semantics to port:

- advance = `percent` greater than the last seen (initial `-1`) OR the `bytes` string changed;
- abort before reject, gated on an abort being registered for the appName;
- **awaiting-user suspension**: while a setup step waits on the user the window is suspended (depth counted) and fully re-armed when the last wait ends.

Today these signals reach the TS as sidecar frames: progress `gogProgress` (`gamelib-gog/src/progress_sink.rs:35`), `legendaryProgress` (`gamelib-legendary/src/progress_sink.rs:26`), `nileProgress` (`gamelib-nile/src/game/progress_sink.rs:33`), `PROGRESS_FRAME = "steamInstallProgress"` (`src-tauri/src/steaminstall_dispatch.rs:43`); awaiting-user `gogInstallAwaitingUser {appName, awaiting}` (`gamelib-gog/src/setup.rs:780-800`) and `AWAITING_FRAME: &str = "nileInstallAwaitingUser"` (`gamelib-nile/src/setup.rs:367`). The Rust watchdog needs an in-process tap at each of these send points (an observer trait injected through each crate's context or the shell's `EngineUi` wrapper). Note that `send_to_sidecar` is dropped when there is no UI, so do not build the tap on top of frame delivery.

### Pattern 5: Runner entry points that exist in Rust

| Runner | Install | Update | Cancel | Result shape |
|--------|---------|--------|--------|--------------|
| gog | op `gog_install` (`gamelib-gog/src/game/mod.rs:395`) | op `gog_update` (`:403`) | `gamelib_launch::runner::call_runner::abort_run` (`call_runner.rs:1416`) | `Status {status: done\|error\|abort, error}` |
| legendary | op `legendary_install` (`gamelib-legendary/src/lib.rs:407`) | op `legendary_update` (`:416`) | same abort table | status object |
| nile | op `nile_install` (`gamelib-nile/src/game/mod.rs:248`) | op `nile_update` (`:256`) | op `nile_stop` (`:270`) | status object |
| steam, native | op `steamlaunch_install` (`gamelib-steamlaunch/src/ops.rs:373`) | op `steamlaunch_update` (`:388`) | `steaminstall_cancel`, `steamlaunch_stop` | `{result, nativeOrphan}` |
| steam, bridge | answers `{route: 'bridge', ...}`; TS `installBottleOrBridge` does the work | answers `UpdateAnswer::Bridge`; TS `driveBridgeUpdate` does the work | TS abort registry + `stopBridgeSession` | TS |
| sideload | not implemented | not implemented | `sideload_stop` | — |

Prefer calling the typed functions behind these ops from the shell adapter; several ops take `deny_unknown_fields` argument structs, so passing a raw queue element through `dispatch` will be rejected.

### Pattern 6: TS work that happens around a Rust install today

The router classes do more than call the shim. When the queue stops calling the routers, each needs an owner:

| Step | Today | Recommendation |
|------|-------|----------------|
| Desktop/menu shortcuts after install (gog, legendary, nile; nile also after update) | TS `addShortcuts`, which builds inputs in TS and calls `RUST_SHORTCUTS_ADD` | One-way Rust-to-sidecar post-install frame (same class as existing hand-off frames), owed to 98; or port `shortcutInputs` |
| GOG mac-arch check and 32-bit reinstall prompt | TS `checkMacArch` / `recovery.ts` | Same post-install frame |
| Legendary mac-arch check, installed refresh | Already Rust | None |
| Steam demoted native orphan removal | TS `removeDemotedNativeOrphan` (row `deletedBy: 98`) | Same frame, keyed by `nativeOrphan` in the answer |
| Steam attended update clears the auto-update attempt marker | TS `clearAutoUpdateAttempt` (`steamRouter.ts:215`) | Do it in the TS-side enqueue path is no longer possible; use the post-run frame or port the 46-line marker |
| Cancel-with-delete for Steam | TS builds the known-installs census and protected roots, then calls Rust | Reuse the shell's `safety_dispatch::census_for` (`src-tauri/src/safety_dispatch.rs:86`) |

### Pattern 7: Cutover shape

1. Record goldens from the TS (queue scenarios with fake managers, store snapshots, emitted events, notification keys, watchdog traces).
2. Build and golden-test the crate with no wiring (dark).
3. Wire ports and taps in the shell, still dark.
4. One cutover plan: native channels on, store ownership flipped, TS queue no longer constructed, TS callers re-pointed. There must be no commit in which both the TS queue and the Rust actor write `download-manager.json`.
5. Deletion plan: TS files and tests, shims, frames, schedule rows, `downloadFile`, `easydl`, store mirror, IPC zod entries + snapshot, todo for the 98 live checks.

D-01 and each quirk fix land as their own commits after the parity golden is green.

### Anti-Patterns to Avoid
- **Polling the sidecar for a run result, or any Rust-to-TS request/reply.** "Rust never calls TS" (95 D-03, 90 D-04, 97 D-14). One-way frames plus TS-to-Rust ops only; see Open Question 1 for the one place this bites.
- **Blocking the native send worker.** Send channels of a slice run FIFO on one worker thread; `pause` and `cancel` must hand a command to the actor and return, never wait for a run to settle.
- **Calling crate ports from inside a tokio runtime.** The native router has `on_plain_thread` because several crate ports refuse runtime context.
- **Re-serialising queue elements through a closed Rust struct.** FND-06: unknown keys must survive. Keep elements as ordered JSON with typed accessors.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Persisting queue/finished | JSON file I/O | `gamelib-store` StoreHost row `store/download-manager` | Atomic writes, migration chain, renderer mirror |
| Killing a runner | pid kill | launch abort table, `nile_stop`, `steaminstall_cancel` | pid proof, group kill, shutdown contract |
| Resume percent for gogdl | Percent folding in the queue | Existing `ResumeBaselines` in `gamelib-gog/src/parse/progress.rs:156-184` | Already ported; the queue must simply not clear it |
| Deleting a cancelled install folder | `remove_dir_all` | `gamelib-safety` guards; `steaminstall_delete_cancelled` for Steam | Shared Steam `common/` trees and path traversal |
| Queue-head "already installed" check | ACF parsing | `steaminstall_queue_head_installed` op | Exists |
| Child spawning | `Command::spawn` | `gamelib-proc` `SpawnClass::Helper` | D-15 |
| Range/resumable HTTP | reqwest Range client | Nothing | No caller of `downloadFile` remains |

## Runtime State Inventory

| Category | Items Found | Action Required |
|----------|-------------|-----------------|
| Stored data | `store/download-manager` (`dir: store`, `name: download-manager`, `kind: user-state`, `dotPaths: true`, `chain: store/download-manager`, schema version 3) [VERIFIED: src/common/types/ipc/storeTable.json:160-169 and :8 `"store/download-manager": 3`], renderer-readable `"downloadManager": ["queue", "finished"]` [VERIFIED: storeChannels.json:46] | No data migration. Code edit only: owner changes TS -> Rust. Keep path, keys and shapes. New key only for D-01. Fixture test with a real-shape file written by the TS |
| Live service config | None. No external service holds queue state | None |
| OS-registered state | None found. The wake lock and notifications are runtime only | None |
| Secrets/env vars | None. Queue elements carry no tokens; no env var names change | None |
| Build artifacts / installed packages | `easydl` in `node_modules` and `pnpm-lock.yaml`; the compiled sidecar bundle still contains the TS queue until rebuilt; `Cargo.lock` gains a member | `pnpm install` after the dependency removal; `pnpm build:sidecar` before any live run (tauri dev does not rebuild it) |

Other runtime state: the renderer keeps per-game progress in `localStorage` under the appName when the user chooses "Stop & Keep Files" (`frontend/helpers/library.ts:127`). Renderer-owned, unaffected.

## Common Pitfalls

### Pitfall 1: Quit kills the run before the queue knows it is quitting
**What goes wrong:** The head is recorded as finished (`abort` or `error`) and removed, so nothing resumes after relaunch. This is the 2026-10-26 live-gate bug.
**Why it happens:** `quitHandler.ts` on "Yes" runs `deps.runner.teardownAll()` (255), `deps.runner.killAllTracked()` (259), `deps.killTrackedRust()` (265) and then `deps.abortAll()` (273) with no queue pause [VERIFIED: src/backend/quitHandler.ts:250-274]. Only `stdinEofRelease` pauses first. In Rust, `handle_exit`'s `depot` drain calls `cancel_install_runs()` first thing [VERIFIED: src-tauri/src/main.rs:991-997], and the children stage kills helpers.
**How to avoid:** Actor flag `quitting`, set synchronously (a) by a TS-to-Rust op awaited before `teardownAll` on the Yes path and (b) in `handle_exit` next to `steamsvc_mark_shutting_down()` (main.rs:990), before the drains are built. While set, `RunSettled` never records finished and never advances. It is an interruption, so it must not set the persisted user-pause flag.
**Warning signs:** A test that quits via the pause path passes while one that only kills the runner fails. Write both.

### Pitfall 2: Stall trips while a GOG or Amazon setup dialog is open
**Why:** The awaiting-user suspension arrives today as a sidecar frame; a port that only taps progress loses it.
**How to avoid:** Tap `AwaitingUser` begin/drop in both crates; test with a clock advanced past 8 minutes while awaiting.

### Pitfall 3: Cancel lost in the registration window
**Why:** A cancel that arrives after the run is started but before the runner has claimed its abort id (or before the Steam op registers) finds nothing to abort. See `steam-dm-queue-wedge` mechanism 2 and todo `2026-12-04-steam-cancel-before-op-registers-is-lost-in-rust`.
**How to avoid:** Hold a per-run cancellation token in the actor, create it before the run task starts, pass it in or re-check it immediately after registration. Test: cancel at tick 0.

### Pitfall 4: A cancelled Steam plan build reports `error`
**Why:** Third mechanism of the wedge; abort-blind plan building.
**How to avoid:** Regression test asserting `cancelled`/`abort`, plus: a run whose token was cancelled never maps to the Steam error dialog.

### Pitfall 5: Startup trigger fires twice or never
**Why:** `frontendReady` is handled in TS today, once-guarded, and a renderer reload re-sends it.
**How to avoid:** Once-per-process latch in Rust on the shell's view of the `frontendReady` send; bounded 5 s timer selecting on the shutdown token; tests for reload and for quit inside the window.

### Pitfall 6: Offline transition lost or inverted at boot
**Why:** Connectivity reaches Rust only as pushes through `engine_set_online`; the queue must see edges, and an online edge must not resume a user-paused head.
**How to avoid:** Subscribe to the same edge gog uses (`on_online_transition` path). Test matrix: {user pause, auto pause, none} x {offline, online}.

### Pitfall 7: Send/invoke mismatch
**Why:** Four queue channels are `send`, `getDMQueueInformation` is `invoke`; a wrong kind fails silently (D-10).
**How to avoid:** Declare kinds in `nativeChannels.json`, regenerate, run `pnpm check:ipc-contract`, and assert the kinds in a test.

### Pitfall 8: Vacuous GOG resume test
**Why:** The percent fold lives in the GOG crate and baselines are cleared only by an error or a finished run [VERIFIED: gamelib-gog/src/progress_sink.rs:14-17]. A queue test with a fake runner proves nothing about it.
**How to avoid:** Drive the regression through the real `gamelib-gog` progress sink: partial run, pause (abort), second run with a smaller total, assert the emitted percent does not drop. Check that an `abort` result does not clear the baseline.

### Pitfall 9: Deleting frames that still have another listener
**How to avoid:** Before deleting each progress/awaiting frame or its bus event, grep for subscribers. At HEAD the only `progressUpdate-*` consumer found is the watchdog.

## Code Examples

Shapes only; names are recommendations [ASSUMED] except where a source is cited.

### Actor command handling
```rust
match cmd {
    Cmd::RunSettled { gen, outcome } => {
        if gen != self.gen || self.quitting || self.state == State::Paused {
            return; // head stays queued
        }
        self.finish_head(outcome);      // upsert finished unless deferred
        self.persist_then_emit();       // store write, then changedDMQueueInformation
        self.start_next(Trigger::Normal);
    }
    Cmd::UserPause => {
        self.gen += 1;
        self.cancel_run();
        self.state = State::Paused;
        self.set_head_user_paused(true); // D-01
        self.persist_then_emit();
    }
    Cmd::Offline => { /* same as pause, auto_paused = true, no persisted flag */ }
    Cmd::MarkQuitting => { self.quitting = true; }
    // ...
}
```

### Watchdog advance rule
```rust
// Source: semantics of src/backend/downloadmanager/installStallWatchdog.ts
fn observe(&mut self, percent: Option<f64>, bytes: Option<&str>) -> bool {
    let mut advanced = false;
    if let Some(p) = percent {
        if p > self.last_percent { self.last_percent = p; advanced = true; }
    }
    if let Some(b) = bytes {
        if self.last_bytes.as_deref() != Some(b) { self.last_bytes = Some(b.to_owned()); advanced = true; }
    }
    advanced // caller re-arms only when true
}
```
Check the TS source for the exact first-observation behaviour of `bytes` when writing the golden; do not take it from this sketch.

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| TS store managers ran installs in-process | Rust crates run them behind `rustInvoke` shims | Phases 90.1-92.3 | Queue can call Rust directly |
| Watchdog listened to in-process events | Rust sends progress/awaiting frames that TS re-emits as bus events | 91, 92.1, 92.2 | 93 replaces frames with in-process taps |
| `easydl` for engine/tool downloads | Rust downloaders in the owning crates | 87-92 | `downloadFile` is dead |
| Serial exit teardown | `run_exit` concurrent drains in a 5 s budget | 83 | Quit flag must be set before drains start |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | The shell can observe the `frontendReady` send without moving its TS handler | Pitfall 5, caller inventory | Fallback is a TS-to-Rust op from the existing once-guard, which leaves one queue-related line in the sidecar against D-16 |
| A2 | An element-level pause key survives the store migration chain and a rollback build | Pattern 3 | D-01 needs a queue-level key instead; verify with a fixture through `gamelib-store` |
| A3 | A one-way post-install frame is an acceptable owner for shortcuts and the GOG mac-arch prompt until 98 | Pattern 6 | Extra porting work in 93 (`shortcutInputs`, mac-arch prompt) |
| A4 | The three TS re-entrancy quirks in Pattern 2 are reachable | Pattern 2 | They are from code reading only; a golden scenario may show a guard elsewhere and the fix commit is then unnecessary |
| A5 | Crate name `gamelib-downloads` and all symbol names in examples | Structure, examples | Naming only |

## Open Questions (RESOLVED)

> Resolved 2026-12-17: Q1 = option (b), operator decision, recorded as D-17 in 93-CONTEXT.md.
> Q2 and Q3 = the recommendations below, taken as planning defaults (no user decision needed).

1. **How does the Rust queue run a Steam bridge-routed install or update? (decide before planning)**
   - What we know: `steamlaunch_install` / `steamlaunch_update` answer a bridge route and TS does the work (sign-in lease, bottle provisioning, engine decision, removal facts, the TS join map `nativeInstallsInFlight`). Those drivers' schedule rows (`installBottleOrBridge`, `installBridgeGame`, `runBridgeInstallFlight`, `driveBridgeUpdate` and siblings) are `deletedBy: 98`.
   - What's unclear: D-12 says direct Rust calls; "Rust never calls TS" forbids asking the sidecar for a result.
   - Options: (a) port the bridge drivers into Rust in 93, pulling a sizeable slice of 98 forward; (b) a bounded hand-off: the queue sends a one-way frame `{runToken, element}`, the TS driver runs and reports with a TS-to-Rust `run settled {runToken, result}` op, cancel as a second one-way frame, sidecar death mapped to `error`, all rows `deletedBy: 98`; (c) reorder so the bridge driver port precedes 93.
   - Recommendation: (b). It keeps 93 at its stated size and deletes cleanly in 98. It is a request/reply in two halves, so it should be recorded as an explicit, temporary exception to "Rust never calls TS" and confirmed by the operator or the plan checker. The watchdog must also see bridge progress and awaiting states on this path.
2. **How much of the bridge launch update gate moves in 93?**
   - What we know: rows `prepareBridgeLaunch`, `steaminstallUpdatePromptPlan`, `steaminstallUpdatePromptAnswer` are due in 93; the gate reads queue facts and enqueues.
   - Recommendation: give it its own plan: Rust pre-step before `steamlaunch_play` reading the actor in-process. It is separable from the queue port and can run after cutover.
3. **Post-install owners** (Pattern 6). Recommendation: one post-run one-way frame covering shortcuts, GOG mac-arch and the Steam orphan/marker steps, with rows `deletedBy: 98`.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| cargo | crate and shell tests | yes | 1.99.1 | — |
| Node | TS golden recording, jest | yes | v22.23.4 | — |
| pnpm | scripts, lockfile edit | yes | 10.28.0 | — |

No missing dependencies. No live services or game accounts are needed (D-08). Operator note: the local cargo `target` has been bloated before; use a fresh `CARGO_TARGET_DIR` if crate tests crawl.

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | `cargo test` (crates) + jest (backend TS, schedule tests, golden recorder) |
| Config file | existing workspace `Cargo.toml` / jest projects; new crate needs adding to `.github/workflows/rust-test.yml:149` |
| Quick run command | `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-downloads 2>&1 \| tail -40` |
| Full suite command | `pnpm test:ci 2>&1 \| tail -40` plus the `cargo test -p ...` line from `rust-test.yml:149`, then `pnpm codecheck`, `pnpm lint`, `pnpm check:ipc-contract`, `pnpm planning-gates` |

### Phase Requirements -> Test Map

All under STO-04. Test names are proposals.

| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| STO-04 | Queue scenarios match TS (enqueue, dedupe, redist, advance, finished list, events, notifications) | golden | `cargo test -p gamelib-downloads --test golden_queue` | no, Wave 0 records, Wave 1 replays |
| STO-04 | Pause keeps head; resume continues; fast pause-resume does not record abort | unit | `cargo test -p gamelib-downloads --test regressions pause` | no |
| STO-04 | User pause survives restart; quit and offline pause resume (D-01/D-02) | integration (actor restart on a FakeHome store) | `cargo test -p gamelib-downloads --test regressions persisted_pause` | no |
| STO-04 | Persisted head cancellable and pausable before startup resume; cancel removes it from disk (D-04) | integration | `cargo test -p gamelib-downloads --test regressions wedge` | no |
| STO-04 | Cancel during Steam pre-download/plan build resolves abort, not error | integration | `cargo test -p gamelib-steamlaunch cancel` plus queue-side test | partial, verify existing coverage |
| STO-04 | Steam head deferred on startup only; already-installed head dropped (D-03) | unit | `cargo test -p gamelib-downloads --test regressions startup_steam` | no |
| STO-04 | Stall at 8 min records error with the i18n key and log text, aborts, starts next (D-05/D-06) | unit, fake clock | `cargo test -p gamelib-downloads watchdog` | no |
| STO-04 | Heartbeat without advance does not re-arm (D-07); awaiting-user suspends and re-arms | unit, fake clock | `cargo test -p gamelib-downloads watchdog` | no |
| STO-04 | GOG percent does not reset across pause/resume | integration through the real progress sink | `cargo test -p gamelib-gog resume` | baseline unit tests exist; two-run test does not |
| STO-04 | Quit: mark-quitting before kill keeps head queued, on both the confirm path and `handle_exit` | unit + source-shape test | `cargo test -p gamelib-downloads --test regressions quit` and a jest test on `quitHandler` call order | no |
| STO-04 | Existing `download-manager.json` loads unchanged; unknown keys kept; `zoom` elements pruned (D-13, FND-06) | unit with fixture | `cargo test -p gamelib-downloads store` | no |
| STO-04 | Channel kinds and payloads unchanged (D-10) | contract | `pnpm check:ipc-contract` | yes (command), entries new |
| STO-04 | No TS queue, registration, shim or `easydl` remains (D-16) | jest source gate | `npx jest --runTestsByPath src/backend/__tests__/downloadPortComplete.test.ts` | no, add in deletion plan |

### Sampling Rate
- **Per task commit:** the crate's own tests, or the single affected jest file, output filtered to failures plus summary; `npx prettier --check` on written non-ignored paths.
- **Per wave merge:** full backend jest + the CI cargo line.
- **Phase gate:** full suite green on three-OS CI before `/gsd-verify-work` (D-08, D-14).

### Wave 0 Gaps
- [ ] TS golden recorder for the queue (scenario runner over `createDownloadQueue` with fake deps, `createFakeHomeProfile()` for any child process) and recorded fixtures under `gamelib-downloads/tests/fixtures/golden/` with `deltas.json`; include vacuous-pass guards (non-empty event lists, scenario count pinned).
- [ ] Watchdog trace fixtures from the TS, including the awaiting-user cases.
- [ ] Crate skeleton with fake runner, fake clock, recording emitter.
- [ ] CI wiring: `rust-test.yml` `-p` entry and `EXPECTED_LOCKFILE_CRATE_NAMES`.
- [ ] Baseline check of known pre-existing reds (pending todos dated 2026-12-17 mention shell test reds and an intermittent steambridge quit test) so they are not attributed to 93.

## Security Domain

`security_enforcement` is not set in `.planning/config.json`, so it is treated as enabled.

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | Runner sessions are unchanged |
| V3 Session Management | no | — |
| V4 Access Control | yes, narrow | New TS-to-Rust ops are sidecar-only and must not be exposed as renderer channels |
| V5 Input Validation | yes | Renderer payloads move from zod to the generated native-channel schema; validate `appName`, `runner`, `path` before any use; bound string sizes |
| V6 Cryptography | no | — |
| V12 Files and Resources | yes | Cancel-with-delete removes directories: `gamelib-safety` guards, folder-name resolution under the root, Steam census + protected roots; GOG manifest delete must validate `appName` as a single path component |

### Known Threat Patterns

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Path traversal via persisted or renderer-supplied `path` / `folder_name` in cancel-delete | Tampering | Resolve and contain under the install root; refuse on doubt (TS `resolveFolderToRemove` refuses) |
| Argument injection into gogdl/legendary/nile via element fields (`build`, `branch`, `installLanguage`) | Tampering | Go through the crates' typed argument decoders, never build argv in the queue |
| Deleting another store's or Steam's shared files on cancel | Tampering | `steaminstall_delete_cancelled` with a server-built census |
| Unbounded boot resume or a hung run holding exit open | Denial of service | Shutdown token, Registrant scoped to the run, 5 s budget |
| Log lines leaking paths or account data | Information disclosure | `gamelib-log` with existing sanitising; log appName and status only |

## Project Constraints (from CLAUDE.md)

- Work through a GSD command; no direct edits outside a workflow.
- React + TypeScript on a Rust/Tauri shell. Do not raise deviation from upstream Heroic as a concern.
- macOS, Linux and Windows are all supported targets.
- New files in `.planning/todos/pending/` carry `severity:`, `platform:`, `ready:` in that order, bare lowercase (applies to the D-09 todo).
- Child processes spawned from `src/` or `meta/` use `createFakeHomeProfile()`.
- Sidecar timers/watchers/sockets are `unref()`-ed; no unbounded in-flight boot work.
- Rust: spawn through `gamelib-proc`; hold a `shutdown::global()` Registrant for in-flight work; exit work fits the single 5 s budget; bound boot work; never `PR_SET_PDEATHSIG`, never a hand-rolled kill.
- `*-UAT.md` items: `### N.` at column 0, inline `expected:`, `result:` opens with a status word.
- Every task's `<verify>` runs `npx prettier --check` over the exact written paths that prettier does not ignore; omit and say so for ignored paths (`.planning/`, locale JSON).
- Executor dispatch: name only the SUMMARY files a plan depends on; put carry-forward obligations into the receiving PLAN.md; filter test/build/lint output to failures plus summary.
- After code changes run `graphify update .`; do not read `GRAPH_REPORT.md` or `graph.json`.
- Project memory relevant here: fix quirks as you go (no "copy and file a todo" default); no users yet, so no legacy-key migration work beyond what D-13 requires; `tauri dev` does not rebuild the sidecar; GSD `commit` must be scoped with `--files`.

## Sources

### Primary (HIGH confidence)
- Source files read this session: `src/backend/downloadmanager/*.ts`, `src/backend/sidecar/{downloadQueueFlowRegistration,installFlowRegistration,appShellFlowRegistration,stdinEofRelease,bootstrap}.ts`, `src/backend/quitHandler.ts`, store-manager routers and Steam bridge drivers, runner crate op tables, progress sinks and setup modules, `src-tauri/src/main.rs` (`handle_exit`), `src-tauri/src/native_router.rs`, `storeTable.json`, the `*ShimSchedule` tests
- `.planning/debug/steam-dm-queue-wedge.md`, `.planning/debug/resolved/gog-download-resume-from-zero.md`
- `.planning/ROADMAP.md` Phase 93 and 98 sections, `.planning/REQUIREMENTS-v0.11.md`, `82-STATE-OWNERSHIP.md`, `src-tauri/crates/README.md`

### Secondary (MEDIUM confidence)
- None; no external documentation was needed for this phase.

### Tertiary (LOW confidence)
- None.

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH - everything is in-repo and already used
- Caller inventory and schedule rows: HIGH - grep plus reads at HEAD
- Architecture / cutover: MEDIUM - reasoned from the code, not prototyped; Open Question 1 is unresolved
- Pitfalls: HIGH for quit ordering, awaiting-user and dead `downloadFile`; MEDIUM for the Pattern 2 quirks (inspection only)

**Research date:** 2026-12-17
**Valid until:** 2026-12-31, or until Phase 94/97/98 work lands on main (they touch the same sidecar files and schedule tests)

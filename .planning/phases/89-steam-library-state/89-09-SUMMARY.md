---
phase: 89-steam-library-state
plan: 09
subsystem: steam-library-state
tags: [rust, owner, reconcile, boot, shutdown-contract, uninstall, metadata, golden, steam]
status: complete

requires:
  - phase: 89-05
    provides: golden/reconcile (21 cases) and the 4 init cases of golden/resume
  - phase: 89-07
    provides: the owner, the install group and D-12 persistence
  - phase: 89-08
    provides: edit_existing_when, ResumeOp, apply_refresh and its needs_reconcile
provides:
  - "Owner::reconcile(ReconcileInput { roots, mode, in_flight, bridge_allowlist }): the boot, focus, after-Refresh and restore-local install-state diff, bounded by RECONCILE_BOUND_MS and the shutdown token"
  - "Owner::resume_surface: the init() surface (breadcrumb self-heal, steamResumePending, one notification per app) and ResumeOp::Surface"
  - "Owner::open applies the idempotent art-URL rewrite to the library and, through metadata.rs sub-key writes, to steam_metadata"
  - "Owner::uninstall_observe: pollUninstallOnce, including clearing forcedWindowsViaBottle"
  - "metadata.rs: set_metadata_subkey and metadata_entry over the steam_metadata store, and Owner::is_bridge_authoritative"
affects: [89-10, 89-12, 89-16, 89-17, 89-19, 89-21]

actuals:
  tokens: 32000
  tasks: 3
  commits: 3
plan_head_before: 4ac72c3ba24c100db4c4173e9bdaf4f068659d92
plan_head_after: 8faf76d9874395c2838d926be8d211fee7524731

tech-stack:
  added: []
  patterns:
    - "a bounded boot pass: one registrant held only while it runs, each root one blocking read raced against the deadline and the shutdown token, the abandoned read holding nothing"
    - "a partial pass decides each entry from the roots in precedence order and leaves it alone when the answer would come from a root that was not read"
    - "a delta that no recorded case isolates is composed from the goldens alone (the TS init step, then the TS focus step) and must differ from the TS init step where the focus step changed something"
    - "a stalled blocking read in a test is released by a drop guard, so a failed assertion cannot hang the runtime's shutdown on it"

key-files:
  created:
    - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
    - src-tauri/crates/gamelib-steamlib/src/metadata.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs
    - src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json
  modified:
    - src-tauri/crates/gamelib-steamlib/src/owner.rs
    - src-tauri/crates/gamelib-steamlib/src/groups.rs
    - src-tauri/crates/gamelib-steamlib/src/persist.rs
    - src-tauri/crates/gamelib-steamlib/src/lib.rs
    - src-tauri/crates/gamelib-steamlib/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs
    - src-tauri/crates/gamelib-steamlib/tests/common/mod.rs
    - src-tauri/crates/gamelib-steamlib/tests/field_groups.rs

key-decisions:
  - "The reconcile reads each root as one blocking read raced against RECONCILE_BOUND_MS (10 s) and the shutdown token, and holds a steamlib-reconcile registrant while it runs; a stalled read is abandoned on its thread and holds nothing"
  - "A pass that stops early decides each entry by walking its precedence list (native, bottle, bridge; a bridge-authoritative title only the bridge) and stops at the first root not read: it corrects what an earlier root answered and leaves the rest. A read that fails skips the whole pass (WR-01)"
  - "Boot is the resume surface and then the install-state diff (A6, delta boot-runs-install-diff); boot pushes only what it surfaces, not the cache load (delta boot-pushes-no-cache-load)"
  - "The surface needs its own op: ResumeOp::Surface sets steamResumePending on an entry without touching is_installed (MarkIncomplete also sets is_installed false, which crash-mid-update contradicts), pushes every time and is PersistClass::Skip (the copied D-20 quirk)"
  - "steam_metadata is written one sub-key at a time through a dot path and then its __timestamp, never as a whole entry, and never into an entry that is not there"
  - "uninstall_observe copies the TS throw on a non-numeric surviving size as 'nothing changes, one log line'; the reconcile coerces such a size to 0 bytes (delta reconcile-coerces-a-non-numeric-size)"

patterns-established:
  - "an op that needs TS-owned input takes it per call (bridge_allowlist), as the roots do, rather than the crate growing a copy of TS state"
  - "ReconcileFs is the one seam between the owner and the disk: the default reads through gamelib-steamfiles and gamelib-steampoll, tests script it"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "Owner::open serves the persisted store at once and applies the idempotent art-URL rewrite to the library and steam_metadata, persisting without a push"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test boot_bounds#open_serves_the_store_before_any_manifest_is_read"
        status: pass
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_reconcile#golden_reconcile_replays_every_recorded_case (art-url-rewrite, -idempotent, -already-migrated: entry, bytes of all three files, write counts)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The reconcile is bounded: a stalled root returns at RECONCILE_BOUND_MS with the roots it read applied, a cancelled token stops it, the registrant is held only while it runs, a failed read skips the pass"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test boot_bounds (6 tests; a mutation that ignored the deadline failed the stalled-root test)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Boot runs the resume surface then the diff; Focus and AfterRefresh run the diff only; RestoreLocal pushes every entry then runs it; a pass that changes nothing writes and pushes nothing"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_reconcile (golden reconcile: compared 21 floor 21; golden resume(init): compared 4; boot_is_the_surface_then_the_diff_the_goldens_compose)"
        status: pass
    human_judgment: false
  - id: D4
    description: "uninstall_observe reproduces pollUninstallOnce: survivor or not, done status, the two notifications, the size throw, and clearing forcedWindowsViaBottle through a sub-key write that keeps the entry's key order"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_write_sites (golden write_sites(uninstall): compared 11; a_confirmed_absent_bottle_clears_the_forced_windows_flag_and_nothing_else; a mutation that skipped the clear failed both)"
        status: pass
    human_judgment: false

duration: 45 min
completed: 2026-11-29
---

# Phase 89 Plan 09: Boot hydration, the shared reconcile and the uninstall observation Summary

**The owner now corrects itself after boot without delaying the first render. `open` serves the store at once and rewrites stale art URLs; one bounded reconcile (boot, focus, after-Refresh, restore-local) reads the roots, holds a shutdown registrant only while it runs, and corrects entries through the install ops, so a pass that finds nothing writes and pushes nothing. `uninstall_observe` is `pollUninstallOnce`. All 21 reconcile goldens, the 4 resume init goldens and the 11 poll-uninstall goldens replay.**

## Performance

- **Duration:** about 45 min (13:32 to 14:10 by the machine clock; the start time was not captured at the start of the run)
- **Tasks:** 3 (a tracer and two auto tasks)
- **Files:** 5 created and 9 modified under `gamelib-steamlib` (and `Cargo.lock`), plus 5 todos

## Accomplishments

- **`reconcile.rs`.** `Owner::reconcile(ReconcileInput { roots, mode, in_flight, bridge_allowlist }) -> ReconcileReply { rev, upserts, surfaced, flipped_native, complete, skipped }` over a `ReconcileFs` seam (`SteampollFs` reads through `gamelib-steamfiles::scan_acfs`, `steam_libraries` and `scan_downloading_app_ids`: no new reader). Per entry the diff takes the TS selection (`refreshInstallState`: bridge-authoritative title consults the bridge map alone, else native, then the bottle, then a bridge copy) and applies a flip, a stale version or a stale path through `edit_existing_when`, evaluated against the entry as held at that moment. `Boot` runs `resume_surface` first, `RestoreLocal` pushes every held entry then diffs, `AfterRefresh { app_ids }` diffs only those, and a library or id list with nothing to diff reads nothing.
- **The bound (D-21, T-89-13).** `RECONCILE_BOUND_MS = 10_000`. A `steamlib-reconcile` registrant is held for the pass only. Each root is one `spawn_blocking` read raced against the deadline and `shutdown.token()`. On a stall or cancel the pass stops reading and applies what it has: an entry is decided by walking its sources in precedence order and stopping at the first one not read, so a native copy still corrects an entry while the entry that needs the stalled bottle root is left alone. A failed read (an unreadable library list) skips the whole pass (WR-01 of the 75 review).
- **`resume_surface`.** Ports the `init()` surface: the downloading scan (filtered to games the library holds) unioned with the breadcrumb appIds in library order, `in_flight` skipped, a breadcrumb whose manifest is fully installed cleared (`ResumeOp::Clear`, the 260821-rb5 self-heal), otherwise `ResumeOp::Surface` and one `gamelib:steam.resumeAvailable.notify` notification. The reads happen in the order the oracle's did (asserted from the recorded calls).
- **`metadata.rs`.** `rewrite_stale_art` (first occurrence only, idempotent), `Owner::set_metadata_subkey` (`<appId>.<key>` as one dot-path write, then `__timestamp.<appId>`; refused for a non-numeric appId, a non-plain key or an absent entry), `Owner::metadata_entry`. `Owner::open` applies the rewrite to the held library (persisted `Coalesced`, no push) and to every `steam_metadata` entry.
- **`uninstall_observe`.** Own-source read: unknown does nothing; absent clears `forcedWindowsViaBottle` for a bottle or bridge source first, probes the other roots in the fixed order (bridge only when bridge-authoritative), and either re-points the entry at the survivor (push, `done`, `copySurvives`) or clears it (push, `done`, `notify.uninstalled`); downloading or flag 0x800 sends `uninstalling`.
- **Goldens.** `golden reconcile: compared 21 floor 21`, `golden resume(init): compared 4`, `golden write_sites(uninstall): compared 11`. The reconcile replays run over real manifests written into a fake profile (native `<HOME>/steam-lib`, the Steam bottle, the legacy bridge bottle) with the profile root as `<HOME>` on every compared string; the init replays and the uninstall replays run over a scripted reader.
- **Mutation checks.** A reconcile that never wrote a cleared entry turned the tracer, the 21-case replay and the boot composition red; a pass that ignored the deadline turned the stalled-root test red (it failed in 5 s, not hung); a `uninstall_observe` that skipped the forced-windows clear turned both uninstall tests red. Each was reverted.

## Task Commits

1. **Task 1 (tracer): the owner reconcile and the focus flip to uninstalled from manifests on disk** - `186c0857b` (feat). Tracer gate: `<verify>` re-run, green (`golden_reconcile` ok, clippy and fmt clean).
2. **Task 2: the boot bound tests, the reconcile deltas and the D-20 todos** - `e244de8fa` (test)
3. **Task 3: every poll-uninstall case through `uninstall_observe`** - `8faf76d98` (test)

**Plan metadata:** the docs commit that follows this file.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Ordering] The source of all three tasks is in Task 1's commit**
- **Issue:** `reconcile.rs`, `metadata.rs` and the owner's `open` share the `Owner` and `Persist` types, and `reconcile_with` cannot compile without `resume_surface` and the metadata read. Splitting the source by task would have meant compiling stubs.
- **Fix:** Task 1's commit holds every source file and the replay test file (which already carries Task 2's replays); Tasks 2 and 3 are their bound tests, deltas, todos and the uninstall replay. The tracer test is a named test (`the_focus_reconcile_flips_one_entry_to_uninstalled`) and the tracer gate ran on it before expanding.
- **Commits:** `186c0857b`, `e244de8fa`, `8faf76d98`

**2. [Rule 3 - Blocking] `ReconcileInput` and `uninstall_observe` take the bridge allowlist**
- **Issue:** the plan lists `ReconcileInput { roots, mode, in_flight }` and `uninstall_observe(app_id, source, roots)`. `isBridgeAuthoritativeForInstallState` needs the bridge allowlist, which is TS state (`bridge/allowlist.ts`, a JSON the crate cannot see), beside the `steam_metadata` half the owner can read.
- **Fix:** `ReconcileInput` carries `bridge_allowlist: Vec<String>`; `uninstall_observe(app_id, source, roots, bridge_authoritative)` takes the answer the caller computes with the public `Owner::is_bridge_authoritative(app_id, allowlisted)`. 89-12's wire `steamlib_reconcile { roots, mode, appIds?, inFlight }` must add `bridgeAllowlist` (and `steamlib_uninstall_observe` a `bridgeAuthoritative` or the allowlist flag).
- **Commit:** `186c0857b`

**3. [Rule 1 - Premise] The surface is not `resume(MarkIncomplete)`**
- **Issue:** the plan says to mark `steamResumePending` "through `resume(MarkIncomplete)`-equivalent writes". `MarkIncomplete` also writes `is_installed: false`, and `crash-mid-update-incomplete` records the surface leaving an installed game installed. The surface also pushes an entry that already carries the marker (`init-surface-scan-unavailable`).
- **Fix:** `ResumeOp::Surface` (`PersistClass::Skip`, always pushes, `is_installed` untouched), covered by the resume property test (`resume_ops_touch_only_resume_keys` now generates it).
- **Commit:** `186c0857b`

**4. [Rule 1 - Premise] The notification key keeps the TS namespace**
- **Issue:** the plan names the key `steam.resumeAvailable.notify`; the TS and the golden use `gamelib:steam.resumeAvailable.notify`, and `gamelib-steampoll` already sends `gamelib:`-prefixed keys.
- **Fix:** `gamelib:steam.resumeAvailable.notify`, the same text the catalog resolves.
- **Commit:** `186c0857b`

**5. [Rule 2 - Missing] Four named deltas where the plan names one**
- **Issue:** the plan asks for `boot-runs-install-diff` in `deltas.json`. The owner also differs from the TS in three recorded or unrecorded ways, each deliberate: it pushes no cache load at boot (Pitfall 10), it writes the library once per pass where the TS wrote once per correction, and it coerces a non-numeric size where the TS threw.
- **Fix:** `deltas.json` names all four with reasons, and `the_recorded_deltas_are_the_ones_the_replays_account_for` fails if one is added or dropped without its reason. `boot-runs-install-diff` is checked against an expectation built from the goldens alone, and must differ from the TS init step in the two cases where the focus step corrected an entry.
- **Commit:** `e244de8fa`

**6. [Rule 3 - Blocking] Paused time and a blocking read**
- **Issue:** under `start_paused`, tokio holds the clock back while a `spawn_blocking` task is outstanding, so a stalled read left the bound test waiting for a deadline that never came.
- **Fix:** the test spawns the pass, waits for the read to start, advances to one millisecond short of the bound (the pass is still waiting) and then one millisecond past it (the pass has returned). A drop guard releases the stalled read so a failed assertion cannot hang the runtime's shutdown.
- **Commit:** `e244de8fa`

**7. [Minor] Test scope and inferences**
- The real-manifest reconcile replays are `#[cfg(unix)]`: the oracle recorded POSIX paths and the file digests are over text that contains them. The init replay, the uninstall replay and the bound tests run on every OS.
- The oracle does not record a case's host, so `flipped-to-installed-linux-host` is recognised by its id; and which game a live in-process install owns in `init-surface-skips-in-flight` is read from its id.
- `Cargo.lock` gains one edge, `gamelib-steamlib` to `gamelib-steamfiles` (already locked, already a dependency of `gamelib-steampoll`); no package was installed (T-89-SC).

**Total deviations:** 7 (3 premise or blocking, 2 ordering or scope, 1 missing coverage, 1 minor). **Impact:** no plan truth changed; the three additions to the plan's interfaces are the allowlist input, the `Surface` op and the extra reply fields.

## D-20 filed

| Candidate | File | Copied by Rust |
|-----------|------|----------------|
| the init surface pushes `steamResumePending` and writes no bytes | `2026-11-28-steam-init-resume-surface-push-without-persist.md` | yes (`Skip`); the double push at boot is gone (delta) |
| an interrupted update is announced as resumable, then the diff clears the marker | `2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff.md` | yes, and now at boot (A6) rather than the first focus |
| `refreshInstallState` throws on a non-numeric size and skips the rest | `2026-11-29-steam-refresh-install-state-aborts-on-a-non-numeric-size.md` | no (delta `reconcile-coerces-a-non-numeric-size`) |
| an uninstall with a non-numeric surviving size does nothing | `2026-11-29-steam-uninstall-observe-survivor-size-not-numeric-does-nothing.md` | yes (no change, one log line) |
| an uninstall with a survivor and no entry says "Game Uninstalled" | `2026-11-29-steam-uninstall-survivor-without-an-entry-announces-uninstalled.md` | yes (no golden case; the branch is copied) |

`resume--init-surface*` and `reconcile--init-sequence`'s double push is in the first todo; `reconcile--crash-mid-update-incomplete` is the second; A6 itself is a named delta, not a todo.

## Issues Encountered

None open. `iconGeometry.oracle.test.ts` and `humbleFixtureRedaction.test.ts` are the known unrelated failures in `deferred-items.md`; neither was run or touched.

## Known Stubs

None. `ReconcileReply::flipped_native` and `surfaced` are real outputs: the caller runs the Mac arch check for the native flips that have no live install poll (`verifyMacArchGroundTruth`, TS until 89-19), and the shell sees the surfaced ids.

## Threat Flags

None. The crate adds no endpoint, auth path or new file access: the reads go through the same `gamelib-steamfiles` and `gamelib-steampoll` readers and path guards the Phase 80 polls use, and `steam_metadata` gains two sub-key writes on entries that already exist. Register: T-89-13 (mitigated: `RECONCILE_BOUND_MS`, the registrant held only while the pass runs, the token watched, `boot_bounds.rs`; mutation-tested), T-89-14 (accepted: a crafted ACF only drives a badge), T-89-SC (no package installed; `Cargo.lock` gained one existing-crate edge).

## Verification

- `cargo test -p gamelib-steamlib`: 14 unit, `boot_bounds` 6, `field_groups` 4, `golden_persist` 1 (`compared 9 floor 9`), `golden_poll_events` 4, `golden_reconcile` 7 (`golden reconcile: compared 21 floor 21`, `golden resume(init): compared 4`), `golden_refresh_apply` 3, `golden_resume` 5, `golden_write_sites` 3 (`write_sites(install): compared 6`, `write_sites(uninstall): compared 11`), `persist_window` 10. All green.
- `cargo clippy -p gamelib-steamlib --all-targets -- -D warnings` and `cargo fmt -p gamelib-steamlib --check`: clean.
- `pnpm planning-gates`: 12 of 12 passed (the five new todos carry `severity:`, `platform:`, `ready:` in order).
- Prettier: the `.rs` files are covered by `cargo fmt`; `deltas.json` is a fixture and the todos are under `.planning`, both prettier-ignored, so no `prettier --check` is carried.
- Not run: the live-app gate (90.2's crash and boot item is what these goldens localise; nothing here starts the shell).

## Notes for the next plans

- **89-12 (dispatcher).** `Owner::reconcile` is `async` (it awaits blocking reads): the shell calls it from its runtime. Add `bridgeAllowlist` to `steamlib_reconcile`'s args and a `bridgeAuthoritative` flag to `steamlib_uninstall_observe`; return `ReconcileReply`'s `surfaced`, `flipped_native`, `complete` and `skipped`. The `AfterRefresh` ids are `RefreshReply::needs_reconcile`.
- **89-17 (shims).** Boot passes `inFlight` (the native in-flight appIds) and runs once in mode `boot` over the 12 s rustInvoke bound (the owner's own bound is 10 s). The TS runs `verifyMacArchGroundTruth` for each `flipped_native` appId that has no live install poll.
- **Roots.** `roots` carries one bridge root. The per-game bridge bottles (`GameLibSteamBridge-<appId>`) are the caller's to pass as that root while the TS owns the bottle config; the goldens cover the legacy shared bottle only (D-15: bridge rows are proven by these goldens alone, no live gate item).
- **Phase 90.** `ResumeOp::Surface` persists nothing today; making it `Coalesced` is the one-word fix in the first todo. `steam_metadata` stays TS-written for every other key until 97; the owner's two sub-key writes are the only ones.
- **A6 timing.** The diff now runs at boot, so the interrupted-update todo's behaviour (marker cleared right after the notification) happens at once; decide it before 90.2's crash item is walked.

## Next

Ready for 89-10.

## Self-Check: PASSED

All created files exist (`reconcile.rs`, `metadata.rs`, `golden_reconcile.rs`, `boot_bounds.rs`, `golden/reconcile/deltas.json` and the five todos); `186c0857b`, `e244de8fa` and `8faf76d98` are reachable from HEAD; `reconcile.rs` holds `pub const RECONCILE_BOUND_MS: u64 = 10_000`; the three replay lines print with N at or above 1 (`golden reconcile: compared 21 floor 21`, `golden resume(init): compared 4`, `golden write_sites(uninstall): compared 11`); `boot_bounds.rs` holds the stalled-root, cancelled-token and serve-before-read tests; `deltas.json` names `boot-runs-install-diff`.

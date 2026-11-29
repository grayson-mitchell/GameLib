---
phase: 89-steam-library-state
reviewed: 2026-11-29T08:51:23Z
depth: standard
files_reviewed: 41
files_reviewed_list:
  - src-tauri/crates/gamelib-steamlib/src/owner.rs
  - src-tauri/crates/gamelib-steamlib/src/persist.rs
  - src-tauri/crates/gamelib-steamlib/src/mirror.rs
  - src-tauri/crates/gamelib-steamlib/src/dispatch.rs
  - src-tauri/crates/gamelib-steamlib/src/groups.rs
  - src-tauri/crates/gamelib-steamlib/src/refresh.rs
  - src-tauri/crates/gamelib-steamlib/src/session.rs
  - src-tauri/crates/gamelib-steamlib/src/runs.rs
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src-tauri/crates/gamelib-steamlib/src/entry.rs
  - src-tauri/crates/gamelib-steamlib/src/metadata.rs
  - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
  - src-tauri/crates/gamelib-steamlib/src/updates.rs
  - src-tauri/crates/gamelib-steamlib/src/sink.rs
  - src-tauri/crates/gamelib-steamlib/Cargo.toml
  - src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs
  - src-tauri/crates/gamelib-steamlib/tests/common/mod.rs
  - src-tauri/crates/gamelib-steampoll/src/host.rs
  - src-tauri/crates/gamelib-steampoll/src/events.rs
  - src-tauri/crates/gamelib-store/src/migrate/strip.rs
  - src-tauri/src/steamlib_dispatch.rs
  - src-tauri/src/steampoll_dispatch.rs
  - src-tauri/src/main.rs
  - src-tauri/src/rust_dispatch.rs
  - src-tauri/src/shell_state.rs
  - src-tauri/src/sidecar.rs
  - src-tauri/Cargo.toml
  - .github/workflows/rust-test.yml
  - .prettierignore
  - src/backend/storeManagers/steam/mirror/SteamLibraryMirror.ts
  - src/backend/storeManagers/steam/mirror/libraryShims.ts
  - src/backend/storeManagers/steam/mirror/updateShims.ts
  - src/backend/storeManagers/steam/mirror/sessionShims.ts
  - src/backend/storeManagers/steam/mirror/oneWayFrames.ts
  - src/backend/storeManagers/steam/gameSessionState.ts
  - src/backend/storeManagers/steam/updateDetection.ts
  - src/backend/storeManagers/steam/gameInstallDepot.ts
  - src/backend/storeManagers/steam/library/rustRefresh.ts
  - src/backend/storeManagers/steam/library/resumeBreadcrumbs.ts
  - src/backend/storeManagers/steam/library/installReconcile.ts
  - src/backend/storeManagers/steam/library/macArch.ts
  - src/backend/storeManagers/steam/library/uninstallPolling.ts
  - src/backend/storeManagers/steam/library/index.ts
  - src/backend/storeManagers/steam/library/refresh.ts
  - src/backend/sidecar/bootstrap.ts
  - src/backend/sidecar/handlers.ts
  - src/common/types/ipc/sidecarInternal.ts
findings:
  critical: 0
  warning: 9
  info: 5
  total: 14
status: issues_found
---

# Phase 89: Code Review Report

**Reviewed:** 2026-11-29T08:51:23Z
**Depth:** standard
**Files Reviewed:** 41 opened and read in full or by phase diff (of the 206 in scope)
**Status:** issues_found

## Summary

Coverage. The `gamelib-steamlib` crate (all 14 `src/` files), the shell wiring (`steamlib_dispatch.rs`, the
`steampoll_dispatch.rs`, `main.rs`, `sidecar.rs`, `shell_state.rs`, `rust_dispatch.rs` diffs), the TS mirror, shims,
session map, update detection, Refresh apply and the changed call sites were read in depth. Of the 108 test files I
read `boot_bounds.rs` and `tests/common/mod.rs` in full and grepped the rest for `#[ignore]`, skips, `expect(true)`,
real-HOME use and golden-fixture-missing fallbacks. I did not open the remaining TS test files, `ipc_contract.rs`
(generated) or the golden JSON, so "no test findings" below means "none found by that scan", not "all tests verified".
The test files I did read assert real behaviour. `manifest()` carries a `floor` so a shrunk golden set fails. The
steamlib crate's only temp-dir use is the read-only owner's scratch path, which is never written.

The Rust owner is carefully built: effects drain outside the lock with a panic guard, the mirror queue and writer follow
the shutdown contract, the persistence generation counters are sound, the `Registrant`s are held only while work is in
flight, and lock order (owner, then mirror queue, then shutdown registry) is consistent. No security vulnerabilities
were found. Arguments are validated before any state is touched and the metadata writes refuse non-numeric appIds and
dotted keys. The defects are in the seams: the mirror's rev rules against multi-rev replies, all-or-nothing
validation, TS callers that gained a fallible `await` on paths that used to be infallible, and boot work that is not
bounded as the contract requires.

No necessity findings (`necessity:` omitted; no impossible-state guards were identified).

## Warnings

### WR-01: A reconcile reply applies every changed entry at the final `rev`, so a concurrent op's frame can be dropped and leave the mirror stale

**File:** `src/backend/storeManagers/steam/mirror/libraryShims.ts:283-290` (with
`src-tauri/crates/gamelib-steamlib/src/reconcile.rs:491-532`)
**Issue:** A reconcile makes one `edit_existing_when` per changed entry, each at its own rev (say 5 for app X). The
reply then reports `reply.rev = self.rev()` read at the end of the pass, and `callAndApplyFrame` applies all the
`upserts` as one frame at that single rev. If another op (a poll's `install_set`, a resume op) changes X at rev 6
while the reconcile is still running, the reply carries X's rev-5 entry at rev 6. `VersionedSlots.apply` drops
anything with `rev <= effective(id)`, so when the reply lands before X's own rev-6 frame, X is recorded as the stale
rev-5 value at rev 6 and the correct rev-6 frame is then rejected as "not newer". The mirror stays wrong until X
changes again. Which message wins the pipe is not controlled, and a reconcile (boot, focus) runs alongside the poll
loops that write the same entries. Refresh does not have the problem, because its one rev covers all its entries.
**Fix:** Carry each upsert's own rev, which the owner already keeps as `Slot.rev`. Have `ReconcileReply.upserts` be
`(entry, rev)` pairs, serialise them as `{ rev, entry }`, and have the shim call `applyReply(entryRev, appId, entry)`
per entry. Take the final `rev` only for the reply's own `rev` field. Alternatively, do not apply the reply to the
mirror at all (frames are authoritative) and only return `surfaced` and `flippedNative`.

### WR-02: One schema-failing entry blanks the whole mirror, and the drop is silent for frames

**File:** `src/common/types/ipc/sidecarInternal.ts:220-224, 251-257`;
`src/backend/storeManagers/steam/mirror/SteamLibraryMirror.ts:284-288, 321-326`
**Issue:** `steamLibraryChanged.upserts` and `steamLibrarySnapshotReply.games` are `z.array(steamGameInfoSchema)`, a
strict object schema. The owner loads `games` from `steam_library.json` without validating or stripping
(`owner.rs:306-325`), and `entry.rs:72-75` documents that the install, resume and mac_arch ops do not strip, so a
persisted entry "can carry what a Refresh would drop". A single entry with an extra key, or a `metacritic_score` that
is not a number, makes the entire boot snapshot fail, so the mirror starts empty ("snapshot malformed" is logged), and
makes every full frame that contains it fail. The frame listener is worse: `registerSteamLibraryMirror` returns on
`!parsed.success` with no log at all (line 286-287). The result is an empty or frozen Steam library in the sidecar
(`getGameInfo` returns the `{}` sentinel, which `games.ts` notes the frontend persists into `nonAvailableGames`),
with nothing in the log to explain it.
**Fix:** Validate per element: parse the envelope with `z.array(z.unknown())` for entries, `safeParse` each one,
apply the good ones and log the bad count by appId. Log (kind and count only) on a rejected frame. Optionally strip
`games` once at `Owner::open` with `strip_invalid_optional` so a bad file self-heals.

### WR-03: The mirror protocol produces gapless revs for a consumer that never checks them, and the shell ignores a failed frame write

**File:** `src/backend/storeManagers/steam/mirror/SteamLibraryMirror.ts:175-206`;
`src-tauri/src/engine_dispatch.rs:199`; `src-tauri/crates/gamelib-steamlib/src/mirror.rs:7-9, 20-25`
**Issue:** `mirror.rs` keeps frame revs gapless on purpose ("a mirror that sees a gap knows it lost one"), and the
class doc in `SteamLibraryMirror.ts` says "A non-full frame is always the previous rev + 1". `applyFrame` never
compares `rev` with the last rev it saw and never asks for a resync. Meanwhile `send_frame_to_sidecar` discards the
`write_frame` result (`let _ = ...`), the writer thread does not retry, and an invalid frame is dropped silently (WR-02).
Any single lost non-full frame therefore diverges the mirror permanently, until the next full frame (a sidecar
READY or a queue overflow). The comment in `steamlib_dispatch.rs` says READY and the boot pull "cover it", but that
holds only for frames sent before the sidecar existed, not for a frame lost on a live pipe.
**Fix:** Track `lastRev` in the mirror. On a non-full frame with `rev > lastRev + 1` (and `rev != lastRev`), call
`steamlib_snapshot` and `applySnapshot`. Make `send_frame_to_sidecar` return the write result so `run_writer` can
turn a failed write into a queued full frame instead of dropping it.

### WR-04: `await clearSteamResumeBreadcrumb` / `markSteamInstallIncomplete` can turn a finished depot download into a thrown error and lose the poll handoff

**File:** `src/backend/storeManagers/steam/gameInstallDepot.ts:580-583, 608-612` (callers of
`library/resumeBreadcrumbs.ts:25-27, 63-69`)
**Issue:** Both writers used to be synchronous and non-throwing. They are now `await steamlibResume(...)`, which
rejects on any rustInvoke failure (`steamlib_resume:panic`, `:no-owner`, a 60 s `INVOKE_TIMEOUT`). The unguarded
`await` at line 608 runs after `downloadSteamDepots` has completed successfully and before `startInstallPolling` and
the `deferredPoll.handoff` assignment. A rejection there throws out of `runNativeDepotDownloadLeased` with every depot
already on disk, so no install poll or Steam-handoff is armed and the game stays in "installing". The line-580 call in
the cancelled branch likewise replaces the intended `{ status: 'abort' }` with a throw. The sibling shims in
`gameSessionState.ts` (`settleBridgeFailed`) already wrap their call for exactly this reason. These two did not get the
same treatment.
**Fix:** Wrap each in a try/catch that logs by kind and carries on, as `settleBridgeFailed` does. For
`clearSteamResumeBreadcrumb` a failure is harmless, because the boot reconcile self-heals a stale breadcrumb.

### WR-05: `MarkIncomplete`, `Clear` and the poll's `installed` apply are `Coalesced`, but the TS contract (and its own doc) says they persist immediately

**File:** `src-tauri/crates/gamelib-steamlib/src/groups.rs:266-273`; `src-tauri/crates/gamelib-steamlib/src/sink.rs:52`;
doc at `src/backend/storeManagers/steam/library/resumeBreadcrumbs.ts:9-18`
**Issue:** The pre-phase `markSteamInstallIncomplete` wrote `steamLibraryStore` synchronously ("so a restart
mid-cancel can't read a stale is_installed:true", GAP-17-BOTTLE-STORE-DIVERGENCE precedent). The new JSDoc repeats that
claim ("Rust edits and persists the entry (immediately, so a restart mid-cancel cannot read a stale
is_installed:true)"), but `persist_class()` maps `MarkIncomplete` and `Clear` to `Coalesced`, and `sink.rs` applies
every poll event, `Installed` included, as `Coalesced`. Those writes now land up to `COALESCE_MAX_WAIT_MS` (2 s) after
the op and are lost on SIGKILL or a crash inside that window. A graceful quit flushes through the `steamlib` drain, so
only the hard-kill case regresses, but that is the case the `Immediate` class and the breadcrumb were built for. The
doc is false as written.
**Fix:** Either make `MarkIncomplete` (and the poll's `Installed`/`Uninstalled` applies) `Immediate`, or correct the
JSDoc and record the 2 s window as a named delta. Only `MarkStarted` is `Immediate` today.

### WR-06: Boot reconcile derives its target set and bridge-root grouping from the mirror, which the boot pull has not necessarily filled

**File:** `src/backend/storeManagers/steam/mirror/libraryShims.ts:349-395`;
`src/backend/storeManagers/steam/library/index.ts:40-52`; `src/backend/sidecar/bootstrap.ts:2613-2627`
**Issue:** `hydrateSteamLibraryMirror` is started but deliberately not awaited, and nothing awaits
`state.steamLibraryPulled`. `reconcileCalls` reads `library.keys()` to group titles by their per-game bridge root. On
a Mac with a ready bridge bottle, a `boot` reconcile that runs before the pull lands sees no keys, falls through to
`groups.set(null, [])`, and sends one unscoped call whose `bridgeSteamappsRoot` is `null`. In Rust that root is read as
an empty map (`read_maps`), so any title installed only in a per-game bridge bottle resolves to `NotInstalled` and is
cleared (`write_cleared`, coalesced to disk). The next focus reconcile, now with a populated mirror, flips it back, so
the badge and `steam_library.json` flap. I could not establish from the code whether `init()` can run before the pull
answers, since `initAll` has no caller visible to grep. The dependency is nevertheless unguarded.
**Fix:** Have `init()` (or the boot reconcile) `await` the pull promise first, or move the grouping into Rust by
sending the list of per-game bridge roots with the call and letting the owner read its own entries.

### WR-07: `apply_enrichment` accepts an `app_name` that differs from the `appId` it targets

**File:** `src-tauri/crates/gamelib-steamlib/src/dispatch.rs:469-479`;
`src-tauri/crates/gamelib-steamlib/src/groups.rs:133-135`; `src-tauri/crates/gamelib-steamlib/src/refresh.rs:202-212`
**Issue:** `OWNER_META_KEYS` includes `"app_name"` and `"runner"`. `steamlib_apply_enrichment` validates the `appId`
and that `game` is an object, but never that `game.app_name == appId`. `apply_enrichment` then `insert_js`es every
owner_meta key of `game` into the entry held under `appId`. A game whose `app_name` is another id rewrites the entry's
`app_name` while the owner's map key stays the old one. The next frame upserts it, and the mirror keys by `app_name`
(`SteamLibraryMirror.ts:181`) while Rust keys by the old id, so the two disagree on which app the entry is and
`snapshot`/`replace_entries` later re-key it. The caller is the trusted sidecar, so this is robustness rather than a
vulnerability, but the owner's stated invariant is that no op can break the key.
**Fix:** Reject in `dispatch.rs` when `game.get("app_name")` is not `appId`, and exclude `app_name` and `runner` from
the enrichment merge (they are identity, not owner_meta, for an existing entry).

### WR-08: The art-URL migration runs synchronously in `run_setup` and is not bounded

**File:** `src-tauri/crates/gamelib-steamlib/src/owner.rs:190-222, 385`;
`src-tauri/src/steamlib_dispatch.rs:244-250`
**Issue:** `install_steamlib_owner` is documented as "Bounded: one file read, no waiting", and the Rust shutdown
contract says nothing started at boot may do unbounded work. `Owner::open_over` calls `migrate_stale_art`, which for
each `steam_metadata` entry with an old capsule URL does `set_subkey` (`store.set` plus a second `store.set` for the
`__timestamp` stamp). Each `Store::set` is an atomic whole-file rewrite with fsync, so a 400-game library that has
never migrated is on the order of 800 fsynced rewrites on the setup thread, ahead of window creation and the sidecar
spawn. It is a one-time cost per profile, which is the only reason it is not worse, but it is neither bounded nor
mentioned in the comment that claims boundedness.
**Fix:** Do the metadata half on the runtime (spawn it after `open` returns, behind a registrant), or write all
rewritten entries in a single store transaction/replace, and correct the "one file read" comment.

### WR-09: The mirror writer has no panic guard, unlike the effect drain

**File:** `src-tauri/crates/gamelib-steamlib/src/mirror.rs:258-296`
**Issue:** `Owner::kick` protects against a panicking host call with `DrainGuard`. `run_writer` calls
`host.send_frame(...)` with no equivalent. If that call ever panics, the writer thread dies with `sending = true` and
the `steamlib-mirror` `Registrant` still held in the queue. Every later `mirror_push` sees a non-closed queue and
queues frames nothing drains, `wait_mirror_idle` never returns true, and every exit reports
`still running at exit deadline: steamlib-mirror` after burning the whole drain budget. Today `send_frame_to_sidecar`
does not panic, but the `OwnerHost` trait is the seam the shell implements, and the same crate treats that seam as
panic-capable elsewhere.
**Fix:** Wrap the `send_frame` call in `catch_unwind(AssertUnwindSafe(..))` and log, or set `closed`, clear the
registrant and notify `idle` from a drop guard on the writer.

## Info

### IN-01: `clamp_logged` is reused as a generic "logged once" set, and its cap is a duplicated literal

**File:** `src-tauri/crates/gamelib-steamlib/src/mac_arch.rs:246-259`; `owner.rs:136`
**Issue:** `log_once` stores `(appId, topic)` pairs in `State::clamp_logged`, which is documented as the
"(appId, field) pairs already logged as truncated", and hard-codes `4_096` instead of `CLAMP_LOG_CAP`. The two uses
share an eviction (`clear()` at the cap), so a flood of one kind of log resets the other. **Fix:** give `log_once` its
own set and use the named constant.

### IN-02: Trivial constant-equals-constant test

**File:** `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs:134-137` (`the_bound_is_ten_seconds`)
**Issue:** The test asserts `RECONCILE_BOUND_MS == 10_000`, which can only fail when someone edits the constant, and
then only to say they edited it. The real bound is already exercised by the stalled-root tests with virtual time.
**Fix:** Delete it, or assert the relation that matters (`RECONCILE_BOUND_MS < RECONCILE_BOOT_BOUND_MS` in the TS shim).

### IN-03: Session registers and update cache grow without a bound

**File:** `src-tauri/crates/gamelib-steamlib/src/session.rs:105-112`;
`src-tauri/crates/gamelib-steamlib/src/updates.rs:389-444`
**Issue:** `SessionFlags.native` never removes an app's registers (by design, to keep a late `Begin` harmless), and
`UpdateCache` keeps a state for every appId observed. Both are bounded only by the numeric-appId check at the
dispatch edge, so a sidecar looping over fresh ids grows them for the session. Not a realistic leak for a trusted
sidecar. **Fix:** cap each map (for example refuse a new appId past `MAX_ENTRIES`).

### IN-04: A thread is spawned per notification and per `flush`

**File:** `src-tauri/src/steampoll_dispatch.rs:221-241` (`show_translated_notification`);
`src-tauri/crates/gamelib-steamlib/src/owner.rs:536-543`
**Issue:** Both spawn a bare `std::thread` for each call and the notification thread holds no `Registrant`. The
notification path was moved, not introduced, and the volume is low. A burst of resume-surface notices at boot (one per
interrupted install) spawns that many threads that the exit does not wait for. **Fix:** route through one worker, or
accept and record it.

### IN-05: `detectSteamUpdates` reports a Rust failure as a PICS failure

**File:** `src/backend/storeManagers/steam/updateDetection.ts:212-217, 266-273`
**Issue:** `steamlibUpdateNeedsPics` is called inside the pass's outer `try`. When the owner rejects (no owner,
timeout), the `catch` sets `outcome = 'failed'`, and the summary line logs `pics=failed` with `apps=0`, which points an
investigator at Steam's PICS rather than at the owner. **Fix:** log the caught error kind and use a distinct outcome
such as `owner-failed`.

---

_Reviewed: 2026-11-29T08:51:23Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

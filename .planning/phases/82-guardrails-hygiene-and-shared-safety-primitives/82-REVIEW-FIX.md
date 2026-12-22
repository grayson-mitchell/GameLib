---
phase: 82
fixed_at: 2026-12-23T00:00:00Z
review_path: .planning/phases/82-guardrails-hygiene-and-shared-safety-primitives/82-REVIEW.md
iteration: 2
findings_in_scope: 11
fixed: 2
skipped: 9
status: all_fixed
---

> Status note (2026-12-23): `all_fixed` means no finding is left open. 2 were fixed (WR-12, IN-12); the other 9 were skipped because the code they cite was deleted by a later phase (sidecar deletion, 95.1-18), or, for IN-10 and IN-11, the cited TypeScript is gone and the Rust port was left as is (a design and a wording choice, noted in each entry). Each is explained below.

# Phase 82: Code Review Fix Report

**Fixed at:** 2026-12-23
**Source review:** .planning/phases/82-guardrails-hygiene-and-shared-safety-primitives/82-REVIEW.md
**Iteration:** 2

**Summary:**
- Findings in scope: 11 (this pass: the eight Info rows still `open`, IN-06 to IN-13; carried from iteration 1 so the
  report stays complete: WR-10, WR-11, WR-12)
- Fixed: 2 (WR-12 from iteration 1; IN-12 this pass)
- Skipped: 9 (WR-10 and WR-11 from iteration 1; IN-06, IN-07, IN-08, IN-09, IN-10, IN-11, IN-13 this pass)

Verification ran in an isolated review-fix worktree, not the main checkout: `cargo test -p gamelib-steaminstall`
(every suite green) and `rustfmt --check` on the edited file, with
`CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target`. No Jest run was needed.

Seven of the eight Info rows cite TypeScript that the sidecar deletion removed (`2652921142 refactor(98.5-09)`,
`2936a42c02 refactor(98.4-12)`, `5ef0118d8b feat(98.4-09)`): `src/backend/sidecar/`, `src/backend/testUtils/fakeSafetyRust.ts`,
`src/backend/safety/`, `src/backend/storeManagers/steam/` (all of it except the `bridge` and `localFiles` dirs, which hold
no cited file), `src/backend/__tests__/steamBridgeKnownFixes.test.ts`. Only `src-tauri/crates/gamelib-safety/src/remove.rs`
(half of IN-10) still exists. The delete flows were ported to Rust; the port was checked for each finding (see below).

Note on integration: the cleanup tail's `--ff-only` merge could not fast-forward because `main` advanced during the run
(`f509746d2e docs(phase-98)`), so the fix commit was cherry-picked onto `main` as `f03b536307`. The temp worktree, temp
branch and recovery sentinel are removed.

## Fixed Issues

### WR-12: the WR-06 sibling-directory rule refuses the most common sideload layouts and has no override

**Files modified:** `src-tauri/crates/gamelib-safety/src/remove.rs`, `src-tauri/crates/gamelib-safety/tests/adversarial.rs`
**Commit:** 59958cb23a (iteration 1)
**Applied fix:** The nested (one level down) test no longer reuses `entry_looks_runnable`. A new
`nested_entry_looks_like_a_game` counts only a `.app` bundle, or an `.exe`, `.appimage` or `.x86_64` file whose
name does not contain a redistributable, installer-helper, uninstaller or crash-handler fragment (`vcredist`,
`dxsetup`, `dxwebsetup`, `dotnet`, `oalinst`, `physx`, `redist`, `unins`, `uninstall`, `crashhandler`,
`crashreport`, `crashpad`). The exec-bit and `.msi`/`.bat`/`.cmd`/`.sh`/`.lnk`/`.command` arms are dropped for
the nested level only; the top-level rule is unchanged, so an installer beside the game still refuses. Added
adversarial rows for `_CommonRedist/vcredist_x64.exe`, `DirectX/DXSETUP.exe`, `Support/Uninstall.exe` and
`Launcher/CrashHandler.exe` (removable) and, on Unix, exec-bit `lib/libfoo.so` and `tools/helper.sh` (removable).
The existing rows for `Other/other.exe` and `Other/Thing.app` still refuse.
Judgement call: an unreadable sibling directory still answers `unknown`, and the reviewer's "no override" point is not
addressed (a force option is a product decision outside this fix). Status: fixed, human-verified 2026-12-23 (accepted as is; the
fragment list is a judgement the owner accepted).

### IN-12: the WR-09 re-assertions are weaker than their comments, and one fails open on a missing item

**Files modified:** `src-tauri/crates/gamelib-steaminstall/src/cancel_delete.rs` (the Rust port of the cited TS)
**Commit:** f03b536307
**Applied fix:** Part (b) only. The cited TS (`cancelDelete.ts`, `bridgeBottleLifecycle.ts`) is deleted, but its port in
`cancel_delete.rs` had the same fail-open shape: a `yes` reply with no `partial` item left `checked` as `None`, and
`changed_since_check` returns `false` for `None`, so the delete ran with no re-assertion. The `Ok(reply)` arm now
refuses with `safety verdict carried no item for the install root` when the item is missing, and otherwise sets
`checked = Some((absent, is_link))`. Parts (a) and (c) are comment rewording and a post-delete outcome relabel in TS
that no longer exists; not applied. Status: fixed, human-verified 2026-12-23. Test added in `tests/single_flight.rs`
(`a_cancel_delete_refuses_a_yes_verdict_that_carries_no_item_for_the_install_root`). Note: `check_removal`'s `answers()`
already rejects an itemless reply as `bad-reply`, so the new refusal is a second guard behind it and the test covers
the pair.

## Skipped Issues

### WR-10: Raw-delete detector still fails open when it cannot parse a call

**File:** `src/backend/testUtils/rawRecursiveDeletes.ts:214-219`
**Reason:** skipped: target deleted by a later phase. `src/backend/testUtils/rawRecursiveDeletes.ts` and its test were
deleted by commit 6185bdc156 (`test(98.5-11)`, the sidecar deletion), and nothing else references
`findRawRecursiveDeletes`. (Iteration 1 outcome, carried forward.)
**Original issue:** The detector silently dropped a matching call when it could not match parens (regex literal
containing a quote), when an `if (a) rmSync(...)` was followed by a `{` block, and for `.call`/`.apply` forms.

### IN-06: `safety_remove_tree` now has no bound at all, so a blocked delete hangs the caller forever

**File:** `src/backend/sidecar/sidecarRpc.ts:139-163,542-547`
**Reason:** skipped: target deleted by a later phase. `src/backend/sidecar/` now holds only `__tests__`; the
`UNBOUNDED_RUST_CHANNELS` channel and `guardedRemoveTree` are gone with the sidecar (98.5-09, 98.4-12). The finding was
optional in any case.
**Original issue:** After WR-03 the channel has no timer and the Rust side has no deadline, so a `remove_dir_all`
blocked on an unresponsive share or dead drive never settles.

### IN-07: `fakeSafetyRustInvoke` delete confinement is lexical, and trust-root answers outrank the configured verdict

**File:** `src/backend/testUtils/fakeSafetyRust.ts:69-75,194-203,236-241`
**Reason:** skipped: target deleted by a later phase. `fakeSafetyRust.ts` and its tests no longer exist; no Rust or TS
file under `src/backend/testUtils/` or `src-tauri/` carries a lexical-confinement fake of that shape.
**Original issue:** `insideTmp` used `resolve()` only (a symlinked parent escapes the temp dir), and the trust-root
objection replaced the configured verdict and reason.

### IN-08: New `games.test.ts` cases copy a POSIX-only path literal and fail on a Windows host

**File:** `src/backend/storeManagers/steam/__tests__/games.test.ts:15144` (also 14484, 15023)
**Reason:** skipped: target deleted by a later phase. `src/backend/storeManagers/steam/__tests__/games.test.ts` no
longer exists.
**Original issue:** The pinned-engine cases asserted a literal `'/ov/runner/CrossOver/bin'` where production uses
`path.join`, so they fail on a Windows host.

### WR-11: the "import after the Jest environment has been torn down" warning is not fixed; it comes from the last test, not the waits

**File:** `src/backend/storeManagers/steam/bridge/__tests__/sharedRedistInstall.test.ts:1507-1514`
**Reason:** skipped: target deleted by a later phase. Both `sharedRedistInstall.test.ts` and `sharedRedistInstall.ts`
were deleted by commit a17fa30f56 (`refactor(95.1-18)`). (Iteration 1 outcome, carried forward.)
**Original issue:** The synchronous "Play-time call joining" test returned with two in-flight
`installSteamBridgeSharedRedists` runs, so the dynamic `import('../depot')` fired after Jest teardown.

### IN-09: slowed-download tracer test leaks a real timer on its failure path and does not prove the slow window elapsed

**File:** `src/backend/storeManagers/steam/bridge/__tests__/sharedRedistInstall.test.ts:986-1014`
**Reason:** skipped: target deleted by a later phase (same deletion as WR-11, `a17fa30f56`).
**Original issue:** The 250 ms `realSetTimeout` was not tracked, the test never asserted the slow window elapsed, and it
duplicated its sibling test.

### IN-10: relative, NUL-containing and `~`-prefixed references are now skipped silently, which turns a fail-closed row into a fail-open one

**File:** `src-tauri/crates/gamelib-safety/src/remove.rs:45-48`, `src/backend/safety/knownInstalls.ts:44-49`
**Reason:** skipped: target deleted by a later phase. The fix is on the TS side (`installFolder` in
`src/backend/safety/knownInstalls.ts`, deleted by 98.5-09) and the finding says to keep the Rust skip, which is still in
place in `remove.rs` (`location_keys`). The Rust census port (`gamelib-safety/src/census.rs`, `install_folder`) also
passes a non-absolute install path through without a log line, but `gamelib-safety` has no logging dependency and the
change is a new design choice (log, or a `skippedReferences` count on the reply), not a port of the cited fix.
**Original issue:** `location_keys` returns no keys for a reference `parse_absolute` rejects, so a known install with a
relative recorded path is invisible to the nested/inside-known-install checks with nothing logged.

### IN-11: `refuseUnsafeCopy` docstring contradicts the WR-05 change, and the refusal reason is misleading

**File:** `src/backend/storeManagers/steam/library/acfState.ts:304-309` (docstring), `:323-328` (reason)
**Reason:** skipped: target deleted by a later phase. `acfState.ts` no longer exists. Its port,
`refuse_unsafe_copy` in `src-tauri/crates/gamelib-steaminstall/src/delete.rs`, already documents that an installed copy it
cannot place is refused, so the docstring half is satisfied; it still reports `canonicalize-failed` for that case, which
is the reason half of the finding and is a product wording choice left open.
**Original issue:** The docstring said an unplaceable installdir is left to `remove_copy`, but the body refuses it, and
the refusal reason `canonicalize-failed` renders as "couldn't be verified".

### IN-13: new slowed-I/O tests leak a real timer on their failure path (same pattern as IN-09)

**File:** `src/backend/__tests__/steamBridgeKnownFixes.test.ts:625-640`, `src/backend/sidecar/__tests__/bootstrap.test.ts:688-696`
**Reason:** skipped: target deleted by a later phase. Neither `steamBridgeKnownFixes.test.ts` nor
`src/backend/sidecar/__tests__/bootstrap.test.ts` exists.
**Original issue:** The slowed `readFile` and `fsPromises.rm` waited on an untracked 250 ms timer that fires after
teardown when `yieldUntil` expires.

---

_Fixed: 2026-12-23_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 2_

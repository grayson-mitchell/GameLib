---
phase: 82
fixed_at: 2026-12-23T00:00:00Z
review_path: .planning/phases/82-guardrails-hygiene-and-shared-safety-primitives/82-REVIEW.md
iteration: 1
findings_in_scope: 3
fixed: 1
skipped: 2
status: partial
---

# Phase 82: Code Review Fix Report

**Fixed at:** 2026-12-23
**Source review:** .planning/phases/82-guardrails-hygiene-and-shared-safety-primitives/82-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 3 (the dispositions still `open` among Critical and Warning: WR-10, WR-11, WR-12)
- Fixed: 1
- Skipped: 2

Verification ran in the isolated review-fix worktree, not the main checkout: `cargo test -p gamelib-safety`
(all suites green, 57 adversarial rows including the two new ones) and `rustfmt --check` on both edited files.
Cargo used `CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target`. No Jest run was needed.

## Fixed Issues

### WR-12: the WR-06 sibling-directory rule refuses the most common sideload layouts and has no override

**Files modified:** `src-tauri/crates/gamelib-safety/src/remove.rs`, `src-tauri/crates/gamelib-safety/tests/adversarial.rs`
**Commit:** 59958cb23a (on branch `gsd-reviewfix/82-59258`, fast-forwarded onto `main` by the cleanup tail)
**Applied fix:** The nested (one level down) test no longer reuses `entry_looks_runnable`. A new
`nested_entry_looks_like_a_game` counts only a `.app` bundle, or an `.exe`, `.appimage` or `.x86_64` file whose
name does not contain a redistributable, installer-helper, uninstaller or crash-handler fragment (`vcredist`,
`dxsetup`, `dxwebsetup`, `dotnet`, `oalinst`, `physx`, `redist`, `unins`, `uninstall`, `crashhandler`,
`crashreport`, `crashpad`). The exec-bit and `.msi`/`.bat`/`.cmd`/`.sh`/`.lnk`/`.command` arms are dropped for
the nested level only; the top-level rule is unchanged, so an installer beside the game still refuses. Added
adversarial rows for `_CommonRedist/vcredist_x64.exe`, `DirectX/DXSETUP.exe`, `Support/Uninstall.exe` and
`Launcher/CrashHandler.exe` (removable) and, on Unix, exec-bit `lib/libfoo.so` and `tools/helper.sh` (removable).
The existing rows for `Other/other.exe` and `Other/Thing.app` still refuse.
Judgement call: an unreadable sibling directory still answers `unknown` (the reviewer made skipping it
conditional on over-refusal not being wanted, and the module states over-refusal as the intended direction), and
the reviewer's "no override" point is not addressed (adding a force option is a product decision outside this
fix). Status: fixed, requires human verification (the boundary is a heuristic; a fragment list is a judgement).

## Skipped Issues

### WR-10: Raw-delete detector still fails open when it cannot parse a call

**File:** `src/backend/testUtils/rawRecursiveDeletes.ts:214-219`
**Reason:** skipped: code context differs from review. `src/backend/testUtils/rawRecursiveDeletes.ts` and its
test `rawRecursiveDeletes.test.ts` were deleted by commit 6185bdc156 (`test(98.5-11)`, the sidecar deletion), and
nothing else in the repo references `findRawRecursiveDeletes`. There is no code left to fix.
**Original issue:** The detector silently dropped a matching call when it could not match parens (regex literal
containing a quote), when an `if (a) rmSync(...)` was followed by a `{` block, and for `.call`/`.apply` forms.

### WR-11: the "import after the Jest environment has been torn down" warning is not fixed; it comes from the last test, not the waits

**File:** `src/backend/storeManagers/steam/bridge/__tests__/sharedRedistInstall.test.ts:1507-1514`
**Reason:** skipped: code context differs from review. Both `sharedRedistInstall.test.ts` and
`sharedRedistInstall.ts` were deleted by commit a17fa30f56 (`refactor(95.1-18)`, the TS shared-redist runner and
its tests are gone). The warning's source no longer exists.
**Original issue:** The synchronous "Play-time call joining" test returned with two in-flight
`installSteamBridgeSharedRedists` runs, so the dynamic `import('../depot')` fired after Jest teardown.

---

_Fixed: 2026-12-23_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_

---
phase: quick-261129-cn5
plan: 01
subsystem: gamelib-knownfix overlay install goldens
tags: [overlay, golden, zip-slip, tests]
status: complete
commits: 3
plan_head_before: 2b9d47fbf13bb563c4bb61a9a837905c4bca39c9
plan_head_after: ff807c30f
key-files:
  modified:
    - src-tauri/crates/gamelib-knownfix/tests/golden_overlay_install.rs
    - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/overlay_install/cases.json
    - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/overlay_install/deltas.json
    - src/backend/__tests__/oracle/knownFixOverlay.cases.ts
  moved:
    - expected/outcome-hostile-archive-with-a-real-dotdot-entry -> expected/outcome-hostile-archive-without-ustar-magic
    - .planning/todos/pending/2026-11-25-overlay-install-hostile-archive-test-fails-on-the-magic-not-the-dotdot-name.md -> completed/
---

# Phase quick-261129-cn5: the hostile-archive install case reaches the ../x path check

The golden case titled "refuses a hostile archive whose sha matches the pin" now installs a well-formed ustar archive with one entry `../x`, so the zip-slip path check refuses it (`".." path segment: ../x`) instead of the magic check. The magic-less archive keeps an install-level case under an honest id.

## Commits

- `b9ad6ff75` fix: the Rust test builders, cases.json, the expected folders (swap), deltas.json, two new tests
- `977ae0518` test: `knownFixOverlay.cases.ts` brought in step with cases.json
- `ff807c30f` docs(todo): todo moved to completed/ with a Resolution

## Baselines at execution (HEAD 2b9d47fbf, after cn4)

- `cargo test -p gamelib-knownfix`: 104 passed (58 unit + 4 + 5 + 3 + 4 + 6 + 7 + 8 + 9); the plan's 102 predates cn2 to cn4. `golden_overlay_install` 6 passed.
- jest `launchPortComplete` + `knownFixTwins.vectors`: 345 passed, 267 skipped (the plan's 339 predates cn2 to cn4). Unchanged by this item: only ids and fixture kinds changed, no case was added or removed.
- Old-name hits (`ts[-_]shape|TsShape`): 0 after (plan: 9 crate and 4 oracle).

## RED (tests added, fixtures untouched, Windows host)

```
panicked at golden_overlay_install.rs: assertion `left == right` failed: knownFixOverlayInstall--ensureoverlayinstalled-refuses-a-hostile-archive-whose-sha-matches-the-pin: the reader refuses the pinned archive for another check
  left: Err("overlay archive: not a POSIX ustar entry")
 right: Err("overlay archive: \"..\" path segment: ../x")
test result: FAILED. 7 passed; 1 failed
```

## GREEN

- `golden_overlay_install`: 8 passed (was 6). Whole crate: 106 passed, 0 failed (104 + 2).
- `cargo +1.99.1 clippy -p gamelib-knownfix --all-targets`: 0 warnings. `cargo fmt --check`: exit 0.
- Byte-identity (run before the Task 1 commit), all `same:`: the titled case's events.json and result.json equal HEAD's old dotdot-case files; the new case's events.json equals HEAD's titled events.json; its requests, spawns and tree equal HEAD's titled files; its result.json equals HEAD's titled result.json with only the kind renamed; old folder gone.
- `knownFixOverlay.cases.ts`: prettier --check clean, eslint clean, `pnpm codecheck` exit 0. The two old-name greps: 0.
- `pnpm planning-gates`: 12/12. Case count still 41 (18 install, 23 env); MANIFEST.json, `OVERLAY_INSTALL_FLOOR` and the split test untouched.

## Design choices

- **Swap, not drop or duplicate.** Dropping the magic-less archive would lose an install-level assertion (a header without magic whose sha matches the pin fails open and leaves nothing). Keeping both dotdot cases would duplicate. The magic-less archive takes the slot of the retired workaround case, so the count stays 41 and the floor, manifest and split test need no edits.
- **Hand-edited golden.** The TS recorder was deleted in 88-16. The edited files are copies of files the CI unix replay already passes, plus one kind rename. Recorded in deltas.json as `hostile-archive-reaches-the-path-check`.
- **Clean no-magic builder.** One `hostile_archive(ustar: bool)` builder: the well-formed header with magic and version left zero, no longer the old typeflag-run accident. The pin is computed from the bytes, so no expected file depends on them.
- The TS `knownFixOverlay.cases.ts` header no longer claims the deleted oracle test guards drift; it says the lists are kept in step by hand.

## Deviations from Plan

None. One execution note: my first python edit wrote real NUL bytes into the `.rs` file in place of `\0` (heredoc escaping); caught by git reporting the file as binary, fixed before any commit.

## Owed to CI

- `rust-test.yml` ubuntu-latest and macos-latest: `every_install_golden_replays` (`#[cfg(unix)]`) over result.json, events.json and tree.json for the titled and the new case.
- `test.yml` ubuntu: `knownFixTwins.vectors.test.ts` (skipped on win32).
- The Windows leg's workspace-wide clippy ratchet (crate clippy is 0 here).

## Self-Check: PASSED

Commits `b9ad6ff75`, `977ae0518`, `ff807c30f` exist; the pending todo path is gone and the completed one carries a Resolution.

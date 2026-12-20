---
phase: quick-261220-gt0
plan: 01
quick_id: 261220-gt0
subsystem: install-dialog, native-ipc
tags: [install-modal, native-channel, tauri, i18n]
status: complete
requires:
  - resolve_cancel_folder (downloads_host.rs)
  - gamelib_launch::move_install::walk_size
provides:
  - native invoke getInstallFolderSize(installPath, folderName) -> number | null
  - useInstalledFilesSize hook and the "Installed" row on the GOG/Epic/Amazon install dialog
branch: quick/261220-gsv-frontend
commits: 6
plan_head_before: 93f1818bd9ae51203d666d44d1406a2df73b43df
plan_head_after: dc29289ad46510b3d09c7cdf6452e771e943a73d
actuals:
  tokens: 15000
  tasks: 3
  commits: 6
metrics:
  duration: about 25 min
  completed: 2026-12-20
---

# Quick 261220-gt0: Show installed size on the install screen Summary

The install dialog now shows "Installed: <size>" when the game's folder under the chosen install path
already holds files. The shell measures the folder that "Delete Files" would remove.

## Commits (in worktree GameLib-wt-frontend-batch)

| Commit | Message |
| ------ | ------- |
| f2ebaf8611 | test: pin the install folder size the shell answers (RED, stub handler) |
| 46d7131d28 | feat: measure the install folder Delete Files would remove |
| d831ff4dbd | feat: register the getInstallFolderSize channel |
| 6f87c9068f | test: pin the install dialog's Installed figure (RED) |
| fa3f45fe9e | feat: show what is already installed on the install dialog |
| dc29289ad4 | chore: refresh the i18n gate scope for the two new frontend modules |

`actuals.tokens` is chars/4 over the whole diff. About half of it is the one-line `generatedBy` string
in `meta/i18nGateScope.json`, which the diff repeats twice.

## Test results

- `cargo test -p gamelib-shell` (whole crate): 1740 passed, 0 failed, 2 ignored. 6 of these are the new `install_folder_size_` tests.
- `check:ipc-contract`, `codecheck`, `lint-translations:gamelib` (0 hard failures), `i18n-churn-guard`: clean.
- InstallModal suites: 545 passed (before the last test-only lint tidy; the new hook suite, 9 tests, re-passed after it).
- `genI18nGateScope` and `hardcodedStringGate` after the scope refresh: 204 passed, 1 skipped.
- Full jest suite (run once, before the scope refresh): 23033 passed, 8 failed, 32 skipped.
  - 1 failure was the fork-touched list; fixed by dc29289ad4.
  - 5 were `msvcCallbackBaseLayout`; it passes when re-run alone.
  - 2 are still failing and are not from this task (below).

## Still failing on this branch (not from this task)

`meta/__tests__/machineFillGamelib.test.ts`: `meta/i18nTranslatorNotes.json` still has notes for
`humbleKeys.activateConfirmBody` and `humbleKeys.activateConfirmBodyRevealed`. Both names come from the
Steam-activate strings that quick 261220-gsx changed (4ec3376da0 "catalogue the Steam activate strings,
retire two"), so that item is the likely cause. Not changed here.

## Deviations from Plan

1. **[Rule 3] i18n gate scope refresh (dc29289ad4).** The new `useInstalledFilesSize.ts` turned
   `genI18nGateScope` red. Regenerated `meta/i18nForkTouchedFiles.json`, added both missing files to
   `meta/i18nGateScope.json` and updated the pinned counts (358 to 360, 484 to 486). The other file,
   `GamePage/stopClickedLatch.ts`, is quick 261220-gsz's and was also missing. These three files are
   outside the plan's list and may conflict with other batch items that add frontend modules.
2. **`ipcSchemaSnapshot.json` also committed.** `pnpm gen:ipc-contract` writes it together with
   `ipc_contract.rs` and `check:ipc-contract` checks it. The plan did not list it. The `ipc_contract.rs`
   diff is exactly the two expected lines.
3. **TDD commits.** Tasks 1 and 3 each have a separate failing-test commit. f2ebaf8611 has one line
   rustfmt would wrap; 46d7131d28 formats it.
4. **Test tidy.** The stale-answer case uses a small `answer()` helper to avoid three new
   `require-await` lint warnings.
5. **Cargo target and checkout.** Used `GameLib-frontend-target` and the worktree, per the batch brief
   (not the plan's `GameLib-gate-target` and main checkout). The worktree branch is not in the `agent-*`
   namespace; committed there because the brief names it.

## Not done

- No live app check (the plan marks it optional): stop a GOG download with "Stop & Keep Files", click
  Install, and confirm the row appears and disappears on switching to an empty folder.
- Todo file not moved; no STATE.md, ROADMAP.md or BATCH.json edits.

## Note

The folder is resolved exactly as Delete Files resolves it, which strips apostrophes from the path and
folder name. For an install path or folder name containing an apostrophe, the row will not appear
unless a folder exists under the stripped name.

## Known Stubs

None.

## Self-Check: PASSED

- `useInstalledFilesSize.ts` and its test exist in the worktree.
- All six commits are ancestors of the branch HEAD (`git log 93f1818bd9..HEAD`).

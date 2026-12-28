---
phase: quick-261229-c3h
plan: 01
subsystem: steam-library
tags: [steam, reconcile, mac-arch, refresh, steam-metadata]
requires:
  - 'quick 261224-fey (three unmerged commits, ported here)'
provides:
  - 'Bounded follow-up reconcile passes after a window focus'
  - 'No 32-bit offer or add report for a game that is not there'
  - 'A Refresh drops the steam_metadata of apps it proves gone (goneAppIds)'
affects: [gamelib-app, gamelib-steamlib, gamelib-steamcm, gamelib-steamsvc, gamelib-shell]
key-files:
  created:
    - src-tauri/crates/gamelib-app/src/install_follow_up.rs
    - src-tauri/crates/gamelib-steamlib/tests/focus_diff.rs
    - src-tauri/crates/gamelib-steamlib/tests/refresh_removed.rs
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/mac_arch/deltas.json
  modified:
    - src-tauri/src/steam_reconcile.rs
    - src-tauri/src/mac32_offers.rs
    - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
    - src-tauri/crates/gamelib-steamcm/src/refresh/mod.rs
    - src-tauri/crates/gamelib-steamsvc/src/refresh.rs
    - src-tauri/crates/gamelib-steamsvc/src/refresh_inputs.rs
decisions:
  - 'No metadata drop for any CM answer on a Mac with the Mac Steam path on'
  - 'A licence package without an appids list, or missing from the answer, leaves the held set unknown'
requirements-completed: [QUICK-261229-c3h]
status: complete
completed: 2026-12-29
commits: 7
plan_head_before: e1247e6d40044bde4ff54f7f9f23097aa73b482a
plan_head_after: a5d24e3af5ac57c23f5aa1b3db0f8aa6eedfea3a
actuals:
  tokens: 39000
  tasks: 3
  commits: 7
---

# Quick 261229-c3h: Three Steam library todos Summary

The install badge now follows a removal without a second focus, a 32-bit verdict offers and reports
only for an installed game, and a Refresh drops the metadata of apps that Steam's answer proves gone.

## Commits

| Commit | Task | What |
| ------ | ---- | ---- |
| `67858f7285` | 1 | pick of `88f0afb932`: bounded follow-up passes |
| `0fc0ecf418` | 1 | pick of `9ac825ce03`: report the uninstalling flag and recheck |
| `b2ceb93ed9` | 1 | pick of `28c468462f`: a pass no longer overwrites a newer write |
| `32869b3517` | 1 | two behaviour tests and the header note |
| `32b115fa96` | 2 | gate the 32-bit frame, report and queued offer |
| `d2fa81fa14` | 3 | `goneAppIds` from both Refresh sources |
| `a5d24e3af5` | 3 | drop the metadata of proven-gone apps |

All three picks applied without conflicts. `c38cef5889` was not taken. The source branch and its
worktree were not touched.

## Tests seen failing first

- **Task 1**, with the fixed offsets emptied and the recheck limit set to zero (not committed):
  - `a_title_removed_after_the_focus_pass_is_found_by_a_follow_up` failed: only the pass at 0 s ran
    (`[0]`, expected `[0, 5, 15, 30, 60]`).
  - `a_removal_after_the_focus_pass_is_seen_by_a_follow_up` failed (`[0]`, expected `[0, 1]`): no
    follow-up ran, so its manifest was never removed.
  - Both passed again with the schedule restored.
  - The two new `focus_diff.rs` tests pin behaviour beside the follow-ups. They are not regression
    proof of the fix.
- **Task 2**: four `golden_mac_arch` tests, the `poll_events` replay and the shell offer test failed.
- **Task 3**: six `gamelib-steamcm` tests, `refresh_removed`, two drop tests and two Refresh tests
  failed against stubs. The tests that assert an entry is kept pass against a stub by nature. The
  renderer test passed at once, as the plan expected.

The ported code holds the shutdown contract as written: the wait is on the focus's own thread, on a
child of the shutdown token, with no registrant held and nothing started at boot. No change was needed.

## Results

| Check | Result |
| ----- | ------ |
| `cargo test`, app + steamlib + steamsvc + steamcm | 969 passed, 0 failed, 4 ignored |
| `cargo test --bin gamelib-shell` (all) | 2211 passed, 0 failed, 2 ignored |
| the plan's shell filters | 94 passed |
| jest `Meta` (all) | 4676 passed, 29 skipped, 0 failed |
| jest `libraryStoreFollowers` | 20 passed |
| clippy 1.99.1 host, `-D warnings`, five crates | clean |
| clippy stable Windows, `-D warnings`, four crates | clean |
| clippy stable Windows, shell | exit 0; 4 warnings in untouched files, none in edited files |
| `cargo fmt --check`, `prettier --check` | clean |
| lockfile, `main.rs`, recorded fixtures | unchanged |

Four golden deltas were added, each with its reason. No recorded case was edited.

## Deviations from plan

1. **Addition 1, read broadly.** "Nothing counts as gone" applies to every CM answer on a Mac with
   the Mac Steam path on: after a failed Mac attempt, and also with no grant (open session), no helper
   or no stored SteamID. The same gap applies to all of them.
2. **[Rule 1] Two existing tests needed an installed game.** The order test and the racing-verdict
   test in `golden_mac_arch.rs` used the shared `game()` entry, which is not installed. The
   absent-entry test now expects no frame and no report.
3. **[Rule 2] Stricter package rule.** An `appids` member that is neither a list nor a map counts as
   unresolved, like a missing one.
4. **Setup.** `build/bin` and `public/bin/.release_tags` were copied from a sibling worktree instead
   of the plan's placeholders. `CARGO_TARGET_DIR` was `/private/tmp/b2-target-c3h`, as dispatched.
5. **Hook side effect.** Restoring the temporarily edited schedule with `git checkout --` ran the
   `post-checkout` hook (`pnpm i`, `pnpm download-helper-binaries`). Nothing was downloaded and no
   tracked file changed.
6. **`graphify update` not run.** This worktree has no `graphify-out/`. Run it after the merge.

## Not done

Nothing in the plan's code tasks. The todo files, `STATE.md`, `ROADMAP.md` and `BATCH.json` were left
alone.

## Live checks owed

None blocks the merge. Use `pnpm tauri:dev` and games that can be installed again.

- **macOS 1.** Uninstall a multi-GB game in Steam, click into GameLib once while it is removing: the
  badge goes by itself by the next of the 5, 15, 30 and 60 s checks.
- **macOS 2.** In `~/Library/Logs/GameLib/gamelib.log`, note whether a `focus reconcile` line written
  during the removal names the appId after `uninstalling:`. Whether Steam writes that flag to disk is
  still not proven.
- **Windows and Linux 3.** Uninstall from GameLib, accept Steam's window at once: the badge goes
  within seconds.
- **Windows and Linux 4.** The same, accepting after three minutes, then click back into GameLib: the
  badge goes within a minute.
- **Windows and Linux 5.** Uninstall a very large game and note any false "did not start" notice.
- **macOS 6.** With a 32-bit Mac game, install it: the Windows version is still offered once.
- **Any OS 7.** After losing a game on the account, Refresh: the tile and its `steam_metadata` entry
  go, and a chosen Windows version or route keeps its entry. On an account Refresh off a Mac, note
  the count in any "licence packages without contents" log line: while it is above zero, nothing is
  dropped there.

## Not covered

- An uninstall in Steam ending more than 60 s after the last focus still needs a new focus when
  Steam does not write the flag to disk (180 s when it does).
- An entry kept because the proof was missing stays for good once its app has left the library.

## Self-Check: PASSED

The seven commits are ancestors of HEAD and the four created files exist.

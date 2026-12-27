---
phase: quick-261227-hqf
verified: 2026-12-27T04:31:42Z
status: passed
score: 7/7 must-haves verified
behavior_unverified: 0
overrides_applied: 0
covered_files:
  - .planning/quick/261227-hqf-gog-fix-three-todos-in-planning-todos-pending-read-each-in-f/261227-hqf-PLAN.md
  - .planning/quick/261227-hqf-gog-fix-three-todos-in-planning-todos-pending-read-each-in-f/261227-hqf-SUMMARY.md
  - src-tauri/crates/gamelib-app/src/game.rs
  - src-tauri/crates/gamelib-app/tests/fixtures/golden/game/deltas.json
  - src-tauri/crates/gamelib-app/tests/golden_game.rs
  - src-tauri/crates/gamelib-gog/src/auth/credentials.rs
  - src-tauri/crates/gamelib-gog/src/auth/user.rs
  - src-tauri/crates/gamelib-gog/src/game/mod.rs
  - src-tauri/crates/gamelib-gog/src/game/move_install.rs
  - src-tauri/crates/gamelib-gog/src/game/own_folder.rs
  - src-tauri/crates/gamelib-gog/src/launch/comet.rs
  - src-tauri/crates/gamelib-gog/src/library/mod.rs
  - src-tauri/crates/gamelib-gog/tests/credentials_stub.rs
  - src-tauri/crates/gamelib-gog/tests/fixtures/golden/auth/deltas.json
  - src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json
  - src-tauri/crates/gamelib-gog/tests/golden_auth.rs
  - src-tauri/crates/gamelib-gog/tests/golden_install.rs
  - src-tauri/crates/gamelib-gog/tests/launch_stub.rs
  - src-tauri/crates/gamelib-gog/tests/lifecycle_stub.rs
  - src-tauri/crates/gamelib-launch/src/runner/redact.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json
  - src-tauri/crates/gamelib-launch/tests/golden_redaction.rs
  - src-tauri/src/game_native.rs
  - src-tauri/src/gog_dispatch.rs
  - src-tauri/src/inprocess_args.rs
covered_digest: "v4:sha256:10747aa5fd76dd1bdc98f316770e6df943721a97c20644a88b50e6d4216793f1"
re_verification:
  previous_status: gaps_found
  previous_score: 6/7
  gaps_closed:
    - "A folder is recorded for a GOG game only when it is shown to be that game's own folder (B1 and B2)"
  gaps_remaining: []
  regressions: []
---

# Quick 261227-hqf Verification Report

## Re-verification after gap closure

**Status:** passed, 7/7. **Verified:** `main` at `a3ef9aec6b`, which holds `ef63319e3f`, `d4a448867e` and `357f5ae050`.
`main` moved on to `8c54de5dd8` during the run; none of this item's 23 files changed.

B1 and B2 are closed. I found no way to record a parent or shared folder beyond the accepted shape, with one reading call
(W1 below) that the coordinator may want to overturn.

### Truth 6, rerun

| Shape | Result |
| ----- | ------ |
| B1: parent with a stray file of this game over the marked game folder | refused (op level, `Games/precious.txt` untouched) |
| B1: shared folder with this game's file, another game's file and subfolder | refused |
| B2: parent named like the game over a renamed, unmarked folder, Windows and Linux | refused |
| Stray file over a Mac bundle, a Linux install, another game's `gameinfo`, a symlinked subfolder | refused |
| Stray DLC file only, over the game folder | refused |
| Picked path is a symlink, with a trailing slash | refused |
| This game's files loose, nothing else with a GOG file; game two levels down | accepted (the accepted shape) |
| Linux build: shared folder holding only this game's `game/goggame-<id>.info` | **accepted** (W1) |

The first three rows (B2 on Windows) and the last ran through the op; the rest ran against `is_own_folder` directly.

The accepted limit is taken from this verification's instructions and the SUMMARY. It contradicts truth 6 in the strict
sense: for that shape, uninstall still deletes the whole picked folder. It is not recorded here as an override.

**Truth 6 test:** `a_parent_with_a_loose_file_of_this_game_is_refused_and_uninstall_spares_it`,
`a_shared_folder_with_another_games_folder_is_refused_and_uninstall_spares_it`,
`a_folder_with_another_games_loose_file_is_refused_and_uninstall_spares_it`,
`a_parent_named_like_the_game_over_an_unmarked_folder_is_refused_and_uninstall_spares_it`.

### Ordinary installs

Accepted: Windows; Windows with a DLC file; Windows with an inner folder of the game's own name; Mac `.app` with a DLC;
Linux with `gameinfo`, `start.sh`, `game/` and `support/`; Linux with `gameinfo` only; Linux with the short `gameinfo` and
GOG's name; Linux DLC `gameinfo` beside the DLC's file.

Refused, each a probe of a layout I could not show a real install has:

- **Linux, `gameinfo` names a DLC and no `goggame-<dlc>.info` exists** (the most worth a live check). `gogdl` 1.3.0
  (`dl/managers/linux.py`) merges `data/noarch` of the game's and each DLC's installer by path, DLC last, so a DLC installer
  that carries a `gameinfo` replaces the game's. Whether DLC installers carry one, or a `goggame` file, I do not know.
- A `gameinfo` or `goggame-*.info` in a direct subfolder of the game, or a file named `gameinfo` at the top of a Windows game.
- A DLC file with a BOM. `gogdl`'s own import would fail on it too.

### Checked against gogdl 1.3.0's public source

- `imports.py`: the three places (folder, `Contents/Resources`, `game`), DLC told apart by `rootGameId`, and `gameinfo`'s
  fifth line as the game id all match.
- `launch.py`: a Windows or Mac launch exits without `goggame-<id>.info`, so refusing such a folder refuses no install that
  `gogdl` could launch. A Linux launch needs `start.sh`.

### Warnings from the first report

| Item | Now |
| ---- | --- |
| W1 (old), Comet sink not pinned | Closed: `the_user_id_in_what_comet_prints_is_redacted_in_its_log` goes red without the user id |
| W2 (old), Linux inner `game` accepted | Closed when the parent holds `gameinfo` |
| W3 (old), Mac folder differing in case | Closed: recorded as picked. A renamed `.app` is still refused, by design |
| `loginTime` of 0 or below | Counts as missing; test goes red without the filter |
| Clock comment | Corrected |
| Symlink | A picked link or junction is refused; a link higher up the path is not |
| A move | Does not call `is_own_folder`; move tests pass. Its one change: on a case-folding platform a Mac folder differing in case only is no longer given the name a second time, which before recorded a folder that did not exist |

### Open findings

**W1 (warning). A shared folder holding only this game's Linux `game` folder is recorded.**
`src-tauri/crates/gamelib-gog/src/game/own_folder.rs`, `is_own_folder` (`places` and `install_place`). Probe:
`Games/precious.txt` and `Games/game/goggame-<id>.info` with no `gameinfo` or `start.sh` in `Games`. Recorded, and uninstall
removed `precious.txt`. I read this as the Linux layout of the accepted shape (part of the install lying loose), so it does
not fail the item. Read "loose" as "at the top level only" and it is wider, and the item should not pass. It needs the user
to move `game` alone out of an install and then pick the folder above it. A cheap fix: count the `game` place only when the
picked folder also holds `start.sh` or `gameinfo`.

**Info.** With no `loginTime` at all the lifetime still counts from the fetch. `keep_saves.rs` still follows a symlinked
install path recorded by another route (read, not probed).

### What was run

In a copy of `main` under `/tmp`, removed afterwards:

| Command | Result |
| ------- | ------ |
| `cargo test --locked -p gamelib-gog -p gamelib-launch -p gamelib-app` | exit 0, 99 suites, 1426 passed, 0 failed |
| `cargo test --locked --bin gamelib-shell -- game_native gog_dispatch inprocess_args` | exit 0, 102 passed |
| `cargo fmt --all -- --check` | exit 0 |
| Probes against `is_own_folder` and the op | as above |
| 15 single breaks, one per new rule | each turned at least one test red |

The 15 breaks: parent check off; any file counted as a DLC; none counted; symlink followed; Linux inner `game` check off;
`game/` no longer part of the install; subfolder `gameinfo` ignored; unreadable subfolder passed; unmarked folder taken on
its name; short-`gameinfo` rule on any build; DLC `gameinfo` refused; Mac case fold removed; `loginTime` filter removed;
Comet sink without the user id; name check dropped under the short-`gameinfo` rule.

Not confirmed: the Windows and Linux legs (junctions included), the clippy ratchet, the jest gates, and what real GOG
installs, DLC installers above all, put in their folders. The owed live checks below still stand; add a Linux game with a
DLC to them.

---

## First verification (superseded by the section above)

**Status then:** gaps_found, 6/7, on merge `1471be9bd1`.

**Goal:** fix three GOG todos (token expiry, account name and id in the log, changed install path), with regression tests.
**Verified on:** main, merge `1471be9bd1`. None of the 23 files changed since the merge. Initial verification.
**Status:** gaps_found

The three todos' own defects are fixed. The one failed truth is the guard that stands before uninstall. The rule used here
is the one set for this verification: any path by which a parent or shared folder gets recorded is a blocker. Both paths
need unusual disk states; neither is a normal flow that I know of.

## Observable truths

| # | Truth | Status | Test that fails if it were untrue |
| - | ----- | ------ | --------------------------------- |
| 1 | A token is used only until `loginTime + expires_in` | VERIFIED | `the_lifetime_counts_from_the_login_time_not_the_fetch`, `a_token_fetched_in_its_last_seconds_is_not_kept_past_its_end` (both fail with the old rule restored). The 401s on a real account are a live check |
| 2 | A token fetched in its last minute costs one `gogdl auth` | VERIFIED | `a_token_fetched_in_its_last_minute_is_kept_to_its_end_and_no_longer` and the same end-to-end spawn-count test |
| 3 | No Comet line holds the GOG user name or id | VERIFIED, with W1 | `comets_start_and_abort_lines_name_no_account_and_no_token` (fails with the two flags removed). No test drives a failure line; it prints the same redacted command. The sink's wiring has no test (W1) |
| 4 | A changed path is recorded in `installed.json` and the library and survives a restart | VERIFIED | `a_changed_path_is_recorded_and_the_game_leaves_the_missing_folders` (reads the file from disk) |
| 5 | A change that cannot be recorded is a rejection | VERIFIED | `a_write_installed_json_refuses_is_rejected_and_the_old_path_stays`, `a_path_change_the_crate_refuses_rejects_with_the_crates_text_and_logs_nothing`. The page's failed state is unchanged renderer code, not run here |
| 6 | Only the game's own folder is recorded | **FAILED (BLOCKER)** | `the_folder_above_the_game_is_refused_and_installed_json_is_as_it_was` covers most parents. No test fails for B1 or B2 |
| 7 | A move that cannot write the new path puts the files back | VERIFIED | `a_refused_write_of_the_new_path_moves_the_files_back_and_answers_an_error` (fails when the write result is ignored) |

**Score:** 6/7

## Findings

### Blockers

**B1. A parent with this game's GOG file is recorded, and uninstall deletes it.**
`src-tauri/crates/gamelib-gog/src/game/own_folder.rs:92-96, 168`. `Markers::Own` returns before any parent check.
Probe: `Games/` holding `precious.txt`, a stray `goggame-<app>.info` and `Games/Capture Title/` (the real game, marked).
`gog_change_install_path(Games)` answered `Ok`; `gog_uninstall` answered success and `precious.txt` was gone.
A second probe, a shared folder with this game's file, another game's file and another game's subfolder, was also recorded.
Uninstall still refuses when the folder holds an install GameLib knows of; unknown content is not protected.
Precondition: something leaves this game's GOG file loose in the parent (contents moved instead of the folder, or an
install straight into a shared folder). Windows and Linux only; a Mac path is always completed with the game's name.

**B2. A parent named like the game, over a renamed game folder with no marker, is recorded.**
`own_folder.rs:170-175`, `may_be_a_parent` 120-140. Probe: `Store/Capture Title/renamed by hand/` answered `Ok` for
`Store/Capture Title`. It needs a build with no GOG file. The plan's behaviour list says a parent holding the game's folder
is refused; its threat row T-261227-hqf-08 accepts a marker-less folder of the right name that holds something else.
If that acceptance is meant to cover this case, add an override:

```yaml
overrides:
  - must_have: "A folder is recorded for a GOG game only when it exists and is shown to be that game's own folder"
    reason: "T-261227-hqf-08 residual: marker-less folder of the game's name"
    accepted_by: "{name}"
    accepted_at: "{ISO timestamp}"
```

An override for this truth would also cover B1, which the plan does not accept anywhere. Fix B1 first.

### Warnings

**W1. Nothing pins the Comet sink to the user id.** `src-tauri/crates/gamelib-gog/src/launch/comet.rs:256`. With
`start()` put back to `vec![access.clone(), refresh.clone()]`, the lib tests, `launch_stub` and `golden_launch` showed no
failure from it (the only red was my own probe). `the_user_id_in_a_request_url_comet_prints_is_redacted` calls
`comet_secrets` itself. The code is correct today.

**W2. A native Linux build's inner `game` folder is accepted.** `own_folder.rs:158-166`. Probe: picking
`Capture Title/game` (which holds `goggame-<app>.info`) recorded that subfolder. No data outside the game is at risk, but the
recorded path is wrong: by reading, launch would miss `start.sh`, and uninstall would leave the rest of the game.

**W3. On macOS the op refuses two folders the plan's behaviour list says are accepted.**
`src-tauri/crates/gamelib-gog/src/game/move_install.rs:148-153` compares the last segment exactly before completing, so a
game folder that differs only in case gets the name appended again and is refused (probe). The unit test of
`is_own_folder` passes `insensitive` and does not see this. A renamed `.app` with the marker is refused too (probe); the plan's
text on Mac completion implies that one. Both fail closed.

### Info

- `auth/credentials.rs:7-8` says a clock set back after sign-in cannot lengthen the lifetime. That holds only when the clock
  goes back past `loginTime`. A smaller step back keeps the token that much longer. `gogdl` uses the same clock and would not
  renew earlier either.
- With no usable `loginTime` the lifetime counts from the fetch, so the old fault returns if `gogdl` ever omits it. A
  `loginTime` of 0 or below is never fresh, so each call runs `gogdl auth`.
- A recorded symlink: uninstall removed only the link, answered success and left the files (probe). By reading only,
  `game/keep_saves.rs:105` canonicalises the path, so with a save folder inside, the link target's other contents are
  deleted.
- A game nested in another game's folder: the outer folder is refused; the inner one is recorded, and uninstall then refuses
  with `inside-known-install`, files kept (probe).

## Other places the name or id could reach a log

I found none. Checked: Comet command lines and output; the drift warning; HTTP failures for presence, playtime and
achievements (status or fixed category only); `gogdl auth` output (no log writer); save-sync output (returned to the
renderer, shown in a dialog; `cloudSync.ts` logs a fixed line); the runner's failure line (exit code, no output); Comet runs
with the error handler off; `gogLogin` in the renderer logs no response. Not settled: whether Comet itself prints the user
name (the sink does not replace it), and what `gogdl` or the game write into per-game logs.

## Artifacts and key links

All five artifacts exist, hold the named content and are used.

| Link | Status | Evidence |
| ---- | ------ | -------- |
| `comet.rs` to `SENSITIVE_FLAGS` | WIRED | `launch_stub` test fails without the flags |
| `game_native.rs` to `rpc_gog_op` | WIRED, by reading | `ProdReads::change_install_path` to `run_runner_op`, `"gog"` arm. The tests use a fake `RunnerReads` |
| `gog_dispatch.rs` to the crate's op | WIRED | `gog_dispatch_a_changed_install_path_reaches_the_crate` |
| op to `record_install_path` | WIRED | op tests |
| op to `is_own_folder` | WIRED | six op tests fail when the check is skipped |
| `record_install_path` to `write_installed` | WIRED | refused-write tests of the op and the move |

## Recorded deviations

| # | Judgment |
| - | -------- |
| 1 `game` marker place for Linux builds only | Sound and tighter than the plan. The stated cost holds. It does not close B1 or W2 |
| 2 Extra shell routing test | Justified; run, passes |
| 3, 4 Comment count, extra tests | Fine; `comet_secrets` is tested as a function only (W1) |
| 5 `own_folder.rs` unit tests had no failing run | Acceptable: skipping the check fails six op tests |
| 6 Local amend | No effect |

No recorded case, `vectors.json` or MANIFEST changed; only four `deltas.json` under the fixtures. No debt marker in added lines.
Requirement QUICK-261227-hqf: blocked on truth 6 only.

## What was run

| Command | Result |
| ------- | ------ |
| `cargo test --locked -p gamelib-gog -p gamelib-launch -p gamelib-app` (main checkout) | exit 0, 99 suites, 1409 passed, 0 failed |
| `cargo test --locked --bin gamelib-shell -- game_native gog_dispatch inprocess_args` (copy under `/tmp`) | exit 0, 102 passed |
| `cargo fmt --all -- --check` | exit 0 |
| Temporary breaks in the copy: old freshness rule, flags removed, own-folder check skipped, write result ignored, abort claim removed, drift ids restored | each turns at least one test red |
| Temporary break in the copy: Comet sink without the user id | no test red (W1) |
| Throwaway probes in the copy | as given above |

Not confirmed: the Windows and Linux legs (including the PowerShell form), the clippy ratchet, the jest gates the SUMMARY
names, and the marker places against gogdl 1.3.0's source or a real install.

## Owed live checks (none run)

As listed in the plan: no 401 blocks over more than two hours signed in; `<redacted>` after `--user-id` and `--username` on
a real Comet launch; on Windows and Linux, pick a hand-moved game's folder (accepted, kept after restart, launches) and the
folder above it (refused, do not uninstall); one of those on a native Linux game; on macOS, pick the folder that contains
the `.app`.

---

_Verifier: Claude (gsd-verifier)_

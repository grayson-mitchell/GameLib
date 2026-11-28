---
created: 2026-11-25T14:05:00.000Z
title: "checkWineBeforeLaunch lets a rejected wine discovery escape as a raw rejection instead of treating it as no wine found"
area: launch
files:
  - src/backend/utils.ts:1209-1215 (checkWineBeforeLaunch awaits getAlternativeWine with no catch)
  - src/backend/utils.ts:1112-1128 (downloadDefaultWine wraps the same call in try/catch and logs it)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/result.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.1-04 check_wine golden (D-20: kept as recorded, not fixed there). When the game wine and the
default wine are both invalid and `RUST_WINE_DISCOVER_ALTERNATIVES` rejects, `checkWineBeforeLaunch` rejects with
the raw error: the golden records `{ error: "wine discovery failed", wineVersionAfter: <the stored wine> }` and no
dialog. The same call inside `downloadDefaultWine` is wrapped in a try/catch that logs and returns null, so the two
call sites of discovery disagree about a failure. A caller that does not wrap the call (`launcher.ts` does not wrap its own call)
gets the rejection where the "was not possible to launch" status would otherwise be shown.

## Solution

Not part of the port. After the Rust op replays the golden, decide whether a failed discovery counts as an empty
list (so the download path runs) or as a failed check (`false`), and change the Rust op and the golden together,
recorded in `deltas.json`.

## Resolution (2026-11-28, quick 261128-tot)

Fixed. A failed alternative-wine discovery inside `checkWineBeforeLaunch` now counts as no wine found, so the
check goes on into the default-wine download exactly as for an empty list. The commits are `95836a275` (the
golden, the delta and the replay, red) and `7b5c9ec42` (the op, green).

The decision: the todo offered two options. A failed discovery now counts as an empty list, so the download path
runs. It does not count as a failed check (`false`), because that would skip the default-wine download an empty
list gets, in exactly the case (both wines invalid) where the download is the self-heal. It also makes
`checkWineBeforeLaunch` agree with `downloadDefaultWine`, which already caught, logged and went on.

What changed in `gamelib-launch/src/prepare/check_wine.rs`:
- `check_wine_before_launch` matches on the discovery result. `Err(reason)` logs one backend error line,
  `Error when looking for an alternative wine version Error: <category word>`, and carries on with an empty list.
  Live, the word is `discovery-failed`: no path, no error text. The line is not gated by `disableLogs`, as
  `download_default_wine`'s own line is not.
- The op's `Err` is now only `bad-args`, so `launch_check_wine_before_launch:failed` no longer comes from a
  discovery. The fixed `failed` reason is gone. `download_default_wine` did not change.

How the golden records it: the delta is `discovery-rejection-is-no-wine-found` in `golden/check_wine/deltas.json`,
which went from an empty array to an object, the shape `golden/epic_status/deltas.json` has in the same test file.
The replay requires the delta documented and used. In `check-alternatives-discovery-rejects`, `result.json`,
`events.json` (seq 4 and 7 added) and `requests.json` (seq 5 and 6 added) were edited by hand. `input.json`,
`dialogs.json`, `log.json`, `writes.json`, `cases.json` and `MANIFEST.json` stay as the TS recorded them. The cause:
the TS recorder is no longer in the tree, so the case cannot be re-recorded. The test-level `REJECTION_DELTA`
(`discovery-rejection-fixed-reason`) was retired, and `download-linux-post-install-discovery-rejects` did not
change. All 49 cases are still compared.

The new unit test, `a_rejected_discovery_is_no_wine_found_and_the_default_download_carries_the_launch_on` in
`tests/utils_pieces.rs`, scripts `check-alternatives-empty-download-success` with its first discovery reply
replaced by `Err("discovery-failed")`. It holds the answer and the two `wineVersion` writes equal to that case's
recorded `result.json` and `writes.json`, asks no dialog, and finds the new log line once, right after the first
discovery call.

The file refs above are stale. `src/backend/utils.ts` no longer holds the check (88.1-14 ported it to
`gamelib-launch`), and `checkWineBeforeLaunch` in `src/backend/launchAdapters.ts` is an adapter over
`checkWineBeforeLaunchRust`. No TS file changed.

Related and still open: `.planning/todos/pending/2026-11-28-launch-wine-check-and-persist-failures-escape-the-launch-with-nothing-released.md`.
A discovery failure no longer reaches that path, but the check can still reject (`bad-args`, `not-ready`, a failed
transport call), and the persist of the bottle wine is untouched.

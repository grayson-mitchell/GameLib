---
phase: quick-batch-261229-c3d
reviewed: 2026-12-29T00:00:00Z
depth: deep
diff: 1e4743bcb9..ec4fcf02b5
findings:
  critical: 0
  warning: 4
  info: 2
  total: 6
status: issues_found
---

# Quick batch 261229-c3d: code review

## Summary

Reviewed the five merged items (c3e, c3f, c3g, c3j, c3k) over `src`, `src-tauri` and `meta`, leaving out locales. No blocker
found. The four warnings are all in how the GOG version pin (c3f) meets Linux builds, Retry (c3k), the version dialog and the
update check. The findings come from reading the code: no test, build or app was run. The Linux arm of `wake_lock.rs` was
compared by eye with `wake_lock/linux.rs` and its types match.

## Narrative Findings (AI reviewer)

## Warnings

### WR-01: A pinned GOG Linux build shows the keep switch off, and Apply unpins it untouched

**File:** `src/frontend/screens/Game/ModifyInstallModal/GOG/GameVersionModal.tsx:42-44`, `:112-116`

**Failure:** A GOG Linux install records `buildId: ""` (`gamelib-gog/src/game/install.rs`, the `is_linux_native` arm of the
record). For a pinned one, `selectedBuild` starts as `""`. The switch reads `!!selectedBuild`, so it shows off while the
Version row says the game is pinned. Flipping it does nothing, because the build list is empty on Linux. Apply without
touching anything sends `changeGameVersionPinnedStatus(..., false)` and removes the pin. This is the case commit
`d7cbe2a1f5` set out to fix. Its test (`versionChoice.test.tsx:237`) cannot catch it: the fixture keeps the default
`buildId: 'b-new'`, which no Linux install has.

**Fix:** Hold "keep this version" as its own boolean, started from `install.pinnedVersion`, and derive the pin from it instead
of from the truthiness of a build id. Do not use a placeholder build id, which would reach `updateGame`. Set `buildId: ''` in
the Linux test.

### WR-02: Retry of a failed GOG update ignores a pin set after the failure

**File:** `src/frontend/screens/DownloadManager/components/DownloadManagerItem/status.ts:40-64`

**Failure:** An update to the newest version fails (disk full, say). Its history entry has no `params.build` and stays across
restarts. The user then opens Change version, turns the keep switch on and presses Apply. No update is queued, because the
chosen build is the installed one, so the entry stays. Retry on it calls `updateGame` with no build. The Rust update takes
`overwrites.build` only and does not read the pin, so the newest version is installed and `pinnedVersion` stays true. The row
then says "pinned to this version" for a version the user never chose.

**Fix:** In `offersRetry`, pass the library's `install.pinnedVersion` and answer false for an `update` element of a pinned game
that names no build. A failed change to a named build keeps its Retry.

### WR-03: Apply after a channel switch can pin a version the user never saw

**File:** `src/frontend/screens/Game/ModifyInstallModal/GOG/GameVersionModal.tsx:99-116`, `:154`

**Failure:** On an unpinned game, the user turns the keep switch on and then picks a channel for which no build is listed (a
private channel with no or a wrong password, or before the new read has answered). `builds` is empty, so the switch is hidden.
Apply drops the left-over build (`build` is undefined) but still pins with `!!selectedBuild`, and drops the update badge. The
game updates to the newest of the new channel and is pinned there.

**Fix:** Pin and drop the badge from `!!build`, the value that is actually sent, not from `selectedBuild` (with WR-01's boolean
for Linux).

### WR-04: An update check already running puts a just-pinned game back on the update list

**File:** `src/frontend/state/libraryState.ts:666-754`, `src-tauri/crates/gamelib-gog/src/library/updates.rs:151-160`

**Failure:** `list_updateable` copies the installed records before its network calls, so a check that began before the pin
still sees the game as unpinned. `dropGameUpdate` removes the badge on Apply, then `refresh` commits `gameUpdates: updates`
and puts it back. The card's update button and the status line's "Click to Update" call `updateGame` with no build, which
moves the pinned game to the newest version. Checks run at boot and after downloads, so the two can overlap. The next check
clears it.

**Fix:** Filter the check's answer at commit time against the current `gogLibrary` records with `install.pinnedVersion`.

## Info

### IN-01: Choosing "Disabled" cannot leave a GOG beta channel (older fault, already filed)

**File:** `GameVersionModal.tsx:95-110`, `src-tauri/crates/gamelib-gog/src/game/update.rs` (`overwritten_branch.or(stored_branch)`)

**Failure:** The dialog sends no `branch`, which the update reads as "keep the installed one". The old dialog did the same.
Already in `.planning/todos/pending/2026-12-29-a-gog-game-cannot-leave-a-beta-channel.md`; no new action.

### IN-02: The retry round-trip test copies the shell's logic instead of running it

**File:** `src-tauri/crates/gamelib-downloads/tests/failed_retry.rs` (`retried`)

**Failure:** `retried()` is a hand copy of `queued_element`, and the element goes straight to the actor, past
`valid_install_args` and `valid_update_args`. A change in either, or a history param the validators refuse, leaves the test
green while a real Retry is refused.

**Fix:** Add a shell-side test that takes a recorded history entry, strips `unattended`, and runs it through the validator and
`queued_element`.

---

_Reviewer: Claude (gsd-code-reviewer)_
_Depth: deep_

## Dispositions (orchestrator, 2026-12-29)

| Finding | Outcome | What was done |
| ------- | ------- | ------------- |
| WR-01 | fixed | The switch is a state of its own; the Linux tests use the empty build id that GOG installs really have |
| WR-02 | fixed | No Retry on an update of a pinned game that names no build |
| WR-03 | fixed | The pin follows what is sent; a channel that lists no versions reads as not kept |
| WR-04 | fixed | A check's answer leaves out games pinned by the time it is committed |
| IN-01 | deferred | Filed: 2026-12-29-a-gog-game-cannot-leave-a-beta-channel.md |
| IN-02 | fixed | A shell test sends the params of a queued element through the validators and `queued_element` again |

Tests for WR-01 to WR-04 were seen failing first. IN-02 adds a test only.

---
created: 2026-11-28T00:00:00.000Z
title: "Resume log capture for a re-adopted game from its capture file"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/game/readopt.rs
  - src-tauri/crates/gamelib-launch/src/game/capture.rs
  - src-tauri/crates/gamelib-launch/src/game/record.rs
severity: minor
platform: any
ready: code
found_by: "Phase 88.3 plan 88.3-09 (D-09 and D-29 of 88-CONTEXT.md): capture is not resumed for a re-adopted game in 88."
---

## Problem

When GameLib crashes or is Force Quit while a game runs, the next start re-adopts the game (`game/readopt.rs`).
D-09 keeps log capture off for that session: the per-game log gains one fixed line saying the session was re-adopted
and that no further output is captured, and nothing tails the game's output any more. The game goes on writing,
though. A Rust-launched game's stdout and stderr go to the private capture file
`<appFolder>/launches/<runner>-<safe app>-<hash>.out` (D-29, 88-RESEARCH.md Pattern 4; find it from a record's
fields with `capture::capture_files_of_launch`), and that file still grows for as long as
the game lives. From the re-adoption on, the player's per-game log has a hole and the game's output is only on disk.

## Idea

Resume the tail from where the crashed GameLib stopped. The launch record would carry a new `captureOffset` field
(the byte offset the tailer had reached), written with the member snapshot that `record::refresh_members` already
keeps current. A re-adopted game's exit watch would start `game::capture`'s tailer at that offset on the capture
file and send what it reads to the per-game log, through `funnel::log` as an append with no rotation (the same
writer the re-adopted line uses). The line that says no output is captured would then become one that says capture
resumed.

## Files a later phase would change

- `src-tauri/crates/gamelib-launch/src/game/readopt.rs`: start the tailer next to the exit watch, and stop it when
  the watch ends.
- `src-tauri/crates/gamelib-launch/src/game/capture.rs`: a tailer that can start at an offset, and an offset the
  running tailer reports.
- `src-tauri/crates/gamelib-launch/src/game/record.rs`: `captureOffset` on `LaunchRecord` (a `serde(default)` field,
  so a record written before the change still reads, and a `version` bump decision since the reader is strict).

## Constraints to keep

- The capture file is read only through the checks its writer already applies (a regular file, the current user's,
  mode 0600); a record that points at a swapped file must not tail it.
- A tailer is bounded work that holds a shutdown registrant only while it runs, like the exit watch.
- No line written to `gamelib.log` may carry a path, a pid or the captured text.
- The exit watch removes the capture file once the game is proved over (quick 261128-t6t), so a resumed tailer must
  reach the end of the file before that removal, draining first as the live arms do.

## Resolution (2026-11-28, quick 261128-vqs)

Fixed. A game that outlives a crashed GameLib no longer leaves a hole in its per-game log beyond about 5 s of output
that may appear twice.

What resumes and where it goes. A re-adopted game whose record carries a `captureOffset`, and whose capture file
passes its writer's checks, has its output from that offset on appended to its per-game log through the same
append-only `funnel::log` writer as the re-adopted line (`LaunchLog::open_appending`, no rotation). The log gains
`RE_ADOPTED_RESUMED_LINE` in place of `RE_ADOPTED_LINE`. The tail runs inside the exit watch's own future, joined
with `wait_for_end`, so it is covered by the `readopt-watch` registrant and adds no task. It reads the file to its end
after the game is proved over and before the watch removes it, the live arms' order. The shutdown token stops it at
once with no drain, so a large backlog never holds the exit; the next start resumes from the recorded offset.

The field and the version. `LaunchRecord.capture_offset: Option<u64>` is the byte offset of the capture file that the
tail had handed to the game's log, always at a character boundary (bytes of a split UTF-8 character are not counted).
`None` is not 0: it means the output did not go to that log, or the record is version 1, and re-adoption then takes the
D-09 fallback. `RECORD_VERSION` is 2 and the reader accepts 1 and 2; a version-1 record reads as a clean version-2 one
with no offset, so a game running across the upgrade is still re-adopted and is not resumed from 0. Without the bump, a
build that reads only version 1 would see `captureOffset` as an unknown field and delete a live game's record as
undecodable; with it, that build answers `Version` and leaves the record in place as a newer build's. Neither
`record.rs` nor `capture.rs` exists at tag v0.10, so no shipped build reads records.

How the tails report. `capture::tail_file` reports the delivered offset after each read that handed text on, on every
idle poll it already makes and once at its end. `record::CaptureOffsetKeeper` decides when that reaches the record: the
first advance at once, then at most once per `CAPTURE_OFFSET_PERIOD` (5 s), none for a silent game, and nothing more
for the run after a failed write (one `Launch record not updated` line per run, not one per period). A report not yet
due is noted, and `flush` writes it where a tail ends with the game still running: `Ended::Shutdown` in both live arms
and the resumed tail's shutdown return. After a crash the resumed log can therefore repeat at most about 5 s of output,
and never after a graceful quit that left the game running. `Instant` is the clock.

The write lock. The keeper rewrites the record far more often than `refresh_members` did, and each rewrite took its
snapshot under the sessions lock and wrote after releasing it. A keeper snapshot taken just before the quit's kill
could have landed after the `quitKilled` rewrite, and the next start would have lost the owed after-script (D-31).
`LaunchSessions::lock_record_writes` is now held across snapshot and write by `refresh_members`, `mark_quit_killed` and
the keeper's write. The lock order is the write lock, then the sessions lock, and no holder takes a game handle lock,
so the quit hook (which runs under one) cannot deadlock.

The checks and the fallback. The record names no arm, so the file is found through `capture_files_of_launch`, and
exactly one candidate may exist (a sideload has two: its runner arm and its Wine arm). `capture::open_resumable`
mirrors `read_record`: a `symlink_metadata` regular-file check, an `O_NOFOLLOW` open on unix, then on the opened
handle itself a regular file owned by the current user at mode exactly 0600 and at least the offset long. The handle
that passed is the one tailed, so a swap after the check changes nothing. The six refusal words are `missing`,
`ambiguous`, `not-regular`, `insecure`, `short` and `io`. A refusal gives the unchanged `RE_ADOPTED_LINE`, nothing
tailed, and one `gamelib.log` line of fixed words plus the refusal word, with no path, pid, name or captured text.
A record with no offset gets `RE_ADOPTED_LINE` and no warning.

Which runs record an offset. Only a run that writes, unsanitized, to the game's own launch log (`launch_log_target`,
the target `LaunchLog::open` resolves, checked against the call's enabled targets with `LogTargets::writes_to`). A run
whose game log is off (`verboseLogs` off) records `None`, so a resumed tail never writes into a log the player turned
off. The runner arm also requires no `log_sanitizer`.

What stays as it was. Output still in the log writer's bounded channel at the instant of a crash is lost, as before,
so an offset recorded as delivered can be a little ahead of what reached the disk. The live arms still drain on
shutdown. A large catch-up can meet the log writer's bounded channel, whose drops it counts and reports as for any
burst. `2026-11-28-launches-folder-is-created-0755-by-the-capture-file` stays open and is not entangled: this change
does not touch `create_capture`'s folder creation.

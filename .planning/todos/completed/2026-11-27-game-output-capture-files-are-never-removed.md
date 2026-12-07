---
created: 2026-11-27T09:30:00.000Z
title: "Game output capture files under launches/ are never removed, and two names can share one file"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/game/capture.rs:66-86 (launches/<runner>-<name>.out, 0600, truncated only by the next launch)
severity: minor
platform: any
ready: code
---

## Problem

88.2 code review IN-02, deferred in 88.2 UAT test 2. The capture file holds the game's raw stdout and stderr; only the
copy written to the log goes through the sanitizer. The file is never removed when the run ends, so raw output stays on
disk across sessions until the same game is launched again. `safe_name` also maps distinct names (`a b`, `a_b`) to one
file, so two games can overwrite each other's capture.

## Solution

Remove the capture file once the tail has drained at run end (keep it only while the game runs or is re-adoptable;
check what 88.3's re-adoption needs from it first), and make the file name collision-free (append a short hash of the
unsanitized name).

## Resolution (2026-11-28, quick 261128-t6t)

Fixed. Raw game output no longer outlives the game that could still need it, and no two names share a capture file
or a launch record.

Where the file is removed. Both game arms (`call_runner`'s `execute_game`, `wine_command`'s `run_game`) call
`capture::discard_capture` after `tokio::join!(tail, wait)` answered `Ended::Finished`, so the tail has read the file
to its end and the game is over, and on a spawn failure (the file is empty, no game exists). Re-adoption removes a
game's capture files (`capture_files_of_launch`: the runner arm's, and for a sideload also the Wine arm's) at the
three places `readopt.rs` already knows the game is over: a `running` record whose game is gone or not ours at boot,
a `quitKilled` record at boot, and the adopted game's exit watch after `finish_session`. `remove_capture` takes a
regular file only: a symlink or a folder at the path is refused and left alone, never followed. The one failure line
in `gamelib.log` is fixed text plus the `io::ErrorKind`, with no path, name, pid or captured text.

What keeps the file. A GameLib crash (nothing runs to remove it), a run dropped by the shutdown token with the game
left running (`Ended::Shutdown` never reaches the removal), a re-adopted game that is still running, and a watch
that ends on the shutdown token. Re-adoption does not read the file today, but the resume todo
(`2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file`) would tail it. Tests pin each removal
and each keep.

The name. `launch_file_stem(label, name)` is `<label>-<safe tail>-<12 hex>`: today's sanitized name cut to its last
100 characters, then the first 6 bytes of SHA-256 over the whole unsanitized name. `a b` and `a_b`, and two long names
that share their last 100, now map to different files. SHA-256 and not `DefaultHasher`: the hash must not change
between Rust releases, because the boot scan compares a record's path with the one its fields compute, and a change
would make every record of a game running across an upgrade read as misfiled. A literal test value
(`the_launch_file_stem_is_pinned`) fails if it ever changes. `sha2` moved from dev-dependencies to dependencies; it
was already locked and `Cargo.lock` is unchanged.

The launch record had the same collision, and a worse one: a second launch overwrote the first game's record, and the
first game's normal end then deleted the second game's. `record_path` now uses the same stem, so a record and its
capture share one. `LaunchRecord` and `RECORD_VERSION` are unchanged: only the file name differs.

Old names. Neither `record.rs` nor `capture.rs` exists at tag v0.10, so no shipped build wrote the old names. A dev
machine may hold old-name files under `<appFolder>/launches/`: an old `.json` record is removed by the next boot scan
as misfiled, but an old `<runner>-<name>.out` is not read by the scan and stays, so delete those by hand.

Not entangled: `2026-11-28-launches-folder-is-created-0755-by-the-capture-file` stays open. This change does not
touch `create_capture`'s folder creation.

---
created: 2026-11-28T05:00:00.000Z
title: "The launches folder is created 0755 by the capture file, not 0700"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/game/capture.rs
  - src-tauri/crates/gamelib-launch/src/game/record.rs
severity: minor
platform: macos
ready: code
found_by: "Live check of 88-HUMAN-UAT item 3 on the dev build, 2026-11-28: `ls -la` of <appFolder>/launches"
---

## Problem

`<appFolder>/launches/` (`~/Library/Application Support/gamelib/launches` on macOS) was `drwxr-xr-x` after a
launch. `record.rs`'s `ensure_dir` means to make the folder 0700 on unix and to refuse a symlink. But
`capture.rs`'s `create_capture` (about line 68) runs first in a launch and makes the folder with a plain
`std::fs::create_dir_all(parent)`, so it gets the default mode. When `ensure_dir` runs later, the folder already
exists and is left as it is.

The files inside are 0600 (`legendary-Emu.json`, `legendary-Emu.out`), so their contents are not exposed. Other
local users can still list the folder and see which game names have launched.

## Idea

Make one function create the folder, for example `record.rs`'s `ensure_dir` made `pub(crate)`, and call it from
`create_capture` too, so the folder is 0700 and refused as a symlink whichever file comes first. An existing 0755
folder could be tightened when it is seen. A test should make a capture file first and assert the folder's mode.

## Constraints to keep

- On Windows this is a no-op, as now (mode bits are unix only).
- No new crate; `std::os::unix::fs::DirBuilderExt` is enough.

## Resolution (quick 261128-r57, 2026-11-28)

**Cause.** `capture::create_capture` ran first in a launch and made the `launches` folder with the plain std recursive
create, so it got the default mode (0755). `record::ensure_dir`, which makes it 0700 and refuses a symlink, then found
the folder already there and left it alone.

**Change.** `record::ensure_dir` is now `pub(crate)` and is the one folder maker. `create_capture` calls it for its
parent, its error mapped by the private `folder_error`, so the folder is 0700 whichever file is written first. A
symlinked (or otherwise non-directory) folder is now refused for the capture file too, as `write_atomic` already did,
with `io::ErrorKind::AlreadyExists`.

**Decision.** The todo left open whether an existing folder is tightened. It is: a `launches` folder with any group or
other bit is set to 0700 the next time either writer sees it, through an `O_NOFOLLOW | O_DIRECTORY` handle (fchmod), so
it never acts through a link. Best effort, and unix only, per the Phase 85-14 `tighten_token_paths` precedent. The
reporting Mac's 0755 folder becomes 0700 at its next launch.

**Verification.** One portable test, `a_capture_file_made_first_makes_its_folder_and_on_unix_the_folder_is_0700`, and
four `#[cfg(unix)]` tests: `a_symlinked_launches_folder_is_refused_and_nothing_is_written_through_it`,
`an_existing_0755_launches_folder_is_tightened_to_0700_by_the_capture_file`,
`an_existing_0755_launches_folder_is_tightened_to_0700_by_a_record_write` and the symlink test's check that its target
keeps 0755. The mode assertions run on the macos-latest and ubuntu-latest legs of `rust-test.yml`, not on the Windows
dev machine, which runs the portable half. `cargo test -p gamelib-launch` on Windows: 295 to 296 passed, 0 failed
before and after (`--lib` 158 to 159 with the first commit; the unix tests compile out). rustfmt and clippy clean on both
files. Commits `800b832f4` and `df1704472`. A live `ls -la` on the Mac is not needed for the code to be proved; it is the
operator's to repeat if wanted, and 88-HUMAN-UAT item 3 is not edited.

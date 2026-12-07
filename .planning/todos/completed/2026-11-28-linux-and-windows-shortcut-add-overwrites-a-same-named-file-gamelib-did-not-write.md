---
created: 2026-11-28T00:00:00.000Z
title: 'Linux and Windows shortcut add overwrites a same-named file GameLib did not write'
area: shortcuts
severity: medium
platform: any
ready: code
found_by: 'Quick 261128-t0m, which made the macOS add refuse an unproven same-named bundle; the Linux and Windows writers were out of scope.'
files:
  - src-tauri/crates/gamelib-shortcuts/src/linux.rs
  - src-tauri/crates/gamelib-shortcuts/src/windows/lnk.rs
  - src-tauri/crates/gamelib-shortcuts/src/add.rs
---

## Problem

`write_desktop_file` opens with `create(true).truncate(true)`, so it overwrites a foreign same-named `.desktop` file and
writes through a symlink at that path. The Windows `.lnk` writer saves over an existing `.lnk` through PowerShell. A
same-named shortcut another launcher made is replaced without any proof that GameLib wrote it.

## What fixing it would change

Refuse an existing item that `is_gamelib_desktop_file` or `is_gamelib_lnk` (both in `proof.rs`) cannot prove, as macOS
now does after quick 261128-t0m, and report it in `AddOutcome.refused`. The change is a delta against the TypeScript
and needs a recorded delta.

## Resolution (2026-12-03)

Fixed 2026-12-03 by quick 261203-7fz (Linux: RED `ea9407234`, GREEN `ed9bfb05e`; Windows: RED `e701c01c7`, GREEN
`79597434f`).

The rule: `judge_write_target` (new, in `src-tauri/crates/gamelib-shortcuts/src/proof.rs`) runs before either writer
touches the path, using `symlink_metadata` so no link is followed. An absent path is written (on Linux with
`create_new`, so a file or link that appears after the check is neither overwritten nor followed). A path
`is_gamelib_desktop_file` or `is_gamelib_lnk` proves is rewritten. Anything else, a symlink (live or dangling), a
folder or an unreadable item included, is `WriteRefused::Unproven`: nothing is opened, no PowerShell is started for a
`.lnk`, and `add_linux` and `add_windows` put the path into `AddOutcome.refused` and `failed`
(`<path>: not written: <path> is not a GameLib shortcut and was left in place`), note one fixed-words log line (no
path, no title) and the renderer path raises `ADD_FAILED`. A store manager's add (`notify: false`) rejects with
`Could not write shortcuts: ` plus the same text. The other requested file is still written. A Linux write that fails
after the open removes its half-written file, so a later add does not refuse it.

What the todo did not say: `is_gamelib_lnk` did not prove the `.lnk` files Electron builds of GameLib wrote. Electron
set the URL as the link target, and Windows stores such a target with a slash added, `gamelib://launch/?appName=`. A
plain guard would have refused GameLib's own older shortcut. The proof now accepts that form, so an add rewrites such a
link, and `remove`, which uses the same proof, now deletes one it used to refuse. The quoted and unquoted `.lnk`
argument forms and both `.desktop` `Exec=` forms were already proven.

Decision (the user, 2026-12-03): a shortcut holding a `heroic://` URL is refused, not rewritten. Heroic's bytes and
those of the pre-rebrand `gamelib-v0.1` are identical, so nothing can tell them apart, and `heroic://` no longer
opens GameLib. This follows quick 261125-uzz (`proves_app_name` for a Steam entry) and `remove`, which already refuse
such a file. The user removes it by hand, after which an add works.

The delta against the TypeScript (which truncated or saved over anything at the path and wrote through a symlink) is
recorded in prose in the module docs of `linux.rs`, `windows/lnk.rs`, `add.rs` and `tests/golden_add.rs`. There is no
`deltas.json` entry: those files key a delta to a recorded case id, no recorded add case seeds an existing file, and
94-24 deleted the oracle. No fixture, `Cargo.toml` or `Cargo.lock` changed.

Evidence: `cargo test -p gamelib-shortcuts` went from 239 passed, 0 failed (baseline, untouched tree) to 248 passed,
0 failed, 1 ignored (as before). The new tests: the two Linux op cases in `tests/golden_add.rs` (a foreign entry, a
Heroic entry and a folder are refused and left byte for byte on the renderer and store-manager paths; all 65 recorded
linux cases that hold an entry, seeded with the TypeScript's own bytes, are rewritten to the fresh-add bytes), the two
Windows op cases (a foreign `.lnk`, a Heroic `.lnk` and a folder are refused with one spawn only, for the other file;
the quoted, unquoted and Electron-era forms are rewritten), two `linux.rs` unit tests (an unproven item; a live and a
dangling symlink, the real target unchanged and the dangling target not created), `proof.rs` unit tests (the judge and
the 218 measured Electron-era bytes) and a real-PowerShell test, `a_real_re_add_rewrites_an_electron_era_lnk`, in which
Windows itself stores the slash form, `is_gamelib_lnk` proves it and an add rewrites it. With the guard but before the
proof change, only the Electron form of the rewrite test went red. `cargo fmt --check` and
`cargo +1.99.1 clippy -p gamelib-shortcuts --all-targets -- -D warnings` pass.

Ran on this Windows host: everything above, including the Linux op and writer tests (the crate compiles its Linux half
on every host) and the symlink tests (this account can create symlinks), plus the real PowerShell tests. Owed to CI
(`ubuntu-latest` and `macos-latest` legs of `rust-test.yml`): the `#[cfg(unix)]` arm, where the `0o777` creation mode
applies to a file created with `create_new` and real Unix symlinks are used. That one block, the `options.mode(mode)`
lines of `write_desktop_file`, was left exactly as it was.

Unchanged: `existsAfter` is still true after a refusal, because the foreign item is present (presence, not ownership).
That is the pending
`.planning/todos/pending/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md`.

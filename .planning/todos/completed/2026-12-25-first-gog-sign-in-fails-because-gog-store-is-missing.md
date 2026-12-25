---
created: 2026-12-25
title: The first GOG sign-in fails on a new profile because the gog_store folder does not exist
area: gog
severity: major
platform: any
ready: live-gate
files:
  - src-tauri/crates/gamelib-gog/src/auth/login.rs
  - src-tauri/crates/gamelib-gog/src/ctx.rs
  - src-tauri/crates/gamelib-store/src/atomic.rs
---

## Problem

99-UAT item 58 on the second 0.16.0 draft (`ea01647234`, Linux). GOG accepted the sign-in, then GameLib said
`Login failed for gog: status=error`. Log: gogdl `Process exited with code 1`, `stdoutLength: 0`.

`~/.config/GameLib/gog_store` did not exist. gogdl's `auth.py` writes `<user data>/gog_store/auth.json` with a plain `open(.., "w")`
and does not create the folder. Reproduced with gogdl's own `auth.py` and a stand-in GOG reply: folder present, exit 0 and output; folder
missing, `FileNotFoundError`, exit 1, no output. No shipped Rust code that creates the folder before the sign-in was found.

This is not the AppImage environment fault: in the cleaned environment gogdl and legendary both start (measured on the same build).
Seen on Linux only. The code is shared, so a new user on macOS and Windows is expected to be hit too; the Mac and Windows sittings
upgraded signed-in 0.15.6 profiles, which already had the folder.

## Solution

Create `store_dir` (private, as the other store folders) before gogdl runs a sign-in. Test: a login over a profile without `gog_store`, with
a gogdl stub that writes the auth file as the real one does. Check the first Epic and Amazon sign-in on a new profile the same way.

## Fixed in code (quick 261225-ras)

GameLib now creates `gog_store` with mode 0700 before gogdl signs in. If the folder cannot be made, the sign-in answers `error` with one
fixed log line and gogdl is not started. The test signs in on a profile without the folder, with a stub that writes the auth file the way
the real gogdl does (a plain open that makes no folder), and it failed before the fix with status `error`.

Epic and Amazon: GameLib creates nothing for them either, but legendary and nile make their own folders. This is known from offline runs
of the bundled Linux x64 binaries on an empty fake profile (`legendary status --offline --json` made `legendaryConfig/legendary`, the
first `nile auth --login --non-interactive` made `nile_config/nile`, parents included), plus first sign-ins on a new profile that worked
live on Linux. Amazon's `register` only runs on the login data that first `auth --login` run produced, so the folder exists by then. Not
measured: the macOS and Windows binaries, and legendary was measured with `status`, not with `auth --code`.

Linux **passed live** on the third draft (`d89a33d213`, 2026-12-25): with `gog_store` moved away the sign-in completed, and the new folder is
`drwx------` and holds `auth.json`. macOS **passed live** the same way on the same draft
(2026-12-25); the first draft failed there with the same exit 1, so the fault was not Linux only.

Windows **passed live** on the third draft (setup sha256 `a67baf6d…`, 2026-12-25), installed over the second 0.16.0 draft: with
`%APPDATA%\gamelib\gog_store` moved into the gate folder, the sign-in completed (`Login Successful`, `gog:healthy`), the GOG library
showed, and the new folder holds `auth.json`, `config.json` and `installed.json`. All three platforms are now checked live.

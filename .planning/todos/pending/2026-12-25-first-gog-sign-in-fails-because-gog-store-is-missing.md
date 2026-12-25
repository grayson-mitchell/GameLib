---
created: 2026-12-25
title: The first GOG sign-in fails on a new profile because the gog_store folder does not exist
area: gog
severity: major
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-gog/src/auth/login.rs
  - src-tauri/crates/gamelib-gog/src/ctx.rs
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

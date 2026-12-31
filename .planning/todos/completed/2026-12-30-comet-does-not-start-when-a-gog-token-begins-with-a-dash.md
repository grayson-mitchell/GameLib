---
created: 2026-12-30
title: Comet does not start when the GOG token begins with a dash
area: gog
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-gog/src/launch/comet.rs
  - src-tauri/crates/gamelib-launch/src/runner/redact.rs
---

## Problem

Seen live on macOS on 2026-12-30, during the checks of batch 261227-hqd: Endless Sky started, but Comet exited at once
with code 2. `runners/comet.log` holds `error: unexpected argument '-T' found`.

`comet.rs` passes the token as an argument of its own after `--access-token`. The stored access token began with `-T` at
that moment, so Comet read it as an option. The bundled Comet does the same with a made-up token that begins with `-T`.

- It lasts as long as that token does, then goes away by itself, so it looks random.
- The Galaxy features Comet provides are off for that session. The user sees nothing; `gamelib.log` has the error line.
- The error text puts the first characters of the token into `comet.log`.

## Solution

Pass each value in one argument with its flag (`--access-token=<value>`), the refresh token, user id and user name too.
The bundled Comet accepts a value that begins with a dash in that form. `redact.rs` documents that it redacts
`<flag>=value`; pin that for these four flags, and test a token that begins with a dash.

## Closed 2026-12-30 (quick 261230-qo8)

- Fixed in 3977b2f70c.
- Comet gets each value joined to its flag (`<flag>=<value>`), so a value that begins with a dash is not read as an option.
- Live check: `2026-12-30-live-checks-of-quick-261230-qo8.md`

---
created: 2027-01-01T23:00:00.000Z
title: GOG refuses one presence report about every 65 minutes, as its token ends
area: gog
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-gog/src/auth/credentials.rs
  - src-tauri/crates/gamelib-gog/src/presence.rs
---

## Problem

Seen on Windows on 2027-01-01 in live check A15 (`verify-windows-signed-in.jsonl` in spike 100): GameLib open and signed in
to GOG from 20:40 to 22:53. 2 of 27 presence reports got a 401, at 21:45:25 and 22:50:25. The tokens had been renewed at
20:45:24 and 21:50:24 and last 3600 s. The report after the first 401 went through.

Quick 261227-hqf accepted one 401 in a token's last seconds as a limit. It is not rare: a token is renewed by a presence
report, reports go out every 300 s, and so the 12th one after a renewal is sent just as the token ends. Its `gogdl auth`
starts about 2 s before the end and answers with the old token, because gogdl renews only a token that has ended.

Effect: one error line in `gamelib.log` each time, and that report is lost until the next one 5 minutes later.

## Solution

Not decided. Likely: when the token that `gogdl auth` answers ends within a few seconds, wait until it has ended and ask
once more, within the callers' time limits. Another way: send a presence report again once, with new credentials, after a 401.

## Done 2027-01-02 (`783ab27127`)

Quick 270102-hoe: the first way. The fetch waits for the end of a token that has 5 s or less left and asks gogdl once more.
Live check A16 in `LIVE-CHECKS.md` is owed.

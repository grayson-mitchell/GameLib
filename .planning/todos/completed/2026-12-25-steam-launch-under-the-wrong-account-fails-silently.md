---
created: 2026-12-25
title: Play on a Steam game fails without any message when the Steam client is signed in to an account that does not own it
area: steam
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
resolved: '2026-12-27, quick 261227-hqg: fixed and verified in code; live checks are in 2026-12-27-live-checks-of-batch-261227-hqd.md'
---

## Problem

99-20 Sitting W, item 33. The Steam client was signed in to a test account; GameLib to the owning one. Play on Total War:
PHARAOH DYNASTIES started nothing; GameLib showed Launching for 90 s and then went back to Play with no message:

```
SteamGame.watch: appId 2951630: no process within start window
SteamGame.watch: appId 2951630: not detected running; ending Launching
```

## Fix

When the start window ends with no process, tell the user the game did not start, and, when the Steam client's signed-in
account differs from GameLib's Steam account, say that (the client's account is readable from Steam's registry or
`loginusers.vdf`).

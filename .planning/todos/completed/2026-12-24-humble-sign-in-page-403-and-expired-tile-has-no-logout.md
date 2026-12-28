---
created: 2026-12-24
title: Humble's sign-in page answered 403 in the login window, and an expired Humble tile offers no Logout
area: humble
severity: minor
platform: any
ready: code
files:
  - src/frontend/screens/Login/signInTileState.ts
  - src-tauri/crates/gamelib-humble/src/user/login.rs
resolved: 2026-12-29
resolution: "Quick 261229-c3e. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

Seen in the Mac sitting of 99-20 on 2026-12-24, in 0.15.6. The Humble session had expired. The login window showed only
`{"error":{"code":403,"details":{"ruleId":"7084fee1"},"message":"Forbidden","reason":"Request blocked.","status":"Forbidden"}}`,
at least three times between 21:52 and 21:55. About an hour later, in 0.16.0, the login page worked and sign-in and sync succeeded.

Known:

- Safari on the same Mac opened the page during the block. `curl` without cookies got 200 too, with Safari's and with the bare WebKit user agent.
- The window's jar held 14 Humble cookies left from the sign-in of 2026-12-08 and no `ory_session_*`. The counts (48 and 14) were the
  same when the login worked, so those leftovers alone do not explain the block. `curl` with the same names and made-up values got 200.
- The cause is unknown. It may be a temporary rule at Humble.

Two gaps in GameLib whatever the cause:

1. The raw JSON is all the user sees; nothing says that Humble refused the request or what to do.
2. `resolveSignInTile` shows an expired account as signed out, so there is no Logout. That is the only control that clears Humble's cookies.

## Solution

If it comes back, note the time, the rule id and the response headers before anything else is tried. Offer a way to clear the Humble web
session for an expired account, and show a plain message when the sign-in page answers 403.

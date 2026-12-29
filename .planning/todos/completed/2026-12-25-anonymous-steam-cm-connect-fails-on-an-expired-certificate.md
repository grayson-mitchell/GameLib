---
created: 2026-12-25
title: The anonymous Steam CM connection at start failed on an expired server certificate, and the update check got no data
area: steam
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamcm
resolved: 2026-12-29
resolution: "Quick 261229-c3j. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

Seen once, on Windows, at the first start of the third 0.16.0 draft (99-20, the first-GOG-sign-in check). `gamelib.log`:

```
(09:24:17) [INFO]:    [Steam]:   CM logon mode=anonymous reason=product-info
(09:24:18) [ERROR]:   [Backend]: failed to verify TLS certificate: invalid peer certificate: Expired
(09:24:18) [WARNING]: [Steam]:   CM session closed mode=anonymous cause=connect-failed
(09:24:18) [INFO]:    [Backend]: Steam: update check apps=43 stale=9 unknown=34 pics=failed
```

The machine clock was right (2026-12-25). Most likely one CM server Valve listed had an expired certificate. No second attempt is in
the log, so that start's update check ran without PICS data. Not seen in the earlier Windows sitting's logs.

## Solution

Check whether the CM connect tries another server from the CM list after a TLS failure; if not, make it try the next one (bounded)
before giving up. Not a 0.16.0 blocker: one failed check at start, nothing lost.

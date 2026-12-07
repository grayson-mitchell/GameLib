---
created: 2026-12-07T00:00:00.000Z
title: "Humble Sync silently shows no keys when the session is vault-only: the hidden webview redirects off origin while the sign-in probe says healthy"
area: humble
files:
  - src-tauri/src/login_window/humble_action.rs:742 (`check_landed_origin` builds `humble_action_open:redirected:<host>`)
  - src-tauri/src/login_window/humble_action.rs:836 (the log line `humble_action_open: the page redirected off its origin` omits the host)
  - src-tauri/src/humble_dispatch.rs (sign-in probe verdict, reqwest session check)
  - .planning/phases/94-humble-bundle-and-shortcuts/94-29-SUMMARY.md (the smoke that found it)
severity: major
platform: any
ready: code
---

## Problem

Found in the 94-29 live smoke (macOS dev build, 2026-12-07). When the Humble session lives only in the
vault (the reqwest requests carry the stored cookie) but the hidden action webview has no Humble cookie in
its WebView jar, Sync fails and tells the user nothing:

- The sign-in probe reports Humble `healthy`, and reqwest page and chunk discovery succeed.
- The hidden webview opens `/home/library`, is redirected to another host (most likely
  `auth.humblebundle.com`) and `open_action_session` returns `humble_action_open:redirected:<host>`.
- Zero library posts run, the Keys screen shows no keys, and nothing prompts the user to sign in again.
- Observed: 2 then 1 redirects on the 13:55 and 13:58 launches; disconnecting Humble and signing in again
  through the app's own login window cleared it (10 posts, all status 200).

## Wanted

1. A `humble_action_open:redirected:<host>` result during Sync should surface as signed out (the Humble
   tile and the Keys screen should ask the user to sign in again), not as a silent empty sync while the
   probe still says healthy.
2. The log line at humble_action.rs ~836 (`humble_action_open: the page redirected off its origin`) should
   name the landed host. The host is already in the error string built by `check_landed_origin` (~742) and is
   public; the path and query must stay out (they can carry a token).

## Notes

The hidden webview reads the cookie from the WebView jar, which only the app's own Humble login window
fills; a vault-only session is not enough. Decide whether the probe should also consult the jar or whether
the redirect alone should flip the signed-in state.

## Escalated by the 94-32 live gate (2026-12-07): this is the upgrade path

The signed-over-signed gate (item 1, `.planning/phases/94-humble-bundle-and-shortcuts/94-HUMAN-UAT.md`) reproduced the
shape on the real upgrade, not only on a dev build. The base build v0.13.0 was signed in to Humble through its OWN login
window (the sign-in probe and the Keychain `humble-session` slot both healthy), then v0.15.2 was installed over it. The
94 build's boot sync and its first Refresh both logged `humble_action_open: the page redirected off its origin` (2 in
all), zero opens, zero posts, no keys, no message. A disconnect and a re-sign-in through the 94 build's own login window
cleared it at once (1 open, 0 redirects, 10 posts all status 200, 47 items).

So the jar the v0.13.0 login window filled was not the jar the 94 hidden action webview reads (or its cookies did not
survive the install). Every user upgrading from a build older than the action webview would see an empty Keys screen
until they re-sign in, with the Humble tile still reading connected. That raises the severity: the redirect must flip
the signed-in state (so the tile reads expired and offers Reconnect) rather than ending as a silent empty sync.

Also found: the redirect log line carries no host (item 1 above), and the Keys screen gave the operator no hint.

## Closed by 94-37 (2026-12-08)

Fixed by 94-33 (the probe measures the sync's own path and latches an unusable session as expired and pushes it; the
redirect line names its landed host) and 94-35 (the Keys screen's expired warning with Reconnect). Live item 6 of
`.planning/phases/94-humble-bundle-and-shortcuts/94-HUMAN-UAT.md` scored `pass`, `branch (a)`, `jar premise: met`, on
launch 1 of the signed 0.15.3 re-run build installed over the signed v0.13.0 base: 2 redirect lines each ending
`(landed host: auth.humblebundle.com)` with nothing after the host, `[signInProbe] humble verdict=latched`, the expired
notice and the Keys screen's `Your Humble Bundle sign-in expired` with Reconnect (no silent empty list); after Reconnect,
sign-in and one Refresh, `denied=0 expired=0`, 10 posts all status 200 and the keys listed. Captures (in
`/tmp/gamelib-gate-94-2026-12-07T16:39:25Z`, never committed): `gamelib-launch-1.log`, `r6-gamelib.log`,
`r7-gamelib.log`, `keychain-1.log`, `notes.log`. Open follow-up from the same run: the global toast is to be removed
(`2026-12-08-remove-the-humble-session-expired-toast-rely-on-the-per-screen-banners.md`).

---
created: 2026-12-13T12:00:00.000Z
title: "A failed GOG mirror-writer thread spawn silently drops frames with no resend"
area: gog
files:
  - src-tauri/crates/gamelib-gog/src/mirror.rs:327-336 (the spawn-failure arm of push)
severity: minor
platform: any
ready: code
---

## Problem

IN-04 of `92-REVIEW.md`. When `std::thread::Builder::spawn` fails in `mirror.rs`, `push` clears `frames`, sets
`full_pending = false` and releases the registrant, so the frame just queued and any earlier ones are lost. The comment says
"the next write tries again", but that write carries only its own delta, so the sidecar mirror stays wrong until some other
full frame arrives. Setting `full_pending = true` alone would not help: the next `push` would return early at
`Some(_) if q.full_pending` before it tries to spawn, so the fix needs both changes.

## Solution

The review's fix: on spawn failure keep `full_pending = true` and let `push` fall through to the spawn when `!q.running`, so the
next call retries the thread and the resulting full frame repairs the mirror. Add a test that forces the spawn to fail once
and asserts the next push delivers a full frame.

From 92-REVIEW.md, deferred by 92-35.

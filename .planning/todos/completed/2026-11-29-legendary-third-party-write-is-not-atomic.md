---
created: 2026-11-29T22:00:00.000Z
title: "The third-party-installed.json write truncates then writes, so a crash leaves an empty file"
area: legendary
files:
  - src/backend/storeManagers/legendary/thirdParty.ts (writeFile)
  - src-tauri/crates/gamelib-legendary/src/disk/third_party.rs (write_list uses std::fs::write, copied as recorded)
severity: minor
platform: any
ready: code
status: "RESOLVED 2026-12-09 by 91.1-18: `third_party::write_list` writes through the store crate's atomic writer (temp file beside the list, renamed over it), so a crash leaves the old list or the new one. Named delta: `third-party-write-is-not-atomic` in golden/flows/deltas.json and golden/library/deltas.json."
resolves_phase: "91.1"
---

## Problem

Found by 91-12 while porting `thirdParty.ts`. `writeFile` (and `std::fs::write`) truncates the file and then writes it,
so a crash or power loss in between leaves an empty file. The next read logs it as corrupt and treats the list as
empty, and the next add starts a list of one. The file is small, so the window is tiny, but it is the only file this
crate writes under legendary's config directory.

## Solution

Not part of the port. Write to a temp file in the same directory and rename it over the list (the store crate has the
atomic writer).

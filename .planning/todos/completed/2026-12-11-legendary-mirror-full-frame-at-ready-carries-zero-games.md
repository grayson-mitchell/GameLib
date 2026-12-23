---
created: 2026-12-11T08:20:00.000Z
title: "The legendary library mirror's full frame at sidecar READY carries games=0, so the Epic library may depend on a live refresh"
area: legendary
files:
  - src-tauri/crates/gamelib-legendary/src/mirror.rs:408 (the full-frame log), :478 (resend_full), the full_frame builder
  - src-tauri/crates/gamelib-legendary/src/library.rs:516 (where state.library is filled)
  - src-tauri/src/legendary_dispatch.rs:661 (resend_full on READY)
severity: medium
platform: any
ready: live-gate
---

## Problem

Seen in the 91.2-26 live gate (2026-12-11). Every launch of v0.15.4 and v0.15.5 logs exactly one
`legendary library mirror: full frame sent rev=2 games=0` at boot, before the library loads. D-53's row (exactly one full frame
after READY) holds, and on v0.15.5 the Library did show Epic titles after the boot refresh (`Game list updated, got 20 games &
DLCs`). But `games` is `state.library`, which only a refresh fills, while `store_cache/legendary_library.json` holds 20 entries
on disk. On v0.15.4 the boot refresh was skipped (Epic offline) and the Library showed no Epic titles at all.

## Check

Whether an offline boot (or any boot where the refresh is skipped or fails) shows the cached Epic titles. If it does not, load
the cached library into the mirror's state before the READY frame. Write a test either way.

## Checked (2026-12-24, debug/epic-at-boot, `2af14f14d3`); live check owed

The mirror is deleted. The renderer reads the `legendary_library` store, and tests show an offline, failed, signed-out or unstartable
refresh keeps the cached titles. Close this when a boot with the network off still lists the Epic titles.

Read in the code, not tested: if legendary's metadata folder were missing while signed in, a refresh would replace the cached list with an
empty one.

## Resolution (2026-12-24): live check passed

Dev build of `9d0e5487b4`, offline boot at 10:32:52: every connectivity probe failed, the log says `Epic is Offline right now, cannot
update game list!` then `got 20 games & DLCs`, and the operator saw the Epic games listed.

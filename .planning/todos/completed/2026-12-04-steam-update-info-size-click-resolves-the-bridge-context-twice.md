---
created: 2026-12-04T16:11:00.000Z
title: "Steam update-info size click resolves the bridge update context twice"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/update_info.rs (get_update_info_with)
  - src-tauri/crates/gamelib-steaminstall/src/estimate.rs (bridge_update_context)
severity: minor
platform: any
ready: code
---

## Problem

A `computeSize` click on a stale bridge game resolves the bridge context (bottle search, two ACF parses and the beta
key read) once inside the estimate and then again only to find the `steamapps` directory for the free-bytes probe.
The second read can also disagree with the first if the ACF changed in between.

The TypeScript `getSteamUpdateInfo` did the same (`update_estimate--info-compute-size-on-click`, recorded by the
90.1-07 oracle). 90.1-17 copied it (D-18).

## Fix

Have the estimate hand back the context it resolved (or take one), and read free bytes from that `steamapps_dir`. The
recording has no channel for either read, so the golden stays as it is; pin the single resolution with a unit test.

## Resolution 2026-12-08

Fixed in 90.4-03. `estimate_bridge_update_resolved` answers the `BridgeUpdateContext` the estimate resolved alongside the
estimate (`estimate_bridge_update_with` is now a thin wrapper over it), and `get_update_info_with` reads the free-bytes
probe's `steamapps` directory from that context instead of resolving the bridge install a second time. One resolution
per size click, so the probe cannot disagree with the estimate. Pinned by
`size_click_resolves_the_bridge_context_once_and_reads_free_space_from_it` in `golden_update_estimate.rs`, which removes
the bridge ACF as the estimate releases its lease (red before the change: `freeBytes` went missing). No golden changed,
because the second resolution read disk, not a port.

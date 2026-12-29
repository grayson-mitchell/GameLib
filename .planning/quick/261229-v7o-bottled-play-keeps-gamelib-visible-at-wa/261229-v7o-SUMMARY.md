---
phase: quick-261229-v7o
plan: 01
subsystem: steam
status: complete
completed: 2026-12-29
commits: [3fb4acaf25]
---

# A bottled Play keeps GameLib visible while it waits for Steam: summary

The raise loop hid GameLib after twelve misses (~18 s), which is when "Waiting for Steam" appears. It never hides now.
It looks for two minutes in all. Past the first 12 rounds a Play's loop also raises a bottled Steam window that is open,
and stops as soon as the game runs, the Play is stopped or a newer Play replaces it. The first-time Steam setup shares
the loop, so it no longer hides GameLib either.

## Deviations

- Planned and executed inline, without the planner and executor agents.
- The `hide_app` port and `rpc_app_hide` had no other caller and are removed.
- The golden `raise-misses-and-hides` is unchanged; its hide is a documented delta.

## Limits

- Raising a Steam window needs macOS to let GameLib count windows (Accessibility). Without it GameLib stays in front.
- A game with no known install path has no monitor, so its loop ends after the first 12 rounds.

## Verified

1855 `gamelib-steambridge` tests and 11 `steambridge_bottled` shell tests pass; clippy and `cargo fmt --check` are clean;
the three AppleScripts compile. Live check passed 2026-12-30 (XCOM): GameLib stayed
visible through "Waiting for Steam". Raising a Steam window was not exercised live.

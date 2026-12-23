---
created: 2026-12-11T00:00:00.000Z
title: "Steam route: two non-DRM reasons (FailedThisSession, Win64NoShim) still route to bottled Steam"
area: steam-launch
files:
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/bottled_no_widening.rs
severity: medium
platform: any
ready: code
---

## Problem

`route.rs` yields `Route::Bottle` for four reasons:

| Reason                | Meaning                                              | Justified by DRM? |
| --------------------- | ---------------------------------------------------- | ----------------- |
| `KnownBad`            | CEG (`drm-wrapped`) title, no user override to the bridge | yes, the permanent exception |
| `UserForcedBottle`    | the user chose the bottle for this title             | the user's choice, not a routing reason |
| `FailedThisSession`   | the bridge failed earlier this session               | no |
| `Win64NoShim`         | a 64-bit title with no shim present                  | no |

Only `KnownBad` (CEG) is DRM. The spike finding (`bridge-steam-drm.md`, "Routing") says only DRM justifies a route into
bottled Steam, that `does-not-run`, `win64-only` and `p2p-required` launch through the bridge with their one-time notice,
and that a new route into bottled Steam needs explicit justification. The standing rule (memory
`bottled-steam-is-narrow-fallback`) is that bottled Steam is a narrow fallback whose goal is elimination. Two reasons,
`FailedThisSession` and `Win64NoShim`, still send non-DRM titles there.

96.3 ported the bottled path to Rust and changed no route: the widening gate (`bottled_no_widening.rs`) pins the four
reasons exactly as the TypeScript build answered them. This todo records the open question RESEARCH raised (Open
Questions, item 5) and puts it to the operator.

## Decision owed

Whether to narrow `FailedThisSession` and `Win64NoShim`, and to what. Options to weigh:

- keep both (the bottle stays the safety net for a failed bridge launch and a missing Win64 shim);
- narrow `Win64NoShim` to a bridge launch with its one-time notice (it already carries a notice reason);
- narrow `FailedThisSession` to a retry through the bridge, or to a notice that offers the bottle.

## Decision (2026-12-12, 96.3 UAT test 3)

Narrow both, in a later phase (not a 96.3 gap):

- `Win64NoShim` → launch through the bridge with its one-time notice.
- `FailedThisSession` → a notice that offers the bottle (the user chooses), not an automatic reroute.

Bottled Steam then remains only for `KnownBad` (CEG) and `UserForcedBottle`.

## Fix

Narrowing either reason changes route answers, so it re-records the route goldens
(`crates/gamelib-steamlaunch/tests/fixtures/golden/route`, `golden_route`, `golden_install_route`) and changes
`bottled_no_widening.rs`, which names the four reasons and must change with the route. Do not edit one without the
other. Verify with the live gate on a Win64 title with no shim (96.4).

## Review cross-reference

This item is also 96.3-REVIEW.md IN-07 (info, round 1: the non-DRM reroutes ported and pinned by the widening gate).
The 96.3 review ledger defers IN-07 to this file (96.3 gap closure).

## Resolution (2026-12-24): already fixed in 97-04 (D-12)

Both narrowings landed in phase 97 (`d866e01757`, `586ba557b4`); this file was left in `pending/`.

- `Win64NoShim` answers `Route::Bridge` with its one-time notice.
- `FailedThisSession` answers `Route::Bridge`: Play retries the bridge. If the launch fails again, the setup dialog offers
  "Fall back to bottled Steam", so the user chooses.
- A new route to the bottle now comes only from `KnownBad` (CEG) and `UserForcedBottle`. A title whose files are already in the
  bottle also stays there (WR-08).

Re-run on 2026-12-24 at `8d15a868ca`: `bottled_no_widening` 30 passed, `golden_route` 8, `golden_install_route` 5, and the 23
route unit tests.

Not done: the live check on a Win64 title with no shim. No record of one was found in the phase 96.4 or 97 UAT and verification
files.

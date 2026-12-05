---
created: 2026-12-05T12:00:00.000Z
title: "Steam route verdict accepts an appId past u32 and still routes and asks for its Mac arch"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs (bridge_route_verdict, the numeric appId check)
severity: minor
platform: any
ready: code
---

## Problem

`NUMERIC_APP_ID = /^\d+$/` passes `4294967296`. A Windows-only metadata entry for it routes `bridge` / `pending-scan`, and even an unknown overflow id sends a `steamlib_mac_arch` call. Steam appIds are u32. The Rust route port keeps the TS check (D-18).

Source: 90.2-01 quirk 1; cases `route--bridge-route-u32-overflow-*`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Refuse a digit string that does not fit a u32 before any read, as the Play op already does for its launch URL (T-90.2-38). Re-record the `route--bridge-route-u32-overflow-*` cases.

## Resolution (2026-12-06)

Fixed in quick 261206-boy (fix commit `090ea35f7`, `route.rs` only). `bridge_route_verdict` now refuses an appId that
is not a u32 written in at most ten decimal digits as its first statement, answering the fail-closed `not-eligible`
verdict before any metadata, library-entry, `.bridge`, settings or known-fix read and before any `steamlib_mac_arch`
call. The native `getSteamBridgeRoute` channel, whose decoder admits any 1 to 10 digits, reaches the guard through
`bridge_route_reply`. The steamlaunch op's `bridge-route` arm was already refused at `ops::app_id`.

The shared check is `route::u32_app_id`, which uses the rule of the Play op's T-90.2-38 check. `ops::valid_app_id` and
`play::protocol_url` now call it (refactor commit `bc3a42f69`), so route.rs, ops.rs and play.rs have one u32 appId
parser between them. The single behavioural difference from play's old inline check is a zero-padded id of eleven or
more digits that fits a u32. It cannot reach `protocol_url`, because `play::play` is called only from `ops`, after
`ops::app_id` has refused anything over ten digits.

On re-recording: the recorder `steamLaunchRoute.oracle.test.ts` was deleted in 90.2-25, and
`steamLaunchPortComplete.test.ts` gates it as deleted. The two recordings are therefore kept as the TypeScript wrote
them, and `route/deltas.json` (the route family's first) records the difference. The replay (`golden_route.rs`,
`expected_case`) derives the expected step from the recording: the answer is the recorded answer of
`route--bridge-route-read-rejects-signed`, and the recorded `steamlib_mac_arch` call is dropped. A new test,
`bridge_route_refuses_a_u32_overflow_app_id_before_any_read`, proves through the World's read recorder that no read is
made. Its live control is `route--row7-covered-miss-falls-to-pending-scan`, which does read.

TS: no change. The TS route verdict was deleted in 90.2-25. `NUMERIC_APP_ID` is still live at other TS sites
(bottledSteam, uninstallBottle, bridgeConfig, launchTarget, importScan, helperProcess), and none of them is the route
verdict.

Evidence (run on macOS). Before the fix (test commit `51253e0da`), `golden_route` failed with
`test result: FAILED. 4 passed; 3 failed`: `bridge_route_refuses_a_u32_overflow_app_id_before_any_read`,
`bridge_route_every_read_does_what_the_typescript_did` and `every_route_case_does_what_the_typescript_did`. Both
overflow cases made the unrecorded `steamlib_mac_arch` call, and windows-only also answered `bridge`. After:
`golden_route` is 7 passed, 0 failed, with `golden route: compared 105 floor 105` and
`golden route bridge-route: compared 53 floor 53`. The whole crate is 127 passed, 0 failed across 14 test binaries (124
before). Pinned clippy (1.99.1) names nothing in `gamelib-steamlaunch`, and `cargo fmt --check` is clean.

Not done here: the digit-only predicate's other callers keep their recorded behaviour. Those are bottle eligibility,
uninstall, update, enrich and the shell decoders. The enrich overflow stays in its own pending todo,
`2026-12-05-steam-enrich-fetches-an-app-id-past-u32`.

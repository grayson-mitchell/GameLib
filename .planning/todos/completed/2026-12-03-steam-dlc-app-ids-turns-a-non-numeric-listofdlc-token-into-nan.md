---
created: 2026-12-03T09:31:00.000Z
title: "Steam dlcAppIds turns a non-numeric listofdlc token into NaN instead of dropping it"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/select.rs (dlc_app_ids)
  - src/backend/storeManagers/steam/depot/select.ts (dlcAppIds)
severity: minor
platform: any
ready: code
---

## Problem

`dlcAppIds` splits `extended.listofdlc` on commas and maps each non-empty token through `Number()`. A token that is not
a number (`"10,abc"`) becomes `NaN`, which the golden records as `null`. A blank-but-not-empty token (`"20, ,30"`)
becomes `0`. Downstream, `collectBranchDepotList` looks the id up as `"NaN"` (or `"0"`) in the fetched DLC infos, finds
nothing and marks the branch depot list incomplete, so an update keeps every depot it could have retired.

Recorded by the 90.1-01 oracle (`plan_select--dlc-app-ids-non-numeric-token`) and copied as recorded by 90.1-09
(D-18): the Rust `dlc_app_ids` returns `f64` values through `js::string_to_number`, `NaN` included.

## Fix

Keep only digit-only tokens (after trimming) as `u32` app ids, in the Rust, and re-record the case. An incomplete list
fails safe (nothing is retired), so this is polish, not a data-loss risk.

## Resolution 2026-12-21: fixed in 90.5-01

Re-checked first (D-06): `dlc_app_ids` still mapped each token through `js::string_to_number`. It now returns
`Vec<u32>`: each comma-split token is trimmed and kept only when it is all ASCII digits and parses as `u32`; blank,
non-numeric, signed, fractional and oversized tokens are dropped. Fixed where the value is made, so all three callers
(`opt_in.rs`, `plan.rs` `fetch_dlc_infos`, `select.rs` `collect_branch_depot_list`) take `u32` ids and no longer filter or
format `f64`. Unit tests `dlc_app_ids_drops_a_non_numeric_token` and `dlc_app_ids_drops_a_token_past_u32` pin it. The
golden case `plan_select--dlc-app-ids-non-numeric-token` was hand re-recorded (`[10,null]` becomes `[10]`) with a
`deltas.json` line.

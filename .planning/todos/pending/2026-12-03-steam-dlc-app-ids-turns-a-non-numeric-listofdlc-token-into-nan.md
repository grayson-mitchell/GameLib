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

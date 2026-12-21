---
created: 2026-12-03T12:30:00.000Z
title: "Steam Verify reads the running app before it checks the appId"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/validate.rs (validate)
severity: minor
platform: any
ready: code
---

## Problem

`validateRegisteredSteamGame` calls `steampoll_read_running_app_id` first and only rejects a non-numeric appId when
it builds the `steam://validate` URL at the end (`validate--invalid-app-id`). Nothing unsafe is built from the appId
(the helper refuses it before any spawn), but an invalid id costs a registry read and the order differs from every other
op, which checks the id first. update_native has the same order (90.1-07).

Recorded by the 90.1-08 oracle and copied as recorded by 90.1-13 (D-18).

## Fix

Check the appId first in `validate` and answer the same error, then re-record the case.

## Resolution 2026-12-21: fixed in 90.5-01

Re-checked first (D-06): `validate` still read the running game before the numeric check, which sat only in the
helper-unavailable fallback. `crate::delete::is_numeric_app_id` is now the first thing `validate` does and answers
`Invalid Steam appId <id>` before any op; the fallback's own copy of the check was dead after that and was removed. Golden
`validate--invalid-app-id` was hand re-recorded (its one `steampoll_read_running_app_id` call dropped, result unchanged)
with a `validate/deltas.json` line. `update_native` has the same order and is outside this plan (its own todo, if filed).

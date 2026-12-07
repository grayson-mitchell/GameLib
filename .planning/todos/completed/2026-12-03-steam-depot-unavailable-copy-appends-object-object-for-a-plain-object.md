---
created: 2026-12-03T09:57:00.000Z
title: "Steam install error: a plain object with an eresult classifies as depot-unavailable but appends ([object Object]) to the copy"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/errors.rs (classify_depot_error, the depot branches; Thrown::text)
  - src/backend/storeManagers/steam/depotErrors.ts (classifyDepotError and errorText: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

The two depot branches (depotBlocked, depotUnavailable) append the error text in brackets after the copy. For a value
that is not an `Error` (a plain object carrying `eresult`), `errorText` is `String(err)`, so the user sees
"... isn't available to download right now. ([object Object])". The classification itself is right; only the appended
detail is noise. Every live producer throws an `Error` (the Rust map builds one per failure), so nothing hits it
today.

Recorded by the 90.1-06 oracle (`errors--classify-depot-unavailable-plain-object`) and copied as recorded by 90.1-11
(D-18).

## If it ever matters

Append the detail only when there is a real message (an `Error` message or a string), and change the golden in a
separate, recorded step.

## Resolution 2026-12-07

Fixed in 90.3-06 (todo 17). The depot branch of `classify_depot_error` appends ` ({text})` only when the thrown value carries a real message (an `Error` with a non-empty message, or a non-empty string); a plain object, a non-string value and `undefined` keep the rendered copy alone. `Thrown::text()` is untouched, since signature matching uses it. `errors--classify-depot-unavailable-plain-object` is re-recorded with a `deltas.json` line.

---
created: 2026-12-05T12:00:00.000Z
title: "Steam metadata enrich fetches and applies an appId past u32"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/enrich.rs (the NUMERIC_APP_ID check, the in-flight map keyed by string)
severity: minor
platform: any
ready: code
status: "FIXED 2026-12-06. enrich.rs fetch gate now uses route::u32_app_id; the case is re-recorded as enrich--fetch-appid-outside-u32-refused-no-call (a refused fetch: no store call, no write)."
---

## Problem

`NUMERIC_APP_ID` admits `4294967296`, so it is fetched and applied (route quirk 1 on the enrich path). The Rust keys in-flight appIds by string to keep it (90.2-09, D-18).

Source: 90.2-04 quirk 14; case `enrich--fetch-appid-outside-u32-still-fetches`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Refuse a digit string past u32 with the route's fix (`2026-12-05-steam-route-accepts-an-app-id-past-u32.md`); re-record the case.

---
created: 2026-12-24T00:00:00.000Z
title: "The Steam bridge stubs Workshop (SteamUGC) queries, so bridged games show no Workshop content"
area: steambridge
severity: medium
platform: macos
ready: code
files:
  - meta/gen_vtables.ts (SUGC_QUERY_COMPLETED and STUB_FAILED_CALL_RESULTS, the SendQueryUGCRequest entries for UGC 016, 017 and 020)
  - meta/sdk/isteamugc020.manifest.json
  - src-tauri/crates/gamelib-steambridge/src/shim_tables.rs
---

## Problem

Seen in the All Will Fall (2706020) live check of quick 261223-vkt, 2026-12-24 05:38. The game asks Steam for Workshop items and the
shim answers from stubs. `gamelib.log` shows `STUBCALL STEAMUGC_INTERFACE_VERSION020` for `CreateQueryUserUGCRequest`,
`SendQueryUGCRequest`, `CreateQueryAllUGCRequest` and `SetRankedByTrendDays`; `Player.log` shows `We have fetched 0 items` and
`Fetched top content of 0`. The game runs normally otherwise. Any bridged game that uses these calls gets the same answer.

Not checked: whether the same query returns items for this game on Windows, and subscribe, download and upload.

## Fix direction

Forward the read-only query path first (create, configure, send, read results, release), including the
`SteamUGCQueryCompleted_t` call result, which today completes at once as a failure so games do not wait forever. Keep that
behaviour for whatever stays stubbed. Subscribed items, downloads and their install paths are a second step: the paths come from Mac
Steam and need mapping into the bottle. Uploads change the user's Steam account content, so decide on those separately.

## Closed 2026-12-30 (quick 261230-tdo)

The first step is built in `7bf926468d`: the read-only query path of UGC 016, 017 and 020 goes to Mac Steam. Never run against real Steam. Subscribe, downloads, install paths and uploads stay stubbed and need a new todo if wanted. Live check: `2026-12-30-live-checks-of-batch-261230-tdo.md`.

---
created: 2026-12-05T12:00:00.000Z
title: "Steam metadata enrich flips the syncing indicator on and off when the store answers nothing"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/enrich.rs (the syncing emit)
severity: minor
platform: any
ready: code
---

## Problem

noData, an error and a rejection all flip the indicator on and off; six concurrent fetches flip it once. A brief spinner for nothing. The Rust keeps it (D-18).

Source: 90.2-04 quirk 19; cases `enrich--fetch-no-data-writes-nothing`, `enrich--fetch-store-error-settles`, `enrich--fetch-invoke-rejects-releases-slot`, `enrich--fetch-six-appids-sixth-waits-for-slot`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Raise the indicator only when a fetch will write; re-record the cases.

## Resolution 2026-12-08: closed in 90.4-06, no code (option-a, ruled 2026-12-08)

The operator ruled option-a on 2026-12-08: keep the indicator as it is. The syncing indicator means "metadata network work in flight", and whether the store will answer with data is unknowable until it answers, so "raise it only when a fetch will write" cannot be built as worded: raised after the answer it would show only for the merge-and-write instant. Fetches for complete entries are already skipped (TS `memberReads.ts` and, since 90.4-04, the Rust op), so the brief spinner is left only for a fetch that really went to the network. Same shape as the 90.3-04 precedent (todos closed with no code change). The alternative (option-b, a roughly 300 ms show delay) was offered and not chosen; `enrich.rs` and the `enrich--*` goldens are unchanged.

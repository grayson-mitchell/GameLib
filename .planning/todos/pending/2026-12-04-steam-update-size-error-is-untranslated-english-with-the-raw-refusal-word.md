---
created: 2026-12-04T16:10:00.000Z
title: "Steam update size error is untranslated English with the raw sign-in refusal word inside it"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/estimate.rs (estimate_bridge_update_with)
  - src-tauri/crates/gamelib-steaminstall/src/update_info.rs (get_update_info_with, sizeError)
severity: minor
platform: any
ready: code
---

## Problem

When the signed-in acquire is refused, the update estimate answers `{ error: 'Steam sign-in unavailable
(not-signed-in)' }`, and the update-info read hands that string to the renderer as `sizeError`. It is fixed English
with no i18n key, and it carries the session policy's internal refusal word (`not-signed-in`, `client-not-ready`, ...)
verbatim. The timeout copy (`Update size estimate timed out after 60 s`) is untranslated the same way.

The TypeScript `estimateBridgeUpdate` did the same (`update_estimate--estimate-sign-in-unavailable`,
`update_estimate--info-compute-size-error`, recorded by the 90.1-07 oracle). 90.1-17 copied it (D-18).

## Fix

Render both through `ctx.catalog` with `gamelib:steam.update.*` keys, mapping each refusal word to a user sentence
(sign in, Steam not ready) rather than printing it. Add the keys to the en catalogue, re-record the two golden cases
and compare the keys in `golden_update_estimate.rs` the way `golden_install_flow.rs` compares a keyed copy.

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

## Resolution 2026-12-06: fixed in 90.3-02

The update size error is keyed copy. The 60 s timeout renders `gamelib:steam.update.estimateTimedOut` (param `seconds`);
a refused sign-in lease renders `gamelib:steam.update.estimateSignIn` for `not-signed-in`, `token-absent`,
`token-unreadable` and `logon-rejected`, and `gamelib:steam.update.estimateNotReady` for every other word. The refusal
word is logged and never shown. `golden_update_estimate` compares the rendered default of the recorded key; the three
goldens are amended with `deltas.json` lines. The catalogue entries land in 90.3-08 (the inline defaults work until
then). `No bridge install found` and `The install manifest could not be read` are left as they were. Fix commit
`60063f6ea`.

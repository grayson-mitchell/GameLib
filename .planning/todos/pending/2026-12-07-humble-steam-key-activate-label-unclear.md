---
created: 2026-12-07T00:00:00.000Z
title: "A Steam key's one-click Activate reveals the key and redeems it into Steam, and the label does not say so"
area: humble
files:
  - src/frontend/screens/Humble/Keys/components/HumbleKeyRow/index.tsx:554 (the Activate label)
severity: minor
platform: any
ready: code
---

## Problem

Found in the 94-32 live gate (item 2). On a Humble Steam key, with Steam signed in, the row's button reads
"Activate" (`HumbleKeyRow/index.tsx:554`, `gamelib:humbleKeys.activate`). Pressing it reveals the key on Humble
(irreversible) AND redeems it into the operator's Steam account in one step: no key is shown, no Mark as redeemed or
Undo is offered. The operator expected a key view first.

## Wanted

The label (or a line under it, or the confirm dialog's text) should say what the one click does: reveal on Humble and
add the game to the signed-in Steam account, which cannot be undone.


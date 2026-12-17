---
created: 2026-12-18T00:00:00.000Z
title: "GameLib counts Steam as signed in when there is no stored refresh token"
area: steam
severity: medium
platform: macos
ready: code
---

## Problem

Log: `logged in but no stored refresh token - cannot reconnect`. The update confirm then says to sign in to see the update size, while the rest of the app shows Steam as signed in.

Seen in the phase 97.3 live gate: `.planning/phases/97.3-steam-bridge-cutover-ts-deletion-and-live-gate/97.3-UAT.md`, Notes and Close-out.

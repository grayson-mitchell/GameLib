---
created: 2026-12-27
title: Nothing times out a renderer invoke any more, so its timeout branches never run
area: shell
severity: minor
platform: any
ready: human
files:
  - src-tauri/src/relay_commands.rs
  - src/frontend/screens/Game/GamePage/actions/rowAction.ts
  - src/frontend/screens/Game/GamePage/actions/useInstallLocationActions.ts
  - src/frontend/screens/Game/GamePage/actions/shortcutsToggle.ts
  - src/frontend/screens/Game/GamePage/actions/useSteamShortcut.ts
  - src/frontend/screens/Game/GamePage/components/RunsForMeToggle.tsx
---

## Problem

Found by plan 100-20. The 60 s bound on an invoke went away with the Node sidecar. `sidecar_invoke` awaits its native handler
with no bound, and nothing in `src-tauri/` produces `sidecar invoke timed out: <channel>`. So `isInvokeTimeout` is
never true in the running app, and only tests reach the branches behind it: Move… (CR-02), the shortcut switch, Show in
Steam and Runs for me. A handler that never answers leaves its row busy until the page is reopened.

## Decide

Either delete `isInvokeTimeout` and its branches, or bound invokes again in Rust (long-running channels excepted). If
the bound comes back, also reword the `runRowAction` hand-off log line, which speaks of "the game".

## Resolution

Closed 2026-12-30 by quick 261230-sgv (`8d2abedb9e`). The user chose to delete `isInvokeTimeout` and its branches, not to bound
invokes again. Accepted: a handler that never answers still leaves its row busy until the page is reopened.

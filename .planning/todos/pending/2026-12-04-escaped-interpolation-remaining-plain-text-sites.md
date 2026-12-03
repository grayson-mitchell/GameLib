---
created: 2026-12-03T17:23:54.000Z
title: "Escaped i18n interpolation on plain-text surfaces, the sites quick 261204-7je left: the TS sidecar (gameEngineDialogs.ts first), the Steam poll notifications and the wine-change question"
area: launch
files:
  - src/backend/storeManagers/steam/gameEngineDialogs.ts (showEngineDialog sends escaped {{title}}/{{reason}} to notify plus a MESSAGE frame)
  - src-tauri/src/steampoll_dispatch.rs (render_notify_text renders through the escaping catalog call into show_notification)
  - src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs (continue_with_found_wine sends {{selectedWine}}/{{foundWine}} through the escaping call into dialogs::ask)
severity: medium
platform: any
ready: code
---

## Problem

The rule, from quick 261204-7je (`completed/2026-12-04-escaped-interpolation-reaches-plain-text-notices.md`): text bound
for a plain-text surface (an OS notification, a `MESSAGE` frame) takes the unescaped call; `ERROR`-frame text stays
escaped, because MessageBoxModal's `decodeHTML` decodes it. 7je applied it to the engine's notices and refusal dialogs
and to Add to Steam. These sites still send escaped values to a plain-text surface, so a title like Baldur's Gate 3 can
show as `Baldur&#39;s Gate 3`.

The known TS instance. `src/backend/storeManagers/steam/gameEngineDialogs.ts` `showEngineDialog` sends five texts to
`notify` plus a `MESSAGE` frame, through the backend i18next, which escapes (its init sets no `interpolation` option):

- `steam.engine.downloadFailed` with `{{reason}}`;
- `restoreFailed`, `sharedBottle` and `markerNewer` with `{{title}}`;
- `drmSwitchRefused` with `{{title}}` and `{{reason}}`.

Two of those keys (`downloadFailed`, `restoreFailed`) are ones the Rust `step.rs` now renders unescaped.

The TS census, measured 2026-12-04 on `9f6f7f061`: 152 `i18next.t(` calls in 31 non-test files under `src/backend`
(`grep -rl 'i18next\.t(' src/backend`, excluding `__tests__` and `.test.`). 20 of those files call `notify(` or
`showDialogBoxModalAuto(`. 7 non-test occurrences of `escapeValue` exist, in `humble/expirationAlerts.ts` (5) and the
gog and nile `setup.ts` (1 each). The 7je planner's own count was 37 files, 32 of them notifying, by a method not
recorded; the call total agreed. Renderer-side `t()` is out of scope: the renderer's init sets `escapeValue: false`.

Rust sites outside 7je's scope:

- `src-tauri/src/steampoll_dispatch.rs` `render_notify_text` sends the escaping call to an OS notification. These are
  game-name poll notifications. Check the steampoll goldens for escaped text, and give a changed slice a `deltas.json`
  entry.
- `gamelib-launch/src/prepare/check_wine.rs` `continue_with_found_wine` sends `{{selectedWine}}` and `{{foundWine}}`
  through the escaping call into `dialogs::ask`. That surface was not traced.

`ERROR`-frame sites that correctly stay escaped, listed so nobody re-audits them: gamelib-launch
`prepare/wine_begin.rs` and gamelib-wine `winetricks/install.rs`.

Found by the planner's census during quick 261204-7je, not seen live.

## Solution

Apply the rule per surface:

- TS: pass `interpolation: { escapeValue: false }` on a plain-text call.
- Rust: `t_unescaped`.
- Add an apostrophe-or-slash title case to each affected test.
- A changed golden slice gets a `deltas.json` entry.

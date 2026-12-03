---
created: 2026-12-03T15:48:48.000Z
title: "Escaped i18n interpolation reaches plain-text surfaces: OS notifications and in-app MESSAGE dialogs can show &#39; and &#x2F;"
area: launch
files:
  - src-tauri/crates/gamelib-engine/src/launch/deadline.rs (the notDetected body interpolates {{title}} through the escaping t)
  - src-tauri/crates/gamelib-engine/src/launch/step.rs (dialog() and its callers: reason, detail, engine, title params)
  - src-tauri/crates/gamelib-engine/src/launch/dialogs.rs (show_engine_dialog: ui.notify plus a MESSAGE frame; show_engine_notice: ui.notify only)
  - src-tauri/crates/gamelib-shortcuts/src/steam/mod.rs (show_error sends t_unescaped text in an ERROR frame)
  - src/frontend/components/UI/DialogHandler/components/MessageBoxModal/index.tsx (decodeHTML runs in the ERROR branch only)
severity: medium
platform: any
ready: code
---

## Problem

gamelib-i18n's `t` escapes interpolated values (`& < > " ' /`). That is i18next's default, kept for parity. Only
`MessageBoxModal`'s ERROR branch decodes the entities back (`decodeHTML`). `ui.notify` (OS notifications) and
`MessageBoxModal`'s non-ERROR branch show text as given, so an interpolated value holding `'` or `/` shows as an entity.
Example: a game title like Baldur's Gate 3 shows as `Baldur&#39;s Gate 3`.

The paths:

- `deadline.rs` notDetected body (`{{title}}`, the game title) → `show_engine_notice` → `ui.notify`.
- `step.rs` `dialog()` (the `reason` / `detail` / `engine` / `title` params) → `show_engine_dialog` → `ui.notify` plus an
  in-app `MESSAGE` frame.

The converse: `gamelib-shortcuts` `steam/mod.rs` `show_error` sends `t_unescaped` text (the game title and the raw error)
in an ERROR frame, so `decodeHTML` can rewrite `&`-sequences in it (`&region=` shows as `®ion=`), as the TS did.

Not yet audited: TS sidecar i18next calls that feed notifications or non-ERROR frames.

Found by reading the code during quick 261204-5ky (which closed
`completed/2026-11-27-error-handler-legendary-modal-html-escapes-the-error-text.md` as not a defect on the ERROR surface).
Not seen live.

## Solution

Decide per surface. Text bound for a plain-text surface (`ui.notify`, a `MESSAGE` frame) should use the unescaped call.
ERROR-frame text should stay escaped while `decodeHTML` decodes (see the guard comment in
`gamelib-launch/src/runner/error_handler.rs` and `MessageBoxModal/__tests__/errorFrameDecode.test.tsx`), which makes the
shortcuts `show_error` the one to switch the other way.

Add a case with an apostrophe or slash in a title to the affected Rust tests. Re-record any golden that holds the escaped
text, with a `deltas.json` entry per changed slice.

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

## Resolution (2026-12-04)

Fixed in quick 261204-7je: engine commit `454225fba`, Add to Steam commit `9f6f7f061`. Escaping is now decided per
surface, as the Solution said.

Per surface:

- An OS notification and a `MESSAGE` frame take `t_unescaped`: `deadline.rs` `fire_notice` (the notDetected title and
  body), `step.rs` `Step::dialog` (every refusal: its body goes to `ui.notify` and a `MESSAGE` frame), and the shortcuts
  `notify_frontend` (the four Add/Remove to Steam notifications).
- The `ERROR` frame takes the escaping call: the shortcuts `show_error`, the same pair quick 261204-5ky pinned for the
  legendary modal.
- Why each is safe. MessageBoxModal's `MESSAGE` branch returns `props.message` as a React text node, so a raw value
  cannot inject markup. Windows toasts (tauri-winrt-notification 0.7.3) XML-escape their own text, which is why the
  escaped text showed as `&#39;` there. MessageBoxModal decodes `ERROR` frames, so escaped text there shows as written,
  `&`-sequences included.

What pins it:

- New Rust tests, all with the title `Baldur's Gate 3 / Director's Cut`: deadline.rs
  `a_deadline_notice_shows_a_title_with_an_apostrophe_and_a_slash_as_written`, step.rs
  `a_refusal_dialog_shows_a_title_with_an_apostrophe_and_a_slash_as_written` and
  `a_refusal_reason_holding_markup_characters_reaches_the_dialog_as_written` (all three red against the escaping call),
  the dialogs.rs pass-through pin `a_dialog_and_a_notice_pass_their_text_through_unchanged`, and steam/mod.rs
  `the_error_dialog_text_is_escaped_for_the_renderer_to_decode` and `a_notification_is_plain_text` (both red before the
  flip).
- `src/frontend/components/UI/DialogHandler/components/MessageBoxModal/__tests__/messageFramePlainText.test.tsx`: raw
  `'` and `/` show as written, an escaped entity shows literally, markup stays text. It went red when the `MESSAGE`
  branch was mutated to decode.
- golden_steam's `escaping-per-surface` entry in `golden/steam/deltas.json`: the replay decodes the port's dialog,
  checks each escapable character is escaped exactly once, and asserts which add goldens changed (7 on unix, 6 on
  Windows, where `add-only-0-and-ac`'s only escapable characters, its path separators, are `\`). Every notification,
  add-title-unicode-quotes' included, compares as recorded.
- gamelib-i18n's docs on `t` (the `ERROR`-frame call) and `t_unescaped` (the plain-text call).

Where the todo was not exact:

- `dialogs.rs` made no interpolating call. Its surfaces take rendered text, and `notify_engine_fallback`'s toasts take no
  params. It got the contract in its docs, the unescaped call (output identical) and a pass-through pin.
- The shortcuts file's four notifications also sent the escaped title to `ui.notify`. The todo did not name them; they
  were fixed under its own rule.
- "Re-record any golden": no engine golden holds an escapable interpolated value (the launch goldens hold no entity at
  all), so none changed. The steam goldens cannot be re-recorded (the TS oracle was deleted in 94-24), so the named delta
  is the record.

Not done here:

- The TS sidecar sites (`gameEngineDialogs.ts` first), the Steam poll notifications and the wine-change question:
  `.planning/todos/pending/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md`.
- Linux notification servers that parse body markup, now that bodies carry raw text:
  `.planning/todos/pending/2026-12-04-linux-notification-body-may-be-parsed-as-markup.md`.

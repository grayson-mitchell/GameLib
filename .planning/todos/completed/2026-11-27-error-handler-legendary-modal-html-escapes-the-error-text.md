---
created: 2026-11-27T16:30:00.000Z
title: "errorHandler's legendary error modal shows the error HTML-escaped (&#x2F; for every slash)"
area: launch
files:
  - src/backend/utils.ts:245 (the box.error.legendary.generic call interpolates { error, newline })
  - src/backend/sidecar/bootstrap.ts (the i18next init sets no interpolation.escapeValue)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/error_handler/expected/error-handler-legendary-legendary-py-with-markup/result.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.2-05 `error_handler` golden (D-20: kept as recorded, not fixed there).
`errorHandler` sends the legendary generic modal with the raw error interpolated through i18next. The sidecar's
i18next init leaves `interpolation.escapeValue` at its default (true), so the modal message carries HTML entities
where the error held a slash, quote, angle bracket or ampersand: `legendary/cli.py` reads `legendary&#x2F;cli.py`.
The renderer shows plain text, so the user sees the entities. Every traceback path is affected.

## Solution

Not part of the port. The Rust port replays the golden as it is (the `interpolation-escaping` delta records the rule).
After that, decide whether the call should pass `interpolation: { escapeValue: false }` (the renderer escapes on
display), in one deliberate change recorded in `deltas.json`.

## Resolution (2026-12-04)

Closed in quick 261204-5ky as not a defect on this surface (test commit `d9aaa13aa`). The escaping `t` stays.

The path. The only live producer is the Rust `src-tauri/crates/gamelib-launch/src/runner/error_handler.rs`: the TS
`errorHandler` left `src/backend/utils.ts` in 88.2-24, and `src/backend/__tests__/launchPortComplete.test.ts` checks that
it stays gone. From there the message goes `show_error_modal` → `ui.show_dialog(.., "ERROR", "")` → the
`engine_dispatch.rs` `showDialog` frame → `DialogHandler` → `MessageBoxModal`, ERROR branch → `decodeHTML` (a detached
`<textarea>`'s innerHTML, read back through `.value`) → React text nodes.

The jsdom probe the planner ran. The golden's escaped message shows as `legendary/cli.py raised <KeyError 'a&b'>
"quoted"`. Unescaped input `?a=1&region=us&copy=2 a&amp;b` would show as `?a=1®ion=us©=2 a&b`: legacy entity names
decode without a semicolon. `</textarea><img onerror=...>` creates no element, so there is no XSS on either setting.
gamelib-i18n's `escape()` covers exactly `& < > " ' /`, so escaping then decoding is exact: the user already sees the raw
error, and switching to `t_unescaped` would change nothing for a normal traceback but would let `decodeHTML` rewrite an
error holding `&amp;` or a query string.

What pins the decision. A guard comment at the `box.error.legendary.generic` call names the escape/decode pair.
`src/frontend/components/UI/DialogHandler/components/MessageBoxModal/__tests__/errorFrameDecode.test.tsx` renders the
Rust golden's 21 legendary generic ERROR frames (read from `tests/fixtures/golden/error_handler/`) and sees each raw
error with no entity left; it also pins escaped entity-like text verbatim and markup as text, and it went red (3 of 3)
when `decodeHTML` was mutated to stop decoding. The `*-with-markup` goldens are unchanged: `golden_error_handler` still
prints `compared 108 floor 108`. No golden, `deltas.json` or `MANIFEST.json` changed, and the `interpolation-escaping`
delta stays accurate as written.

Where this todo was not exact. Its Problem says the renderer shows plain text, so the user sees the entities: the
renderer decodes ERROR frames first. Its Solution says the renderer escapes on display: it decodes on display, then React
escapes the decoded text as a text node. The `utils.ts:245` file reference is stale.

Where the bug really happens: escaped interpolation reaching plain-text surfaces (OS notifications and in-app MESSAGE
dialogs, which do not decode). That is tracked in `.planning/todos/pending/2026-12-04-escaped-interpolation-reaches-plain-text-notices.md`.

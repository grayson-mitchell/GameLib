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

## Resolution (2026-12-04)

Fixed in quick 261204-bjt: commits `e17388f30` (TS, `gameEngineDialogs.ts`), `41d642b30` (TS, the rest of the census)
and `4c74ff121` (Rust). The rule is applied per surface, as the Solution said: a plain-text surface (an OS notification,
a `MESSAGE` frame, a native message box) or a value text takes the unescaped call; an `ERROR` frame keeps the escaping
default, because MessageBoxModal's `decodeHTML` decodes it.

Per surface:

- TS, 25 calls now pass `interpolation: { escapeValue: false }`:
  - `steam/gameEngineDialogs.ts` (5, `e17388f30`): `downloadFailed`, `restoreFailed`, `sharedBottle`, `markerNewer`,
    `drmSwitchRefused`, all to `showEngineDialog` (notify plus a `MESSAGE` frame);
  - `steam/gameLaunch.ts` (10): `steam.bridge.drm.detail` (notify plus a `MESSAGE` frame) and nine `showEngineDialog`
    bodies (`crossoverRequired.drm`/`.bottled`, `downloadFailed`, `overrideUnavailable`, `selectionRejected`,
    `restoreFailed`, `sharedBottle`, `markerNewer`, `didntStart.body`);
  - `steam/gameInstall.ts` (1), `steam/gameLaunchOverlay.ts` (1, the outer `steam.overlay.toast.body`, whose `{{step}}`
    is a translated sentence holding `'`), `steam/updateLaunchPrompt.ts` (5: three notify bodies, two native
    showMessageBox messages) and `steam/updateBridge.ts` (3).
  - Value texts render unescaped too. `gameInstall.ts` `ensureBuiltInEngineForInstall`'s `downloadFailed` was escaped,
    then escaped again by `downloadmanager/utils.ts`'s `box.error.install.failed` `{{error}}` and decoded once, so a `/`
    in the reason showed as `&#x2F;`; now the ERROR frame's own call escapes it exactly once. `updateBridge.ts`'s three
    errors reach only the unattended log line and the update result (the one `update()` caller discards `error`).
  - Stay escaped (ERROR frames): `downloadmanager/utils.ts` `box.error.install.failed`,
    `sidecar/installFlowRegistration.ts` `box.error.moving`, `legendary/launchFailure.ts` `box.error.launch.epic.*` (3).
- Rust (`4c74ff121`): `src-tauri/src/steampoll_dispatch.rs` `render_notify_text` (the Steam poll notifications) and the
  replay CLI's `ReplayHost::render`, which models it, render with `t_unescaped`. `gamelib-launch` `check_wine.rs`
  `continue_with_found_wine` renders all four texts with `t_unescaped`; its surface, traced, is a native rfd box
  (`dialogs::ask` -> the shell's `ShellDialogs` -> `dialogs::rpc_dialog_message`).

The census, as measured at `d824a0ace`:

- 152 `i18next.t(` calls in 31 non-test files under `src/backend`, plus two spellings this todo's count missed: a bare
  `t(` imported from i18next (6 files) and quitHandler's injected `deps.t` (no params).
- 41 calls carry an options object (37 `i18next.t`, 4 bare `t`): 25 plain or value (switched here), 6 already unescaped
  (`humble/expirationAlerts.ts` 4, `nile/setup.ts` 1, `gog/setup.ts` 1), 5 `ERROR` frame (stay escaped) and 5 inert (no
  value can hold an escapable character: a count, `\n`, a defaultValue or `ns` only).
- The todo's figures were right for `i18next.t(`; they missed the bare `t(`.

What pins it:

- `src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts`: the four `prepareDrmBottleForCrossover`
  refusals through the real i18next over the en catalog, title `Baldur's Gate 3 / Director's Cut` (RED 4 before the
  change, each body holding `Baldur&#39;s Gate 3 &#x2F; Director&#39;s Cut`).
- `src/backend/__tests__/plainTextInterpolationCensus.test.ts`: 40 classified calls in 14 files (30 plain, 5 escaped, 5
  inert; `gog/setup.ts` left out because batch neighbour 261204-bjw edits it) plus every file under
  `storeManagers/steam/` (RED 5 before the switch; adding the option to `box.error.moving` failed exactly its escaped
  check).
- `steampoll_dispatch.rs` `a_poll_notification_shows_a_title_with_an_apostrophe_and_a_slash_as_written` and
  `utils_pieces.rs` `the_wine_change_question_shows_wine_names_as_written` (wine names `Wine-GE's 8.0 / x64` and
  `Proton's 9.0 / AT&T <beta>`), each RED 1 against the escaping call.
- 7je's `messageFramePlainText.test.tsx` (the `MESSAGE` branch renders raw values as text), still green.

Goldens: none changed.

- The steampoll streams' notify values (`Test Game`, app ids, `Mac Steam`, `Steam bridge`, `Windows Steam (CrossOver)`)
  hold no escapable character, so all 29 replay equal to `expected-ts` before and after.
- The check_wine wine names (`Wine-Game-8.0`, `Wine-Alt-7.0`, `Wine-Default-9.0`) hold none;
  `every_golden_check_wine_case_replays` passes unchanged.
- So no `deltas.json` or `divergences.json` entry was made. `frozen_parity` itself is red on this Windows machine before
  and after (its `env_clear` leaves the CLI no `TEMP`), so the comparison was run directly with only `SystemRoot`,
  `TEMP` and `TMP` set: `2026-12-04-steampoll-frozen-parity-red-on-windows-without-temp.md`.

Where the todo was not exact:

- The census missed two call spellings (the bare `t(` and `deps.t`).
- `check_wine`'s surface is a native message box, not an in-app frame.
- The steampoll ledger is `divergences.json` (`DV-80-nn`), not a `deltas.json`.

Not done here:

- `.planning/todos/pending/2026-12-04-steampoll-frozen-parity-red-on-windows-without-temp.md` (minor/windows/code).
- `.planning/todos/pending/2026-12-04-rfd-gtk-message-text-is-a-printf-format.md` (medium/any/code): rfd 0.16's GTK3
  backend uses the native box's message as a printf format, untouched by HTML escaping.
- `.planning/todos/pending/2026-12-04-linux-notification-body-may-be-parsed-as-markup.md` gained an update: sidecar and
  poll notification bodies are raw now too.

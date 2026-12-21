---
created: 2026-12-06T09:30:00.000Z
title: "A direct launch that exits early should offer one prompt that starts Steam and turns off Launch without Steam"
area: steam
files:
  - src/frontend/state/SteamRequestNotice.ts
  - src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
severity: minor
platform: any
ready: code
found_by: "90.2-39 live gate item 4, operator feedback 2026-12-06"
---

## Problem

With "Launch without Steam" on, WazHack (264160) uses the Steam API, starts, exits after about 5.6 s and GameLib shows a
notice: "WazHack closed right after starting without Steam, so it probably needs the Steam app. If Launch without Steam
is on for this game, turn it off in its settings: Run > Launch without Steam." GameLib then starts Steam and the game
runs normally. The operator's words: "Note this UX is a bit knaff... if does fail I would think there should be a
prompt asking if you want to launch steam AND remove the setting".

## Decisions (discussed 2026-12-06)

Found while discussing it: GameLib does not start Steam. WazHack's own Steam API restart check relaunched it through
Steam. `report_early_exit` (`direct.rs`) pushes the notice when the first process exits, before the early follow
(`FollowKind::Early`, `watch.rs`, 90 s start window) knows what came next. The Stellaris `dowser` hand-off (3.3 s) gets
the same wrong needs-Steam notice today.

- **Split by what the early follow finds:**
  - (a) The game comes back claimed by Steam (Steam relaunched it): offer only **Turn off Launch without Steam**, plus
    decline. No relaunch: Steam is already running the game.
  - (b) Nothing comes back: offer **Play with Steam**, which turns the setting off for this game and relaunches it with
    `steam://rungameid/{appId}`, plus decline. It never relaunches without the click.
  - (c) A launcher or other non-Steam successor: no prompt.
- **Surface: a modal dialog**, not a toast with a button. The operator chose this over the notice stack.
- **Scope: this game only.** The setting exists only per game today, and the dialog offers no global choice.
- **Timing:** the decision moves from exit time to the follow's result. For (b), do not hold the dialog for the full
  90 s window: show it once no successor appears within a short grace period. If a successor shows up later, close
  the dialog or switch it to (a).

## Fix (original)

On a direct-launch early exit that is judged needs-Steam, show one prompt (not a notice that points at a setting) with a
single action that starts Steam, relaunches the game and turns off Launch without Steam for that game, and a way to
decline. Needs a UX decision (wording, whether to relaunch automatically, whether the setting is per game or global)
before code. Do not show it when a launcher hand-off was running (see
`2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md`).

## Resolution 2026-12-21: fixed in 90.5-10, 90.5-12, 90.5-11 and 90.5-13

- **90.5-10:** the offer-play kind and its in-follow timing. D-10: a declared launcher's offer is held for the follow
  window, so case (c) (a launcher or other non-Steam successor) gets no prompt.
- **90.5-12:** the claim and takeover kinds. Case (a) (Steam relaunches the game, claimed by Steam) offers only Turn
  off, case (b) (nothing comes back) offers Play with Steam, and the retract kind closes a dialog a later successor
  makes stale.
- **90.5-11:** the early-exit dialog itself, with the Play with Steam and Turn off variants. D-09: Turn off only closes
  the dialog after switching the setting off for this game; Play with Steam turns it off and relaunches through
  `steam://rungameid/{appId}` only on the click.
- **90.5-13:** the dev preview (`__gamelibNotices.steam('direct-launch-exit-offer-play')`) drives the dialog through
  the real handler; a test pins D-08, that the three dialog kinds never reach the toast (Mac-native games only;
  bridge games keep `direct-launch-needs-steam`'s toast); and the phase gate ran green.

**Not done here:** the live check of WazHack (264160) and Stellaris on this Mac against a real Steam client
(VALIDATION's manual row) is owed to verify-work.

## Amended 2026-12-21 (D-12, 90.5-17 to 90.5-19)

Case (a) is no longer a dialog: when Steam takes the launch over, GameLib turns Launch without Steam off for that game
itself and shows a notice with Undo. Case (b)'s dialog (the offer to play) now brings GameLib to the front when it
appears. D-09 (the Turn off variant that only closed) is superseded and its dialog kind is gone. The live check is UAT
items 3 and 4 of `90.5-UAT.md`.

## Amended 2026-12-21 (G-90.5-5, 90.5-20)

Case (b) no longer reads "nothing came back" as a failed launch on its own. When Steam attached to the process
GameLib started (Steam's game log, a tracked-process line with no launch command naming that pid), the launch worked
and no offer is made; an exit before any attach, or an attach of another process, still offers. The pid and exit code
are logged at exit. Known limit, which stays: a game that never talks to the Steam API and is quit inside 15 s still
gets the offer, and the two at-once paths (no follow host, a follow that does not start) offer without reading Steam's
log. The live check is UAT item 5 of `90.5-UAT.md`.

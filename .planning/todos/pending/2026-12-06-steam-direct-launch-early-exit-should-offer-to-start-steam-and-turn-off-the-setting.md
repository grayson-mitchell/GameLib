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
ready: human
found_by: "90.2-39 live gate item 4, operator feedback 2026-12-06"
---

## Problem

With "Launch without Steam" on, WazHack (264160) uses the Steam API, starts, exits after about 5.6 s and GameLib shows a
notice: "WazHack closed right after starting without Steam, so it probably needs the Steam app. If Launch without Steam
is on for this game, turn it off in its settings: Run > Launch without Steam." GameLib then starts Steam and the game
runs normally. The operator's words: "Note this UX is a bit knaff... if does fail I would think there should be a
prompt asking if you want to launch steam AND remove the setting".

## Fix

On a direct-launch early exit that is judged needs-Steam, show one prompt (not a notice that points at a setting) with a
single action that starts Steam, relaunches the game and turns off Launch without Steam for that game, and a way to
decline. Needs a UX decision (wording, whether to relaunch automatically, whether the setting is per game or global)
before code. Do not show it when a launcher hand-off was running (see
`2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md`).

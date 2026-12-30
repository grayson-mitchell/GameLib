---
phase: quick-261230-vqa
plan: 01
subsystem: steam-launch
tags: [steam, launch, settings, bridge]
status: complete
provides:
  - "gamelib_steamlaunch::user_args: reads, checks and encodes the per-game launcherArgs"
  - "HeadOptions::user_args; bottled::launch::play takes the user's arguments"
commits: 1
metrics:
  completed: 2026-12-30
---

# Quick 261230-vqa: per-game launch arguments for Steam games Summary

The "Launch arguments" field now works for Steam games (`f761092832`). The words come last, after Steam's own arguments and a known fix's.

| Route | How they travel |
| --- | --- |
| Steam app | `steam://run/<id>//<encoded>/`; the same URL as before when the field is empty |
| Steam restart before Play (adoption) | the same link |
| Launch without Steam (Mac, Windows, Linux, Proton) | appended in `start_direct` |
| Bridge (normal, DRM mode, without Steam) | `HeadOptions::user_args`, appended in the head's fire step |
| Bottled Steam | after `-applaunch <id>` |

## Decisions

- User, 2026-12-30: a launch through the Steam app sends the arguments; the field is not hidden.
- They are kept when a known fix names another exe. Steam's own are dropped there, because they were written for the replaced exe.
- On macOS a link with arguments is opened in front (no `open -g`), so a question from Steam does not open behind GameLib.
- Text that does not split refuses the Play with a notification, as the other stores refuse it. Logs carry only a count.

## Deviations

Planned and executed inline by the orchestrator, without the planner and executor agents: the code was already read for the decision.

## Verification

- `cargo test -p gamelib-steamlaunch -p gamelib-steambridge`: 2338 passed, 0 failed. `cargo check -p gamelib-shell --tests`, clippy on both
  crates and `cargo fmt --check` clean.
- LauncherArgs jest suite 13 passed; Meta i18n and catalog tests 257 passed; `pnpm codecheck` clean.
- Not run live: `2026-12-30-live-check-of-launch-arguments-for-steam-games.md`.

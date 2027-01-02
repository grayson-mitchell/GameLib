---
phase: quick-270102-idd
plan: 01
type: execute
wave: 1
depends_on: []
autonomous: true
requirements: [QUICK-270102-idd]
files_modified:
  - src/frontend/screens/Settings/components/LauncherArgs.tsx
  - src/frontend/screens/Settings/components/__tests__/LauncherArgs.test.tsx
  - public/locales/en/gamelib.json
---

# Quick 270102-idd: say that Steam may ask about the arguments of a game started without Steam

Todo: `2027-01-01-steam-asks-about-arguments-of-a-game-started-without-steam`.

The question is Steam's and GameLib cannot answer it. Giving the game its app id, so that it does not call Steam, is ruled out by
D-04 of 261229-vij (DRM boundary). Of the todo's two options this takes the first, which works on every system and is seen before
the game is started.

1. Under the launch arguments, show a note when the game is a Steam game, Launch without Steam is on, there are arguments and the
   verdict warns (the rule of the switch's own warning, `describeLaunchWithoutSteamControl`).
2. Ask for the verdict only when the other three hold.

Verify: jest on `src/frontend/screens/Settings`, `pnpm codecheck`, eslint and `npx prettier --check` on the three files.

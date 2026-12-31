---
created: 2026-12-07T00:00:00.000Z
title: "Game page shows a bare 'Cannot get game info' when the install-info fetch fails (e.g. SSL cert error)"
area: ui
files:
  - src/frontend/screens/Game/GamePage/index.tsx (getInstallInfo .then, ~line 310)
  - src/backend/gamedetails/dispatch.ts (getInstallInfo catch returns null, logs under Legendary/Gog prefix)
  - src/backend/storeManagers/nile/library.ts (getInstallInfo, `nile install --info`)
severity: minor
platform: any
ready: code
---

## Problem

When the install-info fetch fails, the game page replaces itself with an error screen reading
"Error: Cannot get game info" and a Reset option. Reset then left the app on a blank window
(`failed to fetch dynamically imported module`), but that part was the dev server dying during the
pull, not this bug.

Seen 2026-12-06 on an Amazon game: the PC clock was behind, so Amazon's CDN certificate
(`pg.distribution.games.a2z.com`, notBefore 2026-12-06 11:30 UTC) was "not yet valid" and
`nile install --info` failed with `CERTIFICATE_VERIFY_FAILED`. The real cause was only in
`logs/runners/nile.log`. Resyncing the clock fixed it.

Three things make it ungraceful:

1. `dispatch.ts` `getInstallInfo` catches every backend error and returns `null`, so the cause is
   dropped before it reaches the renderer. The page then throws a generic `Cannot get game info`.
2. The catch logs under `LogPrefix.Legendary` or `LogPrefix.Gog` for every runner, including
   Amazon, so `gamelib.log` points at the wrong store.
3. The page shows the page-level error screen, hiding the game page that had already rendered from
   cache.

## Suggested fix

- Return a typed failure (or the error message) from the handler instead of `null`, and log under
  the runner's own prefix.
- On the page, keep the game page visible and show a scoped, retryable notice in the install area
  ("Couldn't load install details. Check your connection and system clock. Retry"), naming a
  clock/SSL cause when the error is a certificate one.
- Keep the page-level error screen for genuine render failures only.

## Closed 2026-12-31

- The page stays, with a Retry where the install details are needed: quick 261227-hqh.
- The log line carries the store's own prefix: phase 98-11.
- A refused certificate is named, with the date and time as the thing to check, for Epic, GOG and Amazon: quick 261231-dm2. Its
  SUMMARY lists the cases that still show the general text.

Owed: the look in the running app, row I11 of `.planning/LIVE-CHECKS.md`.

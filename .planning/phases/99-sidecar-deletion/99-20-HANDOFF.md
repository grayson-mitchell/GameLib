# 99-20 handover: the Mac sitting is done, Windows is next, then Linux

Written 2026-12-25 on the Mac. Delete this file when `99-20-SUMMARY.md` is written.

## Where the phase is

23 of 27 plans are complete. 99-20 is open: Sitting M is answered in `99-UAT.md` except the five "Update to 0.16.1" items (13 to
17), which wait for 99-22. All of Sitting W (19 to 52, of which 49 and 51 are already skipped) and all of Sitting L are pending.
0.16.0 is an unpublished draft, tag `v0.16.0` on `29a32b57d6`. Publishing is asked in 99-21, not before.

## How to go on

- Run `/gsd-execute-phase 99`. It finds 99-20 without a summary. Do 99-20 in the main session, with the user, and do not start an
  executor for it. Do not repeat Sitting M.
- Read "How this gate runs" at the top of `99-UAT.md`, then start at item 19. Skip the "Update to 0.16.1" items.
- Install 0.15.6 first. Before the first start of 0.16.0, with GameLib closed, copy the data folder (`%APPDATA%\GameLib`; Linux
  `~/.config/GameLib`) into a private folder outside the repository. It can hold sign-in data: never commit it.
- The files are on the two draft releases, which only a signed-in owner sees. Never publish, edit or upload to a release.
- Copy `gamelib.log` after each close: the next start renames it and the one after that drops it.
- After pulling, nothing has to be built for the sitting. Before the next build on that machine, delete `src-tauri/binaries/`,
  `build/main/` and `build/node-dist/`, then run `pnpm install`.
- Write results into `99-UAT.md` and commit them. A push needs the user's yes each time.

## How the user wants it

One step at a time, in plain words, with a recommendation. Never ask them to type "quit": say "then reply done". Never reveal or
redeem a Humble key. Move or uninstall only games they name as disposable. Nothing is fixed during a sitting.

## For the triage in 99-21

- Item 6: a paused GOG download went on by itself at the first start of 0.16.0, because 0.15.6 does not store a pause.
  Recommended: accept. Expect the same in item 24.
- Item 4: the Humble sign-in over the upgrade is not proven, the session had run out before it. Item 22 can still show it on Windows.
- `2026-12-25-no-file-picker-after-a-store-sign-in-on-macos.md` (major, macOS): recommended for 0.16.1.
- `2026-12-25-gog-token-kept-past-its-expiry-every-second-hour.md` (medium, any system): recommended for 0.16.1. On Windows and
  Linux look for `Failed to set gog presence` with 401 if GameLib is open for more than an hour.
- `2026-12-24-humble-sign-in-page-403-and-expired-tile-has-no-logout.md` (minor).

## Stays on the Mac

The gate folder outside the repository, with the 0.15.6 and 0.16.0 images and the data copy, is needed there for 99-22 and is
deleted at its end.

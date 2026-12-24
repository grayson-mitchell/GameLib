# 99-20 handover: all three sittings are done, the new draft waits for its Linux re-check

Brought up to date 2026-12-25 on Linux. Delete this file when `99-20-SUMMARY.md` is written. **Read this first section; where the
older text below disagrees (Linux "next", "start at item 58"), this section is right.**

## Now (Linux, 2026-12-25)

- Sitting L is answered in `99-UAT.md`, item 88 (tests) included, except 91 to 95 (update to 0.16.1, for 99-22).
- Both release-blocking Linux faults are fixed (quick `261225-lu0`) and pushed. The draft and tag `v0.16.0` were replaced with the
  user's yes: commit `ea01647234`, build 51730933565, checked (`99-RELEASE.md`, "second draft"). Not published.
- The Linux re-check on that draft is **done**: 58 (Epic), 68, 71, 73, 75, 76, 78, 83 to 86 pass; 82 needs a game that ships the EOS SDK.
- The first GOG sign-in on a new profile is **fixed in code** (quick `261225-ras`, `b1a1969e68`) and pushed; its todo stays open for the
  live checks below. Epic and Amazon need no change: legendary and nile make their own folders (measured on Linux only).
- The **third draft** is built and checked: commit `d89a33d213`, build 51753097060 (`99-RELEASE.md`, "third draft"). Not published. On this
  machine its AppImage is in `GameLib-gate-99/dl-0.16.0-c`. For any later push, move the untracked leftover `src/backend/` aside and put it back
  after: the pre-push prettier check fails on it. The user has not been asked whether it may be deleted.
- The first GOG sign-in on the third draft **passes on Linux** (99-UAT item 58). The earlier `gog_store` is kept in
  `GameLib-gate-99/gog_store-moved-aside-20261225`; it holds sign-in data, ask the user before deleting it.
- The user wants "human required" said aloud (`spd-say -w "human required"`) whenever they are needed.
- The first GOG sign-in on the third draft **passes on the Mac** too (99-UAT item 1). The third draft is installed there and the original
  `gog_store` is back. The gate folder keeps the folder made by the test (`gog_store-from-draft3-test`, sign-in data; delete it with
  the rest at the end of 99-22) and the old app as an archive.
- The first GOG sign-in on the third draft **passes on Windows** too (2026-12-25): the third-draft setup (sha256 matches `99-RELEASE.md`)
  installed over the second draft, and with `gog_store` moved aside the sign-in passed and the library showed. With the user's yes the old
  `gog_store` (2 installed games) is back in place; the one made by the test is in `C:\Users\grays\GameLib-gate-99\gog_store-third-draft-20261225`
  (sign-in data; delete it with the rest at the end of 99-22). The log is `GameLib-gate-99\logs\third-draft-gog-signin-gamelib.log`. The
  console windows are still there; the user chose to ship 0.16.0 with them and fix them in 0.16.1. New minor todo:
  `anonymous-steam-cm-connect-fails-on-an-expired-certificate`.
- **Next step:** the third-draft check is done on all three machines; write `99-20-SUMMARY.md`, then 99-21.
- In `99-20-SUMMARY.md`: a todo must keep the skipped Linux items 64, 87 and 90 (72 and 74 are in the
  2026-11-27 real-title todo).
- On this machine: 0.15.6 data copy in `data-0.15.6`, the user's own
  earlier data in `data-GameLib-original` and `data-pre-0.15.6-original` (**do not delete; ask the user whether to restore them**).
  Test entries `Adom test` and `clock test` are still in GameLib; remove them without deleting files.

## Where the phase is

23 of 27 plans are complete. 99-20 is open: Sittings M and W are answered in `99-UAT.md` except their "Update to 0.16.1" items
(13 to 17 and 53 to 57), which wait for 99-22. All of Sitting L (58 onward) is pending. 0.16.0 is an unpublished draft, tag
`v0.16.0` on `d89a33d213`. Publishing is asked in 99-21, not before.

## How to go on

- Run `/gsd-execute-phase 99`. It finds 99-20 without a summary. Do 99-20 in the main session, with the user, and do not start an
  executor for it. Do not repeat Sitting M or W.
- Read "How this gate runs" at the top of `99-UAT.md`, then start at item 58. Skip the "Update to 0.16.1" items.
- Install 0.15.6 first. Before the first start of 0.16.0, with GameLib closed, copy `~/.config/GameLib` (or under
  `$XDG_CONFIG_HOME`) into a private folder outside the repository. It can hold sign-in data: never commit it.
- The files are on the two draft releases, which only a signed-in owner sees (`gh release download v0.15.6 -p '<pattern>'`).
  Never publish, edit or upload to a release.
- Copy `gamelib.log` after each close: the next start renames it and the one after that drops it.
- Before the next build on that machine, delete `src-tauri/binaries/`, `build/main/` and `build/node-dist/`, then run
  `pnpm install`. Watch the disk: on Windows `src-tauri/target` had grown to 104 GB and filled C: during the test build.
- Write results into `99-UAT.md` and commit them. A push needs the user's yes each time.
- Many item texts appear in both the W and the L section, so an edit of a `result: pending` line must be anchored on the item's
  own `source:` line and the following `### N.` heading.

## How the user wants it

One step at a time, in plain words, with a recommendation. Never ask them to type "quit": say "then reply done". Never reveal or
redeem a Humble key. Move or uninstall only games they name as disposable. Nothing is fixed during a sitting. Claude can do the
mechanical parts itself (read logs and stores, hold a file lock, end a process by PID) rather than asking the user to.

## For the triage in 99-21

From the Mac:

- Item 6: a paused GOG download went on by itself at the first start of 0.16.0, because 0.15.6 does not store a pause.
  Recommended: accept. Windows item 24 showed the same, and that a pause made on 0.16.0 is kept over a restart.
- Item 4: the Humble sign-in over the upgrade was not proven on the Mac; Windows item 22 proved it (`humble:healthy`).
- `2026-12-25-no-file-picker-after-a-store-sign-in-on-macos.md` (major, macOS): recommended for 0.16.1.
- `2026-12-25-gog-token-kept-past-its-expiry-every-second-hour.md` (medium, any): recommended for 0.16.1. Seen on Windows too.
- `2026-12-24-humble-sign-in-page-403-and-expired-tile-has-no-logout.md` (minor).

From Windows (every must-pass item passed; these are the issues and findings, each a todo of 2026-12-25):

- `steam-game-end-not-seen-on-windows` (major): GameLib stays on Playing after any Steam game ends, no play time. Items 33, 43.
  Recommended for 0.16.1.
- `humble-sync-times-out-at-page-4-on-windows` (major): Humble Keys empty on Windows, sync fails at page 4. Item 42. Not new in
  0.16.0 (0.15.6 the same). Recommended for 0.16.1 if it reproduces.
- `store-helpers-flash-console-windows-on-windows` (medium): a console window per helper run, at every start and Refresh.
  Items 19 to 21. Not new in 0.16.0. Recommended for 0.16.1: the operator found it very ugly, and the fix looks small
  (`hide_window` in gamelib-proc's spec).
- `game-page-replaced-by-cannot-get-game-info-while-a-game-runs` (medium), item 29.
- `verify-and-repair-ends-without-any-feedback` (medium), item 46.
- `pausing-or-removing-a-download-does-not-start-the-next` (medium), items 24, 25.
- `resumed-gog-download-listed-finished-with-nothing-installed` (medium), item 47.
- `steam-uninstall-on-windows-leaves-the-client-listing-it` (medium), item 43.
- Minor: `steam-launch-under-the-wrong-account-fails-silently`, `gog-shortcut-uses-an-exe-without-an-icon-on-windows` (item 36),
  `humble-banner-shows-data-from-ago-without-a-time`, `language-list-shows-letter-codes-instead-of-flags-on-windows`,
  `epic-runner-log-not-written-since-0-16-0`, `windows-test-harness-faults-in-jest-and-steampoll` (item 52).
- Extended, not new: `2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md` now keeps only the four skipped items
  (40, 44, 48, 50); `2026-12-23-tell-the-user-about-a-leftover-folder-from-an-interrupted-move.md` has the item 37 sighting.
- Item 20: the setup asked "Uninstall before installing" or "Do not uninstall" over 0.15.6; the default kept all data. Not filed.
- The untracked `2026-12-07-game-page-install-info-failure-shows-generic-error.md` on the Windows machine is not committed and
  not this session's; merge it with the item 29 todo at triage.

## Stays on the machines

The gate folders outside the repository are needed for 99-22 and are deleted at its end: on the Mac (0.15.6 and 0.16.0 images,
data copy) and on Windows `C:\Users\grays\GameLib-gate-99` (both setup files, the 0.15.6 data copy, logs, test logs). Windows also
has `D:\gamelib-target` (about 90 GB, the Rust test build of item 52), which can be deleted at any time.

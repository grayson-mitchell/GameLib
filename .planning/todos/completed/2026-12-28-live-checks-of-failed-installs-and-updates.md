---
created: 2026-12-28
title: "Live checks: failed Epic, GOG and Amazon installs and updates (quick 261228-8i2)"
area: downloads
severity: medium
platform: any
ready: live-gate
files:
  - src-tauri/crates/gamelib-legendary/src/game/install.rs
  - src-tauri/crates/gamelib-gog/src/game/install.rs
  - src-tauri/crates/gamelib-nile/src/game/install.rs
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

Quick 261228-8i2 made a failed install or update end as failed. It is tested over stand-in helpers only: no real helper has filled a
real disk, and no real Amazon update has run with the folder GameLib now passes.

## Checks

None of it blocks the merge; the code paths are covered by tests over stand-in helpers, but no real helper has filled a real
disk. Start the app with `pnpm tauri:dev`.

**Every system: a small disk that fills up during the download.** The helpers check the free space before they start, so begin
with enough and take it away while the download runs.

1. Make a disk of about 4 GB. macOS: `hdiutil create -size 4g -fs APFS -volname Small ~/small.dmg`, then open it. Windows:
   Disk Management, Create VHD, fixed size, then initialise and format it. Linux: `fallocate -l 4G ~/small.img`,
   `mkfs.ext4 ~/small.img`, and mount it with `-o loop`.
2. Install a game of 1 to 2 GB onto it from each of Epic, GOG and Amazon, one after the other. When the progress shows about a
   third, copy a big file onto the disk until it is full.
3. Expect: the notification says that the installation failed because the disk is full; the game is shown as not installed;
   the files are still in its folder. Free the space and press Install again: it ends as installed. Then run Verify: it finds
   nothing wrong.
   For Amazon, free as much as the whole game needs, not only what is missing: nile asks for the full size again before it
   starts, and says that there is not enough space otherwise. It then keeps the files that are already right.

**macOS**

- The three installs above. For Epic also a game with a native Mac build.
- Amazon Verify on a good game: "All files verified". Change one byte of a large game file, Verify again: "Repaired 1 damaged
  file", and the version shown on the game page is the one from before.
- A Steam game in a bottle with a depot that this account cannot read: Verify says that only part of the game could be checked.
  If no such game is at hand, say so and leave it to the tests.

**Windows** (the operator's Windows computer)

- The Epic and Amazon installs above. No uninstaller and no permission prompt appears at any moment after the failure.
- Amazon: the game's setup programs do not run after a failed download, and do run after the retry.

**Linux**

- The GOG install above with a game that has a native Linux version, and one with a Windows version.
- Do not test a GOG update of a native Linux game with the network cut: that is the separate open todo
  `2026-12-28-gog-linux-update-deletes-the-game-when-gog-answers-an-error.md`.

**Updates, on any one system, when a game has one on offer** (GOG and Epic can install an older build; for Amazon take what is
on offer)

- Fill the disk during the update. Expect: "Update failed: the disk is full", the game keeps its old version, and the update is
  still offered. Free the space and update again: it works, and the game starts.
- Amazon, with the game installed in a folder of your own choice (not `~/Games/nile`): after the update the new files are in that
  folder, the game page still shows it, and no folder of the game appears under `~/Games/nile`.
- Change a settings file of the Amazon game before its update: the update ends as finished.
- Epic, after the failed update: free too little space and update again, so that it stops for space once more. Then run Verify:
  it reads all files again (its progress counts up) and repairs what is damaged.

**Cancel, pause and quit, on any one system, for each store**

- Cancel, pause and resume an install; quit GameLib in the middle of one and start it again. Everything is as before: no
  failure is reported and the download carries on.

## Results

**2026-12-31, macOS, GOG (Racine, Windows build, a 2 GB test disk filled by a script during the download)**

- Install with a full disk: passed. The notification named the full disk, the game was not recorded as installed, its files stayed.
- Install again with space free (1.0.3), then Verify: passed, nothing wrong found.
- Update 1.0.3 to 1.0.7 with a full disk: the notification named the full disk, the game stayed on 1.0.3 and the update stayed on offer.
  `data.win` was left half-written, the known follow-up of 261228-8i2.
- Found: with the auto-update on, the failed update was started again about every 10 seconds until there was space. Fixed in quick
  261231-f25; live check passed: 1.0.4 to 1.0.7 left nothing on offer.
- Update again with space free: ended as finished on 1.0.7. Verify: passed, nothing wrong found. The updated game started.
- Live check of 261231-f25, first try: does not count. The update check found no update, because the change from 1.0.7 to 1.0.3 had
  recorded the etag of 1.0.7. Fixed in ac62e998de.
- Live check of 261231-f25 and ac62e998de (1.0.4 to 1.0.7, full disk): passed. One message, still on 1.0.4 with the update on offer, and
  the log says "already attempted this session"; nothing started again. Verify after a failed update repaired the half-written file.
- A manual update after that: finished on 1.0.7, Verify found nothing wrong.
- Found: the finished update stayed on offer ("1.0.7 available"), and a launch asked to update, when the update ran the game's setup.
  Fixed in 55fb5b7d22; its live check is still owed.

**2026-12-31, macOS, Epic (Our Free World Demo, Windows build, the same test disk)**

- Install with a full disk: passed. legendary ended with "Finished installation process" after its write errors, and GameLib still called it
  a failure: one message that named the full disk, not recorded as installed, nothing started again.
- Install again with space free: installed, Verify found nothing wrong, the game started.
- Pause, resume, quit and cancel of an install (SOMA, native Mac build, on the main drive): passed. No failure was reported, the
  download carried on by itself after the restart, and the cancel removed the files and legendary's resume file. Each resume started the
  big file in progress again, which is legendary's own limit: `2026-12-31-epic-and-gog-resume-starts-a-part-downloaded-file-again.md`.

**2026-12-31, macOS, Amazon (Squirrel with a Gun, 3.6 GB, a 7 GB test disk filled the same way)**

- Install with a full disk: passed. nile printed only "Checksum error", and GameLib still named the full disk; not recorded as
  installed, the part-downloaded file stayed, nothing started again.
- Install again with space free: carried on at 20 %. Pause at 40 % and resume: carried on at 41 %. Quit at 58 % and start again: carried
  on by itself at 59 % and ended as installed. Verify: every file matched.
- Verify after one byte of a 24 MB file was changed: passed. "Repaired 1 damaged file", the version stayed, the file is identical to the
  original again, and the game started.

Steam, a game that Verify can check only in part: left to the tests. DLC the account does not own is left out of the plan before any depot
is asked for, so it does not trigger the message; only a depot that Steam blocks (eresult 40) does, and no log on this Mac has one.

**2026-12-31, macOS, GOG again (Racine): pause, quit and cancel of an install**

- Pause and resume, quit and start again, cancel with delete: no failure was reported, the download carried on by itself, and the cancel
  removed the files. A resume starts at 0 %, which is gogdl's own limit (the todo above).
- One install that was quit late ended as installed 3 seconds after the restart, with no progress line. That fits files that were all
  written before the quit, but its log is gone and it was not verified. So the quit was repeated: closed at 71.9 %, the next start kept the
  finished files (409073323 of 709430235 bytes left to write), ran to 100 % and Verify said "All files look good". Passed.

**2026-12-31, macOS, Amazon: cancel of an install (Squirrel with a Gun)**

- Cancelled with delete, 19 seconds in: no failure was reported, the game shows as not installed, nile has no record of it and the test disk is empty. Passed.

Still open: a failed Epic update and any Amazon update (no game has one on offer), a full disk with a native Mac Epic game, and all of
Windows and Linux.

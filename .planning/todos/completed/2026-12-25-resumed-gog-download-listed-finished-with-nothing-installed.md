---
created: 2026-12-25
title: A resumed GOG download was listed as finished 3 s later with nothing installed, and the next install ran the redistributables again
area: downloads
severity: medium
platform: any
ready: live-gate
files: []
---

## Problem

99-20 Sitting W, item 47, Empire Earth Gold Edition (GOG 1207658777) on 0.16.0:

```
11:29:55 [DownloadManager]: Installation of 1207658777 paused!
11:35:53 [Gog]: Installing 1207658777: … gogdl download …
11:35:56 [DownloadManager]: 1207658777 added to download manager finished.
11:36:07 [DownloadManager]: Empire Earth Gold Edition  was added to the download queue.
11:36:07 [Gog]: Updating GOG redistributables
```

The resume ended within 3 s and was recorded in the finished list although no game was installed; the operator's next install
re-ran "Galaxy Common Redistributables" before it downloaded. The second run finished properly (11:52:58).

## Next

Read the per-game `install.log` of 11:35:53 for gogdl's exit, and check how a gogdl run that ends without installing is
classified (it must not land in `finished` as done). The redistributable step should be skipped when it ran a few minutes ago.

## Status after quick 261227-hqe (2026-12-27)

The code defect is fixed: a gogdl run that reports a failed write is a failed download, also with exit code 0. Not proven: that this is
what happened at 11:35:53 on 2026-12-25. Needed to close: the install log of game 1207658777 from the Windows machine.

## Status 2026-12-29: no code left, one log to read

- **Second redistributables run: explained and fixed** (`a31f419a0b`). 0.16.0 queued the redistributables for every Windows
  game that lists a dependency, installed or not. They are now skipped when the redist folder's manifest covers them.
- **Listed as finished:** the line "added to download manager finished" is written for done, failed and cancelled runs alike,
  so it does not show that the run counted as done. A run that gogdl gave up on is now a failure (`a31f419a0b`,
  `17398f81b1`), and one that nothing confirms is marked "not confirmed" (`9489677be9`).
- **Still unknown:** why gogdl ended after 3 s at 11:35:53.

The log of that run is probably still on the Windows machine. A new install moves `install.log` to `install.log.old`, and
uninstalling does not delete it:

`%LOCALAPPDATA%\GameLib\logs\games\1207658777_gog\install.log.old`

Copy it before installing Empire Earth again: the next install overwrites it. If it is gone, close this todo with Windows
check 3 of quick 261227-hqe (pause and resume a GOG download to the end).

## Closed 2026-12-29 (quick 261229-d6g)

The log of the 11:35:53 run was still on the Windows machine. It holds the command line and `Game Output:`, then nothing: gogdl ended
without printing a word. Its exit code could not be seen, because on Windows it runs under PowerShell's `Start-Process -Wait`, which
exits 0 whatever the program's exit code was (measured: a child that exits 3 reads as 0).

The two earlier fixes did not cover this: with no failure line, the run would still have been recorded as installed, marked "not
confirmed". Since `29c15c29ba` such a run is a failed download and nothing is recorded. Why gogdl ended silently is not known, and no log
can say it. The lost exit code is its own todo: `2026-12-29-windows-helper-exit-codes-are-lost-behind-start-process.md`.

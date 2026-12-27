---
created: 2026-12-25
title: A resumed GOG download was listed as finished 3 s later with nothing installed, and the next install ran the redistributables again
area: downloads
severity: medium
platform: any
ready: code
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

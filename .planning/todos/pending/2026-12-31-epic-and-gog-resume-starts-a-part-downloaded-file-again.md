---
created: 2026-12-31
title: 'Epic and GOG: resuming a download starts every part-downloaded file again'
area: downloads
severity: medium
platform: any
ready: human
files:
  - meta/buildRunnersOnedir.ts
  - meta/nile/resume-downloads.patch
---

## Problem

legendary 0.21.0 resumes by whole file: its `<app>.resume` lists the files that were finished, and a file that was part-written
starts again from its first byte. A game packed into a few big files loses almost everything on each pause, quit or lost
connection, while legendary's own log says "Downloads are resumable".

Measured 2026-12-31 on macOS with SOMA (Mac build, 11699.79 MiB to download), GameLib's Pause and Resume: paused at 2.14 % after
250 MB, resumed at 0 % with 11699.50 MiB left to download. Two small files were kept (4.91 MiB); `_supersecret.rar`, the file in
progress, was started again.

GameLib does its part: it stops the run, and starts it again with the same command.

GOG has the same limit. gogdl 1.3.0 adds a file to `.gogdl-resume` once it is closed (`task_executor.py`), and it keeps up to 1 GiB of
chunks in memory before they are written, so a pause also loses what was downloaded and not yet written. The percentage counts written
bytes, so it stands still and then jumps. Measured 2026-12-31 with Racine: quit at 13.3 % (275 MB downloaded), then the next run started
at 0 % with the full 583303796 bytes to download.
Quit at 71.9 % (510 MB written), the next run kept the finished files and had 409 MB of 709 MB left to write; its percentage counts only
what is left, so it starts at 0 % again.

## Decision needed

Whether GameLib carries a patch for legendary and gogdl, as it does for nile (`meta/nile/resume-downloads.patch`), or takes this upstream and
waits. Without a patch, Pause and the quit question could at least say that part of an Epic or GOG download starts again.

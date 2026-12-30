---
created: 2026-12-30
title: A Steam game whose update is still being prepared reads as not started
area: steam
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlaunch/src/launch_miss.rs
  - src-tauri/crates/gamelib-steampoll/src/acf_state.rs
  - src-tauri/crates/gamelib-steampoll/src/update.rs
---

## Problem

Seen live on macOS on 2026-12-30 with Project Zomboid (108600), during the checks of batch 261227-hqd. Play was pressed
while Steam was updating the game, and after 90 s the plain "doesn't seem to have started" notice came instead of "Steam
is updating".

Steam's `content_log.txt` has the update in its first stage (`Running Update,Reconfiguring`) from 18:53:40 to 18:56:11;
the notice came at 18:55:30. The manifest was not read at that moment. In the next update it was recorded every second,
and that stage, one second long there, looked like this:

| Stage                 | StateFlags                  | TargetBuildID | BytesToDownload | BytesDownloaded |
| --------------------- | --------------------------- | ------------- | --------------- | --------------- |
| Preparing             | 6 (installed, update due)   | 0             | 0               | 0               |
| Downloading or paused | 1030 (6 and update started) | 27379912      | 17938656        | 0, then more    |

`notice_kind` needs a running flag (0x100 or 0x400), or a pending update with bytes left. The first row has neither.
The stage was long because Steam's download speed was limited to about 1,000 KB/s; a slow connection may do the same.

With the update downloading, and with it paused, the right notice came (19:01:15).

## Solution

When the manifest says an update is required (0x2), take it as updating without asking for bytes left. Keep it after the
account comparison, as now: an account that does not own the game also leaves an update pending. Pin the first row above
as a test, and an up-to-date manifest (StateFlags 4, equal counters) as still not updating.

## Closed 2026-12-31: fixed

`notice_kind` takes StateFlags 0x2 as updating with no bytes left asked for, still after the account comparison. An update
known only by its target build or its schedule still needs bytes left. The first row of the table is a test, and an
up-to-date manifest (4, equal counters) still reads as not started.

Not checked live: the stage is short unless the download is slow, so the tests stand in for it.

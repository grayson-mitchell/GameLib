---
created: 2026-12-27
title: "A failed GOG, Epic or Amazon download is labelled (Canceled) and has no Retry"
area: downloads
severity: medium
platform: any
ready: code
files:
  - src/frontend/screens/DownloadManager/components/DownloadManagerItem/status.ts
  - src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx
  - src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/status.test.ts
resolved: 2026-12-29
resolution: "Quick 261229-c3k. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

In the Downloads list, a Steam download that failed says "(Failed)" and has a Retry button. A GOG, Epic or Amazon download that failed
says "(Canceled)" with only a remove button, the same as one the user cancelled. This is on purpose: D-UAT-06 fixed the Steam label and
kept the other stores as they were, and `status.test.ts` pins that.

Found while planning quick 261227-hqe, which makes a GOG download that ended without writing its files count as failed. More of these
rows will show once it lands.

## Operator decision (2026-12-27)

A failed GOG, Epic or Amazon download says "(Failed)" and has a Retry button, as Steam does. A cancelled one still says "(Canceled)".

## Solution

After 261227-hqe has landed (it edits the same component):

- Tell an error from a cancel for every store in `status.ts`, and change the tests that pin the old label.
- Give those rows Steam's Retry, which queues the download again. Check that it works for an install, an update and a sideloaded or
  dependency entry, and that the stored entry still holds what a retry needs.
- Check that each store records a user's cancel as a cancel, not as an error, or a cancel would read "(Failed)".

## Also fix here: clearing an old row stops a new download of the same game

Found by the 261227-hqe verification, confirmed in the source on 2026-12-27; not reproduced in the app.
`handleMainActionClick` in `src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx`
clears a "Canceled" history row with `handleClearItem` and then falls through to
`window.api.removeFromDMQueue(appName)`. When the same game is queued or downloading again, that call
removes it. Since 261227-hqe the queue stops a running download on that command; before, it only took it
out of the queue.

A history row must only clear itself: return after `handleClearItem`. Add a render test with a "Canceled"
row next to a running download of the same game. This matters more once failed rows offer Retry.

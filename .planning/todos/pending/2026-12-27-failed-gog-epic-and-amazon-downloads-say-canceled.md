---
created: 2026-12-27
title: "A failed GOG, Epic or Amazon download is labelled (Canceled) and has no Retry"
area: downloads
severity: minor
platform: any
ready: code
files:
  - src/frontend/screens/DownloadManager/components/DownloadManagerItem/status.ts
  - src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx
  - src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/status.test.ts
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

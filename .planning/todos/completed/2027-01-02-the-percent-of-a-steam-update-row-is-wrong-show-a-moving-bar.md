---
created: 2027-01-02T22:15:00.000Z
title: The percent of an update Steam runs is wrong; show a moving bar without a number
area: downloads
severity: minor
platform: any
ready: code
files:
  - src/frontend/screens/DownloadManager/components/SteamManagedItem/SteamManagedItemView.tsx
  - src/frontend/screens/DownloadManager/components/SteamManagedItem/steamManagedModel.ts
  - src/frontend/screens/DownloadManager/components/DownloadHero/index.css
  - src-tauri/crates/gamelib-steampoll/src/client_updates.rs
---

## Problem

Seen on Windows on 2027-01-02 in live check C9 (`client-update-windows.jsonl` in spike 100), with an update of The Ascent:
4.5 GB to download, 15.7 GB reused from the installed files. The row under "Managed by Steam" came and went as it should, but
its percent and its size did not follow Steam:

- Before the pause it ran ahead of Steam, after it behind, as the operator saw.
- After a resume it fell back, from 29 % to 4 %, and after a restart of Steam from 45 % to 9 %.
- After that restart it stood at 9 % for over four minutes, while Steam downloaded at about 50 Mbps.
- It was at 21 % when the update ended.

Steam writes its byte counts to the manifest only when an update starts, stops or ends, so GameLib works out the rest itself.
This is the second try at the percent: `2d036f28ab` counted the reused content, because GameLib said 14 % where Steam said 80 %.

## Solution

The operator's choice: no percent, but a bar that only shows that something happens. `downloadHero-indeterminate` in
`DownloadHero/index.css` is such an effect.

- Leave out the size as well, as it comes from the same numbers.
- `role="progressbar"` without `aria-valuenow`, and no movement under `prefers-reduced-motion`.
- To decide: the same for the rows GameLib handed to Steam (those with Cancel), which use the same view.
- What only worked out the numbers for the watched rows can then go from `client_updates.rs`.
- C9 on the Mac is open for the percent only, so this settles it; change that row of `LIVE-CHECKS.md` too.

## Done 2027-01-02 (quick 270102-fix, `3be3b1f998`)

All rows under "Managed by Steam" have a moving bar, without percent and size. `client_updates.rs` still sends the figures, unread.

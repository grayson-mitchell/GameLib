---
created: 2026-12-30
title: An Epic game whose owned add-on has no app name cannot be installed, and nothing says so
area: downloads
severity: medium
platform: any
ready: code
files:
  - src/frontend/screens/Library/components/InstallModal/DownloadDialog/index.tsx
  - src/frontend/screens/Library/components/InstallModal/DownloadDialog/DLCDownloadListing.tsx
  - src/common/types/legendary.ts
  - src-tauri/src/downloads_native.rs
  - src-tauri/src/downloads_dispatch.rs
---

## Problem

Seen live on macOS on 2026-12-30, during the checks of batch 261227-hqd. The Outer Worlds (Epic, `Rosemallow`) did not
install: three presses of Install did nothing useful. With the add-on switched off, the same install was queued and ran.

`legendary info` lists one owned add-on for it with no app name:

`"owned_dlc": [{"app_name": null, "title": "Spacer's Choice Upgrade Path audience", "installable": []}]`

- `DownloadDialog` selects every owned add-on when it opens, so `installDlcs` becomes `[null]`.
- `valid_install_args` takes only texts there (`installDlcs` is `texts_4096`) and refuses the whole call.
- The refusal is written only to the shell's stderr (`[shell] native invoke rejected: install`). `gamelib.log` has no
  line for it, so a user's log would not show why.

## Solution

- Leave out an add-on that has no app name, both from the list and from the selection. It has nothing to install
  (`installable` is empty). `DLCInfo.app_name` is typed as always present, which is not true.
- Keep the strict check in Rust.
- Show a failed `install` call to the user, and write a refused call to `gamelib.log`.
- Look at the other reader of `owned_dlc`, `ModifyInstallModal`, for the same entry.

Workaround: switch off "Install all DLCs" in the install window.

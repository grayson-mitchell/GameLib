---
phase: 99-sidecar-deletion
plan: 22
subsystem: release
tags: [release, updater, live-gate]

requires:
  - phase: 99-sidecar-deletion
    provides: v0.16.0 published and the updater feed moved (99-21)
provides:
  - "v0.16.1 published as a pre-release; the updater feed serves it"
  - "0.16.0 updated itself to 0.16.1 through the real feed on macOS, Windows and Linux"
affects: [99-23]

key-files:
  created: []
  modified:
    - package.json
    - public/changelog.json
    - src-tauri/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/tauri.conf.json
    - .planning/phases/99-sidecar-deletion/99-RELEASE.md
    - .planning/phases/99-sidecar-deletion/99-UAT.md

requirements-completed: []
completed: 2026-12-27
---

# Phase 99 Plan 22: 0.16.1 and the live update Summary

**0.16.0 updated itself to 0.16.1 through the real feed on macOS, Windows and Linux; all 15 update items pass and no item of 99-UAT is pending**

## Results

| Check | macOS | Windows | Linux |
|---|---|---|---|
| "Not now" changes nothing | 13 pass | 53 pass | 91 pass |
| Closing right after "Install" leaves a working 0.16.0 | 14 pass | 54 pass | 92 pass |
| The update, with a store download running | 15 pass | 55 pass | 93 pass |
| No box on the second start | 16 pass | 56 pass | 94 pass |
| A link opens the running copy | 17 pass | 57 pass | 95 pass |

- Sign-ins, settings, the Completed list and the queued download were unchanged by the update on all three systems.
- On Linux the updated file is byte for byte the published AppImage and still executable.
- Commit, tag, runs, digests and feed: `99-RELEASE.md`, `## 0.16.1 draft` and `## 0.16.1 published`.

## Found during the live update

- Windows, item 57: a console window beside a GOG game. Fixed after 0.16.1 (quick 261227-czv, `c45b88ac97`), live check passed.
- Linux, item 93: after the update, programs GameLib starts get the old AppImage's library paths until the next normal start; a `.tar.xz`
  does not unpack with them. Fixed in code after 0.16.1 (quick 261227-en4, `5a4d775f21`); the live check needs the next real update. Todo
  `2026-12-27-relaunch-after-linux-self-update-keeps-the-old-appimage-environment.md`.

Neither fix is in a release yet.

## Open

- The gate folders with copies of the data folder still exist, on Linux `~/GameLib-gate-99`. The plan deletes them on the operator's
  word, which has not been given. The Linux folder also holds the AppImage in use, and the `gamelib://` handler points to it, so it has to
  move first. The operator deletes the copies on the Mac and on Windows.

## Next

99-23: evidence table and todos.

---
phase: 99-sidecar-deletion
fixed_at: 2026-12-27T00:00:48Z
review_path: .planning/phases/99-sidecar-deletion/99-REVIEW.md
iteration: 1
findings_in_scope: 8
fixed: 7
skipped: 1
status: partial
---

# Phase 99: Code Review Fix Report

**Fixed at:** 2026-12-27T00:00:48Z
**Source review:** .planning/phases/99-sidecar-deletion/99-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 8 (CR-01, CR-02, WR-01 to WR-06)
- Fixed: 7
- Skipped: 1 (WR-06 is partly fixed and listed as skipped, so that it does not read as closed)
- IN-01 to IN-05 are out of scope and stay open in 99-REVIEW.md

**Where verification ran:** the failing-then-passing tests of each fix ran in an isolated worktree with its own cargo
target directory. The final gates ran in the main checkout with `CARGO_TARGET_DIR=GameLib-gate-target`.

**Final gates, main checkout at 559cb7b96e, all passed:**

| Gate | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| clippy, `-D warnings`, `gamelib-app`, `-core`, `-wine`, `-shell` | clean |
| `cargo test -p gamelib-app` / `-core` / `-wine` | 226 / 52 / 354 passed, 0 failed |
| `cargo test --bin gamelib-shell` | 2194 passed, 0 failed, 2 ignored |
| `pnpm codecheck` | passed |
| Meta jest project | 171 suites passed, 2 skipped; 4678 tests passed, 18 skipped |
| prettier over the changed files | clean |

**Not compiled or run here:** `gamelib-shell` was compiled for macOS only, so its Windows and Linux `cfg` branches
(including the non-Unix `volume_of`) were not compiled. Clippy also passed for `gamelib-core` on
`x86_64-unknown-linux-gnu` and `x86_64-pc-windows-gnu`, and for `gamelib-app` and `gamelib-wine` on
`x86_64-pc-windows-gnu`; their Linux cross-check stops in `ring` for want of a C cross-compiler. No GitHub workflow was
started or re-run. No live app run was made.

## Fixed Issues

### CR-01: Linux updater accepts an inherited APPIMAGE and can overwrite another application

**Status:** fixed: requires human verification
**Files modified:** `src-tauri/src/app_update_native.rs`
**Commit:** 62aa477711
**Applied fix:** `APPIMAGE` is read only when `ChildEnv` says this process runs from an AppImage (`APPDIR` set and the
executable under it). Tests cover an inherited `APPIMAGE` and a published AppImage before and after a self-update
relaunch. Live check: one self-update of a published AppImage on Linux.

### CR-02: macOS start by a gamelib:// link is not detected, so the update check runs anyway

**Status:** fixed: requires human verification
**Files modified:** `src-tauri/src/app_update_native.rs`, `src-tauri/src/links_native.rs`
**Commit:** f4c17ecdcd
**Applied fix:** a link received before the window is ready, from the cold start or the OS event, marks the start, and
the mark is read at check time. A link to an already running GameLib does not set it. The test that fed macOS an
argument now covers Windows and Linux only. The sentence in PRIVACY.md is now true and was not edited. Live check
needed on macOS: that the starting link's event arrives before `frontendReady` (the log shows
`updater: skipped (started by a link)`).

### WR-01: An accepted update cuts off Wine/Proton downloads and game moves without asking

**Status:** fixed: requires human verification
**Files modified:** `src-tauri/src/quit_native.rs`, `src-tauri/src/wine_dispatch.rs`,
`src-tauri/src/{move,import,uninstall,game_control}_native.rs`, `src-tauri/crates/gamelib-app/src/{quit,app_update}.rs`,
`src-tauri/crates/gamelib-wine/src/winetricks/queue.rs`, `public/locales/en/gamelib.json`,
`meta/i18nCatalogPresenceBaseline.json`
**Commit:** 0a977b4258
**Applied fix:** for an update only, the busy question also counts a Wine or Proton install, a Winetricks run, a move,
an import, a repair and an uninstall, with a new line of text (`box.quit.work`). An ordinary quit asks as before, so it
still does not ask about these tasks. Live check: accept an update while a Wine version downloads.

### WR-02: The install step holds no shutdown registrant

**Status:** fixed: requires human verification
**Files modified:** `src-tauri/src/app_update_native.rs`
**Commit:** 5aaec48845
**Applied fix:** on macOS and Linux the install holds `app-update` and releases it before the restart. Windows holds
nothing, because the plugin's hook runs the exit work on the same thread inside the install. An exit that has begun
stops the install and is not turned into a restart. Not covered: a kill, or an exit that skips the shell's exit work;
an exit waits at most its 3.5 s drain.

### WR-03: No feedback during the download, then an unannounced restart

**Status:** fixed: requires human verification
**Files modified:** `src-tauri/src/app_update_native.rs`, `src-tauri/crates/gamelib-app/src/app_update.rs`,
`public/locales/en/gamelib.json`, `meta/i18nCatalogPresenceBaseline.json`
**Commit:** 702e6998b5
**Applied fix:** after a yes, a system notification says the download has begun and that GameLib closes and starts
again when it is done. The 15 minute total limit is replaced by 120 s without data, with a 6 h ceiling. Deferred as a
design decision: asking "restart now?" after the download, and any progress display. The notification is not seen if
notifications are denied or in Steam Deck game mode. Live check: the notification appears and a real download
completes. 99-SECURITY.md (T-99-19) still names the 15 minute bound.

### WR-04: macOS treats a read-only app location as updatable

**Status:** fixed: requires human verification
**Files modified:** `src-tauri/src/app_update_native.rs`
**Commit:** 539a059f15
**Applied fix:** before anything is offered, macOS requires a `.app` bundle that is not translocated, on a writable
volume that is also the temporary folder's volume (the plugin moves the bundle with a rename). A program outside a
bundle is refused, where the plugin would have replaced its folder. The Linux equivalent (an AppImage in a read-only
place) is not covered. Live check: an installed app is still offered an update, and one run from the disk image logs
`cannot update in place`.

### WR-05: The first update check on Linux changes the process-wide certificate environment

**Status:** fixed: requires human verification
**Files modified:** `src-tauri/crates/gamelib-core/src/child_env.rs`, `src-tauri/src/main.rs`,
`src-tauri/src/app_update_native.rs`
**Commit:** 559cb7b96e
**Applied fix:** an AppImage run sets `SSL_CERT_FILE` and `SSL_CERT_DIR` at the top of `main`, to paths that exist, so
the plugin leaves them alone. A marker variable keeps what GameLib set from every child, also after a relaunch. The
plugin was not changed. Residual: on a system with none of the probed paths the plugin still sets its own at check
time. Live check: the update check and a game's TLS on Linux, preferably on Fedora.

## Skipped Issues

### WR-06: Release assets are uploaded before they are inspected or verified

**File:** `.github/workflows/release-tauri.yml`
**Reason:** partly fixed in 5a7914d76a (`release-tauri.yml`, `promote-updater-feed.yml`, new
`meta/__tests__/releaseChecksMarker.test.ts`). The order itself is unchanged: `tauri-action` builds and uploads in one
step, and a safe reorder means replacing the upload. What changed: each leg records a pass mark on the draft only after
all its checks, a failing leg retitles the draft `DO NOT PUBLISH`, and promotion to the updater feed refuses a release
that lacks a mark for any of the three platforms. Still open: a rejected asset can sit on the draft and be downloaded
by hand if the draft is published. Unproven: no workflow was run, including `gh release upload` and `gh release edit`
on a draft by tag and `gh` on the Windows runner.
**Original issue:** release assets are uploaded to the draft before they are inspected or their signatures verified.

## Also changed: `src-tauri/deny.toml`

**Commit:** 56e433dee9. The six `zip` ignores said nothing in GameLib invokes the updater, which has been false since
plan 99-06. All six are still justified, and their reasons were rewritten. `zip` 4.6.1 comes only through
`tauri-plugin-updater`, on Windows only, without AES. The plugin verifies the minisign signature before it returns the
package, and unzips only a package that starts with the zip signature. The published Windows package
(`GameLib_0.16.1_x64-setup.exe`) starts `MZ`, so it is a plain setup program. No dependency was added or upgraded.

| Advisory | Verdict | Why it is not reachable beyond the common facts |
| --- | --- | --- |
| RUSTSEC-2026-0367 | justified | SUID/SGID bits are Unix only |
| RUSTSEC-2026-0368 | justified | needs a zip signed with the release key |
| RUSTSEC-2026-0369 | justified | Unix permissions through a symlink |
| RUSTSEC-2026-0429 | justified | a crash on a crafted entry, needs a signed zip |
| RUSTSEC-2026-0545 | justified | built without `aes-crypto` |
| RUSTSEC-2026-0548 | justified | `ZipStreamReader` is never used |

---

_Fixed: 2026-12-27T00:00:48Z_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_

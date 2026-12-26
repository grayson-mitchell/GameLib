# Phase 99 releases

Record of the releases of phase 99. `release-check.cjs` (this directory) checks each one:

    gh release view <tag> --json tagName,isDraft,isPrerelease,assets > r.json
    gh release download <tag> --pattern latest.json
    node release-check.cjs r.json latest.json <version>

## 0.16.0 draft

### Planned commit

- Version bump: `ae202bd3e6` (the five version files, nothing else).
- The commit to tag is the head of the push of `main` whose tests are green. It must hold the bump. It is not filled in here until that push exists.

### What ships since the release candidate

Release candidate `4bde43d01e` (`99-CI-LOG.md`, Round 5). `git log --oneline 4bde43d01e..main` on 2026-12-24, with `main` at `f3ba0e0c9d`:

| Commit | What | Files |
|---|---|---|
| `7c9db68555` | 99-18: complete the CI and release dry run plan | `.planning/` only |
| `f3ba0e0c9d` | 99-18 complete, 22 of 27 plans | `.planning/` only |

On top of these come this plan's two commits (the version bump, then this record and the checker) and the merge that brings them to `main`.

No code outside this phase is in the list, so the release candidate's checks are not run again for that reason. The bump itself changes code files (the
version), and GitHub's tests run on the pushed commit before the tag command is given. A commit that lands on `main` before the push ships too:
run `git log --oneline 4bde43d01e..main` again then, and add it here.

### The checker on a real release (v0.15.6, 2026-12-24)

| Input | Exit | Output |
|---|---|---|
| v0.15.6 as `0.15.6` | 0 | `ok 0.15.6 keys=6 assets=8 draft=true` |
| v0.15.6 as `0.16.0` | 1 | 22 lines, first `tag differs: v0.15.6, not v0.16.0` |
| copy without `windows-x86_64-nsis`, as `0.15.6` | 1 | `key missing: windows-x86_64-nsis` |

The changed copies also failed, one line each: an unknown key, an empty signature, a link to an asset id that is not this release's, a macOS key
linking to the dmg, an asset removed, an asset twice, a release that is not a prerelease.

The checker is stricter than the plan in one point: each key's link must name the package of its system, not only some asset of the release.

**Operator's answers, 2026-12-24:** Claude runs both pushes: the commit, then the tag `v0.16.0` once all tests of exactly that commit are green. A red from
our code stops and is asked about. Publishing is a separate question. The changelog point on download size does not name 0.15.6, which was never public.

### Commit, tag and build

- The push of `43efad819e` had one red (`99-CI-LOG.md`, Round 6, a test fault). It was fixed with a new commit, and the operator allowed that push.
- **Commit:** `29a32b57d686ebb9bf955579aa2537cdc83af314`. Since the release candidate it holds the version bump, a change to one test file and planning files.
- **Tests:** all five workflows green (`99-CI-LOG.md`, Round 7).
- **Tag:** `v0.16.0`. `git ls-remote --tags origin v0.16.0` gives the same commit; it is on `origin/main` and its version is 0.16.0. The tag was pushed
  before GitHub's macOS test had ended, with the operator's leave, after the same steps had passed on the operator's Mac. The GitHub job passed later.
- **Build:** `release-tauri.yml`, run 51545225054, attempt 1, all three jobs `success`.

### Inspection

| System | Job | Line | Floor |
|---|---|---|---|
| Windows | 159303595858 | `inspected files=245 bytes=157309021 findings=0 result=clean` | 122 |
| Linux | 159303596327 | `inspected files=518 bytes=343192635 findings=0 result=clean` | 259 |
| macOS | 159303596232 | `inspected files=1038 bytes=291068919 findings=0 result=clean` | 259 per tree |

This was the first run of the measured floors on a runner.

macOS signature, on the runner: `valid on disk`, `satisfies its Designated Requirement`, `accepted`, `source=Notarized Developer ID`, `The validate action
worked!`. The downloaded dmg gave the same verdicts on the operator's Mac. The Windows package is unsigned, as before.

- `release-check.cjs`: `ok 0.16.0 keys=6 assets=8 draft=true`, exit 0.
- The dmg's SHA-256 is `f289568865adbdfbf167582e5d7eaa3f02ac13025cb19000f045db47e15ce789`, the same as GitHub's digest.
- The public update feed still says 0.8.0. The release is a draft and a prerelease.

## 0.16.0 second draft (2026-12-25)

The first draft had two Linux faults (99-UAT items 58, 68, 71, 73, 75, 76; quick `261225-lu0`). It was never published. With the operator's yes the
draft and its tag were deleted and made again; the sections above and the sizes below describe the first draft.

- **Commit:** `ea01647234e1838d8f735c0484f03e286938adfa`: the fixes `1aa79d878d`, `8cd9ccc2b2`, `130a481636`, otherwise planning files.
- **Tests:** all five workflows green on that commit. `Rust test` 51719290431 needed attempt 2: in attempt 1 GitHub had no macOS runner.
- **Tag:** `v0.16.0`; `git ls-remote --tags origin v0.16.0` gives the same commit.
- **Build:** `release-tauri.yml`, run 51730933565, all three jobs `success`.
- **Checker:** `ok 0.16.0 keys=6 assets=8 draft=true`.
- **Inspection:** Windows `files=245 findings=0 result=clean`, Linux `files=518 findings=0 result=clean`, macOS `files=1038 findings=0
  result=clean`. macOS signature on the runner: valid, accepted, `source=Notarized Developer ID`, stapled.

| File | Bytes | sha256 |
|---|---|---|
| `GameLib_0.16.0_amd64.AppImage` | 133155320 | `66b7580d63d097826776301b455b449a5fbe9ae6c35f9681f147ce043f2e01ab` |
| `GameLib_0.16.0_x64-setup.exe` | 95947296 | `f6c2fe7a0dd1cb0a08c63962abfcb751b4b1634bebbb3e1cac546fcc7def0d05` |
| `GameLib_0.16.0_aarch64.dmg` | 65587564 | `2e9aebc2471cb49440391d2393b6231bce8243cf6626825a84e8c0978cc25b77` |

## 0.16.0 third draft (2026-12-25)

The second draft failed a first GOG sign-in on a new profile (99-UAT item 58; quick `261225-ras`). It was never published. With the operator's yes
the draft and its tag were deleted and made again.

- **Commit:** `d89a33d21390b064c8e2a9862b0d6e56bda4e622`: the fix `b1a1969e68`, otherwise planning files.
- **Tests:** all five workflows green on that commit. `Rust test` 51743750169 needed attempt 2: in attempt 1 GitHub had no macOS runner.
- **Tag:** `v0.16.0`; `git ls-remote --tags origin v0.16.0` gives the same commit.
- **Build:** `release-tauri.yml`, run 51753097060, attempt 1, all three jobs `success`.
- **Checker:** `ok 0.16.0 keys=6 assets=8 draft=true`.
- **Inspection:** Windows `files=245 findings=0 result=clean`, Linux `files=518 findings=0 result=clean`, macOS `files=1038 findings=0
  result=clean`. macOS signature on the runner: valid, accepted, `source=Notarized Developer ID`, stapled.
- The downloaded AppImage has the sha256 below. The other two values are GitHub's digests.

| File | Bytes | sha256 |
|---|---|---|
| `GameLib_0.16.0_amd64.AppImage` | 133155320 | `8dcd1cb4af2d2a0cbfac73d14c33d8ce29624bb11fc43a6f351376681b4aa573` |
| `GameLib_0.16.0_x64-setup.exe` | 95945688 | `a67baf6dcf38e22aedc89d4ae67a46a0bec5be08af6a44e25c0c2a6e7213b4eb` |
| `GameLib_0.16.0_aarch64.dmg` | 65585886 | `c19beeeeb57084935ee84c890c6bd3d056a647ab208e0972d5fabda580a9b7ab` |

## Sizes

| Package | v0.15.6 bytes | 0.16.0 bytes | Difference | Percent |
|---|---|---|---|---|
| macOS dmg | 104362732 | 65736393 | -38626339 | -37.0 % |
| macOS app.tar.gz | 106083534 | 66313931 | -39769603 | -37.5 % |
| Linux AppImage | 176953848 | 133265912 | -43687936 | -24.7 % |
| Windows setup.exe | 119639793 | 96068775 | -23571018 | -19.7 % |

Installed on macOS, from both images mounted read-only:

| What | v0.15.6 | 0.16.0 | Difference |
|---|---|---|---|
| `GameLib.app` | 262992 KiB | 142772 KiB | -120220 KiB (-45.7 %) |
| `gamelib-shell` | 35687008 bytes | 37137600 bytes | +1450592 bytes (+4.1 %) |
| `gamelib-sidecar` | 124558032 bytes | not in the app | |

## Images for the Mac sitting

In a private directory outside the repository. Both SHA-256 values are the same as GitHub's digest.

| Image | SHA-256 |
|---|---|
| 0.15.6 dmg | `dc2fdef1b86a1266e03e12b95c9f14d77257e3e09b3c3cb8a3398c2afebfa294` |
| 0.16.0 dmg | `f289568865adbdfbf167582e5d7eaa3f02ac13025cb19000f045db47e15ce789` |

The 0.16.0 image on the operator's Mac: `inspected files=520 bytes=146031129 findings=0 result=clean`; `valid on disk`; `satisfies its Designated
Requirement`; `accepted`, `source=Notarized Developer ID`; `The validate action worked!`. The app installed on that Mac before the sitting is the
0.15.6 of the image, file for file.

## Triage of the draft sittings

2026-12-25, after the third draft passed the first GOG sign-in on all three systems. The items `Update to 0.16.1` (13 to 17, 53 to 57, 91 to
95) are still pending, class `needs 0.16.1`: 99-22 runs them.

| Item | System | What happened | Class | Outcome |
|---|---|---|---|---|
| 6 | macOS | A GOG download paused on 0.15.6 went on by itself at the first start of 0.16.0 | must pass | Operator decides in Task 2. Recommended: accept. 0.15.6 does not store a pause; a pause made on 0.16.0 is kept (item 24) |
| 12 | macOS | Move of a game with a DLC | not run | todo `2026-12-23-epic-dlc-record-keeps-the-old-path-after-a-move.md` |
| 29 | Windows | The window showed "Cannot get game info" while Balrum ran; leaving the page brought it back | other | todo `2026-12-25-game-page-replaced-by-cannot-get-game-info-while-a-game-runs.md` |
| 33 | Windows | GameLib stays on Playing after a Steam game ends | other | todo `2026-12-25-steam-game-end-not-seen-on-windows.md`; recommended for 0.16.1 |
| 36 | Windows | A GOG shortcut shows the generic icon when the exe has none | other | todo `2026-12-25-gog-shortcut-uses-an-exe-without-an-icon-on-windows.md` |
| 40 | Windows | The Visual C++ box without the runtime | not run | todo `2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md` |
| 42 | Windows | Humble sync times out at page 4, no keys shown; 0.15.6 the same | other | todo `2026-12-25-humble-sync-times-out-at-page-4-on-windows.md`; recommended for 0.16.1 |
| 43 | Windows | As item 33, no play time; Steam lists the game until it is restarted | other | todo `2026-12-25-steam-game-end-not-seen-on-windows.md`; also `2026-12-25-steam-uninstall-on-windows-leaves-the-client-listing-it.md` |
| 44 | Windows | The Epic overlay in a game | not run | todo `2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md` |
| 46 | Windows | Verify and Repair ends without a message; the Epic runner log is not written | other | todo `2026-12-25-verify-and-repair-ends-without-any-feedback.md`; also `2026-12-25-epic-runner-log-not-written-since-0-16-0.md` |
| 48 | Windows | Amazon install, play, uninstall | not run | todo `2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md` |
| 49 | Windows | A GOG version 1 game | not run | todo `2026-12-12-gog-v1-setup-passes-the-language-as-productid.md` |
| 50 | Windows | Installer signature test (needs PowerShell 7) | not run | todo `2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md` |
| 51 | Windows | An EA or Ubisoft title | not run | todo `2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md` |
| 52 | Windows | 37 TypeScript tests and 1 Rust test fail, all read as test harness faults | other | todo `2026-12-25-windows-test-harness-faults-in-jest-and-steampoll.md` |
| 58 | Linux | Epic and GOG could not sign in | must pass | Fixed before publishing (quick 261225-lu0 and 261225-ras). Epic passed again on the second draft, GOG on the third |
| 64 | Linux | A running download goes on after a restart | not run | todo `2026-12-21-phase-99-linux-checks-carried-from-the-98-family.md` |
| 72 | Linux | A game inside gamescope | not run | todo `2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux.md` |
| 74 | Linux | MangoHud and GameMode | not run | todo `2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux.md` |
| 79 | Linux | Steam still lists a game GameLib uninstalled | other | todo `2026-12-25-steam-uninstall-on-windows-leaves-the-client-listing-it.md` |
| 82 | Linux | The Epic overlay in a game | not run | todo `2026-12-21-phase-99-linux-checks-carried-from-the-98-family.md` |
| 87 | Linux | Amazon install, play, uninstall | not run | todo `2026-12-21-phase-99-linux-checks-carried-from-the-98-family.md` |
| 88 | Linux | 3 Rust tests fail under umask 002, a test assumption | other | todo `2026-12-25-three-rust-tests-fail-under-umask-002.md` |
| 90 | Linux | A start from a Snap | not run | todo `2026-12-21-phase-99-linux-checks-carried-from-the-98-family.md` |

Found beside the items, for 0.16.1:

- `2026-12-25-no-file-picker-after-a-store-sign-in-on-macos.md` (major, macOS): no folder window opens after a store sign-in until a restart.
- `2026-12-25-store-helpers-flash-console-windows-on-windows.md` (medium): the operator chose to ship 0.16.0 with it.
- `2026-12-25-gog-token-kept-past-its-expiry-every-second-hour.md` (medium, any system).

Rehearsal: 7b41e0fe09, same update code as v0.16.0

The three source files, `plugins.updater` and tauri-plugin-updater 2.10.1 are the same in both. `main.rs` changed since, but not in
`handle_exit`: a cfg on two imports, comments, and a Linux-only repeat of the deep-link commands. It does not matter for the update.

The feed before publishing: version 0.8.0, sha256 `8bf7909b4964fc753342e35884f93929697f07b819e9f232c0d7b02a204bf6bd`, kept as
`feed-before-0.16.0.json` in the gate folder on the Mac. It is the file to put back if 0.16.0 has to be withdrawn.

**Operator's decision, 2026-12-25 (99-21 Task 2): fixes first.** 0.16.0 is not published yet; its third draft and tag stay as they are. The
fixes for 0.16.1 are made and tested on `main` first: the Mac folder windows, the end of a Steam game on Windows, the console windows on
Windows, and the Humble sync on Windows, which does not hold up the others. Then 0.16.0 is published, and 0.16.1 soon after it, so that
0.16.0 is public with its known faults only for a short time. Asked again before publishing. Item 6 is not decided yet.

## 0.16.0 published

Published by the operator on 2026-12-26 at 09:42 NZDT (2026-12-25T20:42:39Z), as a pre-release, after the Mac GOG, Windows Steam and Windows
console fixes had passed live on development builds of `main`. Item 6 was put to the operator in the same question, with the
recommendation to accept it; the answer was "done".

- `promote-updater-feed.yml` run 51845262453: success. No second `release-tauri.yml` run began.
- Without an account: the feed's `latest.json` and the release's are the same bytes, sha256
  `a7614b6fc1c697e2b5732805418d2e2fa30d78011294f1e498892dfd6f46ff6e`, version 0.16.0. `release-check.cjs`: ok, 6 keys, 8 assets.
- All six package links answer without an account (206 to a request for the first 100 bytes).
- The full `GameLib_0.16.0_aarch64.app.tar.gz` has sha256 `f00f03aa2d6e706fe0963e1e29ce8fd44ff33b470f058932f77e20e2c40108c2`, the same
  as GitHub's digest.
- The installed 0.16.0 on the Mac, started after the promotion, logged `(09:44:26) [INFO]: [Shell]: updater: up to date` and offered nothing.

## 0.16.1 draft

- **Base:** `main`. Since the published tag (`d89a33d213`) the shipped paths hold only this phase's commits, so no release branch is needed:
  - `b6c44f806d` macOS: folder windows open again after a store sign-in. Passed live on a development build (GOG).
  - `4b7ab7cb39` Windows: the end of a Steam game is seen, play time recorded. Passed live on a development build.
  - `6192a4da2e` Windows: no console window for store helpers and system probes. Passed live on a development build.
  - the version change, `chore(99-22): bump version to 0.16.1`.
- **Not in it:** Humble sync on Windows (cause unknown, does not hold up the release) and
  `2026-12-25-gog-token-kept-past-its-expiry-every-second-hour.md` (not one of the fixes the operator chose on 2026-12-25).
- **Checked on the Mac:** version gates 74 passed, codecheck clean, shell suite 2175 passed and 2 ignored.
- **Update items 13 to 17, 53 to 57, 91 to 95:** button names, order of the questions and log lines agree with the code; no `expected:` changed.
- **Commands for Task 2**, `<commit>` being the version change:
  1. `git push origin <commit>:refs/heads/main`
  2. `git tag v0.16.1 <commit>` and `git push origin refs/tags/v0.16.1`
- **Commit and tag:** `c4d3c20f925d4a47940659648dbdd78711f4fac6`; `git ls-remote --tags origin v0.16.1` gives the same commit.
- **Pushes and workflow starts,** each run by Claude after the operator's yes:
  - `git push origin c4d3c20f92…:refs/heads/main`: yes.
  - `gh run rerun 51925585270 --failed` (`Rust test`, the Mac job): yes.
  - `git push origin refs/tags/v0.16.1`: yes.
  - `gh run rerun 51932770899 --failed` (`Release Tauri`, the Mac job): yes.
- **Tests:** all five workflows green on that commit: Test 51925585222, Code check 51925585231, Lint 51925585236, Supply-chain audit
  51925585245, Rust test 51925585270 (attempt 2; in attempt 1 GitHub had no macOS runner).
- **Build:** `release-tauri.yml`, run 51932770899: Windows and Linux in attempt 1, macOS in attempt 2 (no macOS runner in attempt 1).
- **Checker:** `ok 0.16.1 keys=6 assets=8 draft=true`.
- **Inspection:** Windows `files=245 findings=0 result=clean`, Linux `files=518 findings=0 result=clean`, macOS `files=1038 findings=0
  result=clean`. The app in the downloaded dmg: 0.16.1, `codesign --verify` ok, accepted, `source=Notarized Developer ID`, stapled.
- The files below were downloaded; their sha256 is the same as GitHub's digest.
- The feed before publishing is 0.16.0, sha256 `a7614b6fc1c697e2b5732805418d2e2fa30d78011294f1e498892dfd6f46ff6e`, kept as
  `feed-before-0.16.1.json` in the gate folder on the Mac.

| File | Bytes | sha256 |
|---|---|---|
| `GameLib_0.16.1_amd64.AppImage` | 133151224 | `4039a29b8b30f17b3e4702ee487730002bc16d73f3556800e950d6b7cb567242` |
| `GameLib_0.16.1_x64-setup.exe` | 95951593 | `3f2ba3349e404599b60bf5e4b56bcabe314efd56d0aea948cf54b863a774fb9d` |
| `GameLib_0.16.1_aarch64.dmg` | 65557360 | `00b1410c58d0cae4428461f82859cf6c13ca8a052af0e576f0073644349c9348` |
| `GameLib_0.16.1_aarch64.app.tar.gz` | 66123046 | `1479334433eaf0b6933a9d7530c346f7c7f9591127cc6a8bea45d926d029fa9d` |

## 0.16.1 published

Published by the operator on 2026-12-27 at 08:35 NZDT (2026-12-26T19:35:16Z), as a pre-release.

- `promote-updater-feed.yml` run 51997969805: success. No second `release-tauri.yml` run began.
- Without an account: the feed's `latest.json` and the release's are the same bytes, sha256
  `aaa60e8008600716965ea174b1ae7c5425cfa6920134cf0624a6eb234c91d57b`, version 0.16.1. `release-check.cjs`: ok, 6 keys, 8 assets,
  draft=false.
- All package links answer without an account (206 to a request for the first 100 bytes).

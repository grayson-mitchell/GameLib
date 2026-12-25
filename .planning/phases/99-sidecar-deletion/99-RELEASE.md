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

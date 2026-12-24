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

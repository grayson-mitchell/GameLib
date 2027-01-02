---
created: 2027-01-01
title: "macOS: build gogdl 1.4.1 and pin its digest"
area: gog
severity: major
platform: macos
ready: human
files:
  - meta/runnersOnedirDigests.json
  - .github/workflows/build-runners-onedir-macos.yml
---

## Problem

`meta/releaseTags.ts` names gogdl v1.4.1, but macOS takes its runners from our own rolling release, and the digest pinned in
`meta/runnersOnedirDigests.json` is of a build of v1.3.0. Until that is built again, a Mac keeps v1.3.0 and its fault: Verify swaps the 32-bit and
64-bit files of a GOG game that has both (todo `2027-01-01-gog-verify-swaps-32-and-64-bit-files.md`, completed). A Mac's `public/bin/.release_tags` will say
v1.4.1 all the same, so do not go by it: run `gogdl --version`.

## Solution

1. Push `main`, then start the workflow "Build macOS onedir runners" on it. It builds all three runners and replaces their archives in the rolling
   release, so until step 2 is pushed, a fresh checkout on a Mac fails its digest check.
2. Run `pnpm pin:runner-digests`, commit and push. The new digest makes every Mac download again.
3. On a Mac: `gogdl --version` is 1.4.1, and Verify a GOG game.

Upstream now builds with `uv run --module PyInstaller` and Python 3.13; our workflow uses 3.12. legendary is built from the same form already. gogdl 1.4.1 needs 3.13 only
for its list of files to leave out, which GameLib does not use.

## Update 2027-01-02 (quick 270102-iwh)

Steps 1 and 2 are no longer needed: a Mac now takes the patched gogdl 1.4.1 from the release `gogdl-v1.4.1-gamelib.1` (`meta/gogdl/`). Step 3 is
left, after `pnpm download-helper-binaries`; `gogdl --version` is then `1.4.1-gamelib.1`.

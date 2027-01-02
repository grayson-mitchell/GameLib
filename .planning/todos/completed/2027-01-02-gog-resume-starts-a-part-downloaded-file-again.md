---
created: 2027-01-02
title: 'GOG: resuming a download starts every part-downloaded file again'
area: downloads
severity: medium
platform: any
ready: human
files:
  - meta/legendary/README.md
---

## Problem

gogdl goes on by whole files: it adds a file to `.gogdl-resume` once it is closed, and opens an unfinished one with `wb`. Measured 2026-12-31
with gogdl 1.3.0 and Racine: quit at 13.3 % (275 MB downloaded), the next run started at 0 % with everything left.

Read in the source on 2027-01-02: 1.4.1, which GameLib pins, keeps the list after a failure and records finished files on a stop it can catch,
but part-written files still start again. Nothing newer changes that.

Split from `2026-12-31-epic-and-gog-resume-starts-a-part-downloaded-file-again.md`, whose Epic half is a patch in `meta/legendary/`.

## Decision needed

Whether to patch gogdl as well, once the patched legendary has proven itself. The same journal (a SHA-1 per flushed stretch,
`legendary/downloader/mp/partial.py` in that patch) would fit gogdl's writer. gogdl has three ways to make tasks (v1, v2, Linux), so it is more work.

## Done 2027-01-02 (quick 270102-iwh, `4f932ac278`)

gogdl is patched too, in `meta/gogdl/`, for all three ways. It ships once it is published and pinned (`2027-01-02-publish-and-pin-the-patched-gogdl.md`).

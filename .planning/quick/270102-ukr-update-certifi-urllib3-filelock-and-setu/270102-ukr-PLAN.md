---
phase: quick-270102-ukr
plan: 01
---

# Newer certifi, urllib3, filelock and setuptools in the patched legendary

From GitHub's alerts: 124 of 135 are these four packages in `meta/legendary/requirements-*.txt`. Planned and carried out inline.

## Decided

- certifi 2026.11.20 (trusts no root with stolen keys below it), urllib3 2.8.1, setuptools 84.2.1, on all three.
- filelock 4.7.0 on Windows and macOS, **4.1.0 on Linux**: the Linux build runs on the user's python3, and from 4.2.0 filelock needs Python 3.11 (4.7.0 fails on
  3.10 at import, measured). Its alerts that are fixed after 4.1.0 stay open for Linux.
- Upstream's commit stays: only the locked versions change. The version becomes `0.21.0-gamelib.2`.

## Tasks

1. The three lists from upstream's `uv.lock` with these packages raised; README, version, digests to null. Nothing else may change in the lists.
2. Tests patched and unpatched, local Windows build, legendary's locks and a request tried with the built program, the Linux filelock on Python 3.10.
3. Publish, pin, live check with an Epic game: only after the operator's yes.

## Verify

`build.py test`, `test --unpatched`, `build`; `test_build.py`; jest `patchedLegendary`; `npx prettier --check` over the README and `release.json`.

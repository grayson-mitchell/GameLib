---
phase: quick-270102-ukr
plan: 01
status: complete
---

# Newer certifi, urllib3, filelock and setuptools in the patched legendary: summary

Commit `a8c07cbc72`, in `meta/legendary/`. Published by workflow run 53276830714 as the pre-release `legendary-0.21.0-gamelib.2` and pinned in `f2e8cd8b92`.

- certifi 2026.11.20, urllib3 2.8.1, setuptools 84.2.1; filelock 4.7.0 on Windows and macOS, 4.1.0 on Linux. Nothing else in the three lists changed version.
- `test_build.py` refuses a filelock from 4.2.0 on for Linux: 4.7.0 fails at import on Python 3.10, and CI builds with 3.12. Dependabot's #34 asks for 4.3.0.

## Verified (Windows)

- `test_resume.py`: 12 of 12 patched, also on Python 3.10 with the Linux list; on upstream's the 8 resume tests fail and the 4 controls pass.
- The locks of `user.json` and `installed.json` shut out a second process and let go, and Epic answers over HTTPS: on 3.12 with the Windows list, on 3.10 with the
  Linux list. certifi no longer has `emSign ECC Root CA - G3`.
- The built `legendary.exe` reports `Lowlife, gamelib.2` and gets Epic's own answer to a made-up sign-in code. `test_build.py`, jest (Meta) and prettier pass.
- Live with the published build (`legendary-gamelib2-windows.jsonl` in spike 100), signed in to Epic: Trash Goblin verifies clean; Our Free World Demo uninstalled,
  installed again with the same bytes, and verified clean.
- macOS and Linux: the workflow ran the tests there; not tried with a game.

## Left

- 35 filelock alerts stay open for Linux (1 high, 9 medium, 25 low) as long as Python 3.10 is supported there. Dependabot's #34 must not be merged.

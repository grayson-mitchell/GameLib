---
phase: quick-270102-fij
plan: 01
status: complete
---

# Patch legendary to resume inside a part-written file: summary

GameLib has a patch for legendary 0.21.0 in `meta/legendary/` (what it does: its README). **It is not shipped yet:** the digests are null, so
GameLib still downloads upstream's. Publishing and pinning: todo `2027-01-02-publish-and-pin-the-patched-legendary.md`.

## Verified (Windows)

- `test_resume.py`, with the real processes, killed the way a Pause kills them: 12 of 12. On upstream's source the 8 resume tests fail and the
  4 controls pass.
- `build.py build` makes a working `legendary.exe`; `--version` names the patch. The Linux zipapp was made and started on Windows only.
- jest (5 Meta suites) with null and with made-up pinned digests; cargo test of gamelib-legendary and gamelib-core; codecheck, lint, find-deadcode.

## Not verified

- A real Epic download with the patched build: live check C10.
- The Linux, Windows arm64 and macOS builds: only the workflow makes them.

## Found on the way

- Upstream's writer goes on after a failed write, leaves a hole in the file and lists it as finished. That did no harm only because the list was
  deleted at the end. The patch stops instead.
- Upstream lists an updated file as finished before it takes the old one's place. Also in the patch.
- nile's tests read legendary's real pins and would have failed once those are set. Changed.
- gogdl 1.4.1 keeps its list after a failure and, on a stop it can catch, records what it finished. Part-written files still start again.

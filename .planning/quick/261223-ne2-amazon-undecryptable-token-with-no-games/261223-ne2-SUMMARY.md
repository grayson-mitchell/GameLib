---
phase: quick-261223-ne2
plan: 01
status: complete
completed: 2026-12-23
commits: [e6898d6d7a, 5ab7598d66, abafe7055a]
---

# Quick 261223-ne2: undecryptable Amazon token with no games installed, and the login dialog flash

- `e6898d6d7a`: a library sync that crashes on an unreadable token reports `expired`. Red first: `unknown`.
- `5ab7598d66`: `preparing` no longer mounts the login dialog; the tile's spinner covers the wait of about 1 s.
- `abafe7055a`: the match is a crash inside nile's `is_token_expired` on data it cannot decrypt or parse, not one sentence.
  The first live try failed because the scrambled token gave `PKCS#7 padding is incorrect.`. A file that could not be opened
  (`PermissionError`) is still `unknown`.

## Verified
- `cargo test -p gamelib-nile`: 26 test binaries ok, 0 failed; clippy and fmt clean.
- jest: 184 frontend login tests, 114 Backend nile gates; prettier and tsc clean (before `abafe7055a`, which is Rust only).
- Live, operator pass, 2026-12-23: see the two todos and `92.3-HUMAN-UAT.md` item 1.

## Not verified
- The full `gamelib-shell` suite, Linux and Windows.
- A token file that is missing altogether: nile crashes elsewhere (`AttributeError`, no `is_token_expired` frame), so it is
  still `unknown`. Seen on a throwaway config only; filed as
  `2026-12-23-amazon-missing-token-file-still-reads-signed-in.md`.

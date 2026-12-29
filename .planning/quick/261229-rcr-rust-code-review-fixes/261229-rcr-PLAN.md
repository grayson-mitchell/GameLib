---
phase: quick-261229-rcr
plan: 01
type: execute
autonomous: true
---

# Fixes from the Rust code review of 2026-12-29

Report: https://claude.ai/artifact/V6qo8XAc5WNPVoCG3TiDSs (reviewed at `ec8ad24d`). One commit per finding.

1. Store embed: a page can move onto the art cache's address on Windows and call the app's commands. Answer art requests
   and relay commands for the main page only, sandbox art replies, block `*.localhost` in the embed and its popup.
2. GOG installed list: an uninstall or update writes back a list read before a long wait. Change one row on a fresh read.
3. Depot full install or repair: fails on read-only files and writes through links.
4. "Remove prefix": does not see another game's custom prefix.
5. Two depots with different copies of one path: pick one or stop early.
6. Helper timeout: end the group when its first process has already exited.
7. Findings from the rest of the review (steambridge, wine, launch, Humble library), added as they are confirmed.

Verify: each fix has a test that fails without it; `cargo fmt --check`; crate tests where the crate builds in the cloud
container (steam-vent's host blocks it, so the shell and the crates above it are compiled and tested by CI only).

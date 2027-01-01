---
created: 2027-01-01
title: "GOG: Verify swaps a game's 64-bit files for its 32-bit ones, and back the next time"
area: gog
severity: major
platform: any
ready: code
files:
  - meta/releaseTags.ts
---

## Problem

Seen on Windows in live check H2 (spike 100, `verify-windows-gog.jsonl`) with Balrum. GOG's manifest for its build holds the whole game twice, once
with `osBitness` 32 and once with 64, under the same file names. Our gogdl, v1.3.0, reads `osBitness` and never uses it (`Depot` in
`gogdl/dl/objects/v2.py`), so it works on both sets at once:

- **Verify checks every file against both versions.** One of them never matches, so an intact game is never called intact, and the file is replaced by
  the other version. With one byte of `glfw.dll` changed: "Repaired 160 damaged files", and the 64-bit game had become the 32-bit one. Verify again with
  nothing damaged: "Repaired 158 damaged files", and it was 64-bit again but for two files. So a game can be left with a mix of both, which may not start.
- **The number told is wrong:** one file was damaged.
- **Install** lists the same 2895 files, both sets, so it most likely downloads both too. Which one stays is then a matter of order. Not checked.

It hits every GOG game whose build has both sets. How many do is not known.

## Solution

gogdl has fixed this upstream: `check_bitness` leaves out the depots for the other bitness. v1.4.0 is the first release with it
(v1.3.1 has it not), v1.4.1 of 2026-11-30 the newest. Raise the tag in
`meta/releaseTags.ts` and go through the changes since v1.3.0 first, as GameLib reads gogdl's output. Upstream goes by the bitness of gogdl's own build, so look at
what that means for a Windows game in a 32-bit prefix. Then run H2 again: one damaged file must be told as one, and an intact game as intact.

## Fixed 2027-01-01 on Windows and Linux

gogdl is v1.4.1. Of the 9 GOG games in the library here, Balrum is the only one with both sets, and the new rule leaves no game without files. Every
line of output GameLib reads is still there. A failed download now ends at exit 1 and a full disk is still named as the cause (`install_stub.rs`).
H2 then passed on Windows (`verify-windows-gog-fixed.jsonl`): an intact Balrum is "All files verified", one damaged file is "Repaired 1 damaged
file", and gogdl lists 1446 files in place of 2895. Linux was not run.

A Windows game in a 32-bit Wine prefix gets the 64-bit files where GOG has both, as gogdl goes by its own build. Before, it got whichever set came last.
macOS still has v1.3.0: todo `2027-01-01-build-gogdl-1-4-1-for-macos.md`.

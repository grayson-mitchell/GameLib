---
phase: quick-270102-fij
plan: 01
---

# Patch legendary to resume inside a part-written file

Todo: `2026-12-31-epic-and-gog-resume-starts-a-part-downloaded-file-again.md`. Operator's choice 2027-01-02: patch legendary only, carried the
way `meta/nile` is; gogdl gets its own todo. Planned and carried out inline, without planner and executor agents.

## Tasks

1. `meta/legendary/`: the patch, tests against the real download manager (each resume test must fail on upstream's 0.21.0, each control pass),
   build, manifest and pin, README; `build-patched-legendary.yml`.
   - The writer journals a SHA-1 per flushed stretch. Chunk hashes cannot be used: a file can start or end inside a chunk.
   - Never skip a whole file: with nothing to download, legendary exits before it records the install.
   - After a failed write: write nothing more, stop, keep both lists, do not list the failed file.
   - Keep legendary's exit code and lines: GameLib reads them, and its put-back of `installed.json` relies on what legendary records.
2. `downloadLegendary()` takes the patched build once its five digests are pinned; until then upstream's.
3. `remove_resume_file` takes the journal too.

## Verify

`build.py test`, `test --unpatched`, `build`; `test_build.py`; jest (Meta) with null and with pinned digests; cargo test of gamelib-legendary and
gamelib-core; codecheck, lint, find-deadcode; prettier over the files written outside `.planning` (ignored there).

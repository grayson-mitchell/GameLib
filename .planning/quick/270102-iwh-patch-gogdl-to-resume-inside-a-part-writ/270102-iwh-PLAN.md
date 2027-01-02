---
phase: quick-270102-iwh
plan: 01
---

# Patch gogdl to resume inside a part-written file

Todo: `2027-01-02-gog-resume-starts-a-part-downloaded-file-again.md`. The operator ran it on 2027-01-02, which answers its question: patch gogdl as well, as `meta/legendary` does.
Planned and carried out inline, without planner and executor agents.

## Tasks

1. `meta/gogdl/`: the patch against 1.4.1, tests against the real download manager (each resume test must fail on upstream's, each control
   pass), build, manifest and pin, README; `build-patched-gogdl.yml`.
   - All three ways to make tasks go through `ExecutingManager.setup`, so one journal serves them. Generation 1 and Linux go on at any byte,
     generation 2, updates and patches at the end of a chunk.
   - Print "Attempting to continue the download" when only the journal is there: GameLib's percentage needs it.
2. `downloadGogdl()` takes the patched build once its five digests are pinned; until then upstream's.
3. The check for offline installers also leaves a folder alone that has only the journal.

## Verify

`build.py build`; the tests on upstream's source; `test_build.py`; jest (Meta); cargo test of gamelib-gog and gamelib-core; codecheck, lint,
find-deadcode; prettier over the files written outside `.planning` (ignored there).

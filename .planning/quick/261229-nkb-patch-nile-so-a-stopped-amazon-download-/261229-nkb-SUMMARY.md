---
phase: quick-261229-nkb
plan: 01
subsystem: helper-binaries
tags: [nile, amazon, downloads, resume, pyinstaller, github-actions]
requires: []
provides:
  - "meta/nile/: the resume patch on nile v1.2.0, its tests, and the build, manifest and pin tool"
  - "build-patched-nile.yml: hand-started build and publish of four platforms"
  - "download-helper-binaries switches to the patched nile when four digests are pinned"
affects: [meta/downloadHelperBinaries.ts, meta/releaseTags.ts, meta/pruneStaleHelperBinaries.ts]
tech-stack:
  added: []
  patterns:
    - "Python tool tested against a loopback HTTP server, locked with pip --require-hashes"
key-files:
  created:
    - meta/nile/release.json
    - meta/nile/requirements.txt
    - meta/nile/resume-downloads.patch
    - meta/nile/test_resume.py
    - meta/nile/build.py
    - meta/nile/test_build.py
    - meta/nile/README.md
    - .github/workflows/build-patched-nile.yml
    - meta/__tests__/patchedNileWorkflow.test.ts
    - meta/__tests__/patchedNile.test.ts
  modified:
    - meta/releaseTags.ts
    - meta/downloadHelperBinaries.ts
    - meta/pruneStaleHelperBinaries.ts
    - meta/__tests__/downloadHelperBinaries.test.ts
    - meta/__tests__/pruneStaleHelperBinaries.test.ts
    - README.md
key-decisions:
  - "Four pinned digests in meta/nile/release.json are the only switch; some-but-not-all is an error"
  - "A whole file also removes a stale .patch beside it, so GameLib never reads a whole file as unfinished"
requirements-completed: [QUICK-261229-nkb]
status: complete
duration: about 20 min
completed: 2026-12-29
actuals:
  tokens: 29432
  tasks: 3
  commits: 3
commits: 3
plan_head_before: c2a2f27904d3a0abe9f306afd8c4c30da02370a3
plan_head_after: 2b121cbee48c96562ce6b63d6cca751f00e70245
---

# Quick 261229-nkb: patched nile that continues half-finished files

nile v1.2.0 is patched to continue a `*.patch` file with a Range request, hash the
result, and count bytes on disk. It is built and tested here for macOS arm64, with
a hand-started workflow for four platforms. GameLib still ships upstream's nile:
all four digests are null, so no user has the fix yet.

## Commits

| Task | Commit | Subject |
| ---- | ------ | ------- |
| 1 | `fdccc9c031` | patch nile to continue a half-finished file |
| 2 | `7042775470` | build and publish the patched nile |
| 3 | `2b121cbee4` | take the patched nile once its digests are pinned |

## What was observed

**`build.py test` on the patched source:** 25 tests, all pass.

**`build.py test --unpatched` (nile v1.2.0):** 18 fail, 7 pass.

Fail (every `ResumeTests` test): `test_206_with_a_content_encoding`,
`test_206_with_a_wrong_start`, `test_206_with_a_wrong_total`,
`test_403_to_everything_keeps_the_partial`, `test_416_to_the_range_request`,
`test_500_to_everything_keeps_the_partial`,
`test_500_to_the_range_request_but_200_to_the_plain_one`,
`test_a_body_cut_off_is_continued_by_the_next_run`,
`test_a_body_without_a_length_that_ends_early`,
`test_a_half_finished_file_goes_on_from_its_bytes`,
`test_a_partial_of_another_version_is_fetched_whole`,
`test_a_partial_of_the_full_size_needs_no_request`,
`test_a_refetch_that_is_also_wrong_says_so_once`,
`test_a_whole_file_leaves_no_partial_behind`,
`test_an_error_with_no_partial_leaves_an_empty_one`,
`test_the_eta_never_has_three_digits_of_hours`,
`test_the_eta_uses_only_the_bytes_of_this_run`,
`test_the_whole_path_counts_the_disk_and_ends_at_100`.

Pass (every `ControlTests` test): `test_200_to_the_range_request`,
`test_a_file_fetched_whole_with_a_wrong_hash`, `test_a_fresh_download`,
`test_a_partial_longer_than_the_file`, `test_a_whole_file_is_not_fetched_again`,
`test_a_wrong_partial_of_the_full_size`,
`test_every_line_of_a_tick_is_one_gamelib_reads`.

**Broken patch trial (once):** with one context line of `worker.py` changed in a
copy of the patch, `build.py` stopped at `git apply --check` ("patch does not
apply"), before any venv or pip step.

**Local macOS build:** `build.py build` ran the tests, built the onedir, and the
binary printed `1.2.0-gamelib.1 Robert Speedwagon` from an empty profile. Archive
`nile_macOS_arm64_onedir.tar.gz`, 13 MB, every entry under `nile/`, sha256
`c1fedd38d2b2a8ddd3f1c41a978aca8cd8e92385dbe3ab931c2cf450abad812c`. It holds no
symlinks, because uv's Python is not a framework build.

**Other checks:** `test_build.py` 7 pass. The 11 jest suites of Task 3 pass (250
tests), both with null digests and with the hand-trial digests (macOS one plus
zeros), after which `release.json` was restored. `codecheck`, `find-deadcode`,
`lint` (both ceilings), `jest-mock-ceiling` and scoped prettier pass. With null
digests `pnpm download-helper-binaries` left `.release_tags` nile at `v1.2.0`.
The whole Meta jest project: 4705 passed, 29 skipped, 1 failed. The failure was
`runTs.test.ts`'s host pin, caused by this worktree's `--ignore-scripts` install;
after `pnpm rebuild esbuild` that suite passes (13 of 13).

**Extra checks:** `uv pip install --dry-run --require-hashes --only-binary=:all:`
resolves the lock for Linux x64, Linux arm64 and Windows x64.
`python3 meta/nile/build.py pin` today ends with `HTTP Error 404: Not Found` and
leaves `release.json` as it was.

## Not verified

- The Linux x64, Linux arm64 and Windows builds have never run, and neither has the
  workflow. Nothing was dispatched, released, tagged or pushed.
- Whether Amazon's CDN honours Range is not known. If it does not, half-finished
  files still start over and only the progress is better.
- No live Amazon download with the patched binary.
- Unchanged: nile asks for free space for the whole game also when most of it is on
  disk, so a resume on a nearly full disk can be refused.

## Deviations from Plan

**1. [Rule 2 - correctness] A stale `.patch` beside a whole file is removed**
- **Found during:** Task 1
- **Issue:** upstream returns early for a whole, right file and leaves a `.patch`
  beside it. GameLib reads that as "this file did not end".
- **Fix:** `execute` removes it. New test `test_a_whole_file_leaves_no_partial_behind`
  (fails on v1.2.0).
- **Commit:** `fdccc9c031`

**2. [CLAUDE.md fake-HOME rule] The test run also gets a fresh profile**
- The plan asks for it on the `--version` run only. `build.py` also runs
  `test_resume.py` under a temporary profile. git, pip and PyInstaller keep the
  real profile for their caches, as a comment there says.

**3. Small additions**
- Tests beyond the list: a body without Content-Length that ends early, a refetch
  that is also wrong, a wrong partial of exactly the full size (control).
- `requirements.txt` was compiled with `--no-annotate` too, so no local path is in it.
- The upload step sets `include-hidden-files: true`, because the assets are under
  `.build-tools/`.

**TDD order:** failing tests were seen first for Task 1, Task 3 and the workflow
test. `test_build.py` was written together with the functions it tests, so it was
never seen failing. Each task is one commit, not separate RED and GREEN commits.

## Notes for the orchestrator

- The todo update in the plan is not applied.
- `graphify update .` was not run: this worktree has no `graphify-out/`.
- `.husky/post-checkout` runs `pnpm i` and the helper download on any
  `git checkout`, including the file restore of the hand trial. No tracked file
  changed from it.

## Self-Check: PASSED

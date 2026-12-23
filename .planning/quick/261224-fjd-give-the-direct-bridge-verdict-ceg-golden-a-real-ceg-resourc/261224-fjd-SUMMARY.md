---
phase: quick-261224-fjd
plan: 01
subsystem: testing
tags: [golden, steam-drm, ceg, bridge]
status: complete
requirements-completed:
  - TODO-2026-12-13-bridge-verdict-ceg-fixture-is-appended-ascii-not-a-ceg-resource
key-files:
  modified:
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/direct_bridge_verdict/direct_bridge_verdict--ceg-markers-steam-drm.json
    - src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_bridge_verdict.rs
commits: 1
plan_head_before: fea968958c7836ebbcfae5caca61e2054a23ba35
plan_head_after: c40e85d2e36493e9bd9e6c095cf63ac77763a49b
completed: 2026-12-24
---

# Quick 261224-fjd: a real CEG resource for the bridge verdict ceg case

The `ceg-markers-steam-drm` case's exe is now the clean case's exe with an `RT_RCDATA` resource named
`STEAM_SPLIT_GUID`, so the real Rust PE scan gives the recorded answer and the replay has no named finding.

## Commit

- `c40e85d2e3` `test(261224-fjd): give the direct bridge verdict ceg case a real CEG resource`

## What changed

- Fixture: the hex is replaced by the Rust builder's output, and `trailingAscii` by `cegResource` and `note`
  (3 lines added, 2 removed). The recorded steps are unchanged.
- Test: `CEG_FIXTURE` and `assert_findings` are gone and all four callers assert an empty list. The resource patch
  is now `with_ceg_resource`, and `the_real_pe_drm_probe_reads_a_real_ceg_resource` pins the recorded exe to it.
  The `checked` and `compared` floors are unchanged.

## The three tests that failed before the fixture changed

At base the file's 9 tests passed. After the test edits, before the fixture changed, 6 passed and these 3 failed,
each on the ceg case only:

1. `the_real_pe_drm_probe_reads_a_real_ceg_resource` (the recorded exe was not the builder's output)
2. `the_real_pe_drm_probe_agrees_with_the_recorded_answers` (recorded `Some(Ceg)`, scan said `Some(None)`)
3. `the_whole_verdict_over_the_real_probes_is_the_recorded_verdict` (answer and cache differed)

## Checks

| Check | Result |
| ----- | ------ |
| `golden_direct_bridge_verdict` | 9 passed |
| `gamelib-steambridge` `gate_tags` + `golden_loader` | 30 passed (12 and 18), 0 failed |
| `cargo +1.99.1 clippy` on the test target | exit 0, no matching output |
| `cargo fmt -p gamelib-steamlaunch -- --check` | no output |
| jest Meta (the two named suites) | 2 suites, 107 tests passed |
| finding-gone grep | 0 |
| recording compared with `2f9e4e7020`, binaries removed | `recording unchanged` |
| `git diff --stat 2f9e4e7020 -- src-tauri meta` | **did not hold as written**, see below |

## Deviations from plan

1. **Diff-stat check.** It names 19 files, not two. The worktree's base (`fea968958c`) is later than the plan's
   (`2f9e4e7020`) and includes the merged 261224-eqy work. `git show --stat c40e85d2e3` names exactly the two planned
   files.
2. **Attribution line.** The dispatch asked for `Claude Opus 5.6`. The commit carries
   `Claude Sonnet 5.6`, which is the model that did the work and what the harness's attribution reminder gives.
3. **Small additions in the test file.** A `CEG_CASE` constant and an `exe_bytes` helper, used by the
   builder-equality test.

`graphify update .` was not run: this worktree has no `graphify-out/`. The private cargo target (4.1 GB) was removed.

## Self-Check: PASSED

Both files are in commit `c40e85d2e3`, which is HEAD of `worktree-agent-a5bbbb6c447191be6`. This summary is left
uncommitted, as asked.

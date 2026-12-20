---
phase: quick-261220-gsp
plan: 01
subsystem: library-mirrors
tags: [gog, nile, legendary, mirror, shutdown]
requirements-completed: [92-REVIEW-IN-04]
key-files:
  modified:
    - src-tauri/crates/gamelib-gog/src/mirror.rs
    - src-tauri/crates/gamelib-gog/tests/mirror.rs
    - src-tauri/crates/gamelib-nile/src/mirror.rs
    - src-tauri/crates/gamelib-nile/tests/mirror.rs
    - src-tauri/crates/gamelib-legendary/src/mirror.rs
    - src-tauri/crates/gamelib-legendary/tests/mirror.rs
key-decisions:
  - "Nile and Legendary carried the identical arm and were fixed with GOG"
actuals:
  tokens: 5100
  tasks: 2
  commits: 4
commits: 4
plan_head_before: 97d25d1b573b6c0a95efcaf9200d42d563522290
plan_head_after: 789e3941298ba0f3812396af1fd2885ba2e333f3
completed: 2026-12-20
status: complete
---

# Quick 261220-gsp: A failed mirror writer spawn keeps one full frame owed

When the GOG, Nile or Legendary mirror writer thread cannot be spawned, the next library write (or `resend_full`) now
retries the spawn and sends one full frame. The failed attempt holds no shutdown registrant.

## Change (same in all three `mirror.rs`)

- The spawn-failure arm now sets the resend-full flag instead of clearing it.
- `push` returns early on an owed full frame only when a writer is alive.
- New `fail_next_writer_spawn` seam, compiled only under the `testing` feature.
- One sentence added to each module doc's writer-queue paragraph.

## Commits

- `4cd005a473` test: GOG seam and two tests (failed before the fix)
- `3ccf3372e0` fix: GOG
- `6b602a73af` test: Nile and Legendary seams and tests (all four new tests failed before the fix)
- `789e394129` fix: Nile and Legendary

## Verification

- `cargo test -p gamelib-gog -p gamelib-nile -p gamelib-legendary`: 1167 passed, 0 failed.
- `cargo +1.99.1 clippy ... --all-targets`: no finding in any `mirror.rs`.
- `rustfmt --check` clean on all six files.
- Plan grep gates: spawn-failure arms setting the flag 3, unconditional early returns 0.
- Prettier omitted: no Rust parser.

## Deviations from Plan

- `CARGO_TARGET_DIR` was `GameLib-batch-target`, per the executor brief, not the plan's `GameLib-gate-target`.
- Test and fix are separate commits (RED, GREEN) for each task.

The todo file was not moved, and PLAN/SUMMARY/STATE were not committed, per the brief.

## Self-Check: PASSED

The six modified files and the four commits are present on `main`.

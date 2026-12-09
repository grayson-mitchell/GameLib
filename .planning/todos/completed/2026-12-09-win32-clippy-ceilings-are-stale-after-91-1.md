---
created: 2026-12-09T00:00:00.000Z
title: "The win32 clippy ceilings in meta/clippyRatchet.cjs are stale after 91.1 and will fail the first Windows clippy run"
area: ci
files:
  - meta/clippyRatchet.cjs (win32 block)
  - .github/workflows/rust-test.yml (windows-latest leg, clippy ratchet step)
severity: minor
platform: windows
ready: blocked
---

## Problem

91.1 review finding WR-03 (`.planning/phases/91.1-epic-sign-in-launch-hooks-native-channels-and-the-live-gate/91.1-REVIEW.md`). The ratchet compares each lint's count to its ceiling for equality. 91.1's own edits removed win32 occurrences of `manual_hash_one`, `type_complexity` (2), `cloned_ref_to_slice_refs` (2), `needless_borrows_for_generic_args`, `if_same_then_else` and almost certainly `incompatible_msrv` (the `is_none_or` change), but the win32 ceilings were not lowered (91.1-24 lowered only darwin, measured on the Mac). The Windows clippy step has not run since: the leg's multi-crate `cargo test` step exits 101 on the baseline `gamelib-steamlaunch direct::tests::launcher_settings_declare_the_paradox_launcher` (90.4-04), so later steps are skipped.

Operator decision at 91.1 UAT (2026-12-09): file as a todo, do not fix blind from macOS.

## Solution

Blocked on a Windows leg that reaches the clippy ratchet (the 90.4-04 test fixed, or a manual `cargo +1.99.1 clippy --workspace --all-targets` on Windows). Read that run's win32 tally, lower each win32 ceiling to the measured count (delete entries that reach 0), and keep `meta/__tests__/clippyRatchet.test.ts` green.

## Resolution

Closed by 91.2-01 (D-50). The Windows clippy ratchet and the shell-crate test no longer sit behind the multi-crate test step (`if: always()` in `rust-test.yml`, commit `c31006070`), so the first Windows run to reach the ratchet was CI run 48360092800. It measured every lint at 0 except `dead_code` at 5, and the win32 map in `meta/clippyRatchet.cjs` now holds just that. The re-measure commit is named in `91.2-01-SUMMARY.md`; the run that proves the ratchet green is recorded in `91.2-VALIDATION.md` under "## CI baseline (91.2 start)".

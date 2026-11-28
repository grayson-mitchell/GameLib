---
phase: quick-261128-r55
verified: 2026-11-28T00:00:00Z
status: passed
score: 6/6 must-haves verified
behavior_unverified: 0
---

# quick-261128-r55 Verification

Goal: `windowsExeNameFromCommand` splits on both separators and cuts at the `.exe` that ends the program path. Todo moved to completed.

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | TS rule: `/\.exe(?= \|$)/i` on original text, last of `\` or `/` | VERIFIED | `raise.ts` read. `raise.shims.test.ts` passes (77 tests with the bottleProcessMonitor suite) |
| 2 | Host-path first match hands the raise `fallout2.exe` | VERIFIED | New test "quick 261128-r55" passes when run by name |
| 3 | Rust twin has the same rule and carries the six parity vectors | VERIFIED | `cargo test` `exe_names_are_cut_at_the_exe_that_ends_the_program_path` ok |
| 4 | 25 golden cases replay. Delta recorded. Fixtures untouched | VERIFIED | `golden_window_raise`: 7 passed, compared 25 floor 25. Diff against the baseline shows only `deltas.json` +1 line |
| 5 | `raise.ts` keeps 5 exports. Shim schedule green | VERIFIED | `grep -c '^export'` gives 5. `src/backend/__tests__/engineWineShimSchedule.test.ts` 34/34 passed |
| 6 | Todo moved to completed with a Resolution section | VERIFIED | Not in pending. In completed, `## Resolution (quick 261128-r55, 2026-11-28)` at line 23 |

Note: the test "a game shown by its host path (plain Wine engine) still matches ... (59-UAT G8)" in `bottleProcessMonitor.test.ts` fails locally. It is untouched by this item. It builds `installPath` with Windows separators on this Windows machine, so it is an environment failure, not caused by this item.

No gaps found.

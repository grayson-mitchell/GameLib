---
phase: quick-261223-pjb
plan: 01
type: execute
---

# Quick 261223-pjb: settle the 8 open phase 97 review findings

Fix WR-04, WR-05, WR-06, IN-02 and IN-03. Settle IN-01 (97.3 wired the 15 s timer), IN-04 (97.3-17 retired the second production
path) and IN-05 (the shell fills both paths) in the ledger only. Then set every row of `97-REVIEW-DISPOSITION.md`. Local commits
only, no push; STATE.md is left to the sessions that are running.

- WR-04, `head/run.rs`: write the running flag while the slot is still held.
- WR-05, `gamelib-steamlaunch/src/direct.rs`: keep the `unknown` answer, but log which probe panicked and its message.
- WR-06, `head/prod.rs`: log the refusal's fixed word (never a path, T-28-04).
- IN-02: one `is_steam_app_id` in `gamelib-steambridge`. The engine's own copy and uninstall's any-length log guard stay.
- IN-03: delete `format_direct_launch_started_line`, its test and its golden.

Verify: `cargo test -p gamelib-steambridge -p gamelib-steamlaunch`, clippy on both, `cargo fmt --check`, planning gates, and
`npx prettier --check` on the written paths (`--file-info` first). New tests are run against the old behaviour.

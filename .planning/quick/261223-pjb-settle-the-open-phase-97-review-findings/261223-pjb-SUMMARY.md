---
phase: quick-261223-pjb
plan: 01
status: complete
completed: 2026-12-23
commits: [f3e4cf3444, b30aed3e46, bf0750ae96]
---

# Quick 261223-pjb: the phase 97 review ledger is settled

12 fixed, 0 open. Planned and executed inline, without the planner and executor agents.

- WR-04: `head::run` writes the last running flag before it releases the app.
- WR-05: a panicking probe still answers `unknown`; the warning now names the probe and its message.
- WR-06: a refused launch input logs one line with the app id and the fixed refusal word, never a path.
- IN-02: `crate::app_id::is_steam_app_id` is the one rule in `gamelib-steambridge`. Kept apart on purpose: the engine crate's
  private copy, and uninstall's log guard, which takes any number of digits.
- IN-03: `format_direct_launch_started_line`, its test and its golden are gone; the notices floor is 37 (was 38).
- Ledger only: IN-01 (97.3's 15 s timer), IN-04 (97.3-17 retired the op), IN-05 (the shell fills both paths).

## Verified
- `gamelib-steambridge` and `gamelib-steamlaunch` tests pass with main merged in; clippy 1.99.1 on both is clean; fmt.
- The WR-04 and WR-05 tests fail on the old behaviour.
- Planning gates. Prettier omitted: every written non-Rust path is prettier-ignored.

## Not verified
- The shell crate was not built or tested. Nothing was tried in the running app, or on Linux or Windows.

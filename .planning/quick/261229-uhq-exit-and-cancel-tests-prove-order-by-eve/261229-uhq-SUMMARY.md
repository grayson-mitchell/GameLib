---
phase: quick-261229-uhq
plan: 01
subsystem: testing
status: complete
completed: 2026-12-29
commits: [7955448b74]
---

# Exit and cancel tests prove order by events: summary

The four tests in the todo no longer measure time. Production code is unchanged.

## Deviations

- Planned and executed inline, without the planner and executor agents.
- Two more tests with the same weakness were fixed: `exit_helpers_hold_a_registrant_and_run_after_the_token_is_cancelled`
  (100 ms sleep against a 0.3 s helper) and `cancel_wakes_backoff` (a 50 ms limit).
- Renamed: `..._inside_the_bound` is now `..._at_its_bound`, and `cancel_during_an_outage_wait_returns_promptly` is now
  `cancel_ends_an_outage_wait`. How tightly a call keeps to its bound is no longer measured anywhere.

## Left alone

`no_exit_helper_is_left_in_the_child_set` still needs an `exit 0` helper to be seen ending within 400 ms.

## Verified

The three test targets pass, and clippy reports nothing in the changed files. With two busy loops per core for 40 s:
655 runs of the depot cancel tests, 86 of `exit_run`, 667 of the Valve quit test, no failure. Broken on purpose, the
code failed the matching test each time: helpers run one after another, the bound ignored, only the leader killed, no
registrant, a backoff that ignores the cancel. The Valve test was not checked that way. Run on macOS only.

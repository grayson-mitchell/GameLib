---
phase: quick-270102-i7p
plan: 01
status: complete
completed: 2027-01-02
requirements: [QUICK-270102-i7p]
---

# An Amazon Verify says that the disk is too full: summary

Commit `fb9a96e1b6`.

- New Verify ending `notEnoughSpace`, with `neededBytes` where the size is known. Only Amazon gives it so far.
- Notice and notification: "There isn't enough free disk space to verify this game. The store needs 3.3 GiB free, the size of
  the whole game." Without a readable manifest: "... The store needs room for the whole game."
- Version row: "Verify failed. There is not enough free disk space.", with Retry as before.
- The size is the sum of all files in the installed version's manifest. nile 1.2.0 (`downloading/manager.py`) loads that same
  manifest for a verify and compares that sum with the free space.
- The log line is unchanged.

## Not changed

- nile still asks for room for the whole game. That check is nile's own, so only a changed nile can ask for less.

## Verified

- All tests of `gamelib-app` and `gamelib-nile`, the shell's `game_control_native` tests, 127 jest suites around the notice and
  the game page, `tsc`, clippy on the three crates, the translation lint and prettier, on Windows.

## Not verified

- In the running app: live check H10.

## Process

Planned and carried out in the main session, without the planner and executor agents. The plan was written down after the code.

---
phase: quick-261230-t3f
plan: 01
subsystem: Steam verify
tags: [steam, verify, adoption]
requires: []
provides:
  - "adoption::pending_decision: whether the running Steam has a GameLib install, read only, shared by Play and Verify"
  - "VerifyResult outcomes needsSteamRestart and needsSteamSignIn"
affects: [Verify, Play]
requirements: [QUICK-261230-t3f]
completed: 2026-12-30
status: complete
commits: 1
---

# Quick 261230-t3f: Verify on a game Steam has not loaded yet Summary

Steam refused to verify WazHack because it had not loaded the install GameLib made while Steam was open. Verify now says to
restart Steam (or sign in) first, instead of "Error Repairing". The evidence is in the todo.

## What changed

- `pending_decision` is the decision block of `play_gate`, moved out unchanged. It changes nothing; Play still acts on it.
- Repair asks a new `steam_wait` port on the native-manifest route, right before `steaminstall_validate`. An adopted game, no
  record, a stopped Steam and an unreadable manifest go on as before.
- The notice and the OS notification carry the message. English only, as the other Verify outcomes are.

## Commit

- `c766c30c04` fix(261230-t3f): Verify says to restart Steam first for a game Steam has not loaded yet

## Tests

Full suites of gamelib-app, gamelib-steamlaunch and the shell (2298 passed, 2 ignored), no failure; every recorded golden
replays unchanged. Clippy without warnings, `cargo fmt --check`, tsc, eslint (0 errors), prettier and the related jest suites.

## Not done

- Nothing owed: the live check passed on 2026-12-30 (operator, macOS); its steps are in `todos/completed/2026-12-22-verify-refused-for-a-gamelib-installed-native-steam-game.md`.
- The work ran inline, without the planner and executor agents, in its own worktree: another session was editing the checkout.

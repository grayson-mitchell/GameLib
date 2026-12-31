---
phase: quick-261230-r7h
plan: 01
status: complete
live_gate: owed
---

# Summary: a warning before a game that imports missing Steam functions starts

Code commit: `fcfcc80e1f`. Planned and executed inline, without planner or executor agents.

- The stored scan has two new optional members: `missingImports`, and `missingImportsNoticeShown`, which a new scan resets.
- The notification is "This game may crash when it starts", with up to three function names. The log line
  `[bridge-notice] appId=<id> reason=missing-imports:<names>` has them all, on every launch.
- The place goldens hold `missingImports` to its rule (a part of the misses), because no recording has it.

Tests: gamelib-steambridge 1341 unit and 553 integration, gamelib-steamlaunch 416 and gamelib-steambridge-cli 28 passed.
Clippy, `cargo fmt --check`, prettier and the translation lint are clean. The shell's own suite was not run.

Not changed: a scan stored before this has no `missingImports`, so it warns only after the shim is placed again. A
withheld shim gives no such warning, because the game then loads its own dll.

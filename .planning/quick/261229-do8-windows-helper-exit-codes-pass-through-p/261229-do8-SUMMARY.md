---
phase: quick-261229-do8
plan: 01
subsystem: launch-runner
status: complete
tags: [windows, powershell, gogdl, legendary, nile]
---

# Windows helper exit codes pass through PowerShell

Commit `7046f72367`.

- On Windows a failed gogdl, legendary or nile run now answers `Process exited with code N`, as on macOS and Linux. It read as 0 before.
- A program that cannot be started still gives 1.
- Game launches are unchanged: their exit code is still not seen on Windows when they go through PowerShell.
- The bundled gogdl, legendary and nile were run through the new form: 0 for `--version`, 2 for an unknown command.
- Found on the way, not fixed: `2026-12-29-start-process-wait-adds-a-second-to-every-windows-helper-run.md`.

Tests of gamelib-launch, -gog, -legendary, -nile and -sideload pass on Windows, clippy (launch, gog) and rustfmt too. **Not tried in the
live app.** Planned and written inline, without the planner and executor agents.

---
phase: quick-270102-eqx
plan: 01
status: complete
---

# Start store helpers on Windows without PowerShell: summary

Commit `6974137975`. The rule is `starts_without_powershell` in `gamelib-launch/src/runner/call_runner.rs`.

Measured on Windows 11 with the bundled CLIs, `--version`, captured output, median of five runs:

| CLI       | Through PowerShell | Started itself |
| --------- | ------------------ | -------------- |
| legendary | 1.35 s             | 0.99 s         |
| gogdl     | 1.37 s             | 0.75 s         |
| nile      | 1.37 s             | 0.88 s         |

So a run is 0.4 to 0.6 s shorter; the todo's full second was measured with `cmd /c exit 3`, which ends at once.

## What else changes

- The logged command line of these runs is the CLI itself, no longer `powershell -NoProfile Start-Process ...`.
- A CLI that is missing fails with the start error, not "Process exited with code 1".

## Tests

On Windows: `gamelib-launch`, `gamelib-legendary`, `gamelib-gog`, `gamelib-nile` and `gamelib-sideload` pass; clippy is clean for
`gamelib-launch`. Nothing was run in the app.

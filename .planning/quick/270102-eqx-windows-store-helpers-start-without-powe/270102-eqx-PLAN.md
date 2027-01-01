---
phase: quick-270102-eqx
plan: 01
---

# Start store helpers on Windows without PowerShell

Todo: `2026-12-29-start-process-wait-adds-a-second-to-every-windows-helper-run.md`. Planned and run inline, with no planner or executor agent.

1. `call_runner.rs`: a legendary, gogdl or nile helper whose program is an absolute `.exe` path is started itself. PowerShell stays for game
   runs, `legendary uninstall`, sideloaded programs, and alternative binaries that are batch files or bare names.
2. `windows_quoting.rs`: exit codes (also of a helper that ends at once, repeated), arguments and a missing program, with the real
   powershell.exe on `PATH`.
3. Verify: tests of `gamelib-launch` and the store crates, clippy with `-D warnings`, `cargo fmt --check`, prettier on `deltas.json`.

---
phase: quick-261225-wfx
plan: 01
type: execute
autonomous: true
---

# Quick 261225-wfx: three fixes for 0.16.1

Written with the work, not before it: the causes were read from the code in the main session, and each fix is a few lines.

1. macOS: `rpc_humble_login_close` ends the sheet before it closes the window.
2. Windows: the Steam watch's `stamp_of` answers nothing for a process that has exited.
3. Windows: store helper runs and `ProcRunner` probes ask for no console window; a game launch is unchanged.

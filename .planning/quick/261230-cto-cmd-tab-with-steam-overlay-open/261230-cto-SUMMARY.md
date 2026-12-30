---
phase: quick-261230-cto
plan: 01
status: complete
live_gate: owed
---

# Summary: Cmd+Tab with the Steam overlay open

Built as planned: `overlay_cmdtab.dylib` (all three overlay routes), its build step, and the insert before Steam's dylibs.

Checked:

- `overlayCmdtabSmoke.test.ts`: against a fake Steam hook the switch does not happen without the module and happens once with
  it; once, not twice, with the overlay closed; never when no display is captured.
- Loaded with the real `gameoverlayrenderer.dylib` (x86_64): inserted before it, Steam's hook calls ours; inserted after, it
  does not. The insert order is the fix's one hard requirement.
- All `gamelib-steambridge` tests pass with no golden changed; clippy clean.

Not checked: a real game. That Grim Dawn captures the displays is inferred from its `options.txt` and the desktop mode, not
observed.

Live check: Grim Dawn (219990), Shift+Tab, Cmd+Tab with the overlay open leaves the game; switch back, close the overlay, and
the game still takes input. The DRM wine log has `overlay_cmdtab switch`. If that line is missing, the displays were not
captured or the key did not reach the process, and the cause above is wrong for this title.

---
phase: quick-261230-cto
plan: 01
type: execute
autonomous: true
---

# Cmd+Tab out of a captured fullscreen game while the Steam overlay is open

Todo: `2026-12-18-grim-dawn-cannot-cmd-tab-with-overlay-open`.

Its guess (the input fix is not applied on the DRM route) does not hold: the input fix needs the bridge helper's signal,
which the DRM route has no publisher for, and its block sits in `sendEvent:`, upstream of the handler that does the switch.

Cause, read from the binaries (CrossOver 26.3 `winemac.so`, Mac Steam `gameoverlayrenderer.dylib`):

1. winemac captures the displays for a display mode change (Grim Dawn: 3440x1440 at 100 Hz on a 3840x1600 at 144 Hz desktop).
   Its own `didSendEvent:` then handles Cmd+Tab through `handleCommandTab`.
2. Steam's renderer exchanges `-[NSApplication nextEventMatchingMask:untilDate:inMode:dequeue:]` at load and keeps key events
   while the overlay is open, so `didSendEvent:` never sees the key.

Tasks:

1. `overlay_cmdtab.m`: hook the same method beneath Steam's; after a dequeued Cmd+Tab call `handleCommandTab` on the next main
   queue turn, only while `areDisplaysCaptured`. No event is changed. The vendored shim stays byte for byte.
2. Build it with the other overlay dylibs; insert it between the shim and `steamloader.dylib` on every overlay route, only when
   the file exists.

Verify: smoke test (red without the module), steambridge tests with goldens unchanged, clippy, prettier on the written TS.

Owed: one live Play of Grim Dawn.

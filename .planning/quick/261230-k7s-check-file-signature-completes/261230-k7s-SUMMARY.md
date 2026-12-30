---
phase: quick-261230-k7s
plan: 01
status: complete
live_gate: passed
---

# Summary: CheckFileSignature completes as a failed call

`CheckFileSignature` joined `STUB_FAILED_CALL_RESULTS`, with a new `ioFailure` form that sets the call's failed flag. The
result struct has no error field, and its 0 already means "invalid signature".

The Wine harness replays Portal's loop on the real x86 DLL: before the fix the handle was 0 and never completed, after it the
first poll answers done and failed.

What the game does with it (read from `engine.dll`): it warns, refuses VAC-secured servers for the session, and carries on.

Live check: Play Portal through the bridge; it reaches its menu.

Passed live 2026-12-30: Portal (400) no longer froze, reached its menu, and read its stats and achievements.

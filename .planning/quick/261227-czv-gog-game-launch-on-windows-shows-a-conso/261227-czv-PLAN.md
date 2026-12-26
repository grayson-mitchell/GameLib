---
phase: quick-261227-czv
plan: 01
type: execute
autonomous: true
---

# Quick 261227-czv: no console window beside a game launch on Windows

Written with the work, not before it, in the main session (no planner or executor agent).

1. `gamelib-proc`, `gamelib-launch`: a game run can start with `CREATE_NO_WINDOW`; it does unless the game's program needs a console.
2. `gamelib-gog`, `-legendary`, `-nile`: name the program the store CLI will start.
3. `gamelib-launch`: `0xC000013A` on a game run is a stop, not an error.
4. Move the todo to completed.

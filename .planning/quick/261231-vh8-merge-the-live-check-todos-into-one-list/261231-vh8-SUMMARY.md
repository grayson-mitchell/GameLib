---
quick_id: 261231-vh8
status: complete
completed: 2026-12-31
---

# Quick 261231-vh8: One list for the live checks

`.planning/LIVE-CHECKS.md` holds every open live check once, with a column per system: 115 rows. Open cells: Mac 59, Windows 64, Linux 48.
Planned and run inline, without the planner and executor agents. Planning files only.

- 21 todos moved to `completed/` with `merged_into:` and a note that they are not finished.
- `2026-12-25-steam-game-end-not-seen-on-windows.md` closed; it had passed live.
- Re-filed: the Humble sync fault (`ready: blocked`) and the notices behind store pages (`ready: code`).
- Added checks that no todo held: 261231-cdj 1 to 4, 261231-eq7 4, 5, 7 and 8, the cancel check of 261231-f25, and `bebcd66efe`.
- New todo: `2026-12-31-run-the-merged-live-check-list.md`. `LIVE-CHECKS.md` is in the gsd-graph corpus.

Not done: no check was run, and the test runner is not built. Which rows are `auto` is a judgement; that a script can drive the app is unproven.
`pnpm planning-gates`: 12/12.

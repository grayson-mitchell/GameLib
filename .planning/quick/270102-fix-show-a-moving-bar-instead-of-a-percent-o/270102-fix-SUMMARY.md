---
phase: quick-270102-fix
plan: 01
status: complete
---

# A moving bar instead of a percent on the "Managed by Steam" rows: summary

Commit `3be3b1f998`. Frontend only. `steamManagedPercent` is gone, and a row no longer carries figures.

## Verified

- jest: 598 tests in 15 files (Downloads page, theme tokens); codecheck; prettier; eslint without errors.
- In the app on Windows, with a stand-in update put in the store: the bar moves across, no number. The operator said it looks right.
- Not seen: a real update with the new bar, and macOS and Linux.

## Left as it is

- `client_updates.rs` still works out the percent and the size and sends them in `steamClientUpdates`. The page does not read them.
- The game page and the game card show the percent of an update GameLib handed to Steam from the same kind of counts. Not looked into.

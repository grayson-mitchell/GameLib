---
phase: quick-270102-kgx
plan: 01
status: complete
---

# Fix the four failing rule tests on main: summary

Commit `1abd7a4340`. No rule was changed.

- `mainWindowLookup` (2 tests): the test driver (`dev_drive.rs`) used `get_webview_window`, which finds nothing once a store page has been open.
  That is why it stopped answering in live check A13. It uses `get_webview` now. Not tried in the running app.
- `shellLogCategoryOnly`: the driver's log line already had only the error kind; it is bound to `kind` now.
- `rustSourceRules`: the clean-up of old save backups removes through `guarded_remove`.

## Verified (Windows)

The three suites, 150 tests. cargo test of the shell: 2244 pass. gamelib-steambridge: 1371 pass and 1 fails, with and without this change:
`maintenance::remove_all::tests::a_bottle_goes_after_its_real_game_and_manifest_went`.

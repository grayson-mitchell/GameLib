---
phase: quick-261230-sgv
plan: 01
status: complete
---

# Summary: the renderer's dead invoke-timeout branches are gone

Code commit: `8d2abedb9e`. Planned and executed inline, without planner or executor agents.

- Deleted `isInvokeTimeout`, `isStatusMoving`, the `stillRunning` option, the `release` event and the two re-read helpers,
  with their tests. Every rejected row action is now a failure with Retry.
- No bound was added in Rust (user decision): a handler that never answers still leaves its row busy.

Tests: the GamePage suites (68 suites, 1227 tests) passed; `tsc` and prettier are clean, eslint has 0 errors. The whole
suite was not run. No live check is owed: the deleted branches could not run in the app.

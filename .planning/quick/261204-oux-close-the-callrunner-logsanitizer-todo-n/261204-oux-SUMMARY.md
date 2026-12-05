---
quick_id: 261204-oux
status: complete
date: 2026-12-04
---

# Quick 261204-oux: close the callRunner logSanitizer todo

Closed with no code change. The todo deferred two items to 88.2-22: narrow the TS `logSanitizer` type to the two names,
and re-record the `mask-secret` golden case with a named sanitizer.

- The narrowing was already done. `RunnerOptions.logSanitizer` is `'gogAuth' | 'nileAuth'` (`src/common/types.ts`),
  and gog and nile pass names (88.2-22, `c59633983`).
- The re-record cannot be done. 88.2-23 (`3ec0dd557`) retired the runner oracle and 88.2-24 (`686537757`) deleted
  `commandRunner.ts`, so nothing can record a golden. A hand-written expectation would be fabricated, so the
  `test-local-sanitizer` delta stays as the permanent replay rule for that case.

The todo moved to `.planning/todos/completed/` with a Resolution section. `todo-frontmatter-gate.py` passed (46 pending
todos).

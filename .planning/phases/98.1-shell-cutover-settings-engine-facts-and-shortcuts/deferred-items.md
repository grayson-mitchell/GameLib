# Phase 98.1 deferred items

Found during execution, outside the plan that found them.

- **98.1-01:** `node meta/lintScoped.cjs --tests` fails on one error:
  `src/backend/sidecar/__tests__/steamFlows.test.ts:108` `'SteamGameInfo' is defined but never used`
  (`@typescript-eslint/no-unused-vars`). The file was last changed by 98-13 (`e86b57833e`), before this
  phase. Not fixed: 98.1-01 does not touch it.

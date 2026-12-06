---
phase: quick-261128-tpe
plan: 01
subsystem: settings-ui
tags: [settings, i18n, discord, cleanup]
status: complete
key-files:
  deleted:
    - src/frontend/screens/Settings/components/DiscordRPC.tsx
  modified:
    - src/frontend/screens/Settings/components/index.ts
    - src/frontend/screens/Settings/sections/GeneralSettings/index.tsx
    - meta/i18nForkTouchedFiles.json
    - meta/__tests__/genI18nGateScope.test.ts
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
    - src/common/types.ts
    - src/common/types/ipc/settingsSchema.ts
  moved:
    - .planning/todos/pending/2026-11-25-discord-rpc-setting-inert-after-88-1.md -> completed/
decisions:
  - "discordRPC stays declared as a retired legacy key (schemas.json and ipcSchemaSnapshot.json byte-identical)"
commits: 5
plan_head_before: b5e834b267aacdc049a6c76c9318c08c932e3eaf
plan_head_after: da7a005bfd91925386bf7b0d75f4bfcdd566d86e
completed: 2026-11-28
---

# Quick 261128-tpe: Remove the dead Discord presence toggle

The inert Discord presence toggle is gone from Settings > General. The `discordRPC` key stays declared as a documented retired key, so existing configs and the generated store schemas are unchanged.

## Commits

- `d855667eb` refactor: toggle component, barrel export and use deleted; fork-touched artifact 484 -> 483; DECLARED_UNSCANNED_DEBT -1 with ledger entry.
- `4bce14f54` chore: two fork-owned en strings dropped; presence baseline re-recorded by its writer (22416 -> 22320).
- `76ed12fb7` docs: retired-key comments at the `AppSettings` and `appSettingsShape` declarations.
- `da7a005bf` docs: todo moved to completed/ with a Resolution.

`commits: 5` in the frontmatter is the raw `rev-list` count over the range; one of the five is another task's commit (`95836a275`, quick 261128-tot) that landed on main in between. This plan made four.

## Deviations from Plan

**1. [Rule 1 - Bug] Hard-coded 484 counts in genI18nGateScope.test.ts**
- **Found during:** Task 1 post-commit full-suite run.
- **Issue:** Three `--rewrite-scope guard` specs (A0, A3, A4) and the titles of A2/A3/A4 hard-code the 484-file fork-touched count, which the plan did not list. Deleting a file made them fail (483 received).
- **Fix:** 484 -> 483 in those spec titles and expectations (lines 1549-1646). The commit was amended (own, unpushed) so Task 1 stays one commit.
- **Files modified:** meta/__tests__/genI18nGateScope.test.ts
- **Commit:** d855667eb

Otherwise executed as written.

## Gates

All passed: consumer grep (only parity test and schemas.json); Task 1 automated block (codecheck, both Settings tests, CI-readable ratchet, prettier); full `genI18nGateScope.test.ts` after the fix (26 pass, 1 skipped); `lint-translations:gamelib` (22320 findings, 0 hard failures); `i18n-churn-guard` clean; `genStoreSchemas.ts --check`, `check:ipc-contract`, `settingsParity.test.ts` (126), final `codecheck`; prettier on all non-ignored paths. Not run: the optional `cargo test -p gamelib-store --test corpus` (schemas.json unchanged).

## Known Stubs

None.

## Self-Check: PASSED

Deleted component absent; commits d855667eb, 4bce14f54, 76ed12fb7, da7a005bf are ancestors of HEAD.

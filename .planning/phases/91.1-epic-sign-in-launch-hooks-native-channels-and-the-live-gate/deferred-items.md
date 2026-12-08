# Deferred items, phase 91.1

## Found by 91.1-05 (out of scope, not fixed)

- `pnpm find-deadcode` reports two new knip findings, both in `src/backend/testUtils/legendaryOracle/loginWindowRig.ts`
  (added by 91.1-04): type `SeamAnswer` and type `SeamRejects` are exported and unused. Remove the exports or tag a
  justified one `@public`. 91.1-05's own files have no finding.

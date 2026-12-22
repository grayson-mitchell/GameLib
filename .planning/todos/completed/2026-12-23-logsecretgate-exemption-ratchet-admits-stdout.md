---
created: 2026-12-23T12:00:00.000Z
title: "The logSecretGate exemption ratchet admits stdout as well as stderr instead of pinning to stderr"
area: testing
files:
  - meta/__tests__/logSecretGate.test.ts (the exemption-identifiers assertion near line 473)
severity: minor
platform: any
ready: code
---

## Problem

From 92.1-REVIEW WR-02, validated open in 92.1-VALIDATION (Manual-Only). The ratchet test used to pin the exemption identifiers
to exactly `['stderr', 'stdout']`. It now asserts only that the list is non-empty and every entry is `stderr` or `stdout`. After
92.1-18 deleted GOG's REDmod `stdout` exemption every remaining `log-secret-gate-exempt` marker is a `stderr`, so a new `stdout`
exemption can be added without tripping the test. The count and file-list siblings limit the damage, but the point of the
ratchet is that adding a ninth must be a conscious act.

## Fix

```ts
expect(identifiers).toEqual(['stderr'])
```

with a comment that GOG's REDmod `stdout` exemption was the only one and was deleted in 92.1-18.

## Done when

`npx jest meta/__tests__/logSecretGate.test.ts` is green with the exact pin.

## Resolution (2026-12-23)

Already fixed before this todo was worked. `6185bdc156` (98.5-11) deleted `src/backend/utils.ts` with the sidecar backend, and the
ratchet in `meta/__tests__/logSecretGate.test.ts` now asserts `expect(report.exemptions).toEqual([])`: zero exemptions of
either kind, stricter than the `['stderr']` pin this todo asked for. No code change was needed.

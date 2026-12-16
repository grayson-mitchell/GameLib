# Deferred items, phase 92.2

## From 92.2-07 (found, not caused by it)

- `pnpm find-deadcode` reports three new knip findings, all from 92.2-03's capture tooling: `meta/nileRedact.ts` exports `joinPipe` and `leakHash` with no importer, and `meta/captureNileTranscripts.ts` is reported as an unused file (its entry is the `capture:nile` script). Fix by tagging a justified export `@public` or by registering the entry in the knip config. Owner: whoever next touches 92.2-03's tooling.
  status: resolved
  **Resolved in 92.2-06:** `meta/captureNileTranscripts.ts` is registered as a knip entry in `knip.jsonc`, `leakHash` is no longer exported (used only inside `meta/nileRedact.ts`), and `joinPipe` is imported by the capture tool now that it is an entry; `pnpm find-deadcode` passes.

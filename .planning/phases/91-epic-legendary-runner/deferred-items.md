# Phase 91 deferred items

Out-of-scope discoveries, logged and not fixed by the plan that found them.

## Found by 91-06

- `pnpm find-deadcode` (knip ratchet) fails on findings introduced by 91-03, none in 91-06's files:
  - `meta/legendaryRedact.ts`: exports `joinPipe`, `redactText`; types `PlaceholderName`, `ReplaceCounts`
  - `meta/captureLegendaryTranscripts.ts`: reported as an unused file
  - Fix: tag the justified exports `@public` (or make them module-private), and register the capture tool as a knip entry (it runs through `pnpm capture:legendary`).

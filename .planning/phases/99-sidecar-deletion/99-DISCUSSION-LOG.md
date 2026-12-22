# Phase 99: Sidecar deletion - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-23
**Phase:** 99-sidecar-deletion
**Areas discussed:** Update test, Win/Linux checks, Test gates, Extra debt

---

## Update test

| Question | Options (chosen marked ✓) |
|----------|---------------------------|
| Which build to update from | ✓ 0.15.6 draft · Published v0.8.0 · Both |
| How the app is offered the new build | ✓ Publish for real · Separate test feed |
| Which OSes run the live update | Mac and Windows · Mac only · ✓ All three |

## Win/Linux checks

| Question | Options (chosen marked ✓) |
|----------|---------------------------|
| What closes the phase | ✓ Triage like 98.5 · Everything passes · Split them out |
| A check that cannot be run | ✓ Record and move on · Block until run |

## Test gates

| Question | Options (chosen marked ✓) |
|----------|---------------------------|
| Gates living in `src/backend` | ✓ Move live ones · Delete nearly all |
| Scope of the return gate | ✓ Repo and packages · Repo only |

## Extra debt

| Option | Selected |
|--------|----------|
| EA/Ubisoft installer signature check | ✓ |
| Windows move progress | |
| GOG v1 setup ProductId | |
| None of them | |

## Claude's Discretion

Plan split, deletion order, gate placement, package inspection method, version number, CLAUDE.md wording.

## Deferred Ideas

Windows move progress and GOG v1 ProductId stay as todos.

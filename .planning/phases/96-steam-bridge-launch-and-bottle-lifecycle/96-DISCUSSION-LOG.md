# Phase 96: Steam bridge launch and bottle lifecycle - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-10
**Phase:** 96-steam-bridge-launch-and-bottle-lifecycle
**Areas discussed:** Scope and split

Areas offered but not selected: Bottled Steam (`bottle.ts`), Live gate, Game outlives GameLib?
These were recorded as Claude's discretion with defaults.

---

## Scope and split

### How to split

| Option | Description | Selected |
|--------|-------------|----------|
| Let the planner measure, then split | First planner pass sizes it; a 96 family is proposed past ~15 plans and the operator approves it | ✓ |
| Split now by seam | Fix the sub-phases now, e.g. bottle; helper and launch; stop, deadline and session end; deletion and live gate | |
| One phase, no split | A single Phase 96 however many plans | |

### Native helper TS in 96?

| Option | Description | Selected |
|--------|-------------|----------|
| Yes, port it in 96 | Every bridge launch goes through it; becomes a gamelib-proc spawn with a Registrant | ✓ |
| Defer to 97 | Keep as TS shims, port with DRM mode and the overlay | |

### Files with 97/98 rows

| Option | Description | Selected |
|--------|-------------|----------|
| Thin rustInvoke shims | The 90.1/90.2/95 pattern; never pull 97/98 caller code forward | ✓ |
| Pull 97/98 callers forward | Port the remaining callers in 96 so these files die whole | |

**User's choice:** All three recommended options.

---

## Claude's Discretion

- Bottled Steam (`bottle.ts`): port as scheduled. Put retire-versus-port to the operator if
  research finds it possible.
- Live gate: the 95 D-04 shape. The planner states the relaunch-versus-census split.
- Game lifetime on GameLib exit: research, then propose. It is a checkpoint if what the player
  sees changes.
- Crate shape, and which todos to fold in.

## Deferred Ideas

None.

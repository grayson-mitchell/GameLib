# Phase 97: Steam bridge DRM mode, overlay and known fixes - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-13
**Phase:** 97-steam-bridge-drm-mode-overlay-and-known-fixes
**Areas discussed:** Split and order, Live gate titles, DRM runner and client, Todos to fold

---

## Split and order

| Option | Description | Selected |
|--------|-------------|----------|
| Measure, then split | 96 D-01: planner sizes it, proposes a 97 family, operator approves | ✓ |
| Fix the split now by concern | 97 DRM, 97.1 overlay, 97.2 launch prep, 97.3 cutover and gate | |
| One phase, no split | One big phase (likely 50+ plans) | |

| Option | Description | Selected |
|--------|-------------|----------|
| Launch prep layer first | Verdict, route, notices and launch heads first; DRM and overlay plug into a Rust head | ✓ |
| DRM first | The riskiest part first | |
| You decide | Researcher and planner pick from the importer graph | |

| Option | Description | Selected |
|--------|-------------|----------|
| Keep the 96.4 dating | 97 deletes rows dated 97; drivers stay 98 | ✓ |
| Pull the drivers into 97 | Port the install/maintenance drivers in 97 too | |

**User's choice:** Measure then split; launch prep first; keep the 96.4 dating.

---

## Live gate titles

| Option | Description | Selected |
|--------|-------------|----------|
| All three live | Grim Dawn, Raft, Ranch Simulator relaunched with fresh evidence | ✓ |
| Grim Dawn live, others census | Negotiates criterion 1 down | |

| Option | Description | Selected |
|--------|-------------|----------|
| One TCP-mode and one DRM-mode game | Overlay proven on both paths | ✓ |
| One TCP-mode game only | DRM-mode overlay only if cheap | |
| You decide | Planner picks | |

| Option | Description | Selected |
|--------|-------------|----------|
| One gate at the end | Final tree; also re-runs Avernum 6 and Planet Crafter | ✓ |
| End gate plus an early DRM smoke | Short Grim Dawn check after the DRM sub-phase | |

**User's choice:** All three live; overlay on both paths; one gate at the end.

---

## DRM runner and client

| Option | Description | Selected |
|--------|-------------|----------|
| One shared clone core | One clone/sign/verify module, DRM and overlay policies | ✓ |
| Two separate ports | Mirror the TS | |
| You decide | Researcher picks | |

| Option | Description | Selected |
|--------|-------------|----------|
| Keep failing closed | `unsupported-crossover`, existing notice | ✓ |
| Fail closed, plus a clearer notice | Notice names the CrossOver version | |

| Option | Description | Selected |
|--------|-------------|----------|
| Keep as is, done with reqwest | Three-host allowlist, TLS + manifest sha2, shipped catalogue | ✓ |
| Also pin the Valve client hash | Stricter; breaks on every Valve client update | |

**User's choice:** Shared clone core; fail closed; trust model unchanged.

---

## Todos to fold

| Option | Description | Selected |
|--------|-------------|----------|
| Verdict + route quirks | installPath, stale drm-wrapped reason, forced-Windows nesting | ✓ |
| Confine the wine log path | F-96.2-10, O_NOFOLLOW, trace root | ✓ |
| Non-DRM reasons route to bottled | Narrow route.rs to DRM only | ✓ |
| Planet Crafter quit freeze | Diagnose during the gate | |

Follow-up, what happens instead of routing non-DRM reasons to bottled Steam:

| Option | Description | Selected |
|--------|-------------|----------|
| Stay on the bridge, show the failure | FailedThisSession retries and notices; Win64NoShim fails with a named notice | ✓ |
| Ask the player each time | Offer "Try bottled Steam" as a one-off | |
| You decide | Researcher proposes | |

**User's choice:** Fold the verdict/route quirks, the wine log path and the non-DRM routing; stay on the bridge and show the failure.

---

## Claude's Discretion

- Crate shape; the census's copy of the DRM trace grammar; the DRM restore/registry lifecycle mapping; overlay failure behaviour (keep today's unless research objects).

## Deferred Ideas

- CEG coverage in DRM mode and the retirement of bottled Steam.
- Not folded: the Planet Crafter quit freeze, the winebus PowerA pad wedge, x86 shim SDK parity (999.2), bottled play hiding GameLib.

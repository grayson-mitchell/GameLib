# Deferred items (found during 90.3-11, out of scope)

- 2026-12-07: `pnpm -s planning-gates` reports `seam-parity-sweep-gate.py` failing ("Axis A survivor set changed": the
  smoke guard expected at `src/backend/sidecar/loginSeamRegistration.ts:331` is now at `:334`). The line moved with the
  origin/main merge `8bd621c96` (Phase 94-28..94-31); 90.3-11 touches only `src/backend/storeManagers/nile/` and
  `.planning/`. Not fixed here: the gate's `EXPECTED_AXIS_A_SURVIVOR_SET` belongs to the Phase 94 owner.

---
phase: 90
review: 90-REVIEW.md
titles: json
findings:
  - id: CR-01
    severity: critical
    disposition: fixed
    title: "Sign-in reports success when the refresh token was never persisted"
  - id: WR-01
    severity: warning
    disposition: fixed
    title: "The sign-out generation and epoch are captured after the token read, so a sign-out during the Keychain prompt is not fenced"
  - id: WR-02
    severity: warning
    disposition: fixed
    title: "The guided Steam installer is launched with elevation from a path that is never verified, and two concurrent starts corrupt it"
  - id: WR-03
    severity: warning
    disposition: fixed
    title: "The TS dev vault shares one file with the Rust vault but writes it non-atomically, follows symlinks, and rebuilds it from a failed read"
  - id: WR-04
    severity: warning
    disposition: fixed
    title: "A length bound is counted in UTF-16 units by zod but in bytes by the Rust decode"
  - id: WR-05
    severity: warning
    disposition: fixed
    title: "A shutdown that cuts `sign_out` short leaves the user signed in"
  - id: WR-06
    severity: warning
    disposition: fixed
    title: "A token read racing a write can cache the pre-write value"
  - id: IN-01
    severity: info
    disposition: fixed
    title: "Unused dependencies, and a manifest comment that describes them as used"
  - id: IN-02
    severity: info
    disposition: fixed
    title: "`guarded_helper_path` checks the bundled helper against itself"
  - id: IN-03
    severity: info
    disposition: fixed
    title: "`SessionPolicy.held` is never drained on the shim path, and `held_count` has no caller"
  - id: IN-04
    severity: info
    disposition: fixed
    title: "`RedeemPayload::from_untrusted` and `redeem_untrusted` are unreachable"
  - id: IN-05
    severity: info
    disposition: fixed
    title: "`steam_logout` does not serialise sign-outs, contrary to the router comment"
  - id: IN-06
    severity: info
    disposition: fixed
    title: "The registration header in `steamAuthFlowRegistration.ts` documents channels that no longer exist here"
  - id: IN-07
    severity: info
    disposition: fixed
    title: "`build_refresh_inputs` accepts `in_flight` and discards it"
open: 0
total: 14
recorded: 2026-12-23T00:32:10.000Z
---

# Phase 90: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| CR-01 | critical | fixed | quick 261203-a4l, b991a41f02 (the todo is in .planning/todos/completed/) |
| WR-01 | warning | fixed | 4756460f2b |
| WR-02 | warning | fixed | quick 261203-7fy, 0991600411: only an installer this process downloaded whole is launched, and a lock is held for the whole download |
| WR-03 | warning | fixed | the TypeScript dev vault was deleted, 98.5-09, 2652921142 |
| WR-04 | warning | fixed | the zod half of the wire was deleted, 98.5-10, f15307dc12 |
| WR-05 | warning | fixed | quick 261223-h05, 8c30718807 |
| WR-06 | warning | fixed | quick 261223-h05, d3f9e16482 |
| IN-01 | info | fixed | quick 261223-h05, 8efe8fdc95 |
| IN-02 | info | fixed | quick 261223-h05, 265502dcc9 |
| IN-03 | info | fixed | the shim's lease half was deleted, 98.3-14, 2e1f789c9d; every lease is now released through `SessionPolicy::release` |
| IN-04 | info | fixed | both functions were deleted, quick 261203-nwy, 09ccb31b1b |
| IN-05 | info | fixed | quick 261223-h05, 265502dcc9: the router comment now says that two sign-outs may overlap |
| IN-06 | info | fixed | the file was deleted, 98.3-03, b1c238acb2 |
| IN-07 | info | fixed | quick 261223-h05, 229d27ef7a |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.

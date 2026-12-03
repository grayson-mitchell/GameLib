---
phase: 90-steam-services-and-typescript-depot-path
review: 90-REVIEW.md
---

# Phase 90 review disposition

One row per finding in 90-REVIEW.md. Default is `open`; set `fixed`, `skipped` (with an "accepted:" reason) or `deferred` (with the reason) by hand.

| ID | Severity | Disposition | Source |
|----|----------|-------------|--------|
| CR-01 | critical | deferred | Sign-in reports success when the refresh token was never persisted (inherited from the TS store; deferred: D-18 todos 2026-12-02-steam-sign-in-token-write-failure-still-signs-in.md, fix before 90.2 live sign-in checks) |
| WR-01 | warning | fixed | Sign-out generation and epoch captured after the token read (inherited from the TS) | — fixed in 4756460f2
| WR-02 | warning | open | Guided installer launched elevated from an unverified path; concurrent starts share one `.part` |
| WR-03 | warning | open | TS dev vault shares a file with the Rust vault but writes non-atomically |
| WR-04 | warning | open | Length bound counted in UTF-16 units by zod, in bytes by the Rust decode |
| WR-05 | warning | open | A shutdown that cuts `sign_out` short leaves the user signed in |
| WR-06 | warning | open | A token read racing a write can cache the pre-write value |
| IN-01 | info | open | Unused dependencies in gamelib-steamsvc/Cargo.toml |
| IN-02 | info | open | `guarded_helper_path` checks the bundled helper against itself |
| IN-03 | info | open | `SessionPolicy.held` never drained on the shim path |
| IN-04 | info | open | `RedeemPayload::from_untrusted` and `redeem_untrusted` unreachable |
| IN-05 | info | open | `steam_logout` does not serialise sign-outs, contrary to the router comment |
| IN-06 | info | open | steamAuthFlowRegistration.ts header documents retired channels |
| IN-07 | info | open | `build_refresh_inputs` discards `in_flight` |

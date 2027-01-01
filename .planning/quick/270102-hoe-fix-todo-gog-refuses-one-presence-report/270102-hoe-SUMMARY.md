---
phase: quick-270102-hoe
plan: 01
status: complete
completed: 2027-01-02
requirements: [QUICK-270102-hoe]
---

# No GOG request on a token in its last seconds: summary

Commit `783ab27127`. Rust only, two files.

When `gogdl auth` answers a token that ends within 5 s, or that ended while it ran, the one credential fetch waits for the
end and runs it once more. All callers of `credentials::get` are covered, not only presence. A cached token also counts as
stale in its last 5 s. The shutdown token ends the wait; after a sign-in or a sign-out during it no second run is made.

## Verified

- The four new tests in `credentials_stub.rs` failed before the change. All tests of `gamelib-gog` pass on Windows
  (`--features harness`), clippy reports nothing in the two files, and the format check passes.
- `a_token_fetched_in_its_last_seconds_is_not_kept_past_its_end` now steps its clock by 2 s, not 3 s, so that its calls stay
  outside the last 5 s.

## Not verified

- In the running app: live check A16 in `.planning/LIVE-CHECKS.md` (more than 65 minutes signed in to GOG).

## Cost

- A caller that meets such a token waits up to 5 s and one more `gogdl auth`, about once an hour at most.
- A quit in a token's last 5 s does not delete the presence when the token is only in the cache, as was already so in the
  last minute of a token fetched earlier: the runner starts nothing once the exit has begun.

## Process

Planned and carried out in the main session, without the planner and executor agents.

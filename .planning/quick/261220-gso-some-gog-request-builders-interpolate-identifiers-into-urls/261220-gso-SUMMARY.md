---
phase: quick-261220-gso
plan: 01
subsystem: gamelib-gog
tags: [gog, url-encoding, security, rust]
requires: []
provides:
  - GOG request builders that percent-encode every interpolated identifier and query value
affects: [gamelib-gog]
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-gog/src/http.rs
    - src-tauri/crates/gamelib-gog/tests/http_requests.rs
key-decisions:
  - 'The games_v2 locale is encoded with search_param like every other query value; the TS wrote it raw, and that quirk is not kept'
  - 'A path value that is exactly . or .. is left as is (T-gso-03, accepted): encoding cannot stop dot-segment handling'
metrics:
  completed: 2026-12-20
commits: 2
plan_head_before: 3f78a03bce3f6451bc8a0294e0840d8a20a79755
plan_head_after: 97d25d1b573b6c0a95efcaf9200d42d563522290
status: complete
---

# Quick 261220-gso: encode identifiers in GOG request URLs Summary

The GOG request builders now percent-encode every id they put into a URL path, and the `games_v2` locale, so a value
holding `/ ? # &` can no longer add a segment, query pair or fragment to a request carrying the bearer token.

## Tasks

| Task | Name | Commit | Files |
| ---- | ---- | ------ | ----- |
| 1 (RED) | Pin a hostile id for every builder | 436843d58e | tests/http_requests.rs |
| 1 (GREEN) and 2 | Encode every interpolated value, then crate-wide checks | 97d25d1b57 | src/http.rs, tests/http_requests.rs (rustfmt only) |

## Verification

- RED: `every_interpolated_identifier_is_encoded` failed on the `galaxy_releases_request` line before the fix
  (7 passed, 1 failed).
- `http_requests`: 8 passed, including the golden sweep with `HTTP_SWEEP_FLOOR` still 237.
- Full `gamelib-gog` suite with `harness`: 533 passed, 0 failed. `http::` unit tests: 5 passed.
- Raw-interpolation gate: 11 at the start, 0 now.
- Clippy exits 0 and names neither file; `rustfmt --check` exits 0 on both.
- `graphify update .` run.

## Deviations from Plan

None in the code. Two procedural differences:

- Cargo ran with `CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-batch-target`, as the executor brief
  directs, not the plan's gate target.
- Two commits (test, then fix) under the TDD flow, where Task 2's done line speaks of one. Together they hold exactly
  the two planned files.

## Left open

- The todo `.planning/todos/pending/2026-12-13-gog-request-builders-interpolate-ids-unencoded.md` was not moved, and
  STATE.md and ROADMAP.md were not edited, per the executor brief.
- T-gso-03: a path value of exactly `.` or `..` is still read as a dot segment. A follow-up todo can be filed if wanted.

## Known Stubs

None.

## Self-Check: PASSED

Both source files exist, and commits 436843d58e and 97d25d1b57 are ancestors of HEAD.

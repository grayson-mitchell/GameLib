---
phase: quick-261205-vgs
plan: 01
subsystem: steam-enrich
status: complete
tags: [steam, enrich, metadata, compare-and-set, golden, rust]
requires:
  - "todo:2026-12-05-steam-enrich-two-stale-merges-give-up"
provides:
  - "gamelib_steamcm::refresh::store_enrich_result (the shared merge-to-reply step)"
  - "steamcm_store_enrich ok reply carries result.details"
  - "steamlaunch fetch-once enrichment with a bounded re-merge (MERGE_ATTEMPTS = 4)"
affects:
  - src-tauri/crates/gamelib-steamcm
  - src-tauri/crates/gamelib-steamlaunch
tech-stack:
  added: []
  patterns:
    - "Re-merge a stale CAS from the fetched details under the already-held capture lock, never re-fetch"
    - "Golden marks (unmodelled `refresh: n`, `heldSection: true`) ride through enrich_entry's `rest` carry to prove which write a re-merge was built on"
key-files:
  created:
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--merge-stale-once-retries.json
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--merge-stale-twice-retries.json
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--merge-stale-exhausts-gives-up.json
    - .planning/todos/completed/2026-12-05-steam-enrich-two-stale-merges-give-up.md
  modified:
    - src-tauri/crates/gamelib-steamcm/src/refresh/mod.rs
    - src-tauri/crates/gamelib-steamcm/src/refresh/store_http.rs
    - src-tauri/crates/gamelib-steamlaunch/src/enrich.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/golden_enrich.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--fetch-capture-lock-write-makes-stale.json
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/MANIFEST.json
  deleted:
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--fetch-stale-once-reruns.json
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--fetch-stale-twice-gives-up.json
    - .planning/todos/pending/2026-12-05-steam-enrich-two-stale-merges-give-up.md
decisions:
  - "A stale enrichment write re-merges the one fetch's store details onto re-read entries, bounded at MERGE_ATTEMPTS = 4, instead of re-running the 15 s store fetch (user-approved, quirk 17)"
  - "steamcm_store_enrich's ok reply carries `details`; steamcm's store_enrich_result is the single merge-to-reply function both the store op and steamlaunch's re-merge run"
  - "The four stale-path enrich goldens are Rust-authored and hand-derived from enrich_entry's rules (the TS recorder is gone)"
metrics:
  duration: "15 min"
  completed: 2026-12-05
actuals:
  tokens: 14700
  tasks: 3
  commits: 4
plan_head_before: 46d73c691a49993d04816d675abde168453f0416
plan_head_after: 2871186a45de6a87cea35f827a4ff4c42789141e
---

# Quick 261205-vgs: Steam enrich fetches once and retries only the merge Summary

A stale Steam metadata compare-and-set now re-merges the one fetch's store details onto the re-read library and metadata
entries, up to 4 times under the capture lock it already holds. Before, it re-ran the whole 15 s store fetch and gave up
after the second stale write. Both the store op and the re-merge run steamcm's new `store_enrich_result`.

## What was built

- **steamcm** (`refresh/mod.rs`, `refresh/store_http.rs`): `pub fn store_enrich_result(app_id, cached, current, details,
  known_fix_mac32, now_ms) -> Value` builds the `steamcm_store_enrich` `result` (`delisted`/`enriched`/`noData`), and
  `details: details_json(details)` is added on every kind. `store_enrich` is now fetch + `store_enrich_result`.
  `StoreDetails` derives `Deserialize` (`rename_all = "camelCase"`) so it reads the `details_json` shape back. Tests:
  `store_ops_return_enrichment_and_details` asserts `details` equals the appdetails op's result;
  `details_json_reads_back_into_store_details` round-trips full and all-`None` details;
  `store_enrich_result_carries_details_on_every_kind`.
- **steamlaunch** (`src/enrich.rs`): `ENRICH_ATTEMPTS`/`enum Once`/`enrich_once` replaced by `fetch_once` (every
  settle path and log line verbatim) and `merge_and_write`. That function takes the capture lock once, then loops
  `1..=MERGE_ATTEMPTS`. On stale, it re-reads the metadata entry (the raw value is the next `expected`) and the library
  entry, then calls `remerge`, which re-parses details and the cached entry, re-checks `knownFixMac32` against the fresh
  entry, and calls `store_enrich_result`. `StoreResult.details` is kept as a raw `Value`. Re-merge failures log a fixed
  `steamlaunch:` reason code and the appId only. The apply-enrichment block became the `apply_enrichment` helper,
  unchanged. The module and `Fetch::Settled` docs were updated (quirk 17 noted as fixed).
- **Harness** (`tests/golden_enrich.rs`): `World::concurrent_write` (art_cover `refresh-<n>.jpg` plus the unmodelled
  `refresh: n` mark on the metadata and library entries); `staleMerges` lands a concurrent write just before each of
  the first N metadata writes; `fetch-under-held-lock` takes the held write from `input.heldEntry` (the `.nth(1)` store
  call lookup is gone); module doc names the four Rust-authored cases and why.
- **Goldens**: stale-once renamed to `enrich--merge-stale-once-retries` (`refresh: 1`); stale-twice renamed to
  `enrich--merge-stale-twice-retries` (`staleMerges: 2`, third merge writes, `refresh: 2`); capture-lock rewritten in
  place (`heldEntry` with `heldSection: true`); new `enrich--merge-stale-exhausts-gives-up` (`staleMerges: 4`, one
  store call, no apply, `refresh-4` left); MANIFEST 25 -> 26.

## Verification

- `golden_enrich`: 1 passed, `golden enrich: compared 26 floor 26`. Hand-derived re-merged values matched the replay
  with no reconciliation needed.
- `cargo test -p gamelib-steamlaunch --no-fail-fast`: 124 passed, 0 failed.
- `cargo test -p gamelib-steamcm --lib refresh::`: 135 passed, 0 failed (133 before).
- `cargo +1.99.1 clippy -p gamelib-steamlaunch -p gamelib-steamcm --all-targets`: 0 warning/error lines (after the
  deviation fix below). `cargo fmt --check` on both crates: clean.
- Golden diff since 46d73c691: 7 paths, 0 outside `golden/enrich/`.
- `pnpm planning-gates`: 12/12.
- Bound mutation: `MERGE_ATTEMPTS` set to 3 and to 5 each fails `enrich--merge-stale-exhausts-gives-up` (restored).
- No `npx prettier --check`: every written path is prettier-ignored or has no prettier parser (per the plan's
  `--file-info` measurements); `cargo fmt` is the formatter gate.
- `graphify update .` run (output gitignored).

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 | 51c2c7a70 | fix(quick-261205-vgs): fetch a Steam enrichment once and re-merge a stale write |
| 2 | 75e2bcb70 | test(quick-261205-vgs): rewrite the stale-path enrich goldens and pin the merge bound |
| 3 (deviation) | 61b0f34a7 | fix(quick-261205-vgs): name the re-merge's return type for clippy type_complexity |
| 3 | 2871186a4 | docs(quick-261205-vgs): close the two-stale-merges enrich todo with its Resolution |

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] clippy `type_complexity` on `remerge`'s return type**
- **Found during:** Task 3 (final clippy gate reported 3 lines, expected 0)
- **Issue:** `Result<(Map<String, Value>, Map<String, Value>), &'static str>` trips `clippy::type_complexity` on 1.99.1.
- **Fix:** added `type Remerged = (Map<String, Value>, Map<String, Value>);` and used it in the signature.
- **Files modified:** src-tauri/crates/gamelib-steamlaunch/src/enrich.rs
- **Commit:** 61b0f34a7

**2. [Rule 3 - Blocking] `World` had no case name for the `heldEntry` panic message**
- **Found during:** Task 2
- **Fix:** added `case: String` to the harness `World`, seeded in `replay`.
- **Commit:** 75e2bcb70

Minor implementation notes, not behaviour changes: the per-attempt write moves `entry` instead of cloning it, and the
apply-enrichment block moved verbatim into an `apply_enrichment` helper so the loop reads cleanly.

Side effect to note: restoring `enrich.rs` after the bound mutation with `git checkout -- <file>` fired the repo's
`.husky/post-checkout` hook (`pnpm i` + `download-helper-binaries`). The lockfile was up to date and no tracked file
changed; `pnpm planning-gates` ran fine afterwards.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: all 3 created fixtures, the completed todo, and the modified files; the 3 deleted paths are absent.
- FOUND: 51c2c7a70, 75e2bcb70, 61b0f34a7, 2871186a4 (all ancestors of HEAD).

---
created: 2026-12-05T12:00:00.000Z
title: "Steam metadata enrich gives up after two stale merges and leaves the Refresh's entry"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/enrich.rs (the stale re-run)
severity: minor
platform: any
ready: human
---

## Problem

The second attempt sends the library entry as `current` and the refreshed entry as `cached`, then gives up; the enrich result is lost until the next fetch. The Rust keeps it (D-18).

Source: 90.2-04 quirk 17; case `enrich--fetch-stale-twice-gives-up`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Decide whether a bounded third attempt or a later retry is wanted; change and re-record the case.

## Resolution (2026-12-05)

Fixed in quick 261205-vgs, by user decision (2026-12-05): a bounded retry of the merge, not a third fetch. One
enrichment is now one store call (`steamcm_store_enrich`), however many times its merge goes stale. The first merge
still writes the store reply's own `entry` and applies its own `game`. When that compare-and-set comes back stale, the
merge is redone under the capture lock already held: the `steam_metadata` entry is read again (the raw value is also the
next CAS `expected`), the library entry is read again, `knownFixMac32` is worked out again against the fresh entry, and
the fetched store details are merged onto them. Merging stops after 4 attempts (`MERGE_ATTEMPTS` in
`gamelib-steamlaunch/src/enrich.rs`, which replaces the fetch-loop bound `ENRICH_ATTEMPTS = 2`). To merge again without
fetching, the `steamcm_store_enrich` ok reply now carries `details` (the `steamcm_store_appdetails` shape), and both the
store op and the re-merge run steamcm's new `store_enrich_result`, so they cannot drift. `StoreDetails` reads the
`details` shape back through serde. The retries add no spawn, thread, timer, task or wait: they run on the fetching
thread under the `steamlaunch-enrich` registrant the fetch already holds.

Unchanged: fetch failures, malformed or `ok: false` replies, `noData` and the shutdown answer settle as before, with the
same log lines; the first merge's write; and the exhaustion warn ("kept changing during the fetch; left for the next
enrichment"), which now fires only after four stale merges. A re-merge that cannot run (no details, details or a cached
entry that do not parse, no data) logs a fixed `steamlaunch:` reason code and the appId only.

Cases: `enrich--fetch-stale-once-reruns` became `enrich--merge-stale-once-retries`, and `enrich--fetch-stale-twice-gives-up`
became `enrich--merge-stale-twice-retries` (two stale merges, one store call, the third merge writes).
`enrich--fetch-capture-lock-write-makes-stale` was rewritten in place (its held write now comes from `input.heldEntry`).
`enrich--merge-stale-exhausts-gives-up` is new (four stale merges, no apply call, the fourth write left). MANIFEST went
from 25 to 26. The four are Rust-authored: the TS recorder went in 90.2, and the re-merged values are steamcm's real
`enrich_entry` output, hand-derived and matched by the replay without adjustment. The harness's concurrent write now
sets an unmodelled `refresh: n` mark on the metadata and library entries, so each case shows which write its re-merge
was built on (`refresh: 1`, `refresh: 2`, and `heldSection: true` for the capture-lock case).

Evidence (macOS): `golden_enrich` 1 passed with `golden enrich: compared 26 floor 26` (25 before). The whole
gamelib-steamlaunch suite: 124 passed, 0 failed. The gamelib-steamcm `refresh::` filter: 135 passed, 0 failed (133
before; the new tests are `details_json_reads_back_into_store_details` and
`store_enrich_result_carries_details_on_every_kind`, and `store_ops_return_enrichment_and_details` now checks `details`
against the appdetails op). Clippy 1.99.1 over both crates with `--all-targets`: 0 warning or error lines.
`cargo fmt --check` on both crates: clean. Golden changes since 46d73c691: exactly 7 paths, all under `golden/enrich/`.
The exhaustion case pins the bound from both sides: with `MERGE_ATTEMPTS` mutated to 3 and to 5 it fails each time.

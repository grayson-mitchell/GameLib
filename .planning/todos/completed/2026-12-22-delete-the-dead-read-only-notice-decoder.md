---
created: 2026-12-22T00:00:00Z
title: Delete the read-only stores notice's argument decoder, which can no longer see any input (review WR-03)
area: store
severity: minor
platform: any
ready: code
files:
  - src-tauri/src/frontend_ready_native.rs
  - src-tauri/src/store_native.rs
  - src-tauri/src/inprocess_args.rs
---

## Problem

Phase 98.5 code review WR-03 (necessity): the only production caller of `store_native::read_only_notice` passes the literal
`{"tsEntries": []}`. The `StoreReadOnlyNoticeArgs` decoder, its reason enum, the entry-count and key-length checks, the
`bad-args` path and the merge of TypeScript entries after the host's entries can no longer see any input. The module docs at
`store_native.rs:21-25` still describe a sidecar `frontendReady` supplying the list. Locations: `frontend_ready_native.rs:250-253`,
`store_native.rs:636-690`, `inprocess_args.rs:2455-2490`.

## Fix direction

Make `read_only_notice` take no arguments (read the host's entries and call `read_only_notice_with`), delete the decoder types and
their tests, and update the module docs. Per Phase 98 D-10 the dead surface is deleted, not kept.

Source: `.planning/phases/98.5-shell-cutover-sidecar-off-ts-deletion-and-live-gate/98.5-REVIEW.md` WR-03. The operator's gap
closure for 98.5 covered WR-01 and WR-02 only.

## Resolution (2026-12-23)

Done as the 98.5 review fix for WR-03. `store_native::read_only_notice` takes only the emitter, `StoreReadOnlyNoticeArgs` and its
reason enum and item struct are deleted from `inprocess_args.rs`, the entry-count, key-length, `bad-args` and merge code is gone,
and the module docs describe the host's entries as the only source. The merge/de-duplication test now feeds
`read_only_notice_with` host entries only; the bad-args test is deleted with the path it drove.

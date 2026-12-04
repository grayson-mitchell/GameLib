---
created: 2026-12-03T16:18:47.000Z
title: "Steam bridge Verify answers the same done for a clean tree and for one it repaired"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/bridge_ops.rs (verify_installed_depots_with)
severity: minor
platform: any
ready: code
---

## Problem

Bridge Verify runs an install-mode job pinned to the installed manifests. On a clean tree it fetches nothing. On a
damaged one it re-fetches the chunks that failed. Both answer `{ status: 'done' }`, so the caller cannot tell the user
that files were repaired. It can only say the verify finished.

The goldens `bridge_job--verify-clean` and `bridge_job--verify-damaged` (recorded by 90.1-04) pin this. 90.1-18
copied it in Rust (D-18).

## Fix

Carry what the job did on the outcome: the job's `bytesFetched` / `chunksFetched`, or a `repaired` flag when anything
was fetched. Show "Repaired N files" against "All files verified". Re-record both goldens in the same change.

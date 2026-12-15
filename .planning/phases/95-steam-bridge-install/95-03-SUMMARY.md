---
phase: 95-steam-bridge-install
plan: 03
subsystem: steam-bridge
tags: [gamelib-scan, hostile-bytes, interface-versions, managed-pe, golden-oracle, rust-port]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: 95-01 steambridge tracer crate and the prettier-ignore of the reader vector folder
provides:
  - gamelib_scan::interface_versions (parse_interface_version_strings, parse_interface_version_strings_utf16, read_interface_version_strings, read_managed_interface_version_strings)
  - gamelib_scan::managed (read_pe_clr_header, effective_launch_arch, read_pe_effective_arch, read_managed_steam_api_imports)
  - steamBridgeScanReaders.oracle.test.ts, the recorder of the reader vectors (61 + 117 cases)
  - tests/readers.rs, the replay under recorded-count floors
affects: [95-07, 95-08, 95-10, 95-12]

actuals:
  tokens: 52400
  tasks: 2
  commits: 2
plan_head_before: 696db8cb5fb7c4f7236cafd31e1691db65507f8b
plan_head_after: 7e2edb8d083c42d8265f5706b7bb25309e810677

tech-stack:
  added: []
  patterns:
    - "Vectors are recorded from the TS over synthetic inputs (base64 runs and fill runs, so a megabyte of padding is a few characters) and replayed by the Rust reader; write mode exists in the TS oracle only"
    - "A hand matcher stands in for the TS regex (no regex crate): the letter classes exclude 0 and _, so the run after the literal prefix has one way to end and {2,40} is a length test"
    - "Managed reads go through a Budgeted RangeRead wrapper that refuses past 64 MiB asked for, as the TS counted reader does"

key-files:
  created:
    - src-tauri/crates/gamelib-scan/src/interface_versions.rs
    - src-tauri/crates/gamelib-scan/src/managed.rs
    - src-tauri/crates/gamelib-scan/tests/readers.rs
    - src-tauri/crates/gamelib-scan/tests/fixtures/readers/interface_versions.json
    - src-tauri/crates/gamelib-scan/tests/fixtures/readers/managed.json
    - src/backend/__tests__/oracle/steamBridgeScanReaders.oracle.test.ts
  modified:
    - src-tauri/crates/gamelib-scan/src/lib.rs

key-decisions:
  - "read_interface_version_strings returns Result<Vec<String>, ReadError> (Stat, Cap{size,max}, Open, Read); the TS message carries the OS error text and the path, so the vectors keep the kind and the cap numbers"
  - "The managed readers take &mut dyn RangeRead, so the slice reader and the ranged file reader are interchangeable; the replay runs every PE vector through both and requires they agree"
  - "The two reader modules stay out of OPS: in-process callers only"

requirements-completed: [STM-03]

duration: 40 min
completed: 2026-12-08
---

# Phase 95 Plan 03: Hostile-bytes scan readers Summary

**The interface-version string readers and the Mono managed-import / CLR-arch readers now run in Rust inside gamelib-scan, with the TS answer on all 178 recorded vectors, a version straddling a 1 MiB chunk boundary and truncated, oversized and non-PE inputs included.**

## Accomplishments

- `interface_versions.rs` reads the ASCII and UTF-16LE Steamworks version strings in 1 MiB chunks with a 96-byte (192 for UTF-16) overlap and a 512 MiB cap, answering the same sorted, deduped set as the TS. Stat, cap, open and read failures are a `ReadError`, never a panic; the managed variant reads as no versions.
- `managed.rs` ports the CLR header, the effective launch arch (an AnyCPU assembly without 32BITREQUIRED or 32BITPREFERRED reads x64, D-53-10) and the Mono steam_api import reader over bounded `read_at` calls. Every TS bound is kept: 96 sections, 16 streams, 4 Mi rows, 64 MiB metadata and total bytes asked for, 256-byte version, 32-byte stream name, 512-byte strings. Malformed input answers `parsed: false` / `None`.
- The oracle records 61 interface-version cases and 117 managed cases from the real TS readers on a fake HOME, and compares byte for byte by default, so a hand edit of a vector fails. `tests/readers.rs` replays both files under floors equal to the recorded counts.

## Task Commits

1. Task 1 (tracer, interface versions): `4e1c13b95`
2. Task 2 (managed reader): `7e2edb8d0`

## Deviations from Plan

### Auto-fixed Issues

None needed beyond the below; the plan otherwise ran as written.

### Deliberate choices

**1. Vector input shape.** The plan sketched `{ kind: 'bytes', base64 } | { kind: 'missing' } | { kind: 'repeat', ... }`. The recorded shape is `{ kind: 'segments', segments: [{ base64 } | { fill, count }] }`, `{ kind: 'missing' }` and, for the pure arch rule, `{ kind: 'arch', machine, clrFlags }`. One shape covers the inline and the generated inputs; a zero-run compressor keeps the 65,536-row MethodDef vector small.

**2. TDD rhythm on Task 2.** The recorded vectors are the reference, so there was no separate RED commit: the replay was written beside the port and passed on its first run over all 117 managed cases.

**3. Cyclic table.** The ECMA-335 table layout has no pointer cycle to follow (every table is a fixed-size row run), so the "cyclic or oversized table" edge is covered by the oversized and past-stream row counts, the cap-at-4 Mi vectors, the stream offset and size overflows, and the 64 MiB metadata boundary.

**4. Tracer gate.** After Task 1's commit the `<verify>` was re-run end to end (it passed) before Task 2 expanded; no checkpoint was needed (automated-only verify).

## Known differences and gaps (not claimed as verified edges)

- The STM-03 edge-coverage row stays unclassified and unresolved (flagged assumption in the plan). This plan's explicit edges are the hostile-byte vectors above.
- Not vectored, by design: a directory passed as a path and a read that fails part-way (their OS error kinds differ by platform), and a ModuleRef literally named `__proto__` (in the TS that assignment sets the record's prototype; Rust keeps it as an ordinary key).
- The TS `readInterfaceVersionStrings` error message is not byte-compared (it carries the OS error text); the kind and the cap numbers are.

## Known Stubs

None.

## Threat Flags

None. The threats T-95-07 (interface_versions) and T-95-08 (managed) are mitigated as planned: bounded chunks, overlap and cap, ranged reads only, every count and offset checked against the file, and the truncated, oversized and non-PE vectors answering results. No new package was added.

## Verification

- `pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/steamBridgeScanReaders.oracle.test.ts` passes (compare mode).
- `cargo test -p gamelib-scan` passes (103 unit, 1 golden, 4 readers); `cargo clippy -p gamelib-scan --all-targets -- -D warnings` and `cargo fmt -p gamelib-scan --check` are clean; `npx prettier --check` on the oracle is clean (the vector folder is prettier-ignored since 95-01).

## Self-Check: PASSED

Files, both commits (`4e1c13b95`, `7e2edb8d0`) and the vector counts (61, 117) were confirmed on disk and in `git log`.

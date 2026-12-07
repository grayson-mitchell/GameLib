---
created: 2026-11-25T14:00:00.000Z
title: "formatSystemInfo prints the word undefined for a GPU without sub ids or a driver"
area: info
files:
  - src/backend/utils/systeminfo/index.ts:188-192 (formatSystemInfo interpolates gpu.subdeviceId, gpu.subvendorId and gpu.driverVersion without a fallback)
  - src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/expected/parselspcigpus-omits-driverversion-without-driver-lowercases-hex-toler*/text.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.1-05 system-information golden (D-20: kept as recorded, not fixed there).
`formatSystemInfo` writes each GPU's `SD=`, `SV=` and `Driver:` straight from optional fields, so a GPU lspci lists
with no subsystem ids or no kernel driver (and every Windows GPU whose PnP id carries no subsystem) prints
`IDs: D=2860 V=10de SD=undefined SV=undefined` and `Driver: undefined` in the System Information text a user pastes
into a bug report.

## Solution

Not part of the port. After the Rust formatter replays the golden, decide the wording (omit the field, or print
`unknown`) in the Rust formatter and the golden together, in one deliberate change recorded in `deltas.json`.

## Resolution

Fixed 2026-11-29 (commit `e2cb8b054`). The TS half has no target: `src/backend/utils/systeminfo/index.ts` was deleted in
88.1-18 (`076bf44c0`), so the fix is in `src-tauri/crates/gamelib-info/src/sysinfo/format.rs` only. `format_system_info`
now prints `unknown` for an absent `subdevice_id`, `subvendor_id` or `driver_version`, each on its own, and a present
value prints as before.

The wording is `unknown`, not an omitted field. Every GPU block keeps one shape (four lines and every key), so a reader
can see the field was looked for and not found, where an omitted `Driver:` line looks like a truncated paste or an older
build's text. A GPU with no kernel driver bound stays visible as a diagnostic fact in a bug report. And the word is true
on every platform, where `none` would be wrong on Windows, for which an absent field means the PnP query gave nothing.

The golden carries it without being edited. The `expected/` files stay as the TS recorded them, because the TS oracle
recorder is deleted and they cannot be re-recorded. One wildcard `gpu-field-unknown` text delta in `deltas.json`, with
its reason, rewrites the absent-field spellings of the 15 affected cases. `golden_sysinfo` now compares the formatted
text through the deltas (marking the delta used only when it rewrote a line) and fails any formatted text that contains
`undefined`. Three new unit cases in `format.rs` pin the complete, absent, mixed and two-GPU shapes.

Both consumers get the fix with no edit: the Settings clipboard copy (`src-tauri/src/info_dispatch.rs`) and the launch
log (`gamelib-launch` `prepare/deps.rs`). `golden_launch` is unchanged, because every launch fixture's GPU carries all
three fields.

Counts: `sysinfo::format` 6 (was 3), `gamelib-info` lib 196, `golden_sysinfo` 3 tests over 94 cases, `golden_launch` 4.
rustfmt and clippy `--all-targets -D warnings` are clean.

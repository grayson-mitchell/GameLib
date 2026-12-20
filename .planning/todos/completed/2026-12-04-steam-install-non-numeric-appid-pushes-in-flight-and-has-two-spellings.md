---
created: 2026-12-04T12:00:00.000Z
title: "Steam install of a non-numeric appId pushes in-flight begin and end the owner rejects, and its refusal has two spellings"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/install.rs (install_with, run_native, handoff_install)
severity: minor
platform: any
ready: code
---

## Problem

Two recorded quirks of the same refusal:

- `install_flow--gate-non-numeric-appid`: the native install registers the non-numeric id and pushes
  `steamlib_session_native` begin and end before the client gate refuses it. The owner rejects both pushes as bad
  args, and the rejection is logged. Nothing breaks, but every such call writes two warnings.
- The same bad id is refused as `Invalid appId: "abc"` on the native route (the Rust client gate's text) and as
  `Invalid appId: abc` on the steam://install hand-off (`install_flow--handoff-non-numeric-appid`, the TS URL
  builder's text).

The TypeScript did both (recorded by the 90.1-05 oracle). 90.1-15 copied them as recorded (D-18).

## Fix

Refuse a non-numeric appId in `install_with` before the registry and the gate, with the same text the hand-off uses,
and push nothing to the owner. Re-record `install_flow--gate-non-numeric-appid` with no Rust calls.

## Resolution 2026-12-21: fixed in 90.5-02

Re-checked first (D-06): `run_native` still refused after the client gate and the `begin` push, with the quoted
spelling, so both quirks were real.

`install_with` now refuses a non-numeric appId as its first check (before the target override, the registry, the
client gate and any push), answering `Invalid appId: <id>`, the hand-off's spelling. The late check in `run_native` is
gone. `install_flow--gate-non-numeric-appid` was re-recorded with no Rust calls and carries a delta line in
`install_flow/deltas.json`. `tests/single_flight.rs`
`an_install_of_a_non_numeric_app_id_is_refused_before_the_gate_the_slot_and_any_push` asserts an empty port log and no
run slot for `../../x`.

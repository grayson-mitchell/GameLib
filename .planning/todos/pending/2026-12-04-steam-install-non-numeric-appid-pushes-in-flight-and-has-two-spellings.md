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

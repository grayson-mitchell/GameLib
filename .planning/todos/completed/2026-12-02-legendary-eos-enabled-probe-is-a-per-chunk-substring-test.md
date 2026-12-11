---
created: 2026-12-02T06:10:00.000Z
title: "The EOS enabled probe reads `Overlay enabled` and `Yes` from the same chunk, so output delivered as one chunk with a `Yes` on another line answers true"
area: legendary
files:
  - src/backend/storeManagers/legendary/eos_overlay/eos_overlay.ts:267-298 (isEnabled)
  - src-tauri/crates/gamelib-legendary/src/eos.rs (EnabledProbe)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--isEnabled--windows-registry-lines-in-one-chunk-read-a-yes-from-another-line.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--isEnabled--windows-registry-path-lines-no-with-a-yes-on-another-line.json
severity: minor
platform: windows
ready: code
---

## Problem

Recorded by the 91-10 eos golden (Pitfall 13, D-20 candidate 5), copied by 91-17 (D-15). The probe is `if (data.includes('Overlay enabled')) { enabled = data.includes('Yes'); abort }` over whatever chunk the pipe delivered. On Windows legendary's `info` prints registry lines (`Registry key ... present: Yes`) and on Linux Vulkan-layer lines, so a pipe that delivers the whole output as one chunk answers true for `Overlay enabled: No`. The recorded Windows and Linux info lines are synthetic: nobody has captured the real ones.

## Solution

Capture the real `eos-overlay info` on Windows and Linux (Phase 99), then read the `Overlay enabled: (Yes|No)` line itself instead of a substring of the chunk, buffering across chunks. Update the Pitfall 13 goldens and the replay with the real lines.

## Decision

2026-12-09, operator (91.2 D-54): folded into 91.2, in the same plan as the D-52 EOS latest-version fix, landing
before the live gate (gate item 4 uses the EOS panel). It has been seen live: `91-UAT.md` test 5 observed "the first
eos_is_enabled answered true with no overlay enabled". So the fix comes first, ahead of the capture the Solution
orders: read the `Overlay enabled: (Yes|No)` line itself, buffered across chunks. Capturing the real Windows and
Linux `eos-overlay info` output stays with Phase 99.

## Resolution

2026-12-10, 91.2 plan 04, commit `67e3e5c96` (delta `legendary-eos-enabled-probe-reads-its-line`). The probe keeps each
pipe's text to its line break and reads the whole `Overlay enabled: (Yes|No)` line, so a chunk holding that line and an unrelated
`Yes` no longer answers true (the Pitfall 13 one-chunk golden now answers false) and a line cut across two chunks is read. It
holds no state between runs; `eos_stub` asks twice and compares. Capturing the real Windows and Linux `eos-overlay info`
output stays with Phase 99.

---
created: 2026-12-28
title: "A clean build needs codeberg.org to be up, because steam-vent is a git dependency from there"
area: build
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamcm/Cargo.toml
  - src-tauri/Cargo.lock
  - .github/workflows/audit.yml
---

## Problem

`gamelib-steamcm` takes `steam-vent` from `https://codeberg.org/steam-vent/steam-vent` at a fixed commit. On 2026-12-28 Codeberg did not answer
(HTTP 504, later no reply at all), and the cargo-deny job of the supply-chain audit failed twice with "failed to clone". Jobs with a
cached cargo home passed. A machine without that cache, or a release build whose cache has gone, cannot build while Codeberg is down.

## Solution

Do this before the next release. Either use a crates.io release once one has the commit GameLib needs (the comment in `Cargo.toml` says
0.6.0), or keep a copy of that commit where GameLib's own code is (a fork on GitHub, or `vendor/`), pinned to the same commit and with its
licence. Check that `cargo deny` still matches its advisories.

## Closed 2026-12-30 (quick 261230-tdo)

crates.io still ends at 0.5.0, so the pinned commit is now in `src-tauri/vendor/steam-vent`, taken from the cargo cache of the Windows machine
and checked by git against the pinned commit hash. `Cargo.lock` names no git source any more. Go back to crates.io when 0.6.0 is out.

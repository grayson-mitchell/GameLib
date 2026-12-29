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

## Checked 2026-12-30

The newest release on crates.io is still 0.5.0, which lacks the logon calls GameLib uses. So the way left is a copy of the pinned commit. It could not be made from
the cloud container, because Codeberg refuses its address (HTTP 429). A machine with the commit in its cargo cache can make it.

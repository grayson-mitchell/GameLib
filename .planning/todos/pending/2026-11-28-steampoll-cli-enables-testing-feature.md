---
created: 2026-11-28T00:00:00.000Z
title: 'gamelib-steampoll-cli depends on gamelib-steampoll with the testing feature enabled'
area: steam
severity: minor
platform: any
ready: code
found_by: 'Phase 80 re-review (80-REVIEW.md A-IN-05), carried by Phase 89 D-09'
files:
  - src-tauri/crates/gamelib-steampoll-cli/Cargo.toml
---

## Problem

80-REVIEW.md lists A-IN-05 as "Not fixed": `gamelib-steampoll-cli/Cargo.toml:13` still enables the `testing` feature on
`gamelib-steampoll`, so a binary the shell ships links the test-only surface (and Cargo feature unification can turn it on
for the whole workspace build).

## Fix

Drop `features = ["testing"]` from the dependency and move whatever the CLI needs from it behind a non-test public item,
or make the CLI a dev-only tool that is not part of a release build. Check `cargo build -p gamelib-steampoll-cli`.

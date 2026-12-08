---
created: 2026-12-08T00:00:00.000Z
title: "Validate launch-option quoting in the game settings dialog, so an unterminated quote is caught where it is typed"
area: ui
files:
  - src-tauri/crates/gamelib-legendary/src/command.rs (ArgvRefusal: the launch-time refusal 91.1-13 added)
severity: minor
platform: any
ready: code
---

## Problem

After 91.1-13 (commit 8053ce3bf), launch options with an unterminated quote or a trailing lone backslash are refused at launch with a fixed error. The user only finds out when they press Play. The original todo (`completed/2026-11-29-legendary-argv-unterminated-quote-in-launch-options-throws.md`) named a second half, validating the options where they are edited, and that half was left open.

## Solution

Flag an unbalanced quote or trailing backslash inline in the game settings dialog's launch-options field, using the same split rules as the Rust argv builder.

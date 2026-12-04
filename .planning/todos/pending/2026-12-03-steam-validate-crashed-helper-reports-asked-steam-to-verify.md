---
created: 2026-12-03T12:30:00.000Z
title: "Steam Verify reports \"Asked Steam to verify\" after the helper crashed with no result line"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/validate.rs (validate)
severity: minor
platform: any
ready: code
---

## Problem

A helper that crashed (`code: null`, stderr `segfault`, no result line) maps to `unavailable helper-failed`, and
Verify then falls back to opening `steam://validate/<id>` and answers `handedOffToSteam` with "Asked Steam to verify".
The crash is only in the log; the user sees a normal hand-off (`validate--helper-no-result-line-fallback`).

Recorded by the 90.1-08 oracle and copied as recorded by 90.1-13 (D-18).

## Fix

Keep the fallback (Steam can still verify) but say what happened: a distinct stdout or notice for a helper failure, so a
repeated crash is visible without reading gamelib.log. Re-record the case.

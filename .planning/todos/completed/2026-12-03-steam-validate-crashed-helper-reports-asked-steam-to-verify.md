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

## Resolution 2026-12-07: fixed in 90.3-07

The fallback stays (Steam can still verify): `validate` still opens `steam://validate/<id>` and answers
`handedOffToSteam: true`, but for the `helper-failed` reason it now logs a warning, pushes a `steamRequestNotice` of
kind `verify-helper-failed`, and replies `Steam's verify helper failed, so GameLib asked Steam to verify {title}
instead`. The other reasons (`helper-missing`, `unsupported-platform`, `bad-appid`) keep the old reply and info log
and push no notice. The notice copy and renderer kind live in 90.3-04. `validate--helper-no-result-line-fallback` is
amended with a `deltas.json` line. Fix commit `7db01a51c`.

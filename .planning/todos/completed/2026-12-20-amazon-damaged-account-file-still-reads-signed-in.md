---
created: 2026-12-20
title: A damaged Amazon account file still reads as signed in
area: amazon
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-nile/src/auth
---

## Problem

Found in the 92.3 verify-work run (92.3-HUMAN-UAT.md item 1). With
`nile_config/nile/current_user.json` replaced by `stale`, GameLib logs
`current_user.json is not a JSON object`, but the Amazon tile still reads signed in from the
stored account record. There is no notice and no Sign in button. The user has to sign out
first; `nile auth --logout` then exits 1, but GameLib clears its record and the next sign-in
opens the login window.

Related: `2026-12-16-amazon-sign-in-dead-end-on-undecryptable-nile-token.md`. The undecryptable
`.enc` case it describes was not exercised in this run.

## Solution

When the account file cannot be read, show Amazon as signed out or expired so Sign in is offered.

## Resolution (2026-12-23)

A damaged account file (empty, not UTF-8, not JSON, not an object) now reads as signed out: the stored copy is dropped at the
next read, so the Amazon tile offers Sign in without signing out first, and pressing Sign in removes the damaged file before
nile runs (nile 1.2.0 crashes on such a file, which used to end the sign-in as `run-failed` for ever). A file that merely cannot
be read (a permission or sharing error) keeps the copy and the file. Fixed in `082ab6c2df` (quick 261223-m5k) and proved by
Rust tests over the stub nile and the golden replay, not in the running app. The related todo about an undecryptable token
(`2026-12-16-amazon-sign-in-dead-end-on-undecryptable-nile-token.md`) stays open.

Confirmed in the running app on 2026-12-23 (`pnpm tauri:dev`, real profile): with `current_user.json` set to `stale`, Amazon
read signed out at start, and Sign in removed the file, opened the login window and completed.

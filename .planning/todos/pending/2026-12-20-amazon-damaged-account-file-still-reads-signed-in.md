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

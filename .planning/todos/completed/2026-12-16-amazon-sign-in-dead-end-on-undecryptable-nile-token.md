---
created: 2026-12-16T12:00:00.000Z
title: "Amazon sign-in dead-ends with 'Unexpected end of JSON input' when nile's stored token cannot be decrypted"
area: amazon
files:
  - src/backend/storeManagers/nile/user.ts
  - src-tauri/crates/gamelib-nile/
severity: major
platform: any
ready: code
---

## Problem

Found 2026-12-16 during 92.2-03. The operator's `nile_config/nile/<md5(user_id)>.enc` could not be
decrypted by nile 1.2.0 (`ValueError: Padding is incorrect.` in `Config.get` via
`authorization.py is_token_expired`), while `current_user.json` was still present. Last write of the
`.enc` was Dec 7 17:08; the cause of the corruption is unknown.

In that state:

- Every token-using nile command (library sync, list-updates with installs, install --info) crashes
  before it reaches Amazon.
- Sign in from GameLib fails with "Something went wrong while signing in: Unexpected end of JSON
  input" and never opens the login window. `NileUser.getLoginData` runs
  `nile auth --login --non-interactive`; nile sees `current_user.json`, prints
  `ERROR [CLI]: You are already logged in` to **stderr**, exits 0 with empty stdout, and
  `JSON.parse('')` throws. Reproduced on a scratch copy of the config.
- Sign out probably does not recover either, since `nile auth --logout` needs the token.

The user has no in-app way out. The workaround used was moving `current_user.json` and the `.enc` into
`nile_config/nile/backup-2026-12-16/` by hand.

## Solution

- Treat "already logged in" (empty stdout plus that stderr line) as its own outcome, not a JSON
  parse failure.
- When the stored token cannot be decrypted, treat the account as signed out (or expired) and let sign
  in clear the stale `current_user.json`/`.enc` pair, so the login window opens.
- Natural home: 92.2-16 (nile sign-in ported to Rust). The `auth-expired` capture from 92.2-03 records
  the corrupted-token traceback and can serve as the fixture.

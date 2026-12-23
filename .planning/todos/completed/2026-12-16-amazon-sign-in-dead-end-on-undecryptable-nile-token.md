---
created: 2026-12-16T12:00:00.000Z
title: "Amazon sign-in dead-ends with 'Unexpected end of JSON input' when nile's stored token cannot be decrypted"
area: amazon
files:
  - src/backend/storeManagers/nile/user.ts
  - src-tauri/crates/gamelib-nile/
severity: major
platform: any
ready: live-gate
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

## Resolution (2026-12-16, 92.2-16)

Fixed in the Rust nile sign-in (`gamelib-nile/src/auth/`), checked against the real nile 1.2.0 on the operator's Mac with a
scratch config:

- `nile_login_data` treats `You are already logged in` (empty stdout, exit 0, which the real binary prints with a tab and a
  space after `ERROR [CLI]:`) as a stored session in the way of a new sign-in: it removes `current_user.json`, moves the
  sign-in epoch, sends `nileSignInChanged {kind: signedOut}`, and asks nile again once. Live: a scratch config with a stale
  `current_user.json` answered real login data on the second run; no verifier, serial or client id reached the log. Delta
  `nile-login-data-recovers-a-stale-session` (golden `golden/auth/deltas/login-data-already-logged-in--darwin.json`).
- `nile_probe_session` answers `expired` for the undecryptable-token traceback (`ValueError: Padding is incorrect`), so the
  user is offered a new sign-in. Live: a random `.enc` and one installed game gave `expired` from the real nile. Delta
  `nile-probe-undecryptable-token-is-expired` (golden `golden/auth/deltas/probe-undecryptable-token--darwin.json`, the real
  `auth-expired` capture).
- `nile_logout` removes `current_user.json` after the run whatever the run did, so a sign-out whose `nile auth --logout`
  crashes on the same token no longer leaves the account behind. Live: the real nile exited 1 and the file was gone. Delta
  `nile-logout-removes-a-leftover-account-file`.
- A corrupt `current_user.json` is no account (`nile-user-data-corrupt-file-is-signed-out`) instead of a thrown
  `Unexpected end of JSON input`.

The app reaches these only when 92.3 points the Amazon auth channels at the Rust ops (carried into 92.2-22's `## 92.3`
checklist, with the live gate). The TypeScript `NileUser.getLoginData` still has the bug until then.

## Reopened (2026-12-16, orchestrator)

92.2-16 fixed this in the Rust ops, but the app still signs in through the TS `NileUser.getLoginData`. The dead end remains in the running app until 92.3 repoints the Amazon auth channels at the Rust ops. It is `ready: blocked` on that repoint. Then run the live gate carried in 92.2-22's `## 92.3` checklist (sign in with a real stale `current_user.json`) and close this todo.

92.3-15 (2026-12-17): the app path is repointed to Rust (`getAmazonLoginData` native over `nile_login_data`); automated proof in `nile_native` tests; live check is `92.3-HUMAN-UAT.md` item 1, pending.

## Resolution (2026-12-23)

Live check passed on the real profile (`pnpm tauri:dev`, quick 261223-ne2). With the stored token scrambled and no Amazon
game installed, Amazon read `expired` at start, Sign in opened the login window without a sign-out first, and a full sign-in
cleared the flag and listed 3 games. Getting there needed two more fixes, `e6898d6d7a` (the library sync also reports the
unreadable token; with no game installed the probe never reaches it) and `abafe7055a` (any crash while nile reads the token
counts; nile words it in several ways, and the first live try gave `PKCS#7 padding is incorrect.`).

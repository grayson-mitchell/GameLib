---
created: 2026-12-25
title: The GOG token cache counts the hour from the fetch, not from the token's own login time, so GOG answers 401 for most of every second hour
area: gog
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-gog/src/auth/credentials.rs
resolved: '2026-12-27, quick 261227-hqf: fixed and verified in code; live checks are in 2026-12-27-live-checks-of-batch-261227-hqd.md'
---

## Problem

Seen on the installed 0.16.0 (Mac) in a run of about eight and a half hours left open overnight, 2026-12-24 to 25, during 99-20.
`Failed to set gog presence Request failed with status code 401` was logged 40 times, in blocks of up to eleven, five minutes
apart. Each `gogdl auth` run was at 59:14 past the hour; the blocks fill the 01, 03 and 05 o'clock hours and start again at 07.

## Cause

`put_fenced` sets `fetched_at` to now, and `fresh_at` keeps the token for `expires_in` less one minute from that moment.
`gogdl auth` only renews a token that has expired. Asked a few seconds before the expiry it answers the old token, and GameLib
then keeps that nearly dead token for another 59 minutes. The next fetch finds it expired and gets a new one, so the fault
alternates. The rule was ported from the TypeScript cache ("TTL" in the module's header), so it is not new in the Rust code.

Read from the code and the times in the log; not reproduced in a test.

## Effect

Every GOG call that takes the token from this cache can get a 401 in that hour, not only the presence: the library refresh
(`library/refresh.rs`) and the update check (`library/updates.rs`) take it from there too. Only the presence failures were seen.
A restart of GameLib or a new GOG sign-in ends it.

## Fix

Count the lifetime from the token's own `loginTime` (`auth.json` holds it, in seconds) when `gogdl auth` prints one, else from the
fetch. A token with less than the safety margin left is then not fresh and is asked for again at the next call. Check that this
does not run `gogdl auth` in a tight loop during the last minute. Test: a fetch that answers a token with ten seconds left must
not be used five minutes later.

## Seen on Windows too (99-20 Sitting W, 2026-12-25)

`Failed to set gog presence Request failed with status code 401` at 09:10:29 and 09:13:37, and `Failed attempt to get playtime of
1542190742 401` four times between 09:19 and 09:21, in a GameLib started at 09:00 after earlier starts from 08:22. So this is not
Mac-only.

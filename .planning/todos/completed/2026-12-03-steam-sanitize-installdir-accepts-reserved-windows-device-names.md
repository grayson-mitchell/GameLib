---
created: 2026-12-03T09:53:00.000Z
title: "Steam sanitizeInstalldir accepts reserved Windows device names (CON, nul, COM1, LPT1.txt) as installdirs"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/location.rs (sanitize_installdir)
  - src/backend/storeManagers/steam/installLocation.ts (sanitizeInstalldir)
severity: minor
platform: any
ready: code
---

## Problem

`CON`, `nul`, `COM1` and `LPT1.txt` pass the installdir check. On Windows those names (with or without an extension)
open a device rather than a directory, so an install into `steamapps/common/CON` fails or writes to the console. Steam
itself never emits such an installdir, so this needs a hostile or broken PICS answer or a planted ACF.

Recorded by the 90.1-01 oracle (`install_location--sanitize-reserved-windows-name`) and copied as recorded by 90.1-09
(D-18): the Rust accepts the same four names.

## Fix

Reject the reserved stems (`CON`, `PRN`, `AUX`, `NUL`, `COM0`-`COM9`, `LPT0`-`LPT9`, case-insensitive, any extension)
on every platform, as a security rejection with the usual message, and re-record the case. The check is desk-ready on
any machine; only a live Windows run would show the device behaviour itself.

## Resolution 2026-12-06: fixed in 90.3-01

`is_denylisted` and the TS twin reject a candidate whose text before the first `.` (trailing spaces trimmed) is CON,
PRN, AUX, NUL, COM0-9 or LPT0-9 in any case, on every platform, with the existing denylist message. `CONSOLE`,
`COM10`, `Nullify` and `LPT` stay accepted (unit-tested). The golden was renamed to
`install_location--sanitize-unsafe-reserved-windows-name` so its four rejections count under the unsafe guard.
Fix commit `714ab190c`.

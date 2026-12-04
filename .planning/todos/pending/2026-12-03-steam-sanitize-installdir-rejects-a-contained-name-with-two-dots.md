---
created: 2026-12-03T09:52:00.000Z
title: "Steam sanitizeInstalldir rejects a contained installdir that has two dots in a row (Foo...Bar)"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/location.rs (is_denylisted, sanitize_installdir)
  - src/backend/storeManagers/steam/installLocation.ts (INSTALLDIR_DENYLIST)
severity: medium
platform: any
ready: code
---

## Problem

The installdir denylist rejects any `..` substring, not only a `..` path segment. An installdir such as `a..b`, or an
ellipsis title like `Foo...Bar`, stays inside the install root but is refused as unsafe, which aborts the install with
the "unsafe file path" error. The containment check that follows the denylist already catches a real `..` segment, and
a separator is denylisted on its own.

Recorded by the 90.1-01 oracle (`install_location--sanitize-safe-names`, step `a..b`) and copied as recorded by
90.1-09 (D-18): the Rust `is_denylisted` rejects the same names with the same message.

## Fix

Deny `..` only as a whole segment (the candidate equal to `..`, since separators are already denied), keep the
containment check, and re-record the case. Keep a golden for `..` itself and for `../x` so the security cases stay
pinned (T-37-01).

---
created: 2026-11-29T12:00:00.000Z
title: "An interrupted update is announced as resumable, then the install-state diff clears the marker"
area: steam-library
severity: medium
platform: any
ready: human
files:
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src-tauri/crates/gamelib-steamlib/src/groups.rs
---

## Problem

Golden `reconcile--crash-mid-update-incomplete` (89-05): a kill mid-update leaves an installed game with a manifest at
StateFlags 1026. The boot surface marks it `steamResumePending: true` (still installed) and shows "An interrupted install
for {{game}} is ready to resume". The install-state diff then finds no fully installed manifest, so it writes
`is_installed: false` and `install: {}`, which drops the resume marker with the rest of the install object. The offer the
user was just shown has no button until the next boot's scan marks it again.

In the TS the diff only ran at the first window focus, so the marker lived from boot to the first focus. The owner runs the
diff at boot (A6, delta `boot-runs-install-diff`), straight after the surface, so the marker is gone before the user can
see it.

## Copied, not fixed (D-20)

`install_clear` replaces the whole `install` object, as the TS spread does (`groups.rs`, the one named exception in the
per-group property test), and `reconcile` applies it as the TS did, so the replay matches the golden. The golden's second
step is the evidence; the Rust boot composes both steps into one.

## Fix

A decision is needed first: should a clear that follows a not-fully-installed manifest keep `steamResumePending`? If so,
the diff writes `install: { steamResumePending: true }` for a manifest that exists and is incomplete, and `{}` only when no
manifest exists. That changes the bytes of this case and of `reconcile--init-sequence`'s third game, so it is a golden
update with a `deltas.json` entry.

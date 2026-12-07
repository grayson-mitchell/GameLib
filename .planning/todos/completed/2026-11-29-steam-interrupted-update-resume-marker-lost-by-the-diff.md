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

## Resolution (quick 261204-wqi, 2026-12-04)

Closed 2026-12-04 by quick 261204-wqi: `f674bc1cb` (the tracer test, committed alone and RED), `04c683ecf` (the Rust
reader, the diff's resumable clear and the groups writer) and `90d74a633` (the golden update and its delta).

**Decision (D-01).** Keep the marker. When the install-state diff clears an installed entry whose Steam manifest exists
but is not fully installed (StateFlags present, bit 4 clear, for example 1026 after a kill mid-update), it writes
`is_installed: false` and `install: {steamResumePending: true}`. It writes `install: {}` when there is no such manifest.
This diverges on purpose from the copied TS behaviour (D-20). "A manifest exists" is read as a manifest in the
**native** libraries only: that is the evidence the marker already lives by. The boot surface sets it from
`downloading()` (`scan_downloading_app_ids`, native only), `clear_unbacked_markers` keeps it only while that scan lists
the app, and the resume path (`locateDownloadingTarget`) looks in the native libraries. A marker written for a bottle-
or bridge-only manifest would be cleared again at the next boot as unbacked, so such an entry still clears to `{}`. An
entry that is already not installed is never touched, whatever its manifest says.

**What changed.** `ReconcileFs::read_source` returns a `SourceRead` (the fully installed map and the not-fully-installed
appIds) from one manifest pass. Its default wraps `installed` with an empty set, so no test double changed;
`SteampollFs` overrides it with the loop `installed` had, and `installed` now delegates to it. No new read, task or
timer: the set comes out of the scan that already runs inside `run_bounded`, under the reconcile registrant and
`RECONCILE_BOUND_MS`. `Maps.native_incomplete` keeps the native read's set, and the diff's `NotInstalled` arm calls
`groups::write_cleared_resumable` for an appId in it, else `write_cleared`. The groups.rs property test runs the same
2,000 random entries through the new writer: nothing outside the install group moves, `install` is exactly
`{steamResumePending: true}` and the install-group keys keep their place. The module docs of groups.rs, lib.rs (D-10)
and reconcile.rs name the second clear.

**Golden (D-02).** The recordings are frozen (the reconcile oracle is gone), so no recording file changed; only
`deltas.json` did. The delta is `reconcile-clear-keeps-the-resume-marker`. The replay derives a step's expected library
and pushes from its recording (`derive_step`), and asserts that the derivation moves exactly
`CLEAR_KEEPS_MARKER_CASES`. One case moved: `reconcile--crash-mid-update-incomplete`, step 1 and its composed boot.
Contrary to this todo's Fix paragraph, `init-sequence`'s third game did not move: it (3000) is already
`is_installed: false` with the surface's marker at both steps, so the diff's "only a flip changes anything" guard never
reaches it and the marker survives untouched. The entry that step does flip (2000) has no manifest, so it stays
`install: {}`. `surface-persists-the-marker` and `boot-runs-install-diff` were amended to point at the new delta.

**TypeScript readers.** Unchanged, because they already handle the new state. `MainButton.tsx` shows "Resume Install"
only for `!is_installed && install.steamResumePending`, which is exactly the new state (the boot surface's
installed-plus-marker state never showed it). `hasStatus.ts` threads `steam-incomplete` from the marker.
`SteamGame.install()` (`gameInstall.ts`) routes a pending entry to `resumeInterruptedSteamInstall`, which finds its
target on disk with `locateDownloadingTarget`, not from `install_path`. One reader sees no change either way:
`knownInstalls.ts`' in-progress fallback reads a pending entry's `install_path`, which neither `{}` (before) nor
`{steamResumePending: true}` (now) carries.

**Tests.** `cargo test -p gamelib-steamlib --no-fail-fast` before the change: 18 binaries, 176 tests, all green
(golden_reconcile 7). RED (`f674bc1cb`): the tracer failed on 1000 with `install` `{}` where
`{steamResumePending: true}` was expected. After `04c683ecf` the tracer and the groups tests passed and exactly the two
expected golden tests were red, each on `reconcile--crash-mid-update-incomplete`
(`golden_reconcile_replays_every_recorded_case` step 1's push, `boot_is_the_surface_then_the_diff_the_goldens_compose`
its library). After `90d74a633`: 177 tests, all green (golden_reconcile 8), `golden reconcile: compared 21 floor 21`,
clippy 1.99.1 (`--lib --test golden_reconcile -D warnings`) and rustfmt clean.

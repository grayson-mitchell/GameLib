# Phase 90.1 deferred items

Out-of-scope discoveries logged during execution (not fixed: they predate the plan that found them).

## 90.1-03

- **`findImporters` misses `sidecar/installFlowRegistration.ts`'s imports.** `findImporters` parses the
  comment-stripped `code` of each file, and `stripSourceComments` mangles that file's long comment block, so every
  import after it disappears (the file's own line-125 comment already works around this for one import). A census over
  the raw text (`code: raw`, which the TypeScript parser reads with comments intact) finds four importers the stripped
  census does not: `installLocation.ts` (`listSteamLibraryTargets`), `optInDlc.ts` (`getSteamOptInDlc`),
  `installFormIpc.ts` (`getSteamBottleEligibilityVerdict`) and `updateInfo.ts` (`getSteamUpdateInfo`). Any gate that
  relies on `findImporters` for this file under-reports. Later 90.1 plans that cite `findImporters` should run the raw
  pass too, or the stripper should be fixed (`src/backend/testUtils/stripSourceComments.ts`).

## 90.1-10

- **A depot job takes 5 to 12 s in `gamelib-steaminstall`'s test graph and 0.02 s in `gamelib-depot`'s.** Measured on
  this Mac, in the agent sandbox: `gamelib-depot`'s own `install_zip_deflate_matches_fixture`, copied unchanged into a
  steaminstall test binary, finished in 11.73 s against 0.02 s in the depot crate. Every second of it is before the
  first progress event, and the host is not involved (the `call_blocking` request-code ask took 65 µs). The likely
  cause is feature unification: `cargo tree -e features -i reqwest` shows `default`, `default-tls`, `http2` and
  `system-proxy` enabled in steaminstall's graph and only `rustls-no-provider` + `stream` in the depot crate's, so the
  depot crate's one-time `reqwest::Client` build there runs the macOS system-proxy lookup (SystemConfiguration),
  which the sandbox may stall. Not confirmed outside the sandbox. The shell binary unifies the same features, so the
  first depot job per app launch may pay this too; worth one live timing before 90.1-27 retires the TS path. The
  test passes either way; only its wall time is affected.

## 90.1-22

- **`moduleStateCensus.test.ts` fails at HEAD on `session/installReplies.ts:222` (`UPDATE_REASONS new Set`).** The
  module-level `new Set` came in with 90.1-21 (`d8c6c1a8b`); the census allows module state only in its sanctioned list,
  and 90.1-21 ran only the session suites, so it was not seen. Not caused by 90.1-22 and `installReplies.ts` is not in
  this plan's files. The fix is one line (an array `includes`, or a function-local set) or a sanctioned entry; whichever
  plan next touches `installReplies.ts` (90.1-23..25) should take it.
  **Resolved in 90.1-23 (`b664ee40e`):** `UPDATE_REASONS` is a frozen array read with `includes`; the census is zero
  again with no sanctioned entry added.
- **`bridge/drm/__tests__/valveClient.test.ts` "rejects a symlink entry" fails on this Mac** (`unzip extraction
  failed` instead of the `regular file` refusal). It drives the real system `unzip` (Apple's UnZip 6.00 build); nothing
  it imports changed in 90.1-22. Environment-dependent, pre-existing.
- **`humbleFixtureRedaction.test.ts` and `humblePortComplete.test.ts` (`noRollbackFlag`) fail** over Phase 94 files:
  the untracked `gamelib-humble/tests/fixtures/recorded/real/` capture (another actor's, uncommitted) and
  `testUtils/humbleOracle/harImport.ts` (94-10). Unrelated to the Steam install path.

## 90.1-23

- **`gameMetadata.rust.test.ts` crashes its jest worker under a `-t` filter that skips its table.** Its
  `it.each`-style table at line 129 builds `Promise.reject(new Error('boom'))` at describe time; when `-t` filters out
  the test that would consume it, the rejection is unhandled and the worker dies ("4 child process exceptions"). Run
  alone or unfiltered it passes (13 tests). Seen through 90.1-23 Task 2's `-t "verify|launchTarget|LaunchedDeps"`
  verify over `steam/__tests__`; nothing it imports changed in 90.1-23. Fix: build the rejected promise lazily (a
  thunk in the table). Out of scope here.
- **`valveClient` "rejects a symlink entry"** still fails on this Mac (host `unzip`, see 90.1-22); unchanged.

## 90.1-25

- **`autoUpdateAttempts.ts` still imports `getLastKnownSteamUpdateState` from `updateDetection.ts`.** It is a
  scheduled straggler that 90.1-26 keeps, while 90.1-26 deletes `updateDetection.ts`. That read was not in 90.1-25's
  callers (only `library/index.ts`'s detection pass was), so 90.1-26 must repoint it (the mirror read relocated to
  `mirror/updateShims.ts` in 90.1-23 is the likely target) before the deletion. `library.updates.test.ts` still mocks
  it through `../updateDetection`.
- **The other non-test importers of the 90.1-26 deletions are themselves on 90.1-26's list:** `updateInfo.ts`,
  `updateLaunchPrompt.ts`, `depotRust/updateEstimate.ts` (updateDetection, acfInstalldir), `cancelDelete.ts`,
  `depot/sharedRedist.ts`, `depotRust/verify.ts` (installLocation) and `validateNative.ts` (steamInstallApp). None is
  reached from a 90.1-25 caller any more.
- **`valveClient` "rejects a symlink entry" and the two Humble gates** still fail as in 90.1-22; unchanged.

## 90.1-26

- **`iconGeometry.oracle.test.ts` fails on this Mac: every `icon_geometry` golden is missing.** The darwin-only suite
  (`testUtils/shortcutsIconGeometry`, `/usr/bin/sips`) compares against
  `src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/icon_geometry/`, which has never been committed (no
  `icon_geometry` path in `git ls-files`). Phase 94's lane; nothing 90.1-26 touched reaches it.
- **`getClient` on the session shim has no production caller.** Its last caller, `depot/plan.ts`, is deleted here. The
  member and `createLiveLeaseClient` stay because the Phase 90 lease-table goldens (`session--two-leases-latest-wins`,
  `session--no-lease-unknown`) replay through it in `sessionShim.test.ts`; the row is re-scheduled 90.1 -> 97 with the
  session shim object (`lastCallerDeletedIn: '90.1-26'`). Deleting it means retiring those goldens' TS replay first.
- **`steamsvcEnsureClientReady` (deletedBy 90.1) still exists with no caller** (90.1-22 left it, `usedBy: []`). Not this
  plan's file; it and its RUST_STEAMSVC_ENSURE_CLIENT_READY shim want the same sweep before the phase closes.
- **The rustInvoke channels of the four deleted steamlib shims stay registered** (`steamlib_resume`,
  `steamlib_update_needs_pics`, `steamlib_update_observe`, `steamlib_update_set_estimate`): TS constants, zod and the
  generated contract. Rust calls the owner in-process now; retiring the channels is a contract change like 90.1-27's.
- **`.dependency-cruiser.cjs`'s `no-depot-parent-back-edge` rule names a directory that no longer exists** (its
  synthetic test in `meta/__tests__/boundaryGates.test.ts` still passes). Harmless; drop it with the depot gates.

## 90.1-27

- **The four 90.1-26 sweep items above are reviewed and still open.** 90.1-27 retired only the four `depot_*` channels
  its plan names. The four steamlib channels (`steamlib_resume`, `steamlib_update_needs_pics`, `steamlib_update_observe`,
  `steamlib_update_set_estimate`) are a contract change of the same shape, but they reach `steamlib_dispatch.rs`, the
  `gamelib-steamlib` dispatch and its tests, `steamLibChannelParity`, `games.test.ts` and `SteamLibraryMirror.ts`, none of
  them in this plan's files. `steamsvcEnsureClientReady` and its channel are mocked by `games.test.ts`,
  `removeCopies.test.ts` and `macArchKnownFixRouting.test.ts` and scheduled in `steamServicesShimSchedule`. `getClient`
  is re-scheduled to 97. The `no-depot-parent-back-edge` rule is unchanged. All four want one sweep plan before the
  phase closes, or a 90.2 or 97 pickup.
- **`steamInstallOracle/__tests__/harness.test.ts` still scripts `depot_job_run` as an arbitrary channel name**
  (`'depot_job_run' as never`). It tests the harness, not the channel, and it is test source, which the port-complete
  gate does not scan. Renaming it to a neutral name is optional tidying.
- **The two Humble gates** (`humbleFixtureRedaction`, `humblePortComplete`) were the only failures in this plan's run over
  `src/backend/__tests__`, `src/backend/sidecar` and `meta`, as in 90.1-22. `valveClient` was not in that run.

## 90.1-28

- **`steamsvc_dispatch::tests::logout_steam_starts_the_sign_out_and_clears_the_stored_account` can race.** It waits
  (10 s bound) for `isLoggedIn` to clear, then asserts `userData` is clear too; the sign-out runs on the async runtime,
  so under load the test can read between the two writes. Failed once in the full-gate `cargo test --bin
  gamelib-shell` run while jest ran beside it; passed 3/3 alone and in a full re-run (1139 passed). Phase 90's test,
  untouched by 90.1 (`git log 101a5446f..HEAD -- src-tauri/src/steamsvc_dispatch.rs` is empty). Fix: wait on both keys.
- **`gamelib-depot`'s timing tests fail in a multi-crate `cargo test` build and pass in the crate's own build.**
  `delta`, `delta_resume`, `fetch`, `job_install` and `job_modes` (8 cases) timed out or saw zero host attempts in the
  rust-test.yml multi-crate run (the two `fetch` cases again in the 4-crate verify run); `cargo test -p gamelib-depot` of the same targets passed
  68/68 in under 3 s each. The multi-crate build unifies reqwest's `default`/`system-proxy` features (pulled in
  through `gamelib-steamcm`'s dependency graph; `cargo tree -i reqwest -e features -p gamelib-steamcm` shows them, and 90.1
  changed no reqwest feature) into the depot test binaries: the 90.1-10 note above. 90-20 classified the
  two `fetch` cases the same way. CI runs the same multi-crate step on three OS legs, so watch it there.

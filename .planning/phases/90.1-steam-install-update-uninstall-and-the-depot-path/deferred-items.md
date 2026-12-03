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

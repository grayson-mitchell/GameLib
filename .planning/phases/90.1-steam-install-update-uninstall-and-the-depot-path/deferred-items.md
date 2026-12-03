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

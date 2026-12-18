# Deferred items, phase 92.2

## From 92.2-07 (found, not caused by it)

- `pnpm find-deadcode` reports three new knip findings, all from 92.2-03's capture tooling: `meta/nileRedact.ts` exports `joinPipe` and `leakHash` with no importer, and `meta/captureNileTranscripts.ts` is reported as an unused file (its entry is the `capture:nile` script). Fix by tagging a justified export `@public` or by registering the entry in the knip config. Owner: whoever next touches 92.2-03's tooling.
  status: resolved
  **Resolved in 92.2-06:** `meta/captureNileTranscripts.ts` is registered as a knip entry in `knip.jsonc`, `leakHash` is no longer exported (used only inside `meta/nileRedact.ts`), and `joinPipe` is imported by the capture tool now that it is an entry; `pnpm find-deadcode` passes.

## From 92.2-09 (found, not caused by it)

- `pnpm codecheck` (tsc) reports one error in `src/backend/storeManagers/nile/__tests__/oracle/parsers.oracle.test.ts` line 260: `idFor(base)` takes the read-only `TranscriptName` union, and `[...TRANSCRIPTS, ...LIFECYCLE_TRANSCRIPTS]` passes the lifecycle ids too (TS2345). It came in with `26cb366599` (the wave 3 post-merge fix) and the test itself passes at runtime. Fix by widening `idFor`'s parameter to `TranscriptName | (typeof LIFECYCLE_TRANSCRIPTS)[number]`. Owner: whoever next touches `parsers.oracle.test.ts` (92.2-07's file).
  status: fixed in c7deada120 (idFor widened)
- `pnpm gameinfo-narrowing-ceiling` fails with `src/backend/testUtils/nileOracle/libraryRig.ts has 3, baseline 0`. The three narrowings (`as NileGameInfo[]` and two `as unknown as` reads of the manager's private maps) are 92.2-07's; 92.2-09 only added `export` to five of its helpers. Fix by adding the file to the ceiling's baseline, or by narrowing less. Owner: 92.2-07's follow-up.
  status: fixed in c7deada120 (libraryRig.ts and installRig.ts moved beside the nile oracles, as sideloadRig did in ba07813629; the ratchet passes)
- `pnpm backend-di-ceilings` fails with new `jestMock` violations in `src/backend/__tests__/settingsParityReport.test.ts`, `src/backend/storeManagers/steam/__tests__/bridgeBottleAdapters.test.ts` and `.../sweepInstallCopies.test.ts`. None is a nile oracle file. Owner: whoever added those mocks.
  status: fixed in the commit after c7deada120 (the seven jest.mock calls are now jest.spyOn on the module namespace; the gate passes). Correction: the gate does not pass vacuously without node_modules. It crashes with exit 1, which an earlier FAIL-line count misread as 0.

## From 92.2-29 (found by reading, not reproduced, not caused by it)

- For a nile launch with known-fix or caller arguments the argv ends in `-- <tail>`, and `call_runner` takes the last part as the run's app name (`app_name_from_command_parts`). The error handler is handed that name, so a handler branch that acts on the app (the "appears to be deleted" force-uninstall question) would act on the tail argument. The did-not-start verdict is unaffected: it is kept under the abort id. Owner: whoever next touches `gamelib-launch/src/runner/call_runner.rs`.
  status: fixed in f99c16dee6
  **Fixed in 92.2-33 (WR-29):** nile's app name now ends at the first `--` after the command word, which corrects the three consumers of the name at once: the capture file name (and so the restart re-adoption and cleanup of that file), the error handler's app name, and the abort id a call falls back to when it passes none.

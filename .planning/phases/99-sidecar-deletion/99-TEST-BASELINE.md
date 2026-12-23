# Phase 99: test baseline (D-06)

Taken by plan 99-02 at commit `9b501f1c060df58f797be9166a69d290b9a59db9`, before anything in the phase was moved or deleted. Each jest
project was run once with `--json`; the counts below come from those reports. No report has a failed test.

## Per project

| Project | Suites | Tests | Failed | Skipped |
| --- | --- | --- | --- | --- |
| Backend | 124 | 4787 | 0 | 1 |
| Common | 29 | 795 | 0 | 0 |
| Frontend | 425 | 7259 | 0 | 0 |
| Preload | 12 | 226 | 0 | 0 |
| Meta | 99 | 3006 | 0 | 28 |
| Relay | 10 | 184 | 0 | 0 |

## Suites with skipped tests

| Project | File | Skipped |
| --- | --- | --- |
| Backend | src/backend/__tests__/nileFixtureRedaction.test.ts | 1 |
| Meta | meta/__tests__/overlayInputProbeSmoke.test.ts | 9 |
| Meta | meta/__tests__/overlayInputSmoke.test.ts | 7 |
| Meta | meta/__tests__/bridgeCensus.test.ts | 1 |
| Meta | meta/__tests__/genI18nGateScope.test.ts | 1 |
| Meta | meta/__tests__/steamclientLayerNotice.test.ts | 8 |
| Meta | meta/__tests__/gamelibSteambridgeCli.test.ts | 1 |
| Meta | meta/__tests__/gamelibDepotCli.test.ts | 1 |

## How the counts were taken

- Backend, Common, Frontend, Preload and Relay: one run each, the projects running at the same time.
- Meta: a second, complete run on its own. Its first run, beside the other five, failed 8 tests in two suites:
  `downloadHelperBinaries.test.ts` (1, the gitignored `public/bin/.release_tags` was missing from the fresh
  worktree) and `shimAbiGate.test.ts` (7, `zig cc` spawn errors under load). The file was copied in from the main
  checkout and both suites passed, then the whole project passed. No source file changed between the two runs.
- Skipped counts depend on the machine (this one: macOS, arm64). Compare later runs from the same kind of machine.

## `src/backend` test files

124 files, 4787 tests. The plan was written against 125 files; quick task 261223-nv7 deleted
`src/backend/sidecar/__tests__/seamBranchParity.test.ts` (commit `d8bef8ec52`) before this phase started.
`Fate` was completed by plan 99-13; the case count in a `Fate` cell is the count now.

| File | Tests | Skipped | Fate |
| --- | --- | --- | --- |
| src/backend/__tests__/capabilitiesDefault.test.ts | 12 | 0 | moved to `meta/__tests__/capabilitiesDefault.test.ts` (12 cases) |
| src/backend/__tests__/cargoFeatures.test.ts | 25 | 0 | moved to `meta/__tests__/cargoFeatures.test.ts` (25 cases) |
| src/backend/__tests__/depotChannelParity.test.ts | 3 | 0 | moved to `meta/__tests__/depotChannelParity.test.ts` (3 cases) |
| src/backend/__tests__/depotPortComplete.test.ts | 56 | 0 | deleted: (99-12) port-complete gate of a finished port. Live rules (retired flag names) lifted to `meta/__tests__/rustSourceRules.test.ts`; its deleted-path lists scanned a tree that is gone; package and patch checks pass to 99-15 |
| src/backend/__tests__/dialogOptionForwarding.test.ts | 14 | 0 | moved to `meta/__tests__/dialogOptionForwarding.test.ts` (14 cases) |
| src/backend/__tests__/discordPresenceAbsent.test.ts | 13 | 0 | moved to `meta/__tests__/discordPresenceAbsent.test.ts` (13 cases) |
| src/backend/__tests__/downloadPortComplete.test.ts | 58 | 0 | deleted: (99-12) port-complete gate of a finished port. `GAMELIB_DOWNLOADS_TS` lifted to `meta/__tests__/rustSourceRules.test.ts`; the rest censused deleted TypeScript |
| src/backend/__tests__/dummyStoreHarnessContainment.test.ts | 6 | 0 | moved to `meta/__tests__/dummyStoreHarnessContainment.test.ts` (6 cases) |
| src/backend/__tests__/e2eSurfaceGone.test.ts | 15 | 0 | moved to `meta/__tests__/e2eSurfaceGone.test.ts` (15 cases) |
| src/backend/__tests__/engineWineFixtureRedaction.test.ts | 10 | 0 | moved to `meta/__tests__/engineWineFixtureRedaction.test.ts` (10 cases) |
| src/backend/__tests__/engineWinePortComplete.test.ts | 339 | 0 | deleted: (99-12) port-complete gate of a finished port. `GAMELIB_ENGINE`, `GAMELIB_WINE` and store rows lifted to `meta/__tests__/rustSourceRules.test.ts`; the rest censused deleted TypeScript |
| src/backend/__tests__/fakeHomeIsolation.test.ts | 7 | 0 | moved to `meta/__tests__/fakeHomeIsolation.test.ts` (7 cases) |
| src/backend/__tests__/gogFixtureRedaction.test.ts | 20 | 0 | moved to `meta/__tests__/gogFixtureRedaction.test.ts` (20 cases) |
| src/backend/__tests__/gogGateLiterals.test.ts | 34 | 0 | deleted: (99-12) literal table for a live gate that has already been run and closed |
| src/backend/__tests__/gogPortComplete.test.ts | 108 | 0 | deleted: (99-12) port-complete gate of a finished port. `GAMELIB_GOG_TS` and store rows lifted to `meta/__tests__/rustSourceRules.test.ts`; the fixtures are held by the Rust replays |
| src/backend/__tests__/humbleFixtureRedaction.test.ts | 24 | 0 | moved to `meta/__tests__/humbleFixtureRedaction.test.ts` (24 cases) |
| src/backend/__tests__/humblePortComplete.test.ts | 109 | 0 | deleted: (99-12) port-complete gate of a finished port. `GAMELIB_HUMBLE` and store rows lifted to `meta/__tests__/rustSourceRules.test.ts`; the rest censused deleted TypeScript |
| src/backend/__tests__/i18nGolden.test.ts | 3 | 0 | moved to `meta/__tests__/i18nGolden.test.ts` (3 cases) |
| src/backend/__tests__/infoPortComplete.test.ts | 198 | 0 | deleted: (99-12) port-complete gate of a finished port. ITAD define, coverage file, host names, migration wiring, store rows and switches lifted to `meta/__tests__/rustSourceRules.test.ts`; channel registrations are guarded by `nativeChannelOwnership` |
| src/backend/__tests__/jestGlobalSetup.test.ts | 16 | 0 | deleted: (99-12) guarded the Backend jest project's global setup; the project is deleted by 99-13 |
| src/backend/__tests__/keyringDiagPersistence.test.ts | 18 | 0 | moved to `meta/__tests__/keyringDiagPersistence.test.ts` (18 cases) |
| src/backend/__tests__/launchHookChannelRetired.test.ts | 11 | 0 | moved to `meta/__tests__/launchHookChannelRetired.test.ts` (11 cases) |
| src/backend/__tests__/launchPortComplete.test.ts | 278 | 0 | deleted: (99-12) port-complete gate of a finished port. `GAMELIB_LAUNCH`, `GAMELIB_KNOWNFIX` and the two pci.ids store rows lifted to `meta/__tests__/rustSourceRules.test.ts`; the rest censused deleted TypeScript |
| src/backend/__tests__/legendaryFixtureRedaction.test.ts | 17 | 0 | moved to `meta/__tests__/legendaryFixtureRedaction.test.ts` (17 cases) |
| src/backend/__tests__/legendaryPortComplete.test.ts | 105 | 0 | deleted: (99-12) port-complete gate of a finished port. `GAMELIB_LEGENDARY_TS` and store rows lifted to `meta/__tests__/rustSourceRules.test.ts`; the rest censused deleted TypeScript |
| src/backend/__tests__/loggerPortComplete.test.ts | 45 | 0 | deleted: (99-12) port-complete gate of a finished port. Shell names, the steamcm subscriber rule and `GAMELIB_LOGGER` lifted to `meta/__tests__/rustSourceRules.test.ts`; its TypeScript file-write rules have no TypeScript writer left |
| src/backend/__tests__/loginChromeCssInjection.test.ts | 13 | 0 | moved to `meta/__tests__/loginChromeCssInjection.test.ts` (13 cases) |
| src/backend/__tests__/longRunningChannels.test.ts | 18 | 0 | moved to `meta/__tests__/longRunningChannels.test.ts` (18 cases) |
| src/backend/__tests__/macosEpicEmbedDiagPersistence.test.ts | 7 | 0 | moved to `meta/__tests__/macosEpicEmbedDiagPersistence.test.ts` (7 cases) |
| src/backend/__tests__/macosEpicEmbedSource.test.ts | 15 | 0 | moved to `meta/__tests__/macosEpicEmbedSource.test.ts` (15 cases) |
| src/backend/__tests__/moduleStateCensus.test.ts | 7 | 0 | deleted: (99-02) censused top-level mutable state in `src/backend` production code; backend module state has no subject left |
| src/backend/__tests__/nativeSeamPortComplete.test.ts | 491 | 0 | deleted: (99-12) port-complete gate of a finished port. Per-slice switch names lifted to `meta/__tests__/rustSourceRules.test.ts`; channel ownership is guarded by `nativeChannelOwnership` |
| src/backend/__tests__/nileFixtureRedaction.test.ts | 24 | 1 | moved to `meta/__tests__/nileFixtureRedaction.test.ts` (24 cases) |
| src/backend/__tests__/nileGateLiterals.test.ts | 20 | 0 | deleted: (99-12) literal table for a live gate that has already been run and closed |
| src/backend/__tests__/nilePortComplete.test.ts | 90 | 0 | deleted: (99-12) port-complete gate of a finished port. `GAMELIB_NILE_TS` lifted to `meta/__tests__/rustSourceRules.test.ts`; the rest censused deleted TypeScript |
| src/backend/__tests__/packagingConfig.test.ts | 46 | 0 | moved to `meta/__tests__/packagingConfig.test.ts` (46 cases) |
| src/backend/__tests__/phase983RowCensus.test.ts | 5 | 0 | moved to `meta/__tests__/phase983RowCensus.test.ts` (5 cases) |
| src/backend/__tests__/phase984RowCensus.test.ts | 4 | 0 | moved to `meta/__tests__/phase984RowCensus.test.ts` (4 cases) |
| src/backend/__tests__/plainTextInterpolationCensus.test.ts | 2 | 0 | deleted: (99-12) the census list was empty and the tree it scanned is gone; the `gamelib-i18n` goldens cover the text |
| src/backend/__tests__/quitTeardownWiring.test.ts | 6 | 0 | moved to `meta/__tests__/quitTeardownWiring.test.ts` (5 cases; one removed by 99-08) |
| src/backend/__tests__/releaseWorkflow.test.ts | 114 | 0 | moved to `meta/__tests__/releaseWorkflow.test.ts` (114 cases) |
| src/backend/__tests__/runnerCallSites.test.ts | 1 | 0 | deleted: (99-12) pinned one type literal in deleted TypeScript |
| src/backend/__tests__/runnersOnedirWorkflow.test.ts | 47 | 0 | moved to `meta/__tests__/runnersOnedirWorkflow.test.ts` (47 cases) |
| src/backend/__tests__/safetyChannelParity.test.ts | 3 | 0 | moved to `meta/__tests__/safetyChannelParity.test.ts` (3 cases) |
| src/backend/__tests__/safetyWireParity.test.ts | 8 | 0 | moved to `meta/__tests__/safetyWireParity.test.ts` (8 cases) |
| src/backend/__tests__/scannerPortComplete.test.ts | 14 | 0 | deleted: (99-12) port-complete gate of a finished port. Fixtures, objdump and switch names lifted to `meta/__tests__/rustSourceRules.test.ts`; the parser names it banned belonged to deleted TypeScript |
| src/backend/__tests__/settingsBaseOptionalKeys.test.ts | 1 | 0 | moved to `meta/__tests__/settingsBaseOptionalKeys.test.ts` (1 cases) |
| src/backend/__tests__/sharedBridgeBottleRetired.test.ts | 9 | 0 | moved to `meta/__tests__/sharedBridgeBottleRetired.test.ts` (9 cases) |
| src/backend/__tests__/shellDiagPersistence.test.ts | 2 | 0 | moved to `meta/__tests__/shellDiagPersistence.test.ts` (2 cases) |
| src/backend/__tests__/shellLogCategoryOnly.test.ts | 45 | 0 | moved to `meta/__tests__/shellLogCategoryOnly.test.ts` (45 cases) |
| src/backend/__tests__/shortcutsChannelParity.test.ts | 2 | 0 | moved to `meta/__tests__/shortcutsChannelParity.test.ts` (2 cases) |
| src/backend/__tests__/shortcutsFixtureRedaction.test.ts | 8 | 0 | moved to `meta/__tests__/shortcutsFixtureRedaction.test.ts` (8 cases) |
| src/backend/__tests__/shortcutsPortComplete.test.ts | 49 | 0 | deleted: (99-12) port-complete gate of a finished port. `GAMELIB_SHORTCUTS` lifted to `meta/__tests__/rustSourceRules.test.ts`; the rest censused deleted TypeScript |
| src/backend/__tests__/sideloadPortComplete.test.ts | 34 | 0 | deleted: (99-12) port-complete gate of a finished port. `GAMELIB_SIDELOAD_TS` lifted to `meta/__tests__/rustSourceRules.test.ts`; the rest censused deleted TypeScript |
| src/backend/__tests__/signInPortComplete.test.ts | 51 | 0 | deleted: (99-12) port-complete gate of a finished port. `GAMELIB_SIGNIN_TS` lifted to `meta/__tests__/rustSourceRules.test.ts`; the rest censused deleted TypeScript |
| src/backend/__tests__/signMachOResources.test.ts | 38 | 0 | moved to `meta/__tests__/signMachOResources.test.ts` (38 cases) |
| src/backend/__tests__/steamAuthSessionPolicy.test.ts | 12 | 0 | moved to `meta/__tests__/steamAuthSessionPolicy.test.ts` (12 cases) |
| src/backend/__tests__/steamBridgeFixtureRedaction.test.ts | 8 | 0 | moved to `meta/__tests__/steamBridgeFixtureRedaction.test.ts` (8 cases) |
| src/backend/__tests__/steamBridgeInstallPortComplete.test.ts | 130 | 0 | deleted: (99-12) port-complete gate of a finished port. Crate, bottle, logon and manifest rules lifted to `meta/__tests__/rustSourceRules.test.ts`; the `notify.install.finished` census scanned deleted TypeScript |
| src/backend/__tests__/steamCmPortComplete.test.ts | 25 | 0 | deleted: (99-12) port-complete gate of a finished port. Switch names lifted to `meta/__tests__/rustSourceRules.test.ts`; its npm package and patch checks pass to 99-15 |
| src/backend/__tests__/steamFilesPortComplete.test.ts | 19 | 0 | deleted: (99-12) port-complete gate of a finished port. Switch names lifted to `meta/__tests__/rustSourceRules.test.ts`; its package checks pass to 99-15 |
| src/backend/__tests__/steamInstallPortComplete.test.ts | 85 | 0 | deleted: (99-12) port-complete gate of a finished port. Crate and manifest rules lifted to `meta/__tests__/rustSourceRules.test.ts`; retired channel names and the TypeScript census have no subject |
| src/backend/__tests__/steamLaunchPortComplete.test.ts | 171 | 0 | deleted: (99-12) port-complete gate of a finished port. Every rule named retired TypeScript names or imports, and that TypeScript is gone |
| src/backend/__tests__/steamLibPortComplete.test.ts | 30 | 0 | deleted: (99-12) port-complete gate of a finished port. The store-write rule lifted to `meta/__tests__/rustSourceRules.test.ts`; the mirror-write and identifier censuses scanned deleted TypeScript |
| src/backend/__tests__/steamPollChannelParity.test.ts | 2 | 0 | moved to `meta/__tests__/steamPollChannelParity.test.ts` (2 cases) |
| src/backend/__tests__/steamPollsPortComplete.test.ts | 32 | 0 | deleted: (99-12) port-complete gate of a finished port. Hold rules and switch name lifted to `meta/__tests__/rustSourceRules.test.ts`; the TypeScript and `reg query` censuses scanned deleted code |
| src/backend/__tests__/steamServicesPortComplete.test.ts | 52 | 0 | deleted: (99-12) port-complete gate of a finished port. Token and manifest rules lifted to `meta/__tests__/rustSourceRules.test.ts`; its import specifier checks pass to 99-15 |
| src/backend/__tests__/storeHostPortComplete.test.ts | 70 | 0 | deleted: (99-12) port-complete gate of a finished port. `GAMELIB_STORE` lifted to `meta/__tests__/rustSourceRules.test.ts`; the `conf` import check passes to 99-15 |
| src/backend/__tests__/storeKinds.test.ts | 27 | 0 | moved to `src/frontend/helpers/__tests__/storeKinds.test.ts` (27 cases) |
| src/backend/__tests__/storeMapping.test.ts | 8 | 0 | moved to `src/common/discounts/__tests__/storeMapping.test.ts` (8 cases) |
| src/backend/__tests__/stripSourceComments.test.ts | 15 | 0 | moved to `src/common/testUtils/__tests__/stripSourceComments.test.ts` (15 cases) |
| src/backend/__tests__/tauriConf.test.ts | 56 | 0 | moved to `meta/__tests__/tauriConf.test.ts` (56 cases) |
| src/backend/__tests__/tauriShellSource.test.ts | 307 | 0 | moved to `meta/__tests__/tauriShellSource.test.ts` (307 cases) |
| src/backend/__tests__/tauriWindowConfig.test.ts | 11 | 0 | moved to `meta/__tests__/tauriWindowConfig.test.ts` (11 cases) |
| src/backend/__tests__/titleMatch.test.ts | 21 | 0 | moved to `src/common/matching/__tests__/titleMatch.test.ts` (21 cases) |
| src/backend/__tests__/trayIconAssets.test.ts | 10 | 0 | moved to `meta/__tests__/trayIconAssets.test.ts` (10 cases) |
| src/backend/__tests__/windowsDeepLinkSuppression.test.ts | 5 | 0 | moved to `meta/__tests__/windowsDeepLinkSuppression.test.ts` (5 cases) |
| src/backend/discounts/__tests__/badges.test.ts | 16 | 0 | moved to `src/common/discounts/__tests__/badges.test.ts` (16 cases) |
| src/backend/discounts/__tests__/storeSearchBadges.test.ts | 16 | 0 | moved to `src/common/discounts/__tests__/storeSearchBadges.test.ts` (16 cases) |
| src/backend/info/__tests__/fixtureRedaction.test.ts | 12 | 0 | moved to `meta/__tests__/infoFixtureRedaction.test.ts` (12 cases) |
| src/backend/launchrust/__tests__/knownFixes.shims.test.ts | 2 | 0 | moved to `src/common/__tests__/overlayBaseEnv.test.ts` (2 cases) |
| src/backend/logger/__tests__/forwarder.test.ts | 37 | 0 | deleted: (99-12) tested the TypeScript logger's forwarder, which had no caller left; the `gamelib-log` goldens cover the format |
| src/backend/logger/__tests__/forwarderCalibration.test.ts | 3 | 0 | deleted: (99-12) calibrated the TypeScript logger's forwarder, which had no caller left |
| src/backend/logger/__tests__/forwarderGolden.test.ts | 58 | 0 | deleted: (99-12) replayed goldens through the TypeScript logger, which had no caller left; `gamelib-log` reads the same goldens |
| src/backend/logger/__tests__/logPrefixParity.test.ts | 3 | 0 | deleted: (99-12) parity between the Rust prefixes and `logger/constants.ts`, the TypeScript side of which is deleted |
| src/backend/logger/__tests__/loggerWriters.test.ts | 6 | 0 | deleted: (99-12) tested the TypeScript logger's writers, which had no caller left |
| src/backend/logger/__tests__/targetWriter.test.ts | 36 | 0 | deleted: (99-12) tested the TypeScript logger's target writer, which had no caller left |
| src/backend/scanners/__tests__/scanChannelParity.test.ts | 2 | 0 | moved to `meta/__tests__/scanChannelParity.test.ts` (2 cases) |
| src/backend/sidecar/__tests__/gameDetailsImportGate.test.ts | 1 | 0 | moved to `meta/__tests__/gameDetailsImportGate.test.ts` (1 cases) |
| src/backend/sidecar/__tests__/gamelibNamespaceLoad.test.ts | 4 | 0 | moved to `meta/__tests__/gamelibNamespaceLoad.test.ts` (4 cases) |
| src/backend/sidecar/__tests__/installFlows.test.ts | 1 | 0 | moved to `meta/__tests__/installFlows.test.ts` (1 cases) |
| src/backend/sidecar/__tests__/ipcDomainCensus.test.ts | 14 | 0 | moved to `meta/__tests__/ipcDomainCensus.test.ts` (12 cases; two removed by 99-10) |
| src/backend/sidecar/__tests__/ipcSchemas/appShell.test.ts | 54 | 0 | moved to `meta/__tests__/ipcSchemas/appShell.test.ts` (54 cases) |
| src/backend/sidecar/__tests__/ipcSchemas/gameInfoParity.test.ts | 6 | 0 | moved to `meta/__tests__/ipcSchemas/gameInfoParity.test.ts` (6 cases) |
| src/backend/sidecar/__tests__/ipcSchemas/humble.test.ts | 18 | 0 | moved to `meta/__tests__/ipcSchemas/humble.test.ts` (18 cases) |
| src/backend/sidecar/__tests__/ipcSchemas/logger.test.ts | 9 | 0 | moved to `meta/__tests__/ipcSchemas/logger.test.ts` (9 cases) |
| src/backend/sidecar/__tests__/ipcSchemas/mainWindowTestStubs.test.ts | 38 | 0 | moved to `meta/__tests__/ipcSchemas/mainWindowTestStubs.test.ts` (38 cases) |
| src/backend/sidecar/__tests__/ipcSchemas/queueStorePush.test.ts | 46 | 0 | moved to `meta/__tests__/ipcSchemas/queueStorePush.test.ts` (46 cases) |
| src/backend/sidecar/__tests__/ipcSchemas/runnerMiscEngine.test.ts | 5 | 0 | moved to `meta/__tests__/ipcSchemas/runnerMiscEngine.test.ts` (5 cases) |
| src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts | 147 | 0 | moved to `meta/__tests__/ipcSchemas/sidecarInternal.test.ts` (147 cases) |
| src/backend/sidecar/__tests__/ipcSchemas/wineTools.test.ts | 11 | 0 | moved to `meta/__tests__/ipcSchemas/wineTools.test.ts` (11 cases) |
| src/backend/sidecar/__tests__/nativeChannelOwnership.test.ts | 8 | 0 | moved to `meta/__tests__/nativeChannelOwnership.test.ts` (8 cases) |
| src/backend/sidecar/__tests__/phase70PassthroughCensus.test.ts | 2 | 0 | deleted: (99-12) censused one identifier that has been removed from the code |
| src/backend/sidecar/__tests__/rendererAllowList.test.ts | 14 | 0 | moved to `meta/__tests__/rendererAllowList.test.ts` (14 cases) |
| src/backend/sidecar/__tests__/structuralContainment.test.ts | 21 | 0 | deleted: (99-12) guarded the structure of the Backend jest project, which 99-13 deletes |
| src/backend/sidecar/__tests__/testContainment.test.ts | 23 | 0 | deleted: (99-12) guarded HOME containment in the Backend jest project, which 99-13 deletes; Meta spawns are held by `fakeHomeIsolation` |
| src/backend/storeManagers/steam/__tests__/installAppHarness.test.ts | 23 | 0 | moved to `meta/__tests__/steamHelpers/installAppHarness.test.ts` (23 cases) |
| src/backend/storeManagers/steam/__tests__/metadataCapture.test.ts | 5 | 0 | moved to `meta/__tests__/metadataCapture.test.ts` (5 cases) |
| src/backend/storeManagers/steam/__tests__/removeCopies.test.ts | 1 | 0 | moved to `meta/__tests__/removeCopies.test.ts` (1 cases) |
| src/backend/storeManagers/steam/__tests__/steamAppStateHelper.test.ts | 7 | 0 | moved to `meta/__tests__/steamHelpers/steamAppStateHelper.test.ts` (7 cases) |
| src/backend/storeManagers/steam/__tests__/steamDepotSkipCopyCensus.test.ts | 10 | 0 | moved to `meta/__tests__/steamDepotSkipCopyCensus.test.ts` (10 cases) |
| src/backend/storeManagers/steam/__tests__/steamInstallAppHelper.test.ts | 36 | 0 | moved to `meta/__tests__/steamHelpers/steamInstallAppHelper.test.ts` (36 cases) |
| src/backend/storeManagers/steam/__tests__/steamInstallFormContracts.test.ts | 13 | 0 | moved to `src/common/types/__tests__/steamInstallFormContracts.test.ts` (13 cases) |
| src/backend/storeManagers/steam/__tests__/steamPlayingSessionHelper.test.ts | 16 | 0 | moved to `meta/__tests__/steamHelpers/steamPlayingSessionHelper.test.ts` (16 cases) |
| src/backend/storeManagers/steam/bridge/__tests__/allowlist.test.ts | 11 | 0 | moved to `meta/__tests__/bridgeAllowlist.test.ts` (12 cases; one added by 99-07) |
| src/backend/storeManagers/steam/bridge/__tests__/cbqueue.test.ts | 83 | 0 | moved to `meta/__tests__/steamHelpers/cbqueue.test.ts` (83 cases) |
| src/backend/storeManagers/steam/bridge/__tests__/helperIntegration.test.ts | 67 | 0 | moved to `meta/__tests__/steamHelpers/helperIntegration.test.ts` (67 cases) |
| src/backend/storeManagers/steam/bridge/__tests__/helperNetHarness.test.ts | 34 | 0 | moved to `meta/__tests__/steamHelpers/helperNetHarness.test.ts` (34 cases) |
| src/backend/storeManagers/steam/localFiles/__tests__/shortcutsFixtures.test.ts | 4 | 0 | moved to `meta/__tests__/shortcutsFixtures.test.ts` (4 cases) |
| src/backend/stores/__tests__/schemaDescriptor.test.ts | 5 | 0 | moved to `meta/__tests__/schemaDescriptor.test.ts` (5 cases) |
| src/backend/stores/__tests__/storePolicyVectors.test.ts | 8 | 0 | moved to `meta/__tests__/storePolicyVectors.test.ts` (8 cases) |
| src/backend/stores/__tests__/storeTable.test.ts | 7 | 0 | moved to `meta/__tests__/storeTable.test.ts` (7 cases) |
| src/backend/testUtils/__tests__/censusFloor.test.ts | 7 | 0 | moved to `meta/testUtils/__tests__/censusFloor.test.ts` (7 cases) |
| src/backend/testUtils/__tests__/steamBridgeHelperWire.test.ts | 23 | 0 | moved to `meta/testUtils/__tests__/steamBridgeHelperWire.test.ts` (23 cases) |

## Reconciliation

Measured by plan 99-13 on 2026-12-24, on the same machine (macOS, arm64), after `src/backend` was deleted. Each jest project was run with
`--json`; no report has a failed test. For a per-file "before", the Common, Frontend and Meta projects were run again at the baseline commit
in a scratch clone (11060 tests, equal to the table above), and the Preload and Relay totals are unchanged.

| Project | Suites before | Tests before | Suites now | Tests now | Skipped now |
| --- | --- | --- | --- | --- | --- |
| Backend | 124 | 4787 | 0 | 0 | 0 |
| Common | 29 | 795 | 36 | 886 | 0 |
| Frontend | 425 | 7259 | 429 | 7324 | 0 |
| Preload | 12 | 226 | 12 | 226 | 0 |
| Meta | 99 | 3006 | 173 | 4723 | 29 |
| Relay | 10 | 184 | 10 | 184 | 0 |
| **Total** | **699** | **16257** | **660** | **13343** | **29** |

### The equation

```
16257 (before)
- 3091 (cases of deleted files)
-   11 (single cases removed inside files that remain)
+  137 (cases added by this phase)
+   51 (cases added by other work in the meantime)
= 13343 (now)
```

A file that moved keeps its cases, so a move is not a term.

### Deleted files: 3091

| Plan | Files | Cases |
| --- | --- | --- |
| 99-12 | 38 `src/backend` test files (rows above) | 2901 |
| 99-02 | `src/backend/__tests__/moduleStateCensus.test.ts` (row above) | 7 |
| 99-02 | `meta/__tests__/backendDiCeilings.test.ts`, rewritten as `jestMockCeiling.test.ts` (counted again under "added") | 133 |
| 99-02 | `meta/__tests__/steamLineCeiling.test.ts`, retired with the line limit | 29 |
| 99-02 | `meta/__tests__/boundaryGates.test.ts`, retired with the import boundary | 9 |
| 99-02 | `meta/__tests__/boundaryWiring.test.ts`, retired with the import boundary (two cases re-created in `runnerLiteralSelectors`) | 7 |
| 99-02 | `meta/__tests__/steamLineCeilingWiring.test.ts`, retired with the line limit | 5 |

Of the 4787 Backend cases, 2908 were in deleted files and 1879 in the 85 moved files, which hold 1877 now (-1, -2, +1 below).

### Single cases removed: 11

Each is a net change of one file, found by comparing test names before and after.

| Plan | File (now) | Net | What went |
| --- | --- | --- | --- |
| 99-02 | `meta/__tests__/gameInfoNarrowingWiring.test.ts` | -2 | the pre-push cases of the retired `boundaries`, `steam-line-ceiling` and `backend-di-ceilings` gates became one `jest-mock-ceiling` case |
| 99-02 | `meta/__tests__/jestMockCeilingWiring.test.ts` | -4 | the wiring cases of the retired `boundaries` and `steam-line-ceiling` steps (21 old names, 17 new) |
| 99-05 | `meta/__tests__/sidecarBackendAbsent.test.ts` | -2 | "a SURVIVORS entry missing from the listing is reported" and "every SURVIVORS entry is tracked" |
| 99-08 | `meta/__tests__/quitTeardownWiring.test.ts` | -1 | C8, a search for a stale comment inside `src/backend` |
| 99-10 | `meta/__tests__/ipcDomainCensus.test.ts` | -2 | case (a) "every registered channel is declared in its paired domain file" and its near-miss: they read sidecar registrations |

99-13 replaced two `sidecarBackendAbsent` cases ("a planted production file is reported" and "no production file outside SURVIVORS") with two
that assert `src/backend` is empty, and renamed one `viteRendererConfig` and one `gameInfoNarrowingCeiling` case. None changes a count.

### Added by this phase: 137

| Plan | File | Cases |
| --- | --- | --- |
| 99-02 | `meta/__tests__/jestMockCeiling.test.ts` (new) | 32 |
| 99-02 | `meta/__tests__/logSecretGate.test.ts` (renderer, preload and common scope) | 3 |
| 99-02 | `meta/__tests__/runnerLiteralSelectors.test.ts` (ESLint wiring) | 2 |
| 99-07 | `meta/__tests__/bridgeAllowlist.test.ts` | 1 |
| 99-12 | `meta/__tests__/rustSourceRules.test.ts` (new) | 99 |

### Added by other work in the meantime: 51

Found with `git log 9b501f1c06..HEAD` over `*.test.*` paths. No Phase 100 commit appears there; these are quick tasks and one fix.

| Work | Files | Cases |
| --- | --- | --- |
| quick 261223-ujg | `SteamBottleSetupNotice` (+10), `steamBottleResume` (+6), `SteamBottleSetup` (+15), `SteamBottleSetup.styles` (+2), `noticeStackStylesheetGate` (+3) | 36 |
| quick 261223-vkt | `gen_vtables` (+10), `extractProtonInventory` (+2), `callbackRegistryHost` (+1) | 13 |
| `ad1decdce9` (Humble refresh after redeem) | `refreshAfterRedeem` (+2) | 2 |

The skipped count is 29 before (1 Backend, 28 Meta) and 29 now; the Backend one moved with `nileFixtureRedaction`.

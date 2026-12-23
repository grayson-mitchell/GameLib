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
`Fate` is completed by plan 99-13.

| File | Tests | Skipped | Fate |
| --- | --- | --- | --- |
| src/backend/__tests__/capabilitiesDefault.test.ts | 12 | 0 | |
| src/backend/__tests__/cargoFeatures.test.ts | 25 | 0 | |
| src/backend/__tests__/depotChannelParity.test.ts | 3 | 0 | |
| src/backend/__tests__/depotPortComplete.test.ts | 56 | 0 | |
| src/backend/__tests__/dialogOptionForwarding.test.ts | 14 | 0 | |
| src/backend/__tests__/discordPresenceAbsent.test.ts | 13 | 0 | |
| src/backend/__tests__/downloadPortComplete.test.ts | 58 | 0 | |
| src/backend/__tests__/dummyStoreHarnessContainment.test.ts | 6 | 0 | |
| src/backend/__tests__/e2eSurfaceGone.test.ts | 15 | 0 | |
| src/backend/__tests__/engineWineFixtureRedaction.test.ts | 10 | 0 | |
| src/backend/__tests__/engineWinePortComplete.test.ts | 339 | 0 | |
| src/backend/__tests__/fakeHomeIsolation.test.ts | 7 | 0 | |
| src/backend/__tests__/gogFixtureRedaction.test.ts | 20 | 0 | |
| src/backend/__tests__/gogGateLiterals.test.ts | 34 | 0 | |
| src/backend/__tests__/gogPortComplete.test.ts | 108 | 0 | |
| src/backend/__tests__/humbleFixtureRedaction.test.ts | 24 | 0 | |
| src/backend/__tests__/humblePortComplete.test.ts | 109 | 0 | |
| src/backend/__tests__/i18nGolden.test.ts | 3 | 0 | |
| src/backend/__tests__/infoPortComplete.test.ts | 198 | 0 | |
| src/backend/__tests__/jestGlobalSetup.test.ts | 16 | 0 | |
| src/backend/__tests__/keyringDiagPersistence.test.ts | 18 | 0 | |
| src/backend/__tests__/launchHookChannelRetired.test.ts | 11 | 0 | |
| src/backend/__tests__/launchPortComplete.test.ts | 278 | 0 | |
| src/backend/__tests__/legendaryFixtureRedaction.test.ts | 17 | 0 | |
| src/backend/__tests__/legendaryPortComplete.test.ts | 105 | 0 | |
| src/backend/__tests__/loggerPortComplete.test.ts | 45 | 0 | |
| src/backend/__tests__/loginChromeCssInjection.test.ts | 13 | 0 | |
| src/backend/__tests__/longRunningChannels.test.ts | 18 | 0 | |
| src/backend/__tests__/macosEpicEmbedDiagPersistence.test.ts | 7 | 0 | |
| src/backend/__tests__/macosEpicEmbedSource.test.ts | 15 | 0 | |
| src/backend/__tests__/moduleStateCensus.test.ts | 7 | 0 |deleted by 99-02: backend module state has no subject left |
| src/backend/__tests__/nativeSeamPortComplete.test.ts | 491 | 0 | |
| src/backend/__tests__/nileFixtureRedaction.test.ts | 24 | 1 | |
| src/backend/__tests__/nileGateLiterals.test.ts | 20 | 0 | |
| src/backend/__tests__/nilePortComplete.test.ts | 90 | 0 | |
| src/backend/__tests__/packagingConfig.test.ts | 46 | 0 | |
| src/backend/__tests__/phase983RowCensus.test.ts | 5 | 0 | |
| src/backend/__tests__/phase984RowCensus.test.ts | 4 | 0 | |
| src/backend/__tests__/plainTextInterpolationCensus.test.ts | 2 | 0 | |
| src/backend/__tests__/quitTeardownWiring.test.ts | 6 | 0 | |
| src/backend/__tests__/releaseWorkflow.test.ts | 114 | 0 | |
| src/backend/__tests__/runnerCallSites.test.ts | 1 | 0 | |
| src/backend/__tests__/runnersOnedirWorkflow.test.ts | 47 | 0 | |
| src/backend/__tests__/safetyChannelParity.test.ts | 3 | 0 | |
| src/backend/__tests__/safetyWireParity.test.ts | 8 | 0 | |
| src/backend/__tests__/scannerPortComplete.test.ts | 14 | 0 | |
| src/backend/__tests__/settingsBaseOptionalKeys.test.ts | 1 | 0 | |
| src/backend/__tests__/sharedBridgeBottleRetired.test.ts | 9 | 0 | |
| src/backend/__tests__/shellDiagPersistence.test.ts | 2 | 0 | |
| src/backend/__tests__/shellLogCategoryOnly.test.ts | 45 | 0 | |
| src/backend/__tests__/shortcutsChannelParity.test.ts | 2 | 0 | |
| src/backend/__tests__/shortcutsFixtureRedaction.test.ts | 8 | 0 | |
| src/backend/__tests__/shortcutsPortComplete.test.ts | 49 | 0 | |
| src/backend/__tests__/sideloadPortComplete.test.ts | 34 | 0 | |
| src/backend/__tests__/signInPortComplete.test.ts | 51 | 0 | |
| src/backend/__tests__/signMachOResources.test.ts | 38 | 0 | |
| src/backend/__tests__/steamAuthSessionPolicy.test.ts | 12 | 0 | |
| src/backend/__tests__/steamBridgeFixtureRedaction.test.ts | 8 | 0 | |
| src/backend/__tests__/steamBridgeInstallPortComplete.test.ts | 130 | 0 | |
| src/backend/__tests__/steamCmPortComplete.test.ts | 25 | 0 | |
| src/backend/__tests__/steamFilesPortComplete.test.ts | 19 | 0 | |
| src/backend/__tests__/steamInstallPortComplete.test.ts | 85 | 0 | |
| src/backend/__tests__/steamLaunchPortComplete.test.ts | 171 | 0 | |
| src/backend/__tests__/steamLibPortComplete.test.ts | 30 | 0 | |
| src/backend/__tests__/steamPollChannelParity.test.ts | 2 | 0 | |
| src/backend/__tests__/steamPollsPortComplete.test.ts | 32 | 0 | |
| src/backend/__tests__/steamServicesPortComplete.test.ts | 52 | 0 | |
| src/backend/__tests__/storeHostPortComplete.test.ts | 70 | 0 | |
| src/backend/__tests__/storeKinds.test.ts | 27 | 0 | |
| src/backend/__tests__/storeMapping.test.ts | 8 | 0 | |
| src/backend/__tests__/stripSourceComments.test.ts | 15 | 0 | |
| src/backend/__tests__/tauriConf.test.ts | 56 | 0 | |
| src/backend/__tests__/tauriShellSource.test.ts | 307 | 0 | |
| src/backend/__tests__/tauriWindowConfig.test.ts | 11 | 0 | |
| src/backend/__tests__/titleMatch.test.ts | 21 | 0 | |
| src/backend/__tests__/trayIconAssets.test.ts | 10 | 0 | |
| src/backend/__tests__/windowsDeepLinkSuppression.test.ts | 5 | 0 | |
| src/backend/discounts/__tests__/badges.test.ts | 16 | 0 | |
| src/backend/discounts/__tests__/storeSearchBadges.test.ts | 16 | 0 | |
| src/backend/info/__tests__/fixtureRedaction.test.ts | 12 | 0 | |
| src/backend/launchrust/__tests__/knownFixes.shims.test.ts | 2 | 0 | |
| src/backend/logger/__tests__/forwarder.test.ts | 37 | 0 | |
| src/backend/logger/__tests__/forwarderCalibration.test.ts | 3 | 0 | |
| src/backend/logger/__tests__/forwarderGolden.test.ts | 58 | 0 | |
| src/backend/logger/__tests__/logPrefixParity.test.ts | 3 | 0 | |
| src/backend/logger/__tests__/loggerWriters.test.ts | 6 | 0 | |
| src/backend/logger/__tests__/targetWriter.test.ts | 36 | 0 | |
| src/backend/scanners/__tests__/scanChannelParity.test.ts | 2 | 0 | |
| src/backend/sidecar/__tests__/gameDetailsImportGate.test.ts | 1 | 0 | |
| src/backend/sidecar/__tests__/gamelibNamespaceLoad.test.ts | 4 | 0 | |
| src/backend/sidecar/__tests__/installFlows.test.ts | 1 | 0 | |
| src/backend/sidecar/__tests__/ipcDomainCensus.test.ts | 14 | 0 | |
| src/backend/sidecar/__tests__/ipcSchemas/appShell.test.ts | 54 | 0 | |
| src/backend/sidecar/__tests__/ipcSchemas/gameInfoParity.test.ts | 6 | 0 | |
| src/backend/sidecar/__tests__/ipcSchemas/humble.test.ts | 18 | 0 | |
| src/backend/sidecar/__tests__/ipcSchemas/logger.test.ts | 9 | 0 | |
| src/backend/sidecar/__tests__/ipcSchemas/mainWindowTestStubs.test.ts | 38 | 0 | |
| src/backend/sidecar/__tests__/ipcSchemas/queueStorePush.test.ts | 46 | 0 | |
| src/backend/sidecar/__tests__/ipcSchemas/runnerMiscEngine.test.ts | 5 | 0 | |
| src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts | 147 | 0 | |
| src/backend/sidecar/__tests__/ipcSchemas/wineTools.test.ts | 11 | 0 | |
| src/backend/sidecar/__tests__/nativeChannelOwnership.test.ts | 8 | 0 | |
| src/backend/sidecar/__tests__/phase70PassthroughCensus.test.ts | 2 | 0 | |
| src/backend/sidecar/__tests__/rendererAllowList.test.ts | 14 | 0 | |
| src/backend/sidecar/__tests__/structuralContainment.test.ts | 21 | 0 | |
| src/backend/sidecar/__tests__/testContainment.test.ts | 23 | 0 | |
| src/backend/storeManagers/steam/__tests__/installAppHarness.test.ts | 23 | 0 | |
| src/backend/storeManagers/steam/__tests__/metadataCapture.test.ts | 5 | 0 | |
| src/backend/storeManagers/steam/__tests__/removeCopies.test.ts | 1 | 0 | |
| src/backend/storeManagers/steam/__tests__/steamAppStateHelper.test.ts | 7 | 0 | |
| src/backend/storeManagers/steam/__tests__/steamDepotSkipCopyCensus.test.ts | 10 | 0 | |
| src/backend/storeManagers/steam/__tests__/steamInstallAppHelper.test.ts | 36 | 0 | |
| src/backend/storeManagers/steam/__tests__/steamInstallFormContracts.test.ts | 13 | 0 | |
| src/backend/storeManagers/steam/__tests__/steamPlayingSessionHelper.test.ts | 16 | 0 | |
| src/backend/storeManagers/steam/bridge/__tests__/allowlist.test.ts | 11 | 0 | |
| src/backend/storeManagers/steam/bridge/__tests__/cbqueue.test.ts | 83 | 0 | |
| src/backend/storeManagers/steam/bridge/__tests__/helperIntegration.test.ts | 67 | 0 | |
| src/backend/storeManagers/steam/bridge/__tests__/helperNetHarness.test.ts | 34 | 0 | |
| src/backend/storeManagers/steam/localFiles/__tests__/shortcutsFixtures.test.ts | 4 | 0 | |
| src/backend/stores/__tests__/schemaDescriptor.test.ts | 5 | 0 | |
| src/backend/stores/__tests__/storePolicyVectors.test.ts | 8 | 0 | |
| src/backend/stores/__tests__/storeTable.test.ts | 7 | 0 | |
| src/backend/testUtils/__tests__/censusFloor.test.ts | 7 | 0 | |
| src/backend/testUtils/__tests__/steamBridgeHelperWire.test.ts | 23 | 0 | |

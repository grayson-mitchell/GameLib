---
phase: 99-sidecar-deletion
reviewed: 2026-12-26T23:28:41Z
depth: standard
files_reviewed: 331
files_reviewed_list:
  - .github/copilot-instructions.md
  - .github/workflows/lint.yml
  - .github/workflows/promote-updater-feed.yml
  - .github/workflows/release-tauri.yml
  - .github/workflows/rust-test.yml
  - .github/workflows/test.yml
  - .gitignore
  - .husky/pre-push
  - .prettierignore
  - PRIVACY.md
  - README.md
  - doc/ipc.md
  - eslint.config.mjs
  - knip.jsonc
  - meta/__tests__/acfParseHost.test.ts
  - meta/__tests__/bridgeAllowlist.test.ts
  - meta/__tests__/bridgeCensus.test.ts
  - meta/__tests__/callbackRegistryHost.test.ts
  - meta/__tests__/capabilitiesDefault.test.ts
  - meta/__tests__/captureNileLifecycle.test.ts
  - meta/__tests__/cargoFeatures.test.ts
  - meta/__tests__/clippyRatchet.test.ts
  - meta/__tests__/depotChannelParity.test.ts
  - meta/__tests__/depotParitySweep.test.ts
  - meta/__tests__/dialogOptionForwarding.test.ts
  - meta/__tests__/discordPresenceAbsent.test.ts
  - meta/__tests__/dummyStoreHarnessContainment.test.ts
  - meta/__tests__/e2eSurfaceGone.test.ts
  - meta/__tests__/engineWineFixtureRedaction.test.ts
  - meta/__tests__/fakeHomeIsolation.test.ts
  - meta/__tests__/fixtures/buildShortcutsFixtures.ts
  - meta/__tests__/fixtures/steamworksNetFlatNames.json
  - meta/__tests__/gameDetailsImportGate.test.ts
  - meta/__tests__/gameInfoNarrowingCeiling.test.ts
  - meta/__tests__/gameInfoNarrowingWiring.test.ts
  - meta/__tests__/gamelibNamespaceLoad.test.ts
  - meta/__tests__/genIpcContract.test.ts
  - meta/__tests__/gen_vtables.test.ts
  - meta/__tests__/gogFixtureRedaction.test.ts
  - meta/__tests__/hardcodedStringGate.test.ts
  - meta/__tests__/helpers/defined.ts
  - meta/__tests__/helpers/workflowSteps.ts
  - meta/__tests__/humbleFixtureRedaction.test.ts
  - meta/__tests__/i18nGolden.test.ts
  - meta/__tests__/infoFixtureRedaction.test.ts
  - meta/__tests__/installFlows.test.ts
  - meta/__tests__/ipcSchemas/appShell.test.ts
  - meta/__tests__/ipcSchemas/gameInfoParity.test.ts
  - meta/__tests__/ipcSchemas/humble.test.ts
  - meta/__tests__/ipcSchemas/logger.test.ts
  - meta/__tests__/ipcSchemas/mainWindowTestStubs.test.ts
  - meta/__tests__/ipcSchemas/queueStorePush.test.ts
  - meta/__tests__/ipcSchemas/runnerMiscEngine.test.ts
  - meta/__tests__/ipcSchemas/sidecarInternal.test.ts
  - meta/__tests__/ipcSchemas/wineTools.test.ts
  - meta/__tests__/isIntelMacRemoved.test.ts
  - meta/__tests__/jestMockCeiling.test.ts
  - meta/__tests__/keyringDiagPersistence.test.ts
  - meta/__tests__/knipRatchet.test.ts
  - meta/__tests__/launchHookChannelRetired.test.ts
  - meta/__tests__/legendaryFixtureRedaction.test.ts
  - meta/__tests__/loginChromeCssInjection.test.ts
  - meta/__tests__/longRunningChannels.test.ts
  - meta/__tests__/macosEpicEmbedDiagPersistence.test.ts
  - meta/__tests__/macosEpicEmbedSource.test.ts
  - meta/__tests__/metadataCapture.test.ts
  - meta/__tests__/msvcCallbackBaseLayout.test.ts
  - meta/__tests__/networkingLocalHost.test.ts
  - meta/__tests__/nileFixtureRedaction.test.ts
  - meta/__tests__/nileRedact.test.ts
  - meta/__tests__/noNodeInPackage.test.ts
  - meta/__tests__/noNodeInPackageWorkflow.test.ts
  - meta/__tests__/nodeRetired.test.ts
  - meta/__tests__/overlayInputProbeSmoke.test.ts
  - meta/__tests__/overlayInputSmoke.test.ts
  - meta/__tests__/overlaySignal.test.ts
  - meta/__tests__/packagingConfig.test.ts
  - meta/__tests__/phase983RowCensus.test.ts
  - meta/__tests__/phase984RowCensus.test.ts
  - meta/__tests__/quitTeardownWiring.test.ts
  - meta/__tests__/releaseItadKey.test.ts
  - meta/__tests__/releaseNeedles.test.ts
  - meta/__tests__/releaseWorkflow.test.ts
  - meta/__tests__/removeCopies.test.ts
  - meta/__tests__/runnerLiteralSelectors.test.ts
  - meta/__tests__/runnersOnedirWorkflow.test.ts
  - meta/__tests__/rustSourceRules.test.ts
  - meta/__tests__/rustTestWorkflow.test.ts
  - meta/__tests__/safetyChannelParity.test.ts
  - meta/__tests__/safetyWireParity.test.ts
  - meta/__tests__/scanChannelParity.test.ts
  - meta/__tests__/schemaDescriptor.test.ts
  - meta/__tests__/settingsBaseOptionalKeys.test.ts
  - meta/__tests__/sharedBridgeBottleRetired.test.ts
  - meta/__tests__/shellDiagPersistence.test.ts
  - meta/__tests__/shellLogCategoryOnly.test.ts
  - meta/__tests__/shimAbiGate.test.ts
  - meta/__tests__/shortcutsChannelParity.test.ts
  - meta/__tests__/shortcutsFixtureRedaction.test.ts
  - meta/__tests__/shortcutsFixtures.test.ts
  - meta/__tests__/signMachOResources.test.ts
  - meta/__tests__/steamApiPinCdnCheck.test.ts
  - meta/__tests__/steamAuthSessionPolicy.test.ts
  - meta/__tests__/steamBridgeFixtureRedaction.test.ts
  - meta/__tests__/steamDepotSkipCopyCensus.test.ts
  - meta/__tests__/steamHelpers/cbqueue.test.ts
  - meta/__tests__/steamHelpers/fixtures/cbqueue_harness.c
  - meta/__tests__/steamHelpers/fixtures/installapp_harness.c
  - meta/__tests__/steamHelpers/fixtures/net_harness_driver.c
  - meta/__tests__/steamHelpers/helperIntegration.test.ts
  - meta/__tests__/steamHelpers/helperNetHarness.test.ts
  - meta/__tests__/steamHelpers/installAppHarness.test.ts
  - meta/__tests__/steamHelpers/steamAppStateHelper.test.ts
  - meta/__tests__/steamHelpers/steamInstallAppHelper.test.ts
  - meta/__tests__/steamHelpers/steamPlayingSessionHelper.test.ts
  - meta/__tests__/steamPollChannelParity.test.ts
  - meta/__tests__/storePolicyVectors.test.ts
  - meta/__tests__/storeTable.test.ts
  - meta/__tests__/stringReturnRoundTrip.test.ts
  - meta/__tests__/tauriConf.test.ts
  - meta/__tests__/tauriShellSource.test.ts
  - meta/__tests__/tauriWindowConfig.test.ts
  - meta/__tests__/trayIconAssets.test.ts
  - meta/__tests__/windowsDeepLinkSuppression.test.ts
  - meta/__tests__/wireExtendedCompile.test.ts
  - meta/__tests__/x86CallbackWineHarness.test.ts
  - meta/__tests__/x86ModernLookupWineHarness.test.ts
  - meta/assembleRendererDist.ts
  - meta/bridgeCensus.ts
  - meta/buildDrmNativeParts.ts
  - meta/buildLsteamclient.ts
  - meta/buildSteamBridgeShims.ts
  - meta/captureGogTranscripts.ts
  - meta/captureLegendaryTranscripts.ts
  - meta/captureNileTranscripts.ts
  - meta/depotParitySweep.ts
  - meta/fixtures/registeredStores.json
  - meta/fixtures/tray-set-icon-wire-args.json
  - meta/gameInfoNarrowingBaseline.json
  - meta/gameInfoNarrowingCeiling.cjs
  - meta/gamelibDepotCli.ts
  - meta/gamelibScanCli.ts
  - meta/gamelibSteambridgeCli.ts
  - meta/gamelibSteamcmCli.ts
  - meta/gamelibSteamfilesCli.ts
  - meta/genI18nGolden.ts
  - meta/genIpcContract.ts
  - meta/genStoreTable.ts
  - meta/genThemeTokens.ts
  - meta/hardcodedStringGate.ts
  - meta/harvestStoreCorpus.ts
  - meta/i18nCatalogPresenceBaseline.json
  - meta/knip-baseline.txt
  - meta/noNodeInPackage.cjs
  - meta/pruneStaleHelperBinaries.ts
  - meta/releaseTags.ts
  - meta/runTs.cjs
  - meta/scanTypes.ts
  - meta/signMachOResources.ts
  - meta/steam-bridge-helper.entitlements.plist
  - meta/steamFilesTypes.ts
  - meta/tauriDevPreflight.cjs
  - meta/testUtils/__tests__/censusFloor.test.ts
  - meta/testUtils/__tests__/steamBridgeHelperWire.test.ts
  - meta/testUtils/censusFloor.ts
  - meta/testUtils/fakeHomeProfile.ts
  - meta/testUtils/gameInfoFixtures.ts
  - meta/testUtils/humbleFixtureScan/literalScan.ts
  - meta/testUtils/infoPortGate.ts
  - meta/testUtils/ipcSchemaFixtures.ts
  - meta/testUtils/rustQuoteBalance.ts
  - meta/testUtils/steamBridgeHelperWire.ts
  - meta/testUtils/storeSchemaVersions.ts
  - meta/testUtils/tauriShellSource.ts
  - meta/trayIconVariants.ts
  - meta/updaterSigningKey.ts
  - meta/verifyRunnerBundle.ts
  - native/steam-bridge/helper/bridge_helper.c
  - package.json
  - pnpm-lock.yaml
  - public/locales/en/gamelib.json
  - src-tauri/Cargo.toml
  - src-tauri/capabilities/default.json
  - src-tauri/crates/README.md
  - src-tauri/crates/gamelib-app/src/app_update.rs
  - src-tauri/crates/gamelib-gog/tests/http_requests.rs
  - src-tauri/crates/gamelib-i18n/src/lib.rs
  - src-tauri/crates/gamelib-log/tests/fixtures/golden/NOTES.md
  - src-tauri/crates/gamelib-steambridge/src/bottle/mod.rs
  - src-tauri/crates/gamelib-steambridge/src/bottle/session_end.rs
  - src-tauri/crates/gamelib-steamfiles/tests/fixtures/README.md
  - src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/228983-vcredist-2010.vdf
  - src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/228986-vcredist-2015.vdf
  - src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/228989-vcredist-2022.vdf
  - src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/228990-directx-jun2010.vdf
  - src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/229004-dotnet-4.5.2.vdf
  - src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/229007-dotnet-4.8.vdf
  - src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/229033-physx-9.14.0702.vdf
  - src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/entries.json
  - src-tauri/crates/gamelib-steaminstall/tests/golden_redist.rs
  - src-tauri/crates/gamelib-steamlaunch/data/bridge-allowlist.json
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs
  - src-tauri/crates/gamelib-steamsvc/src/refresh_inputs.rs
  - src-tauri/src/app_update_native.rs
  - src-tauri/src/art_scheme.rs
  - src-tauri/src/main.rs
  - src-tauri/src/single_instance/windows_protocol.rs
  - src-tauri/tauri.conf.json
  - src/common/__tests__/overlayBaseEnv.test.ts
  - src/common/discounts/__tests__/badges.test.ts
  - src/common/discounts/__tests__/storeMapping.test.ts
  - src/common/discounts/__tests__/storeSearchBadges.test.ts
  - src/common/matching/__tests__/titleMatch.test.ts
  - src/common/testUtils/__tests__/stripSourceComments.test.ts
  - src/common/testUtils/stripSourceComments.ts
  - src/common/types.ts
  - src/common/types/__tests__/steamInstallFormContracts.test.ts
  - src/common/types/ipc/settingsSchema.ts
  - src/common/types/safety.ts
  - src/common/types/sidecarTransport.ts
  - src/frontend/__tests__/consoleDialogListener.test.tsx
  - src/frontend/__tests__/muiTabsSelectorScoping.test.ts
  - src/frontend/__tests__/muiTheme.test.ts
  - src/frontend/__tests__/routerInitialLoadFallback.test.ts
  - src/frontend/components/UI/CachedImage/__tests__/index.test.tsx
  - src/frontend/components/UI/Dialog/__tests__/dialogStoreEmbedSuppression.test.ts
  - src/frontend/components/UI/Dialog/__tests__/dialogWindowChrome.test.ts
  - src/frontend/components/UI/Dropdown/__tests__/dropdownDisclosure.test.tsx
  - src/frontend/components/UI/Header/__tests__/scrollbarGutterCorrection.test.ts
  - src/frontend/components/UI/LanguageSelector/__tests__/reportLinkWiring.test.ts
  - src/frontend/components/UI/NavShell/__tests__/FilterViewList.test.tsx
  - src/frontend/components/UI/NavShell/__tests__/NavShellTour.test.tsx
  - src/frontend/components/UI/NavShell/__tests__/NavTabsComponent.test.tsx
  - src/frontend/components/UI/NavShell/__tests__/appShellLayout.test.ts
  - src/frontend/components/UI/NavShell/__tests__/appShellMount.test.ts
  - src/frontend/components/UI/NavShell/__tests__/cssTokenSweep.test.ts
  - src/frontend/components/UI/NavShell/__tests__/navTourAnchorCensus.test.ts
  - src/frontend/components/UI/NavShell/__tests__/shellTokens.test.ts
  - src/frontend/components/UI/NavShell/__tests__/themeTokens.test.ts
  - src/frontend/components/UI/NavShell/__tests__/windowControlsPlacement.test.ts
  - src/frontend/components/UI/NavShell/components/FilterFocusRow/__tests__/filterFocusRow.test.tsx
  - src/frontend/components/UI/NoticeStack/__tests__/noticeStackStylesheetGate.test.ts
  - src/frontend/components/UI/RedeemSteamKeyDialog/__tests__/redeemSteamKeyDialogStylesheet.test.ts
  - src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/launchNoticeThemeTokens.test.ts
  - src/frontend/components/UI/TextInputField/__tests__/textInputFieldTextChecking.test.ts
  - src/frontend/components/UI/ToggleSwitch/__tests__/disabledContrast.test.ts
  - src/frontend/components/UI/WindowControls/__tests__/captionButtons.test.tsx
  - src/frontend/customThemes/__tests__/builtinTokens.test.ts
  - src/frontend/customThemes/__tests__/contrastFloors.test.ts
  - src/frontend/customThemes/__tests__/nordLightPalette.test.ts
  - src/frontend/customThemes/__tests__/thumbnailPalette.test.ts
  - src/frontend/helpers/__tests__/inputModality.test.ts
  - src/frontend/helpers/__tests__/signInIdentityResync.test.ts
  - src/frontend/helpers/__tests__/steamInstallOptionsEntry.test.ts
  - src/frontend/helpers/__tests__/storeKinds.test.ts
  - src/frontend/hooks/__tests__/minimumSpinCallSites.test.ts
  - src/frontend/jest.config.js
  - src/frontend/screens/Accessibility/__tests__/windowSettingsPlacement.test.ts
  - src/frontend/screens/ConsoleMode/InstallOverlay/__tests__/consoleSteamTarget.test.ts
  - src/frontend/screens/Discounts/components/DiscountFilters/__tests__/filterLayout.test.ts
  - src/frontend/screens/DownloadManager/__tests__/downloadManagerLayout.test.ts
  - src/frontend/screens/Game/GamePage/__tests__/gamePageActionDock.test.ts
  - src/frontend/screens/Game/GamePage/__tests__/gamePageBackButton.test.ts
  - src/frontend/screens/Game/GamePage/__tests__/gamePageGate.test.tsx
  - src/frontend/screens/Game/GamePage/__tests__/gamePageTabs.test.ts
  - src/frontend/screens/Game/GamePage/__tests__/playClickedLatch.test.ts
  - src/frontend/screens/Game/GamePage/__tests__/stopClickedLatch.test.ts
  - src/frontend/screens/Game/GamePage/components/LeftCard/__tests__/leftCardSource.test.ts
  - src/frontend/screens/Game/GamePage/components/__tests__/labelSuiteI18nCensus.test.ts
  - src/frontend/screens/Game/GamePage/components/__tests__/mainButtonCatalogDefaults.test.ts
  - src/frontend/screens/Game/GamePage/components/__tests__/permanentlyMountedPolls.test.ts
  - src/frontend/screens/Game/GamePage/components/__tests__/steamBottleSetupSeeding.test.ts
  - src/frontend/screens/Game/GamePage/components/__tests__/steamResumeCopyCensus.test.ts
  - src/frontend/screens/Humble/Keys/__tests__/humbleKeysStylesheet.test.ts
  - src/frontend/screens/Humble/Keys/__tests__/index.test.tsx
  - src/frontend/screens/Library/__tests__/alphabetLetterIsAFilter.test.ts
  - src/frontend/screens/Library/__tests__/filterChipRowPlacement.test.ts
  - src/frontend/screens/Library/__tests__/libraryHeaderVisibility.test.ts
  - src/frontend/screens/Library/__tests__/libraryHookStaleness.test.ts
  - src/frontend/screens/Library/__tests__/libraryPipeline.test.ts
  - src/frontend/screens/Library/__tests__/librarySessionSearch.test.ts
  - src/frontend/screens/Library/__tests__/librarySignInNoticeSource.test.ts
  - src/frontend/screens/Library/__tests__/librarySyncIndicator.test.ts
  - src/frontend/screens/Library/__tests__/librarySyncNoticeSource.test.ts
  - src/frontend/screens/Library/__tests__/libraryTileSize.test.ts
  - src/frontend/screens/Library/__tests__/signInTracer.test.ts
  - src/frontend/screens/Library/__tests__/steamLibraryVisibility.test.ts
  - src/frontend/screens/Library/__tests__/tier2Portal.test.ts
  - src/frontend/screens/Library/components/FilterChipRow/__tests__/index.test.tsx
  - src/frontend/screens/Library/components/FocusRowStrip/__tests__/focusRowStripSource.test.ts
  - src/frontend/screens/Library/components/GameCard/__tests__/cardVisibility.test.ts
  - src/frontend/screens/Library/components/GameCard/__tests__/gameCardControllerGeometry.test.ts
  - src/frontend/screens/Library/components/GameCard/__tests__/gameCardFocusRing.test.ts
  - src/frontend/screens/Library/components/InstallModal/DownloadDialog/__tests__/useInstalledFilesSize.test.tsx
  - src/frontend/screens/Library/components/InstallModal/SteamDialog/__tests__/EligibilityLoadingRow.test.tsx
  - src/frontend/screens/Library/components/InstallModal/SteamDialog/__tests__/steamDialogSource.test.ts
  - src/frontend/screens/Library/components/InstallModal/WineSelector/__tests__/engineFilter.test.ts
  - src/frontend/screens/Library/components/InstallModal/__tests__/crossoverRatingConfirmWiring.test.ts
  - src/frontend/screens/Library/components/InstallModal/__tests__/defaultPlatform.test.ts
  - src/frontend/screens/Library/components/InstallModal/__tests__/engineInstallDialogs.test.tsx
  - src/frontend/screens/Library/components/InstallModal/__tests__/installModalBottleSeeding.test.ts
  - src/frontend/screens/Library/components/InstallModal/__tests__/installModalSource.test.ts
  - src/frontend/screens/Library/components/InstallModal/__tests__/steamEligibilityProbe.test.ts
  - src/frontend/screens/Library/components/InstallModal/__tests__/steamEligibilityWiring.test.ts
  - src/frontend/screens/Library/components/InstallModal/__tests__/steamSectionGating.test.ts
  - src/frontend/screens/Login/__tests__/index.test.tsx
  - src/frontend/screens/Login/__tests__/loginCrossfade.test.ts
  - src/frontend/screens/Login/__tests__/loginInFlightUiReachability.test.tsx
  - src/frontend/screens/Login/__tests__/oauthLoginOverlay.test.ts
  - src/frontend/screens/Login/__tests__/overlayDismiss.test.ts
  - src/frontend/screens/Login/components/SteamLogin/__tests__/steamCreateAccountLink.test.tsx
  - src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginWindowChrome.test.ts
  - src/frontend/screens/Settings/components/__tests__/egsSyncDialogTitles.test.ts
  - src/frontend/screens/Settings/components/__tests__/framelessWindowCopy.test.ts
  - src/frontend/screens/Settings/components/__tests__/gameStartWindowSetting.test.ts
  - src/frontend/screens/Settings/components/__tests__/trayIconVariantSetting.test.ts
  - src/frontend/screens/StoreSearch/__tests__/StoreSearchScreen.test.tsx
  - src/frontend/screens/StoreSearch/__tests__/storeSearchSession.test.ts
  - src/frontend/screens/WebView/__tests__/HumbleLoginWatchErrorHandling.test.ts
  - src/frontend/screens/WebView/__tests__/WebViewAdtractionGapDeclared.test.ts
  - src/frontend/screens/WebView/__tests__/WebViewAmazonLoginDataSpawn.test.ts
  - src/frontend/screens/WebView/__tests__/WebViewOAuthNavigation.test.ts
  - src/frontend/screens/WebView/__tests__/humbleLoginChromeCss.test.ts
  - src/frontend/screens/WebView/__tests__/storeEmbedSingleOpener.test.ts
  - src/frontend/screens/WebView/components/__tests__/TauriLoginPanel.test.tsx
  - src/frontend/screens/WebView/components/__tests__/WebviewUnavailablePanel.test.tsx
  - src/frontend/state/__tests__/GlobalStateFramelessRefresh.test.ts
  - src/frontend/state/__tests__/GlobalStateRefreshLibraryOrigin.test.ts
  - src/frontend/state/__tests__/InstallGameModal.test.ts
  - src/frontend/state/__tests__/steamSyncStatusWiring.test.ts
  - src/frontend/styles/__tests__/focusIndicator.test.ts
findings:
  critical: 2
  warning: 6
  info: 5
  total: 13
  necessity: 0
status: issues_found
---

# Phase 99: Code Review Report

**Reviewed:** 2026-12-26T23:28:41Z
**Depth:** standard
**Files Reviewed:** 331 (read depth varies, see "Coverage")
**Status:** issues_found

## Summary

The findings are concentrated in the new launch updater (`app_update.rs`, `app_update_native.rs`) and in the order of the release workflow. Two are blockers: on Linux the updater can overwrite another application's AppImage, and on macOS the "no update check when started by a link" rule does not work, although the plan and `PRIVACY.md` both state it. The deletion itself (moved tests, import changes, path roots) showed no lost cases or scans that now find nothing under the checks described below. Six suites under `meta/__tests__` run scoped passed (203/203).

### Coverage

- Read in full: `app_update.rs`, `app_update_native.rs`, `meta/noNodeInPackage.cjs`, `meta/tauriDevPreflight.cjs`, `nodeRetired.test.ts`, the `noNodeInPackage*.test.ts` and `rustTestWorkflow.test.ts` suites, `release-tauri.yml`, `promote-updater-feed.yml`, `tauri.conf.json` and the per-OS overlays, `capabilities/default.json`, `package.json`. The `lint`, `test` and `rust-test` workflows were read with comment lines removed.
- Checked by diff only: the other `src-tauri/` files, the non-test `meta/` scripts and `src/common`. `meta/runTs.cjs` was read only in part (its change is comments).
- Moved tests: compared by script (counts of `expect`, `test` and `skip` against the old path, path-literal and `__dirname` join resolution) plus selective diffs. They were not read line by line.
- Read only in part or not at all: `README.md`, `PRIVACY.md`, `copilot-instructions.md` (changed sections only), `doc/ipc.md`, `crates/README.md`, fixtures, JSON baselines, the lockfile, locales, `.vdf` files.
- Not run: the full test suites, any cargo build or test, the release workflow, and a live update on any OS.
- CI checklist items that predate this phase (no job `timeout-minutes` in `lint`, `test`, `promote-updater-feed` and `release-tauri`; no `concurrency` group in `release-tauri`; `dtolnay/rust-toolchain@master` at `rust-test.yml:193`) are not listed as findings.

## Narrative Findings (AI reviewer)

## Critical Issues

### CR-01: Linux updater accepts an inherited APPIMAGE and can overwrite another application

**File:** `src-tauri/src/app_update_native.rs:319-324` (value read at `:355`)
**Issue:** `updatable_in_place` asks only whether `APPIMAGE` names an existing file. The variable is inherited by every child of any AppImage. A GameLib release binary that is not itself an AppImage (for example a self-built `target/release` binary), started from a terminal inside an AppImage editor or terminal emulator, passes the gate. `tauri-plugin-updater` 2.10.1 then uses `env.appimage` as its executable path (`lib.rs`, about lines 98-105). `tauri-utils` only logs a warning when the running binary is not under that AppImage. On Install, `install_appimage` renames the other application's AppImage into a temporary directory and writes GameLib over it, then relaunches. The other application is lost.

The trigger is narrow: a non-AppImage release build, an inherited `APPIMAGE`, and the user accepting the offer. A build whose bundle type is `deb` or `rpm` goes to that installer instead, which would fail on the AppImage payload rather than overwrite. `gamelib_core::child_env` already names this exact situation ("started from another AppImage's terminal") as not being an AppImage run.
**Fix:**
```rust
/// The AppImage this process is really running from, if any.
let appimage = gamelib_core::child_env::ChildEnv::current()
    .is_active() // APPDIR set and the running executable is under it
    .then(|| std::env::var_os("APPIMAGE").map(PathBuf::from))
    .flatten();
```
Add a test where `APPIMAGE` names an existing file but the executable is outside `APPDIR`, expecting `NotUpdatableInPlace`.

### CR-02: macOS start by a gamelib:// link is not detected, so the update check runs anyway

**File:** `src-tauri/src/app_update_native.rs:338-340` (test asserting it at `:947-962`)
**Issue:** `started_by_link` looks for `gamelib://` in the program arguments. On macOS a link that starts the process is not in `argv`; it arrives as an Apple Event after launch. `main.rs:673-674` says so, and `single_instance/macos_launch_url.rs` exists for that reason. So on macOS, a link that cold-starts GameLib to launch a game still gets the feed request and, if a newer version exists, the update box over the starting game. This contradicts the 99-03 must-have (check skipped "when GameLib was started by a `gamelib://` link") and the published statement at `PRIVACY.md:132-133`. The test `a_start_by_a_link_is_skipped_on_all_three_systems` feeds the link through `argv` for `Platform::Mac`, a shape macOS does not produce, so it passes while the behaviour is wrong.
**Fix:** Record the fact where the link is actually received, and read it at check time rather than at setup. The 15 s delay after `frontendReady` leaves time for the event to arrive.
```rust
// links_native: set when a link is dispatched during the launch window.
static STARTED_BY_LINK: AtomicBool = AtomicBool::new(false);

// app_update_native::check(), before ask_feed
if links_native::started_by_link() {
    shell_log("updater: skipped, started by a link");
    return;
}
```
Cover the Apple Event path in a test, not only `argv`.

## Warnings

### WR-01: An accepted update cuts off Wine/Proton downloads and game moves without asking

**File:** `src-tauri/crates/gamelib-app/src/app_update.rs:232-235`, `src-tauri/crates/gamelib-app/src/quit.rs` (`run`)
**Issue:** The doc comment says "an update never cuts a running game or download short unasked". The busy question reads only the download queue, bridge hosting and running games. A Wine or Proton install runs under `gamelib_wine::guarded` (registrant `"wine"`, `gamelib-wine/src/lib.rs:581-598`) and a game move under registrant `"app-move"` (`move_native.rs:46,341`); neither is in the queue. Consent is given before a download of up to 15 minutes. A user who accepts, then starts a Wine download or moves a game, gets a restart that cancels it with no second question.
**Fix:** Before `end_app_work` reports the app free, also check the shutdown registrants for `"wine"` and `"app-move"` (and any other long user operation), then either ask again or defer the install until they finish.

### WR-02: The install step holds no shutdown registrant

**File:** `src-tauri/src/app_update_native.rs:201-206`
**Issue:** `download` registers `OFFER_NAME`, `install` does not, against the Rust shutdown contract for in-flight work. The quit flight held by the update stops OS quit gestures, but `rpc_app_exit` and `rpc_app_relaunch` (`app_lifecycle.rs:102-111,124-126`) do not consult it, and the relaunch latch is set only afterwards (`app_update_native.rs:210`). An app exit or relaunch from the UI during the install reaches `handle_exit`, which has nothing to wait for. On Linux the plugin writes the new AppImage with a plain `std::fs::write`; on macOS it renames twice. Ending between those steps leaves a truncated or missing app, with the old one in a temporary directory. The window is short, so this is unlikely. A registrant does not cover `SIGTERM`, which the shell does not handle.
**Fix:** On Linux and macOS, hold `self.shutdown.register(OFFER_NAME)` across `package.install` and refuse to start if `self.exiting()`. Do not hold it on Windows, where the installer hook runs the exit work on this same thread and would wait on its own registrant.

### WR-03: No feedback during the download, then an unannounced restart

**File:** `src-tauri/src/app_update_native.rs:57,94-101`
**Issue:** The progress closures are empty, so after "Install" nothing shows for up to 15 minutes. The user carries on using the app, and it then installs and restarts without a further notice. `DOWNLOAD_TIMEOUT` bounds the whole transfer, so a slow but working link fails at 15 minutes, discards everything, and is offered the same download at the next start.
**Fix:** Show progress or at least a "downloading" notice; ask "restart now?" before `end_app_work`; bound idle time between chunks rather than total time.

### WR-04: macOS treats a read-only app location as updatable

**File:** `src-tauri/src/app_update_native.rs:319-323`
**Issue:** `Platform::Mac` is always `true`. An app run from the mounted `.dmg`, or under App Translocation, sits on a read-only volume. The user is asked, downloads over 100 MB, has running work ended, and then the plugin's rename fails. This repeats at every start.
**Fix:** Skip with `NotUpdatableInPlace` when the bundle path is under `/Volumes/`, contains `/AppTranslocation/`, or its parent is on a read-only filesystem.

### WR-05: The first update check on Linux changes the process-wide certificate environment

**File:** `src-tauri/src/app_update_native.rs:395`
**Issue:** `tauri-plugin-updater` 2.10.1 `check()` (`updater.rs:392-401`) calls `std::env::set_var` for `SSL_CERT_FILE` (`/etc/ssl/certs/ca-certificates.crt`) and `SSL_CERT_DIR` when they are unset. This phase added the only call. It happens 15 s or more after launch with many threads running, which makes `set_var` unsound on glibc, and every game, Wine and runner child spawned afterwards inherits the values (`child_env` removes only AppImage entries). The file path is the Debian layout and does not exist on some other distributions; the effect on child TLS there was not verified.
**Fix:** Set both variables at the very start of `main`, before any thread, to paths that are probed and exist, so the plugin leaves them alone. Alternatively remove them from child environments when GameLib did not inherit them.

### WR-06: Release assets are uploaded before they are inspected or verified

**File:** `.github/workflows/release-tauri.yml:686-695` (inspections at `:743`, `:773`, `:795`, signature check at `:816`)
**Issue:** `tauri-action` uploads the installers and `latest.json` into the draft release, and the "no Node runtime" inspections and the macOS signature/notarization check run after it. A failing check turns the job red but leaves the rejected assets in a publishable draft. `promote-updater-feed.yml` promotes on publish and does not check the result of the release run, so publishing that draft ships the rejected package to every updater.
**Fix:** Build without uploading, inspect, then upload; or add an `if: failure()` step that deletes the leg's assets. Alternatively have the promote workflow require a successful release run for the tag.

## Info

### IN-01: The update outcome is never logged

**File:** `src-tauri/src/app_update_native.rs:449` (and `:236-242`)
**Issue:** `run_offer`'s result is discarded, so `Declined`, `Stayed` and a started install leave no line, although the module doc promises one `updater:` line saying what happened. On failure only the step reaches `gamelib.log`; the reason goes to stderr, so a user report cannot be diagnosed.
**Fix:** Log the `UpdateOutcome`, and a path-free error class for failures.

### IN-02: A failed Windows installer launch closes the app silently

**File:** `src-tauri/src/app_update_native.rs:392`
**Issue:** The plugin ignores the `ShellExecuteW` result after `on_before_exit` and calls `process::exit(0)`. If the installer is blocked, GameLib disappears with nothing installed and nothing shown. This is upstream behaviour that cannot be detected from the hook.
**Fix:** Log "handing over to the installer" in the hook, so the case can be recognised.

### IN-03: The update box can appear long after start

**File:** `src-tauri/src/boot_native.rs:38`
**Issue:** The check waits for the network up to `ONLINE_WAIT_BOUND` (30 minutes), so an offline start can raise the box mid-use. `PRIVACY.md:129` says "shortly after the window loads".
**Fix:** Use a short bound for the update check, or adjust the wording.

### IN-04: The update reuses the quit wording

**File:** `src-tauri/crates/gamelib-app/src/quit.rs:204`
**Issue:** After choosing "Install", a user with running work is asked "... Quit anyway?" with no mention of the update, and answering no drops the update without a message.
**Fix:** Give the update path its own final sentence, for example "Restart and update anyway?".

### IN-05: Comments still describe a running sidecar

**File:** `src-tauri/src/main.rs:335`, `:450`, `:2204`; `src/common/types.ts:787`
**Issue:** These speak in the present tense of the sidecar's log, its log frames and its event loop, all removed by this phase.
**Fix:** Reword or delete.

---

_Reviewed: 2026-12-26T23:28:41Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

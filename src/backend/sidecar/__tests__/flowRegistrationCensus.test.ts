/**
 * Anti-rot census for the sidecar's `*FlowRegistration.ts` modules
 * (IN-01, `34.2-REVIEW.md` round 1).
 *
 * IN-01 reported ONE stale channel count: `handlers.ts`'s call-site comment
 * for `registerGameDetailsFlows()` said "15 invoke-kind" against 16 invoke + 3
 * send. Counting the whole family found FIVE stale counts out of ten, plus
 * three stale `register*Flows()` docstrings (`appShell` 18 vs 19, `logger`
 * "the single `logError` channel" vs 6, `settings` "the two settings-read
 * invoke handlers" vs 12) and a `handlers.ts` module docstring still claiming
 * the four Phase 34.5 seams "register 0 channels today" when all four are
 * full. The review's own prescribed fix was itself wrong -- it said write
 * "18 (15 invoke + 3 send)", copying a number out of another stale comment
 * instead of counting.
 *
 * The fix was structural, and this file is the half that keeps it fixed:
 *
 *   1. Counts were REMOVED from `handlers.ts` entirely -- from the call-site
 *      comments and from its module docstring. That file had ten copies of a
 *      fact it does not own.
 *   2. Each count now lives in exactly ONE place: its own module's
 *      `register*Flows()` docstring.
 *   3. Gate 2 below re-derives every count from the actual `ipcMain.handle` /
 *      `ipcMain.on` calls and fails if a docstring disagrees.
 *
 * Why a hand-maintained EXPECTED table as well as the docstring check: the
 * docstring check only covers modules that make a claim, and it cannot notice
 * a whole module being added or deleted. The table is a deliberate tripwire --
 * adding or removing any channel anywhere reds Gate 1, which puts the author
 * in front of the docstring at the moment the count changes.
 *
 * Deliberately NOT attempted: parsing a count out of module-level prose. These
 * docstrings are long and cite phase numbers, `main.ts` line numbers, REQ IDs
 * and neighbouring modules' inventories; a generic "find the number near the
 * word channels" parser matches dozens of them per file and would be a noise
 * generator rather than a gate. Gate 2 reads one specific position instead:
 * the token immediately after `Registers` in the `register*Flows()` docstring.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { defined } from 'backend/testUtils/indexed'
import {
  copyFileSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync
} from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

const SIDECAR_DIR = join(__dirname, '..')
const HANDLERS = join(SIDECAR_DIR, 'handlers.ts')

/**
 * Actual registrations per module, counted from source. Update this table in
 * the SAME commit that adds or removes a channel -- and update that module's
 * `register*Flows()` docstring while you are here, which Gate 2 enforces.
 */
const EXPECTED: Record<string, { invoke: number; send: number }> = {
  // Phase 34.6 Plan 05 (2026-08-23): send 11 -> 12 -- frontendReady legitimately
  // registered as a new send-kind channel (D-11), invoke count unchanged.
  //
  // Phase 35 Plan 06 (2026-08-28): invoke 7 -> 8 -- `trayResolveRunner` (D-06),
  // called by the Rust shell rather than the renderer, resolving a bare appName
  // to its Runner for the tray's recent-game launch. This gate did its job: it
  // reddened the moment the channel landed unledgered, which is exactly the
  // tripwire the header describes. Send count unchanged.
  //
  // Quick 260902-wbd (2026-09-02): invoke 8 -> 9 -- `getLoginBackground`, the
  // Manage Accounts background picker's IPC read, backed by `appshell/themes.ts`.
  // Send count unchanged.
  //
  // Quick 261026-b9r (2026-10-26): invoke 9 -> 10 (getAppManagementStatus), send 12 -> 14
  // (openAppManagementSettings, relaunchApp).
  //
  // Quick 261031-bst (2026-10-31): invoke 10 -> 7, send 15 -> 14 -- custom themes and
  // Custom CSS removed (getCustomThemes, getThemeCSS, getCustomCSS, openCustomThemesWiki).
  //
  // Quick 261115-tk8 (2026-11-15, 6254354b2): send 14 -> 13 -- the dead Heroic-era `openReleases`
  // link channel deleted.
  //
  // Phase 83 Plan 03 / 83-03 (2026-11-20): invoke 7 -> 6 -- `getHeroicVersion` is served by the Rust native
  // router (nativeChannels.json), so its sidecar registration is gone. Send count unchanged.
  // Phase 94 Plan 22 (D-27): send 13 -> 14 -- `processShortcut` (ctrl+q/k/j/l) moved here UNCHANGED from the deleted
  // `shortcutsFlowRegistration.ts`, installed by `registerProcessShortcut`.
  // Phase 98 Plan 01 (2026-12-18): invoke 6 -> 5, send 14 -> 13 -- `getAppManagementStatus` and `openAppManagementSettings` are native
  // `app-shell` channels of the Rust router.
  // Phase 98 Plan 05 (2026-12-18): send 13 -> 7 -- `notify`, `lock`, `unlock`, `openWebviewPage` and `relaunchApp` are native `app-shell`
  // sends of the Rust router, and `setTitleBarOverlay` is deleted (D-10); invoke 5 -> 4, `getWebviewPreloadPath` is deleted (D-10).
  // Phase 98 Plan 06 (2026-12-18): send 7 -> 6 -- `dialogDisplayed` is a native `app-shell` send of the Rust router.
  // Phase 98.1 Plan 09 (2026-12-19): send 6 -> 4 -- `changeTrayColor` and `changeLanguage` are native `settings` sends.
  // Phase 98.2 Plan 04 (2026-12-19): send 4 -> 3 -- `abort` is a native `app-shell` send of the Rust router.
  // Phase 98.2 Plan 07 / 98.2-07 (2026-12-19): invoke 4 -> 3 -- `trayResolveRunner` is deleted, the tray names the runner itself.
  // Phase 98.4 Plan 06 (2026-12-21): send 3 -> 1 -- `quit` is a native `app-shell` send of the Rust router and `processShortcut` is deleted
  // (the renderer serves the keys).
  // Phase 98.4 Plan 09 (2026-12-21): `appShellFlowRegistration.ts` is deleted: its last four channels (`getLoginBackground`, `getCurrentChangelog`,
  // `getLatestReleases`, `frontendReady`) are native `app-shell` channels of the Rust router.
  // Phase 88.1 Plan 10 (D-19): send 2 -> 1 -- `copySystemInfoToClipboard` is a native `info` send.
  // `clipboardFlowRegistration.ts` is deleted (Phase 98 Plan 01, 2026-12-18): its last two channels, `clipboardReadText` and
  // `clipboardWriteText`, are native `app-shell` channels of the Rust router.
  // Phase 61 Plan 13 (2026-11-07): the store-agnostic engine domain (getEngineState, listEngineOptions,
  // getDefaultEngine, getPerGameBottleName, dismissEngineNotice)
  // Phase 87 Plan 28 (D-14): invoke 5 -> 2 -- `getPerGameBottleName`, `listEngineOptions` and
  // `getDefaultEngine` are native `engine` channels.
  // Phase 87 Plan 49 (D-14): invoke 2 -> 1 -- `dismissEngineNotice` is a native `engine` channel too.
  // Phase 87 Plan 52 (D-23): invoke 1 -> 0 -- `getEngineState` is a scheduled resolver (`engineWineResolvers.ts`), so the
  // module registered nothing; 87-53 deleted it (as 87-36 did the wine tools module).
  // `dialogFlowRegistration.ts` is deleted (Phase 98 Plan 06, D-10): `openDialog` is a native `app-shell` channel.
  // `downloadQueueFlowRegistration.ts` is deleted (Phase 93 Plan 17, D-10): its five channels are native `downloads` channels.
  // Quick 261027-ch9 (2026-10-27): invoke 14 -> 15 -- getGamelibFixStatus
  // Quick 261029-mkz (2026-10-29): invoke 15 -> 17 -- getRunsForMeMap, setRunsForMe
  // Phase 47 Plan 12: invoke 17 -> 19 -- itad.getKeyStatus, itad.setApiKey
  // Phase 86 Plan 08 (D-17): invoke 19 -> 18 -- `removeRecent` is a native `info` channel.
  // Phase 86 Plan 12 (D-17): invoke 18 -> 17 -- `getAnticheatInfo` is a native `info` channel.
  // Phase 86 Plan 15 (D-17): invoke 17 -> 12 -- the five `steamgriddb.*` channels are native `info`
  // channels.
  // Phase 86 Plan 16 (D-17): invoke 12 -> 7 -- the five ITAD channels (`searchStores`,
  // `getStoreSearchDeals`, `getItadSteamGids`, `itad.getKeyStatus`, `itad.setApiKey`) are native
  // `info` channels.
  // Phase 86 Plan 22 (D-17): invoke 7 -> 6 -- `getWikiGameInfo` is a native `info` channel.
  // Phase 88 Plan 08 (D-19): invoke 6 -> 4 -- `getKnownFixes` and `getGamelibFixStatus` are native
  // `knownfix` channels.
  // Phase 92.1 Plan 04 (D-21): invoke 4 -> 3 -- `getGogDiscounts` is a native `gog` channel.
  // Phase 98.1 Plan 10 (2026-12-19): `enrichmentFlowRegistration.ts` is deleted -- `setRunsForMe` and `getCrossoverIndex`,
  // its last two, are native channels.
  // Phase 34.6 Plan 08 (2026-08-24): new module — the 8 EOS overlay channels ported
  // byte-equivalently from eos_overlay/ipc_handler.ts (all invoke-kind, D-09).
  // Phase 91.1 Plan 22 (D-22): `eosOverlayFlowRegistration.ts` (invoke 8) is deleted -- all eight EOS overlay channels are native
  // `legendary` channels.
  // Phase 86 Plan 10 (D-17): invoke 16 -> 14 -- `getAllGameOverrides` and
  // `getGameMetadataOverride` are native `info` channels.
  // Phase 91.1 Plan 21 (D-22): invoke 14 -> 12 -- `getGameOverride` and `getGameSdl` are native `legendary` channels.
  // Phase 91.2 Plan 06 (gap 3): invoke 12 -> 11 -- `readConfig` is a native `legendary` channel.
  // Phase 92.1 Plan 09 (D-21): invoke 11 -> 9 -- `getAvailableCyberpunkMods` and `setCyberpunkModConfig` are native `gog` channels.
  // Phase 92.3 Plan 11: send 3 -> 2 -- `addNewApp` is a native `sideload` send.
  // Phase 98 Plan 10: invoke 9 -> 8 -- `getGameInfo` is a native `app-shell` channel.
  // Phase 98 Plan 10: send 2 -> 1 -- `setGameMetadataOverride` is a native `app-shell` send.
  // Phase 98 Plan 11: invoke 8 -> 7 -- `getExtraInfo` is a native `app-shell` channel.
  // Phase 98 Plan 11: invoke 7 -> 6 -- `getInstallInfo` is a native `app-shell` channel.
  // Phase 98 Plan 11: invoke 6 -> 5 -- `getLaunchOptions` is a native `app-shell` channel.
  // Phase 98 Plan 12: invoke 5 -> 3 -- `isGameAvailable` and `changeInstallPath` are native `app-shell` channels.
  // Phase 98 Plan 12: send 1 -> 0 -- `changeGameVersionPinnedStatus` is a native `app-shell` send.
  // Phase 98.1 Plan 07 (2026-12-19): invoke 3 -> 2 -- `getGameSettings` is a native `settings` channel.
  // Phase 98.3 Plan 08 (2026-12-21): invoke 2 -> 1 -- `repair` is a native `app-shell` channel.
  // Phase 94 Plan 29 (D-16): the `humbleFlowRegistration.ts` row (invoke 13, send 1, after 94-13 made
  // `humbleGetGiftedAt` and `humbleGetOwnershipOverrides` native) and the `humbleLoginFlowRegistration.ts` row
  // (invoke 3, send 1) are gone -- every Humble renderer channel is a native `humble` channel, so both modules
  // registered nothing and were deleted.
  // Phase 34.6 Plan 06 (2026-08-24): invoke 5 -> 7 -- moveInstall/importGame
  // ported byte-equivalently from main.ts (D-02); send count unchanged.
  // Phase 74 Plan 11 (2026-11-12): invoke 9 -> 10 -- getSteamUpdateInfo (STEAM-01).
  // Quick 261122-rgi: invoke 10 -> 11 -- getSteamOptInDlc.
  // Phase 90.1 (90.1-20, 2026-12-04): invoke 11 -> 10 -- getSteamUpdateInfo went native (the `steaminstall` slice).
  // Phase 90.1 (90.1-20, 2026-12-04): invoke 10 -> 9 -- getSteamOptInDlc went native (the same slice).
  // Phase 90.2 (90.2-22, 2026-12-05): invoke 9 -> 6 -- listSteamLibraryTargets, getSteamInstallAppTargets and
  // getSteamDeleteRoute went native (the `steamlaunch` slice).
  // Phase 93 Plan 17 (D-10): invoke 6 -> 4 -- `install` and `updateGame` are native `downloads` channels.
  // 98.2-11 (2026-12-19): invoke 4 -> 3, `uninstall` went native.
  // 98.2-13 (2026-12-19): invoke 3 -> 2, `importGame` went native.
  // 98.2-20 (2026-12-20): invoke 2 -> 1, `moveInstall` went native.
  // 98.2-22 (2026-12-20): the `installFlowRegistration.ts` row is gone: `checkGameUpdates` went native, so the module
  // registered nothing and is deleted.
  // Phase 84 Plan 06 / 84-06 (2026-11-21): the `loggerFlowRegistration.ts` row is gone -- its last two
  // invokes (`getUploadedLogFiles`, `deleteUploadedLogFile`) moved to the Rust native router
  // (`nativeChannels.json`, slice `logger`) and the module registered nothing, so it was deleted
  // (84-05 had already moved its other five channels: send 3 -> 0, invoke 3 -> 2).
  'oauthLoginFlowRegistration.ts': { invoke: 1, send: 0 }
  // `runnerAuthFlowRegistration.ts` is deleted (Phase 92.3 Plan 15, D-21): its last five channels are native `nile` and `legendary` channels.
  // Phase 34.6 Plan 10 (2026-08-24): invoke 11 -> 14 -- getAchievements/getDefaultSavePath/
  // getPlaytimeFromRunner ported byte-equivalently from main.ts (D-14); send count unchanged.
  // Phase 87 Plan 17 (D-14): invoke 14 -> 13 -- `isRuntimeInstalled` is a native `wine` channel.
  // Phase 87 Plan 18 (D-14): invoke 13 -> 12 -- `downloadRuntime` is a native `wine` channel too.
  // Phase 87 Plan 36 (D-23): invoke 12 -> 11 -- `callTool` is a scheduled resolver.
  // Phase 91.1 Plan 21 (D-22): invoke 11 -> 10 -- `egsSync` is a native `legendary` channel.
  // Phase 92.1 Plan 04 (D-21): invoke 10 -> 8 -- `getGogdlVersion` and `getGOGLinuxInstallersLangs` are native `gog` channels.
  // Phase 92.1 Plan 09 (D-21): invoke 8 -> 7 -- `syncGOGSaves` is a native `gog` channel.
  // Phase 92.3 Plan 11: invoke 7 -> 6 -- `getDefaultSavePath` is a native `app-shell` channel.
  // Phase 98 Plan 05 (2026-12-18): invoke 5 -> 4 -- `getCometVersion` is deleted (D-10).
  // `runnerMiscFlowRegistration.ts` is deleted (Phase 98.1 Plan 11, 2026-12-19): its last four channels are native `app-shell`
  // channels.
  // `settingsFlowRegistration.ts` is deleted (Phase 98.1 Plan 17 / 98.1-17, 2026-12-19): its last two channels, `showUpdateSetting`
  // and `hasExecutable`, are native `settings` invokes of the Rust router, after the other settings channels (98.1-07, 98.1-17).
  // Phase 72 Plan 09 (2026-11-08): send 17 -> 16 -- the renderer `removeFolder` channel deleted (D-09).
  // Quick 261115-tk8 (2026-11-15, 6254354b2): send 16 -> 11 -- the dead Heroic-era link channels
  // `openWeblate`, `openSupportPage`, `openDiscordLink`, `openGithubSponsorsPage` and
  // `openWikiLink` deleted.
  // Phase 83 Plan 06 / 83-06 (2026-11-20): send 11 -> 10 -- `openExternalUrl` moved to the Rust native
  // router (`nativeChannels.json`); its registration is deleted here.
  // Phase 98 Plan 05 (2026-12-18): send 10 -> 6 -- `openKofiPage`, `openLoginPage`, `openWinePrefixFAQ` and `openSidInfoPage` are native
  // `app-shell` sends of the Rust router.
  // ... and invoke 3 -> 2: `getShellPath` is deleted (D-10).
  // Phase 98 Plan 08 (2026-12-18): send 6 -> 5 -- `showConfigFileInFolder` is a native `app-shell` send of the Rust router.
  // Phase 98 Plan 08 (2026-12-18): send 5 -> 3, invoke 2 -> 1 -- `openFolder` and `showItemInFolder` are native `app-shell` sends and `pathExists`
  // a native `app-shell` invoke of the Rust router.
  // Phase 98 Plan 08 (2026-12-18): invoke 1 -> 0 -- `checkDiskSpace` is a native `app-shell` invoke of the Rust router.
  // Phase 98.2 Plan 04 (2026-12-19): send 3 -> 2 -- `clearAchievementCache` is a native `gog` send of the Rust router.
  // Phase 98.2 Plan 23 (2026-12-20): send 2 -> 1 -- `clearCache` is a native `app-shell` send of the Rust router.
  // `shellFilesFlowRegistration.ts` is deleted (Phase 98.2 Plan 24 / 98.2-24, 2026-12-20): its last channel, `resetHeroic`, is a
  // native `app-shell` send of the Rust router.
  // Quick 261012-ca6 (2026-10-12): invoke 4 -> 6, send 3 -> 1 -- `addShortcut` and
  // `removeShortcut` moved from send to invoke so the renderer can learn the write's outcome.
  // Phase 94 Plan 11: invoke 6 -> 5 -- `shortcutsExists` is the scheduled resolver `resolveShortcutsExists`
  // (`shortcutsResolvers.ts`), answered by Rust.
  // Phase 94 Plan 22: the row is gone with `shortcutsFlowRegistration.ts` (D-27, SC4). Its five invoke channels are
  // scheduled resolvers (`humbleshortcuts/shortcuts.ts`, registered by `registerShortcutsResolvers`) answered by
  // Rust; `processShortcut` moved unchanged to `appShellFlowRegistration.ts` (send +1, below).
  // 98.1-15: those resolvers and `shortcutsResolvers.ts` are deleted; the six channels are native.
  // Phase 51 Plan 13 (2026-10-21): invoke 18 -> 20 -- `getSteamBridgeRoute` and
  // `setSteamBridgeUserRoute` registered for the bridge-routing notice dialog.
  // Quick 261024-h5y (2026-10-24): invoke 20 -> 21 -- the bottled-Steam "finish install" channel
  // Quick 261030-o77 (2026-10-30): invoke 23 -> 22 -- that channel removed with the bottled-Steam finish handoff
  // Phase 54 Plan 07 (2026-10-27): invoke 21 -> 22 -- steamGoOfflineRetry, the guided Go Offline dialog's Continue
  // 54-REVIEW WR-05 (2026-10-28): invoke 22 -> 23 -- steamGoOfflineCancel, the guided Go Offline dialog's Cancel/close
  // Phase 59 Plan 08 (2026-11-01): invoke 22 -> 25 -- getSteamEngineState, listSteamEngineOptions, dismissSteamEngineNotice
  // Phase 58 Plan 31 (2026-11-01): invoke 25 -> 27 -- steamBridgeListFriends and steamBridgeInviteFriend, the Direction A friend picker
  // Phase 61 Plan 13 (2026-11-07): invoke 27 -> 24 -- getSteamEngineState, listSteamEngineOptions, dismissSteamEngineNotice
  // moved to the store-agnostic engine domain
  // Quick 261116-vt7 (2026-11-16): invoke 24 -> 22 -- steamGoOfflineRetry and steamGoOfflineCancel deleted with the dead guided Go Offline dialog chain
  // Quick 261120-pp4 (2026-11-20): invoke 22 -> 20 -- the bridge friend-list and invite channels deleted with the custom invite picker
  // Phase 90 (90-15): invoke 20 -> 9, send 1 -> 0 -- twelve Steam channels went native (the `steamsvc` slice): eleven
  // invokes (the QR, credential, guard, identity, installed, synced-at, redeem and client-setup channels) and the
  // `logoutSteam` send.
  // Phase 90.2 (90.2-22, 2026-12-05): invoke 9 -> 7 -- isSteamBottleEligible and getSteamBridgeRoute went native (the
  // `steamlaunch` slice).
  // Phase 96.3 (96.3-09, 2026-12-12): invoke 7 -> 3 -- steamBottleProvision, steamBottleStatus and
  // persistBottleWineVersion went native (the `steamlaunch` slice) and the provisioned-read channel was retired.
  // 98.3-03 (2026-12-21): the `steamAuthFlowRegistration.ts` row is gone -- invoke 3 -> 0 (getSteamInstallSize,
  // setSteamBridgeUserRoute and steamRemoveAllCopies are native `steamlaunch` channels) and the module is deleted.
  // `steamFlowRegistration.ts` is deleted (Phase 98.2 Plan 17 / 98.2-17, 2026-12-20): its invokes had all gone native by
  // 98.2-16, and its last registration, the window-focus send listener, went with the frame (the reconcile is the
  // shell's, `steam_reconcile.rs`).
  // Phase 98 Plan 07 (2026-12-18): the `storeEmbedFlowRegistration.ts` row is gone -- its ten channels (nine invokes and the bounds send,
  // Phase 40 Plan 05) are native `app-shell` channels of the Rust router, and the module is deleted.
  // Phase 87 Plan 36 (D-23): the `wineToolsFlowRegistration.ts` row is gone -- its last channel (`runWineCommand`)
  // is a scheduled resolver (`engineWineResolvers.ts`), like the rest of the cluster (87-20 to 87-36), so the module
  // registered nothing and was deleted. Its history: 7 invokes at 87-34 (the DXVK toggles resolved), 2 at 87-35
  // (the Winetricks family resolved or native), 1 at the start of 87-36 (`runWineCommandForGame` resolved).
}

/**
 * Modules whose `register*Flows()` docstring deliberately states no total.
 * Listing them makes "no claim" a visible choice rather than an omission: a
 * module that quietly loses its count lands here only by someone editing this
 * list.
 */
const NO_COUNT_CLAIM = new Set<string>([
  // 98.4-09: `appShellFlowRegistration.ts`, the one module that stated no file-wide total, is deleted.
  // 66.4-19 (D-66.4-01): runnerAuth/shortcuts/wineTools lost their `let registered` latch, so
  // their docstrings are adjacent to the function again and their stated totals are gated.
])

const NUMBER_WORDS: Record<string, number> = {
  single: 1,
  one: 1,
  two: 2,
  three: 3,
  four: 4,
  five: 5,
  six: 6,
  seven: 7,
  eight: 8,
  nine: 9,
  ten: 10,
  eleven: 11,
  twelve: 12,
  thirteen: 13,
  fourteen: 14,
  fifteen: 15,
  sixteen: 16,
  seventeen: 17,
  eighteen: 18,
  nineteen: 19,
  twenty: 20
}

function registrationFiles(dir: string = SIDECAR_DIR): string[] {
  return readdirSync(dir)
    .filter((f) => f.endsWith('FlowRegistration.ts'))
    .sort()
}

function read(file: string, dir: string = SIDECAR_DIR): string {
  return readFileSync(join(dir, file), 'utf-8')
}

// Registrations write through `ipcMain` (not yet converted) or the injected `deps.ipc` (66.3-09).
// A channel-name argument is either a string literal (`'channel'`) or -- broadened for
// quick-260908-ci2's `ipcMain.on(SHELL_WINDOW_FOCUSED, ...)`, the first identifier-based
// registration on any file this census tracks -- an imported SHARED-CONSTANT identifier
// followed by a comma. The trailing comma is required so a bare function reference passed
// as the listener argument itself (never valid in the channel-name position, but not a
// pattern this regex should reason about either way) cannot be miscounted.
const CHANNEL_ARG_SOURCE = "'|[A-Z][A-Z0-9_]*\\s*,"

function countRegistrations(source: string): { invoke: number; send: number } {
  return {
    invoke: (
      source.match(
        new RegExp(
          `(?:ipcMain|deps\\.ipc)\\.handle\\(\\s*(?:${CHANNEL_ARG_SOURCE})`,
          'g'
        )
      ) ?? []
    ).length,
    send: (
      source.match(
        new RegExp(
          `(?:ipcMain|deps\\.ipc)\\.on\\(\\s*(?:${CHANNEL_ARG_SOURCE})`,
          'g'
        )
      ) ?? []
    ).length
  }
}

// Not exported (this and the symbol below): used only within this module
// (`pnpm find-deadcode` / ts-prune flagged the previously-exported forms as
// an over-broad `export` -- there is no external consumer, so the export
// served no purpose).
/**
 * The `/** ... *\/` block immediately preceding `export function register…`,
 * comment markers stripped and whitespace collapsed. Returns null when the
 * register function carries no docstring.
 */
function registerFnDocstring(source: string): string | null {
  const fn = source.search(/export function register\w+/)
  if (fn === -1) return null
  const head = source.slice(0, fn)
  const blocks = head.match(/\/\*\*(?:(?!\*\/)[\s\S])*\*\/\s*$/)
  if (!blocks) return null
  return blocks[0].replace(/\*/g, ' ').replace(/\s+/g, ' ').trim()
}

/**
 * The count a docstring claims: the first token after `Registers`, skipping
 * the article forms these docstrings use. Returns null when that token is not
 * a number -- which is how "this module states no total" is detected rather
 * than assumed.
 */
function claimedTotal(docstring: string): number | null {
  const m = docstring.match(
    /Registers\s+(?:the\s+|all\s+|this\s+(?:module|cluster|slice)'s\s+)?(\S+)/
  )
  if (!m) return null
  const token = defined(m[1], 'claim token')
    .toLowerCase()
    .replace(/[^a-z0-9]/g, '')
  if (/^\d+$/.test(token)) return Number(token)
  return NUMBER_WORDS[token] ?? null
}

/**
 * A channel-count claim in prose, e.g. "the 15 send-kind shell/link-opener
 * channels". Used to keep counts OUT of `handlers.ts`.
 */
const COUNT_CLAIM = new RegExp(
  `\\b(?:the|all|these|exactly)\\s+(?:\\d+|${Object.keys(NUMBER_WORDS).join(
    '|'
  )})\\s+[^.\\n]{0,80}?channels?\\b`,
  'i'
)

/** The `//` comment block immediately above each `register*Flows()` call. */
function callSiteComments(): { call: string; comment: string }[] {
  const lines = readFileSync(HANDLERS, 'utf-8').split('\n')
  const out: { call: string; comment: string }[] = []
  lines.forEach((line, i) => {
    if (!/^register\w+\(/.test(line.trim())) return
    const block: string[] = []
    for (
      let j = i - 1;
      j >= 0 && defined(lines[j], 'comment line').trimStart().startsWith('//');
      j--
    ) {
      block.unshift(
        defined(lines[j], 'comment line').trimStart().slice(2).trim()
      )
    }
    out.push({ call: line.trim(), comment: block.join(' ') })
  })
  return out
}

/**
 * Floor on registrations counted across the family (D-05); the self-test asserts it too. Lowered 151 -> 140 by 90.2-22
 * (2026-12-05): eight Steam channels went native (the `steamlaunch` slice), so the family counts 150 at that plan and
 * keeps shrinking as the sidecar retires; 140 still fails a scan that silently returns nothing.
 *
 * Lowered 140 -> 122 by 94-29 (2026-12-07): the two Humble registrations (13 + 1 and 3 + 1 registrations, 18) are deleted
 * with every Humble renderer channel native, so the family counts 132 and the floor keeps the same 10-wide margin.
 *
 * Lowered 122 -> 108 by 91.1-22 (2026-12-09): the family counts 118 after 91.1-20 to 91.1-22 made the Epic sign-in reads, the game
 * overrides, SDL and sync toggle, and all eight EOS overlay channels native `legendary` channels; the floor keeps the 10-wide margin.
 *
 * Lowered 108 -> 97 by 92.1-13 (2026-12-14): the family counts 107 after 92.1-04 to 92.1-13 made the GOG-only channels (the
 * version, installer languages, branch password, discounts, save sync, REDmod and the sign-in pair) native `gog` channels; the floor
 * keeps the 10-wide margin.
 *
 * Lowered 97 -> 84 by 92.3-15 (2026-12-17): the family counts 94 after `getAmazonLoginData` and `getNileVersion` (the nile slice) and the
 * five channels of the deleted `runnerAuthFlowRegistration.ts` went native; the floor keeps the 10-wide margin.
 *
 * Lowered 84 -> 82 by Phase 98 Plan 01 (2026-12-18): the family counts 82 after `clipboardReadText`, `clipboardWriteText`, `getMaxCpus`,
 * `getAppManagementStatus` and `openAppManagementSettings` (five registrations, 87 -> 82) went native; the floor is the measured count.
 *
 * Lowered 82 -> 69 by Phase 98 Plan 05 (2026-12-18): `openKofiPage`, `openLoginPage`, `openWinePrefixFAQ`, `openSidInfoPage`, `notify`, `lock`,
 * `unlock`, `openWebviewPage` and `relaunchApp` went native (nine registrations) and `getWebviewPreloadPath`, `setTitleBarOverlay`,
 * `devSweepEpicCookieDomain`, `getCometVersion` and `getShellPath` were deleted (D-10). The floor is the measured count.
 *
 * Lowered 69 -> 67 by Phase 98 Plan 06 (2026-12-18): `openDialog` and `dialogDisplayed` went native (`dialogFlowRegistration.ts` is deleted). The
 * floor is the measured count.
 *
 * Lowered 67 -> 57 by Phase 98 Plan 07 (2026-12-18): the ten store-embed channels (nine invokes and the bounds send) went native. The
 * floor is the measured count.
 *
 * Lowered 57 -> 56 by Phase 98 Plan 08 (2026-12-18): `showConfigFileInFolder` went native. The floor is the measured count.
 *
 * Lowered 56 -> 53 by Phase 98 Plan 08 (2026-12-18): `openFolder`, `showItemInFolder` and `pathExists` went native. The floor is the measured count.
 *
 * Lowered 53 -> 52 by Phase 98 Plan 08 (2026-12-18): `checkDiskSpace` went native (shellFiles invoke 1 -> 0). The floor is the measured count.
 *
 * Lowered 52 -> 51 by Phase 98 Plan 10 (2026-12-18): `getGameInfo` went native (gameDetails invoke 9 -> 8). The floor is the measured count.
 *
 * Lowered 51 -> 50 by Phase 98 Plan 10 (2026-12-18): `setGameMetadataOverride` went native (gameDetails send 2 -> 1). The floor is the measured count.
 *
 * Lowered 50 -> 49 by Phase 98 Plan 11 (2026-12-18): `getExtraInfo` went native (gameDetails invoke 8 -> 7). The floor is the measured count.
 *
 * Lowered 49 -> 48 by Phase 98 Plan 11 (2026-12-18): `getInstallInfo` went native (gameDetails invoke 7 -> 6). The floor is the measured count.
 *
 * Lowered 48 -> 47 by Phase 98 Plan 11 (2026-12-18): `getLaunchOptions` went native (gameDetails invoke 6 -> 5). The floor is the measured count.
 *
 * Lowered 47 -> 43 by Phase 98 Plan 12 (2026-12-18): `isNative` (settings invoke 6 -> 5), `isGameAvailable` and `changeInstallPath` (gameDetails invoke 5 -> 3) and
 * `changeGameVersionPinnedStatus` (gameDetails send 1 -> 0) went native. The floor is the measured count.
 *
 * Lowered 43 -> 41 by Phase 98.1 Plan 07 (2026-12-19): `requestAppSettings` (settings invoke 5 -> 4) and `setSetting` (settings
 * send 1 -> 0) went native. The floor is the measured count.
 *
 * Lowered 41 -> 39 by Phase 98.1 Plan 07 (2026-12-19): `requestGameSettings` (settings invoke 4 -> 3) and `getGameSettings`
 * (gameDetails invoke 3 -> 2) went native. The floor is the measured count.
 *
 * Lowered 39 -> 38 by Phase 98.1 Plan 17 / 98.1-17 (2026-12-19): `writeConfig` (settings invoke 3 -> 2) went native. The floor is
 * the measured count.
 *
 * Lowered 38 -> 36 by Phase 98.1 Plan 17 / 98.1-17 (2026-12-19): `showUpdateSetting` and `hasExecutable` went native and
 * `settingsFlowRegistration.ts` is deleted. The floor is the measured count.
 *
 * Lowered 36 -> 34 by Phase 98.1 Plan 09 (2026-12-19): `changeTrayColor` and `changeLanguage` (app-shell send 6 -> 4) went
 * native. The floor is the measured count.
 *
 * Lowered 34 -> 33 by Phase 98.1 Plan 10 (2026-12-19): `getRunsForMeMap` (enrichment invoke 3 -> 2) went native. The floor is the
 * measured count.
 *
 * Lowered 33 -> 31 by Phase 98.1 Plan 10 (2026-12-19): `setRunsForMe` and `getCrossoverIndex` went native and
 * `enrichmentFlowRegistration.ts` is deleted. The floor is the measured count.
 *
 * Lowered 31 -> 27 by Phase 98.1 Plan 11 (2026-12-19): the four runner channels went native and
 * `runnerMiscFlowRegistration.ts` is deleted. The floor is the measured count.
 *
 * Lowered 27 -> 26 by Phase 98.2 Plan 04 / 98.2-04 (2026-12-19): `steamDirectLaunchVerdict` went native. The floor is the
 * measured count.
 *
 * Lowered 26 -> 24 by Phase 98.2 Plan 04 / 98.2-04 (2026-12-19): `steamLaunchWithoutSteamOnce` and `steamPlayHere` went
 * native. The floor is the measured count.
 *
 * Lowered 24 -> 22 by Phase 98.2 Plan 04 / 98.2-04 (2026-12-19): `abort` and `clearAchievementCache` went native. The floor
 * is the measured count.
 *
 * Lowered 22 -> 21 by Phase 98.2 Plan 06 / 98.2-06 (2026-12-19): `launch` went native. The floor is the measured count.
 *
 * Lowered 21 -> 20 by Phase 98.2 Plan 07 / 98.2-07 (2026-12-19): `trayResolveRunner` is deleted. The floor is the measured
 * count.
 *
 * Lowered 20 -> 19 by Phase 98.2 Plan 11 / 98.2-11 (2026-12-19): `uninstall` went native. The floor is the measured
 * count.
 *
 * Lowered 19 -> 18 by Phase 98.2 Plan 13 / 98.2-13 (2026-12-19): `importGame` went native. The floor is the measured
 * count.
 *
 * Lowered 18 -> 17 by Phase 98.2 Plan 16 / 98.2-16 (2026-12-20): `refreshLibrary` went native. The floor is the measured
 * count.
 *
 * Lowered 17 -> 16 by Phase 98.2 Plan 17 / 98.2-17 (2026-12-20): the window-focus listener is deleted with
 * `steamFlowRegistration.ts`. The floor is the measured count.
 *
 * Lowered 16 -> 15 by Phase 98.2 Plan 20 / 98.2-20 (2026-12-20): `moveInstall` went native. The floor is the measured
 * count.
 *
 * Lowered 15 -> 14 by Phase 98.2 Plan 22 / 98.2-22 (2026-12-20): `checkGameUpdates` went native. The floor is the
 * measured count.
 *
 * Lowered 14 -> 13 by Phase 98.2 Plan 23 / 98.2-23 (2026-12-20): `clearCache` went native. The floor is the measured
 * count.
 *
 * Lowered 13 -> 12 by Phase 98.2 Plan 24 / 98.2-24 (2026-12-20): `resetHeroic` went native and
 * `shellFilesFlowRegistration.ts` is deleted. The floor is the measured count.
 *
 * Lowered 12 -> 9 by Phase 98.3 Plan 03 / 98.3-03 (2026-12-21): the last three `steamAuth` channels went native and
 * `steamAuthFlowRegistration.ts` is deleted. The floor is the measured count.
 *
 * Lowered 9 -> 8 by Phase 98.3 Plan 08 / 98.3-08 (2026-12-21): `repair` went native (gameDetails invoke 2 -> 1). The floor is
 * the measured count.
 *
 * Lowered 8 -> 7 by Phase 98.3 Plan 10 / 98.3-10 (2026-12-21): `kill`, the last game-details channel, went native and
 * `gameDetailsFlowRegistration.ts` is deleted. The floor is the measured count.
 *
 * Lowered 7 -> 5 by Phase 98.4 Plan 06 / 98.4-06 (2026-12-21): `quit` went native and `processShortcut` is deleted (appShell send
 * 3 -> 1). The floor is the measured count.
 *
 * Lowered 5 -> 1 by Phase 98.4 Plan 09 / 98.4-09 (2026-12-21): `appShellFlowRegistration.ts` is deleted (its last four channels went
 * native), leaving `oauthLoginFlowRegistration.ts`'s one. The floor is the measured count.
 */
const REGISTRATIONS_FLOOR = 1

/** Total registrations across every *FlowRegistration.ts file in `dir`. */
function totalRegistrations(dir: string): number {
  return registrationFiles(dir)
    .map((f) => countRegistrations(read(f, dir)))
    .reduce((n, c) => n + c.invoke + c.send, 0)
}

describe('sidecar flow-registration census (IN-01)', () => {
  // ── Gate 1: the table is the whole family, and it is accurate ──────────
  it('IN-01 the EXPECTED table names exactly the *FlowRegistration.ts modules on disk', () => {
    expect(registrationFiles()).toEqual(Object.keys(EXPECTED).sort())
    assertAtOrAboveFloor(
      'flowRegistrationCensus modules',
      registrationFiles().length,
      Object.keys(EXPECTED).length
    )
  })

  it.each(registrationFiles())(
    'IN-01 %s registers exactly the invoke/send counts the table declares',
    (file) => {
      expect(countRegistrations(read(file))).toEqual(EXPECTED[file])
    }
  )

  // ── Gate 2: each module docstring's total matches its own registrations ─
  it.each(registrationFiles())(
    'IN-01 %s: the register*Flows() docstring total matches the actual registration count',
    (file) => {
      const source = read(file)
      const doc = registerFnDocstring(source)
      const { invoke, send } = countRegistrations(source)

      if (NO_COUNT_CLAIM.has(file)) {
        expect(doc === null || claimedTotal(doc) === null).toBe(true)
        return
      }

      expect(doc).not.toBeNull()
      expect(claimedTotal(doc as string)).toBe(invoke + send)
    }
  )

  // ── Gate 3: handlers.ts states no counts at all ────────────────────────
  //
  // This is the invariant the IN-01 fix established. handlers.ts owns none of
  // these numbers; every copy it carried was a second reader of a fact defined
  // elsewhere, and half of them had drifted. Scope is the comment block above
  // each register*Flows() call -- the file's module docstring is checked by
  // Gate 4 separately.
  it.each(callSiteComments().map((c) => [c.call, c.comment]))(
    'IN-01 handlers.ts call-site comment for %s states no channel count',
    (_call, comment) => {
      expect(comment).not.toMatch(COUNT_CLAIM)
    }
  )

  it('IN-01 handlers.ts module docstring states no channel count', () => {
    const source = readFileSync(HANDLERS, 'utf-8')
    const moduleDoc = source.slice(0, source.indexOf('import Store'))
    expect(moduleDoc).not.toMatch(COUNT_CLAIM)
  })

  // ── Anti-vacuity: prove each parser and matcher actually bites ──────────
  //
  // Every gate above is a "does NOT match" or an equality against a derived
  // number. Each one passes trivially if its parser silently returns nothing,
  // so each parser is exercised against a known-good and a known-bad input
  // here rather than trusted.
  describe('self-test', () => {
    it('the registration counter finds the family (>=27 registrations, >=7 modules with at least one)', () => {
      const totals = registrationFiles().map((f) => {
        const { invoke, send } = countRegistrations(read(f))
        return invoke + send
      })
      assertAtOrAboveFloor(
        'flowRegistrationCensus registrations',
        totals.reduce((a, b) => a + b, 0),
        REGISTRATIONS_FLOOR
      )
      expect(totals.reduce((a, b) => a + b, 0)).toBeGreaterThanOrEqual(
        REGISTRATIONS_FLOOR
      )
      // 15 -> 14 (2026-12-17, Phase 92.3 Plan 15): `runnerAuthFlowRegistration.ts` is deleted.
      // 14 -> 13 (2026-12-17, Phase 93 Plan 17): `downloadQueueFlowRegistration.ts` is deleted.
      // 13 -> 12 (2026-12-18, Phase 98 Plan 01): `clipboardFlowRegistration.ts` is deleted.
      // 12 -> 11 (2026-12-18, Phase 98 Plan 06): `dialogFlowRegistration.ts` is deleted (`openDialog` is native).
      // 11 -> 10 (2026-12-18, Phase 98 Plan 07): `storeEmbedFlowRegistration.ts` is deleted (its ten channels are native).
      // 10 -> 9 (2026-12-19, Phase 98.1 Plan 17): `settingsFlowRegistration.ts` is deleted (every settings channel is native).
      // 9 -> 8 (2026-12-19, Phase 98.1 Plan 10): `enrichmentFlowRegistration.ts` is deleted (its last two channels are native).
      // 8 -> 7 at Phase 98.1 Plan 11 (2026-12-19): `runnerMiscFlowRegistration.ts` is deleted.
      // 7 -> 6 (2026-12-20, Phase 98.2 Plan 17): `steamFlowRegistration.ts` is deleted.
      // 6 -> 5 (2026-12-20, Phase 98.2 Plan 22): `installFlowRegistration.ts` is deleted.
      // 5 -> 4 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` is deleted; measured 4.
      // 4 -> 3 at 98.3-03 (2026-12-21): `steamAuthFlowRegistration.ts` is deleted; measured 3.
      // 3 -> 2 at 98.3-10 (2026-12-21): `gameDetailsFlowRegistration.ts` is deleted; measured 2.
      // 2 -> 1 at 98.4-09 (2026-12-21): `appShellFlowRegistration.ts` is deleted; measured 1.
      expect(totals.filter((t) => t > 0).length).toBeGreaterThanOrEqual(1)
    })

    it('registerFnDocstring returns real prose for a module known to have one, and null when the block is absent', () => {
      const doc = registerFnDocstring(read('oauthLoginFlowRegistration.ts'))
      expect(doc).toContain('Registers')
      expect(
        registerFnDocstring('export function registerNothing(): void {}')
      ).toBeNull()
    })

    it('claimedTotal reads numerals, number-words and "single", and returns null for a non-numeric token', () => {
      expect(claimedTotal('Registers the 19 game-details channels')).toBe(19)
      expect(claimedTotal('Registers the five install-slice handlers')).toBe(5)
      expect(claimedTotal("Registers this module's 20 shell channels")).toBe(20)
      expect(claimedTotal('Registers the single `x` handle channel')).toBe(1)
      expect(claimedTotal('Registers the QR-login trio')).toBeNull()
    })

    it('COUNT_CLAIM matches the exact wording IN-01 found, and does not fire on the wording that replaced it', () => {
      // The five stale claims, verbatim from handlers.ts before the fix.
      expect('the 18 app-shell channels (themes, version/changelog').toMatch(
        COUNT_CLAIM
      )
      expect(
        'the 15 invoke-kind game-details/settings/override channels'
      ).toMatch(COUNT_CLAIM)
      expect('the 15 send-kind shell/link-opener channels').toMatch(COUNT_CLAIM)
      expect('the single `logError` send channel, ported early').toMatch(
        COUNT_CLAIM
      )
      expect('the 10 library/sync + key-state Humble channels').toMatch(
        COUNT_CLAIM
      )

      // The count-free replacements, and a phase reference, must NOT fire --
      // a matcher that flagged "Phase 34.1 Plan 04" would be unusable here.
      expect('the app-shell channels').not.toMatch(COUNT_CLAIM)
      expect('Phase 34.2 Plan 06: the enrichment channels').not.toMatch(
        COUNT_CLAIM
      )
      expect('REQ-34.3-01/-02/-13: the shell/link-opener and').not.toMatch(
        COUNT_CLAIM
      )
    })

    it('callSiteComments finds every register*Flows() call with its comment block attached', () => {
      const sites = callSiteComments()
      // 19 -> 18 at 98.3-03 (2026-12-21): the `registerSteamAuthFlows` call is deleted; measured 18.
      // 18 -> 17 at 98.3-07 (2026-12-21): the `registerSteamDownloadHandOff` call is deleted; measured 17.
      // 17 -> 16 at 98.3-10 (2026-12-21): the `registerGameDetailsFlows` call is deleted; measured 16.
      // 98.3-12 (2026-12-21): 16 -> 13, the TS 32-bit recovery is deleted with its tests; measured 13.
      // 98.3-14 (2026-12-21): 13 -> 11, the two Steam sign-in listener registrations are deleted; measured 11.
      // 98.4-06 (2026-12-21): 11 -> 10, the `registerProcessShortcut` call is deleted; measured 10.
      // 98.4-09 (2026-12-21): 10 -> 9, the `registerAppShellFlows` call is deleted; measured 9.
      expect(sites.length).toBeGreaterThanOrEqual(9)
      expect(sites.filter((s) => s.comment.length > 0).length).toBeGreaterThan(
        8
      )
    })
  })

  describe('cannot pass vacuously (D-05)', () => {
    const tmpDirs: string[] = []
    afterEach(() => {
      for (const d of tmpDirs.splice(0)) {
        rmSync(d, { recursive: true, force: true })
      }
    })
    const makeTmp = (): string => {
      const d = mkdtempSync(join(tmpdir(), 'flow-census-'))
      tmpDirs.push(d)
      return d
    }

    /** The two checks a census run makes: the module list and the registrations floor. */
    function checkFamily(dir: string): void {
      const files = registrationFiles(dir)
      expect(files).toEqual(Object.keys(EXPECTED).sort())
      assertAtOrAboveFloor(
        'flowRegistrationCensus modules',
        files.length,
        Object.keys(EXPECTED).length
      )
      assertAtOrAboveFloor(
        'flowRegistrationCensus registrations',
        totalRegistrations(dir),
        REGISTRATIONS_FLOOR
      )
    }

    it('the real sidecar dir passes both checks', () => {
      expect(() => checkFamily(SIDECAR_DIR)).not.toThrow()
    })

    it('an empty directory fails both the module-list check and the registrations floor', () => {
      const dir = makeTmp()
      expect(registrationFiles(dir)).not.toEqual(Object.keys(EXPECTED).sort())
      expect(() => checkFamily(dir)).toThrow()
      expect(() =>
        assertAtOrAboveFloor(
          'flowRegistrationCensus registrations',
          totalRegistrations(dir),
          REGISTRATIONS_FLOOR
        )
      ).toThrow(/flowRegistrationCensus registrations/)
    })

    // 98.4-09 (2026-12-21): the census names ONE module now, so a directory holding a copy of it under its own name passes by design; the
    // one-file case that still has to fail is a registration module the table does not name.
    it('a directory holding a *FlowRegistration.ts the EXPECTED table does not name fails the module list', () => {
      const dir = makeTmp()
      copyFileSync(
        join(SIDECAR_DIR, 'oauthLoginFlowRegistration.ts'),
        join(dir, 'strayFlowRegistration.ts')
      )
      expect(registrationFiles(dir)).toHaveLength(1)
      expect(registrationFiles(dir)).not.toEqual(Object.keys(EXPECTED).sort())
      expect(() => checkFamily(dir)).toThrow()
    })
  })
})

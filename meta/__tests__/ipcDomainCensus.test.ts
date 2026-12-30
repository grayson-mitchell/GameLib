/**
 * Census for the per-domain IPC channel declarations (Phase 62 Plan 11, D-09/D-10/D-11).
 *
 * `src/common/types/ipc/<domain>.ts` declares the channels, and `ipc/index.ts` assembles the
 * umbrella types as intersections of the per-domain parts. Nothing but this census stops a
 * channel drifting back into one file, or a part silently falling out of an intersection.
 *
 *   (b) UNIQUENESS: per umbrella kind, a channel is declared in exactly one domain file.
 *   (c) COMPLETENESS: every part interface is named in the matching index intersection.
 *   (d) OWNER-LESS TRIPWIRE: declared channels the native manifest does not own are an explicit,
 *       dated allowlist (push-only FrontendMessages, window controls, test stubs). A channel in
 *       nativeChannels.json is owned by the Rust native router (Phase 83), so it is excluded
 *       rather than listed.
 *   (e) NATIVE DECLARATIONS: native.ts declares exactly the manifest's channels (Async for
 *       invoke, Sync for send), and no manifest channel is declared in any other domain file.
 *
 * The letters date from when (a) paired each sidecar registration with its domain file; that half
 * went with the sidecar. Plain fs reads; no backend module is imported or executed.
 */
import { readFileSync } from 'fs'
import { join } from 'path'

import { assertAtOrAboveFloor } from '../testUtils/censusFloor'
import {
  IPC_DIR,
  KINDS,
  parseDomainFile,
  domainSources,
  nativeChannelNames,
  type DomainPart,
  type Kind
} from '../testUtils/ipcDomainParse'
import { defined } from './fixtures/indexed'

const UMBRELLA: Record<Kind, string> = {
  Sync: 'SyncIPCFunctions',
  Async: 'AsyncIPCFunctions',
  FrontendMessages: 'FrontendMessages'
}

// Phase 62 Plan 11 (2026-11-06): initial census, 65 channels. Key is `<Kind>:<channel>`, value is
// the domain file that declares it. A channel appears here exactly when the native manifest does
// not own it. Giving one of these a native owner, or declaring a new owner-less channel, must
// change this table in the same commit.
const NO_REGISTRATION_OWNER: Record<string, string> = {
  'Sync:setZoomFactor': 'window',
  'Sync:createNewWindow': 'testStubs',
  'Sync:clearDMFinished': 'testStubs',
  'Sync:minimizeWindow': 'window',
  'Sync:maximizeWindow': 'window',
  'Sync:unmaximizeWindow': 'window',
  'Sync:closeWindow': 'window',
  'Sync:setFullscreen': 'window',
  'Async:updateAll': 'testStubs',
  'Async:isFullscreen': 'window',
  'Async:isFrameless': 'window',
  'Async:isMaximized': 'window',
  'Async:isMinimized': 'window',
  // Phase 87 Plan 34 (D-23): the three DXVK toggles are scheduled resolvers (`engineWineResolvers.ts`), not
  // `*FlowRegistration.ts` handles.
  // Phase 87 Plan 35 (D-23): the Winetricks apply and catalog reads are scheduled resolvers.
  // Phase 87 Plan 36 (D-23) listed `callTool` here as a scheduled resolver; it is a native channel since 98.1-14.
  // 98.1-15: the six shortcut channels left this list with the `shortcuts` IPC domain file: they are declared in
  // `ipc/native.ts` and answered by the Rust `shortcuts` slice (`shortcuts_native.rs`).
  'Async:gamepadAction': 'testStubs',
  'FrontendMessages:gameStatusUpdate': 'appShell',
  'FrontendMessages:wineVersionsUpdated': 'wineTools',
  'FrontendMessages:showDialog': 'appShell',
  'FrontendMessages:changedDMQueueInformation': 'downloadQueue',
  'FrontendMessages:maximized': 'appShell',
  'FrontendMessages:unmaximized': 'appShell',
  'FrontendMessages:fullscreen': 'appShell',
  'FrontendMessages:openScreen': 'humble',
  'FrontendMessages:launchGame': 'appShell',
  'FrontendMessages:installGame': 'appShell',
  'FrontendMessages:recentGamesChanged': 'appShell',
  'FrontendMessages:pushGameToLibrary': 'gog',
  'FrontendMessages:steamBottleSetupRequired': 'steam',
  'FrontendMessages:steamSetupDownloadProgress': 'steam',
  'FrontendMessages:steamBridgeSetupRequired': 'steam',
  'FrontendMessages:engineStateChanged': 'engine',
  'FrontendMessages:steamRequestNotice': 'steam',
  'FrontendMessages:steamAdoptionStatusChanged': 'steam',
  // Quick 261231-gjo: pushed by the Rust watch of Steam's own updates; no *FlowRegistration owns a push.
  'FrontendMessages:steamClientUpdates': 'steam',
  'FrontendMessages:settingWriteFailed': 'appShell',
  'FrontendMessages:readOnlyStoresNotice': 'appShell',
  // Phase 82 Plan 06: backend-pushed removal-refusal notice; no *FlowRegistration owns a push.
  'FrontendMessages:removalRefusedNotice': 'appShell',
  'FrontendMessages:steamBridgeRouteNotice': 'steam',
  'FrontendMessages:steamBottleLaunchWaiting': 'steam',
  'FrontendMessages:steamClientSetupRequired': 'steam',
  'FrontendMessages:steamMetadataSyncing': 'steam',
  'FrontendMessages:steamSyncStatus': 'steam',
  'FrontendMessages:progressOfWinetricks': 'wineTools',
  'FrontendMessages:progressOfWineManager': 'appShell',
  'FrontendMessages:installing-winetricks-component': 'wineTools',
  'FrontendMessages:winetricksQueueChanged': 'wineTools',
  'FrontendMessages:logFileUploaded': 'logger',
  'FrontendMessages:logFileUploadDeleted': 'logger',
  'FrontendMessages:progressUpdate': 'steam',
  'FrontendMessages:metadataChanged': 'appShell',
  'FrontendMessages:crossoverIndexChanged': 'appShell',
  'FrontendMessages:runsForMeChanged': 'appShell',
  'FrontendMessages:humbleAuthState': 'humble',
  'FrontendMessages:signInProbeOutcomes': 'appShell',
  'FrontendMessages:humbleKeysUpdated': 'humble',
  'FrontendMessages:humbleSyncProgress': 'humble',
  'FrontendMessages:humbleSyncStateChanged': 'humble',
  'FrontendMessages:message': 'appShell'
}

/** For each kind, channels declared in more than one domain file. */
function duplicateDeclarations(
  domains: Record<string, DomainPart[]>
): string[] {
  const seen = new Map<string, string[]>()
  for (const [domain, parts] of Object.entries(domains)) {
    for (const p of parts) {
      for (const key of p.keys) {
        const id = `${p.kind}:${key}`
        seen.set(id, [...(seen.get(id) ?? []), domain])
      }
    }
  }
  return [...seen].filter(([, d]) => d.length > 1).map(([id]) => id)
}

function parsedDomains(): Record<string, DomainPart[]> {
  return Object.fromEntries(
    Object.entries(domainSources()).map(([d, s]) => [d, parseDomainFile(s)])
  )
}

/**
 * Declared channels no native manifest owns, keyed `<Kind>:<channel>` -> domain file. A
 * manifest-owned channel is owned by Rust, not owner-less.
 */
function ownerlessChannels(
  domains: Record<string, DomainPart[]>,
  native: ReadonlySet<string>
): Record<string, string> {
  const computed: Record<string, string> = {}
  for (const [domain, parts] of Object.entries(domains)) {
    for (const p of parts) {
      for (const key of p.keys) {
        if (!native.has(key)) {
          computed[`${p.kind}:${key}`] = domain
        }
      }
    }
  }
  return computed
}

// Floors (D-05). Never lower: a parse miss must turn the census red, not shrink it. The scanned-files floor counted the
// sidecar's `*FlowRegistration.ts` files (22 at its highest) and was retired at 98.4-10, when the last one was deleted.

const DECLARATIONS_FLOOR = 284

/** Declared channels across every domain part, all kinds. */
function declarationTotal(domains: Record<string, DomainPart[]>): number {
  return Object.values(domains)
    .flat()
    .reduce((n, p) => n + p.keys.length, 0)
}

/**
 * The vacuous-scan guard shared by the real run and the negative cases below, so the negative
 * cases exercise the same code the census does.
 */
function checkCensusNotVacuous(scan: { total: number }): void {
  assertAtOrAboveFloor(
    'ipcDomainCensus declarations',
    scan.total,
    DECLARATIONS_FLOOR
  )
}

describe('ipc per-domain declarations (D-09/D-10/D-11)', () => {
  const domains = parsedDomains()

  it('(b) per umbrella kind, a channel is declared in exactly one domain file', () => {
    expect(duplicateDeclarations(domains)).toEqual([])
    // Non-vacuity: the two legitimately dual-kind channels exist and are counted per kind.
    const all = Object.values(domains).flat()
    expect(
      all.filter((p) => p.kind === 'Async' && p.keys.includes('refreshLibrary'))
    ).toHaveLength(1)
    expect(
      all.filter(
        (p) =>
          p.kind === 'FrontendMessages' && p.keys.includes('refreshLibrary')
      )
    ).toHaveLength(1)
  })

  it('(c) every part interface is named in the matching index intersection, and nothing else is', () => {
    const index = readFileSync(join(IPC_DIR, 'index.ts'), 'utf-8')
    let total = 0
    for (const kind of KINDS) {
      const m = new RegExp(
        `export type ${UMBRELLA[kind]} =\\s*([\\s\\S]*?)\\n\\n|export type ${UMBRELLA[kind]} =\\s*([\\s\\S]*)$`
      ).exec(index)
      const named = (m?.[1] ?? m?.[2] ?? '')
        .split('&')
        .map((s) => s.trim())
        .filter(Boolean)
      const actual = Object.values(domains)
        .flat()
        .filter((p) => p.kind === kind)
        .map((p) => p.name)
      expect([...named].sort()).toEqual([...actual].sort())
      total += Object.values(domains)
        .flat()
        .filter((p) => p.kind === kind)
        .reduce((n, p) => n + p.keys.length, 0)
    }
    // 60 Sync + 6 TestSync + 186 Async + 42 FrontendMessages, as at the Plan 11 split; +1 Async (EngineAsync) and +1 FrontendMessages
    // (EngineFrontendMessages) in Phase 61 Plan 13.
    // Phase 72 Plan 09 (2026-11-08): -1 Sync (`removeFolder` deleted from shellFilesSyncArgs, D-09).
    // Phase 68 Plan 06: +1 FrontendMessages (readOnlyStoresNotice); owner-less allowlist 65 -> 66.
    // Phase 74 Plan 11: +1 Async (getSteamUpdateInfo in install.ts).
    // Quick 261122-rgi: +1 Async (getSteamOptInDlc in install.ts).
    // Quick 261116-vt7: -3 (steamGoOfflineRetry, steamGoOfflineCancel, FrontendMessages steamGoOfflineRequired); owner-less allowlist 66 -> 65.
    // Quick 261115-tk8 (6254354b2): -6 (openWeblate, openSupportPage, openDiscordLink, openGithubSponsorsPage,
    // openWikiLink, openReleases).
    // Quick 261117-p38 (481168a3c): +2 (the Launch without Steam channels in ipc/steam.ts).
    // Quick 261117-q1t: -1 (steamLaunchWithoutSteam removed; Play honours a game setting).
    // Phase 47 Plan 08: +1 getItadSteamGids, -1 getStoreSearchStoreMap (net 0).
    // Phase 47 Plan 12: +2 (itad.getKeyStatus, itad.setApiKey).
    // Phase 81 Plan 07: +1 Async (steamLaunchWithoutSteamOnce, the one-shot launch from the refused-restart notice).
    // Phase 81 Plan 08: +1 Async (steamAdoptionStatus, the game page's pending-adoption read).
    // Phase 81 Plan 08 task 2: +2 Async (steamAdoptionRestartNow, steamAdoptionOpenSteam).
    // Phase 81 Plan 09: +1 FrontendMessages (steamAdoptionStatusChanged, the live adoption status push); owner-less allowlist 65 -> 66.
    // Quick 261120-pp4: -2 (the bridge friend-list and invite channels, deleted with the custom invite picker).
    // Phase 82 Plan 06: +1 FrontendMessages (removalRefusedNotice, the guard refusal toast); owner-less allowlist 66 -> 67.
    // Phase 82 Plan 10: -2 TestSync (setGogdlCommandStub, resetGogdlCommandStub, the gogdl e2e stub deleted, D-19); owner-less allowlist 67 -> 65.
    // Phase 82 Plan 15: -2 TestSync (setLegendaryCommandStub, resetLegendaryCommandStub, the legendary e2e stub deleted, D-19); owner-less allowlist 65 -> 63.
    // Phase 82 Plan 15: -2 TestSync (setNileCommandStub, resetNileCommandStub, the nile e2e stub deleted, D-19); owner-less allowlist 63 -> 61.
    // That removed the last TestSync channel, so the TestSync kind left the census.
    // Phase 87 Plan 34 (D-23): +3 Async (toggleDXVK, toggleDXVKNVAPI, toggleVKD3D, now scheduled resolvers); owner-less allowlist 61 -> 64.
    // Phase 83 Plan 03 (2026-11-20): getHeroicVersion moved from appShell.ts to native.ts (NativeAsync), net 0.
    // Phase 84 Plan 06 (2026-11-21): getUploadedLogFiles and deleteUploadedLogFile moved from logger.ts (LoggerAsync, deleted) to native.ts (NativeAsync), net 0.
    // Phase 85 Plan 16 (2026-11-22): +1 NativeAsync (sidecar:store-fetch, now a native channel; it had no typed declaration before, only its sidecarInternal zod key, which is the renamed store:ts-fetch).
    // Phase 85 Plan 17 (2026-11-22): +1 NativeSync (storeSet, now a native channel; it had no typed declaration before, only its sidecarInternal zod key, which is the renamed store:ts-set).
    // Phase 85 Plan 17: +3 more (sidecar:store-set-checked NativeAsync, storeDelete and storeNew NativeSync), the same way.
    // Debug play-here-other-device (2026-11-30): +1 Async (steamPlayHere, "Play here" on the Playing-on-another-device dialog).
    // Phase 90.2 Plan 22 (2026-12-05): steamAdoptionStatus moved from steam.ts (SteamAsync) to native.ts (NativeAsync),
    // net 0.
    // Phase 90.2 Plan 22: steamAdoptionRestartNow and steamAdoptionOpenSteam (steam.ts) and isSteamBottleEligible and
    // getSteamBridgeRoute (steamAuth.ts) moved to native.ts (NativeAsync), net 0.
    // Phase 90.2 Plan 22: listSteamLibraryTargets, getSteamInstallAppTargets and getSteamDeleteRoute (install.ts) moved
    // to native.ts (NativeAsync), net 0.
    // Phase 94 Plan 29 (2026-12-07): the 17 Humble renderer channels (humble.ts HumbleSync/HumbleAsync and humbleLogin.ts
    // HumbleLoginSync/HumbleLoginAsync, 18 declarations with the dev-only humbleRunValidation) moved to native.ts as 17
    // (NativeAsync 15, NativeSync 2) and humbleRunValidation was deleted (D-28), net -1.
    // Phase 96.3 Plan 09 (2026-12-12): steamBottleProvision, steamBottleStatus and persistBottleWineVersion (steamAuth.ts)
    // moved to native.ts (NativeAsync), net 0; isSteamBottleProvisioned (steamAuth.ts) was retired, net -1.
    // Phase 98 Plan 01 (2026-12-18): clipboardReadText and clipboardWriteText (clipboard.ts, deleted), getMaxCpus (settings.ts),
    // getAppManagementStatus and openAppManagementSettings (appShell.ts) moved to native.ts (NativeAsync 3, NativeSync 2), net 0.
    // Phase 98 Plan 05 (2026-12-18, D-10): `getWebviewPreloadPath` (appShell.ts), `setTitleBarOverlay` (appShell.ts), `getShellPath` (shellFiles.ts) and
    // `getCometVersion` (runnerMisc.ts) are deleted outright (no caller), net -4: 294 -> 290.
    // Phase 98.2 Plan 04 / 98.2-04 (2026-12-19): steamDirectLaunchVerdict (steam.ts) moved to native.ts (NativeAsync), net 0.
    // Phase 98.2 Plan 04: steamLaunchWithoutSteamOnce and steamPlayHere (steam.ts) moved to native.ts too, net 0.
    // Phase 98.2 Plan 04: abort (appShell.ts) and clearAchievementCache (shellFiles.ts) moved to native.ts, net 0.
    // Phase 98.2 Plan 06 / 98.2-06 (2026-12-19): launch (steam.ts) moved to native.ts, net 0.
    // Phase 98.2 Plan 16 / 98.2-16 (2026-12-20): refreshLibrary (steam.ts, the last SteamAsync member; the part is deleted)
    // moved to native.ts, net 0.
    // Phase 98.2 Plan 20 / 98.2-20 (2026-12-20): moveInstall (install.ts) moved to native.ts, net 0.
    // Phase 98.2 Plan 22 / 98.2-22 (2026-12-20): checkGameUpdates (install.ts, the last InstallAsync member; the part is
    // deleted) moved to native.ts, net 0.
    // Phase 98.2 Plan 24 / 98.2-24 (2026-12-20): resetHeroic (shellFiles.ts, the last ShellFilesSync member; the file is
    // deleted) moved to native.ts, net 0.

    // Quick 261220-gt0 (2026-12-20): +1 NativeAsync (getInstallFolderSize, a new native `app-shell` channel).
    // Phase 98.3 Plan 03 / 98.3-03 (2026-12-21): getSteamInstallSize, setSteamBridgeUserRoute and steamRemoveAllCopies
    // (steamAuth.ts, its last three members; the file is deleted) moved to native.ts (NativeAsync), net 0.
    // Phase 98.4 Plan 06 / 98.4-06 (2026-12-21): `quit` (appShell.ts) moved to native.ts (NativeSend), net 0; `processShortcut` is
    // deleted, net -1.
    // debug/epic-at-boot (2026-12-24): isLoggedIn and getEpicGamesStatus (NativeAsync) are deleted outright (no caller), net -2:
    // 290 -> 288. The floor below stays: 288 clears it.
    // quick 261229-c3e (2026-12-29): the two link channels of Epic's code form deleted with it, net -2: 286.
    // quick 261230-l01 (2026-12-30): +1 NativeAsync (getInterruptedMoves, a new native `app-shell` channel): 287.
    // quick 261230-l01 (2026-12-30): +1 NativeAsync (deleteMoveLeftover, a new native `app-shell` channel): 288.
    // quick 261230-l5r (2026-12-30): +1 NativeAsync (getSteamInstallCopies, the Steam installs of a title): 289.
    // quick 261231-gjo (2026-12-31): +1 FrontendMessages (steamClientUpdates): 290.
    expect(total).toBe(290)
    // Floor (Phase 67): originally measured - 6. Re-measured at 290 after quick 261115-tk8's deliberate
    // six-channel deletion and quick 261117-p38's two added channels (288 + 2), so the floor moves
    // 290 -> 284 and the parse-miss margin stays the same 6.
    // A parse miss in either declaration form (interface or const-args) turns this red instead of
    // silently shrinking the census.
    checkCensusNotVacuous({ total })
    expect(total).toBeGreaterThanOrEqual(DECLARATIONS_FLOOR)
  })

  it('(d) the owner-less channel allowlist equals the computed set', () => {
    const computed = ownerlessChannels(domains, nativeChannelNames())
    expect(computed).toEqual(NO_REGISTRATION_OWNER)
    // Phase 87 Plan 35 (D-23): +3 Async (winetricksApply, winetricksAvailable, winetricksInstalled, now scheduled
    // resolvers); owner-less allowlist 64 -> 67. winetricksQueueState and winetricksCancelRemaining became native channels.
    // Phase 87 Plan 36 (D-23): +3 Async (runWineCommandForGame, runWineCommand, callTool, now scheduled resolvers); 67 -> 70.
    // Phase 87 Plan 52 (D-23): +1 Async (getEngineState, now a scheduled resolver); 70 -> 71.
    // Phase 94 Plan 11 (86 D-24): +1 Async (shortcutsExists, now a scheduled resolver); 71 -> 72.
    // Phase 94 Plan 22 (86 D-24): +5 Async (addShortcut, removeShortcut, addToSteam, removeFromSteam, isAddedToSteam, now
    // scheduled resolvers); 72 -> 77.
    // Phase 92.3 Plan 14: 77 -> 76, `getSignInProbeOutcomes` is a native `signin` channel (the manifest owns it), net 0 in the declarations.
    // Phase 98 Plan 09 (2026-12-18): 76 -> 72. `connectivity-changed` (Sync), `set-connectivity-online` (Sync) and `get-connectivity-status` (Async) are native
    // `app-shell` channels (the manifest owns them), so the computed table drops them (-3). The `FrontendMessages` `connectivity-changed` push entry drops out
    // with them (-1): the computed set excludes every manifest name, whichever direction declares it. The plan expected 73 (it kept the push entry in the table).
    // Phase 98.1 Plan 12 (2026-12-19): 72 -> 66. The three DXVK toggles and the three Winetricks channels are native `wine` channels.
    // Phase 98.1 Plan 13 (2026-12-19): 66 -> 65. `getEngineState` is a native `engine` channel. 65 -> 63 at the same plan:
    // `runWineCommand` and `runWineCommandForGame` are native `wine` channels.
    // Phase 98.1 Plan 14 (2026-12-19): 63 -> 62. `callTool` is a native `wine` channel.
    // Phase 98.1 Plan 15 (2026-12-19): 62 -> 56. The six shortcut channels are native on the `shortcuts` slice.
    // Quick 261231-gjo (2026-12-31): 56 -> 57, the `steamClientUpdates` push.
    expect(Object.keys(NO_REGISTRATION_OWNER)).toHaveLength(57)
  })

  it('(d) near-miss: a manifest-owned channel leaves the computed owner-less set', () => {
    const fakeDomains: Record<string, DomainPart[]> = {
      fake: [
        { kind: 'Async', name: 'FakeAsync', keys: ['nativeOwned', 'orphan'] }
      ]
    }
    const none = ownerlessChannels(fakeDomains, new Set())
    expect(none).toEqual({
      'Async:nativeOwned': 'fake',
      'Async:orphan': 'fake'
    })
    const withNative = ownerlessChannels(fakeDomains, new Set(['nativeOwned']))
    expect(withNative).toEqual({ 'Async:orphan': 'fake' })
  })

  it('(e) native.ts declares exactly the manifest channels by kind, and no other domain file declares one', () => {
    const manifest = JSON.parse(
      readFileSync(join(IPC_DIR, 'nativeChannels.json'), 'utf-8')
    ) as { channels: Record<string, { kind: 'invoke' | 'send' }> }
    const byKind = (kind: 'invoke' | 'send') =>
      Object.entries(manifest.channels)
        .filter(([, spec]) => spec.kind === kind)
        .map(([name]) => name)
        .sort()
    const declared = (kind: Kind) =>
      (domains['native'] ?? [])
        .filter((p) => p.kind === kind)
        .flatMap((p) => p.keys)
        .sort()
    expect(Object.keys(domains)).toContain('native')
    expect(declared('Async')).toEqual(byKind('invoke'))
    expect(declared('Sync')).toEqual(byKind('send'))
    expect(declared('FrontendMessages')).toEqual([])
    // Non-vacuity: the manifest names at least one channel, so the equalities above bind.
    expect(Object.keys(manifest.channels).length).toBeGreaterThan(0)
    const native = nativeChannelNames()
    const elsewhere = Object.entries(domains)
      .filter(([domain]) => domain !== 'native')
      .flatMap(([domain, parts]) =>
        parts
          .filter((p) => p.kind === 'Async' || p.kind === 'Sync')
          .flatMap((p) => p.keys)
          .filter((k) => native.has(k))
          .map((k) => `${domain}:${k}`)
      )
    expect(elsewhere).toEqual([])
  })

  it('parseDomainFile reads the const-args conversion form', () => {
    const parts = parseDomainFile(
      "export const fooSyncArgs = {\n  bar: z.tuple([]),\n  'baz-q': z.tuple([])\n}\n"
    )
    expect(parts).toEqual([
      { name: 'FooSync', kind: 'Sync', keys: ['bar', 'baz-q'] }
    ])
    const sat = parseDomainFile(
      'export const fooAsyncArgs = {\n  a: z.tuple([])\n} satisfies ArgsMap\n'
    )
    expect(sat).toEqual([{ name: 'FooAsync', kind: 'Async', keys: ['a'] }])
  })

  it('near-miss: (b) fails for the same Async key declared in two domain files', () => {
    const a = parseDomainFile(
      "export interface AAsync {\n  'dup-key': () => void\n}\n"
    )
    const b = parseDomainFile(
      "export interface BAsync {\n  'dup-key': () => void\n}\n"
    )
    expect(duplicateDeclarations({ a, b })).toEqual(['Async:dup-key'])
    expect(duplicateDeclarations({ a })).toEqual([])
  })

  describe('cannot pass vacuously (D-05)', () => {
    it('the real tree clears the declarations floor', () => {
      expect(() =>
        checkCensusNotVacuous({ total: declarationTotal(domains) })
      ).not.toThrow()
    })

    it('fails on empty input: zero declarations', () => {
      expect(declarationTotal({})).toBe(0)
      expect(() =>
        checkCensusNotVacuous({ total: declarationTotal({}) })
      ).toThrow(/ipcDomainCensus declarations/)
    })

    it('fails on truncated input: all but the first domain dropped', () => {
      const [first] = Object.entries(domains)
      const truncated = Object.fromEntries([defined(first, 'first domain')])
      expect(() =>
        checkCensusNotVacuous({ total: declarationTotal(truncated) })
      ).toThrow(/ipcDomainCensus declarations/)
    })

    it('fails on truncated input: about two thirds of the declarations survive', () => {
      const keep = Math.floor((declarationTotal(domains) * 2) / 3)
      expect(keep).toBeLessThan(DECLARATIONS_FLOOR)
      expect(() => checkCensusNotVacuous({ total: keep })).toThrow(
        /ipcDomainCensus declarations/
      )
    })

    it('fails when one declaration short of the floor (the adjacent boundary)', () => {
      expect(() =>
        checkCensusNotVacuous({ total: DECLARATIONS_FLOOR - 1 })
      ).toThrow(/ipcDomainCensus declarations/)
      expect(() =>
        checkCensusNotVacuous({ total: DECLARATIONS_FLOOR })
      ).not.toThrow()
    })
  })
})

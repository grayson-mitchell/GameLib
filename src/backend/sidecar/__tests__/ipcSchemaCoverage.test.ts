/**
 * Every registered or declared IPC channel has a schema (Phase 67 D-15, D-20). No ceiling table,
 * no exemption list: the ratchet from plan 67-02 reached zero in plan 67-18, so adding a channel
 * without a schema now fails here.
 *
 * Two schema sources: `channelSchemas` (zod, the sidecar owner) and `nativeChannels.json` (the Rust
 * native router's manifest, Phase 83 D-07 -- the Rust args type is that owner's schema authority).
 * A channel covered by the manifest needs no zod entry; the manifest is read, not listed here.
 *
 * Registered set = the union of
 *   - runtime registries after `import('backend/sidecar/handlers')` (the outcomes pull handler is not registered any more:
 *     `getSignInProbeOutcomes` is a native channel since 92.3-14);
 *   - the static scan in `backend/testUtils/ipcRegistrationScan` of non-test `src/backend/**` for
 *     `ipcMain.handle/on/once`, `addHandler`, `addListener` (catches bootstrap-time registrations -- the online
 *     monitor -- which importing the handlers does not populate). `initOnlineMonitor()` is deliberately never called here: it pings
 *     sites and arms retries.
 */
import { createTestServices } from 'backend/testUtils/testServices'
import { createCaptureLog } from 'backend/testUtils/captureLog'
import { defined } from 'backend/testUtils/indexed'
import { join } from 'path'

import {
  domainSources,
  nativeChannelNames,
  parseDomainFile,
  type DomainPart
} from 'backend/testUtils/ipcDomainParse'
import { scanRegistrations } from 'backend/testUtils/ipcRegistrationScan'
import {
  channelSchemas,
  collidingPushSchemas,
  pushSchemaFor
} from 'common/types/ipc/channelSchemas'

type Bucket = 'invoke' | 'send' | 'push' | 'local'

const BACKEND_DIR = join(__dirname, '..', '..')

function declaredParts(): DomainPart[] {
  return Object.values(domainSources()).flatMap((s) => parseDomainFile(s))
}

async function registered(): Promise<{
  invoke: Set<string>
  send: Set<string>
  push: Set<string>
  local: Set<string>
  declared: Set<string>
}> {
  const { registerHandlers } = await import('backend/sidecar/handlers')
  const services = createTestServices()
  registerHandlers({
    log: createCaptureLog(),
    services
  })
  const scan = scanRegistrations(BACKEND_DIR)
  // Every registration writes into the test host's injected registry.
  const invoke = new Set([
    ...services.host.ipc.handlerMap().keys(),
    ...scan.invoke
  ])
  const send = new Set([
    ...services.host.ipc.listenerMap().keys(),
    ...scan.send
  ])
  const parts = declaredParts()
  const push = new Set(
    parts.filter((p) => p.kind === 'FrontendMessages').flatMap((p) => p.keys)
  )
  const declared = new Set(parts.flatMap((p) => p.keys))
  const allRegistered = new Set([...invoke, ...send])
  const local = new Set(
    parts
      .filter((p) => p.kind === 'Sync' || p.kind === 'Async')
      .flatMap((p) => p.keys)
      .filter((k) => !allRegistered.has(k))
  )
  return { invoke, send, push, local, declared }
}

function bucketOf(entry: (typeof channelSchemas)[string]): Bucket {
  if (entry.caller === 'local') return 'local'
  return entry.kind
}

/**
 * Names with no schema in `bucket`: neither a `channelSchemas` entry of that bucket nor a native
 * manifest channel. Shared by the real run and the near-miss below.
 */
function schemaMisses(
  names: Iterable<string>,
  bucket: Bucket,
  native: ReadonlySet<string>
): string[] {
  return [...names].filter((name) => {
    if (native.has(name)) return false
    const entry = bucket === 'push' ? pushSchemaFor(name) : channelSchemas[name]
    return !entry || bucketOf(entry) !== bucket
  })
}

describe('IPC schema coverage (D-15)', () => {
  it.each(['invoke', 'send', 'push', 'local'] as Bucket[])(
    'bucket %s: every channel has a schema in that bucket (no exemptions)',
    async (bucket) => {
      const reg = await registered()
      expect(schemaMisses(reg[bucket], bucket, nativeChannelNames())).toEqual(
        []
      )
    }
  )

  it('near-miss: a declared channel in neither schema source is reported; a manifest channel is not', () => {
    const unknown = 'definitelyNotAChannel'
    expect(schemaMisses([unknown], 'local', new Set())).toEqual([unknown])
    expect(schemaMisses([unknown], 'local', new Set([unknown]))).toEqual([])
    expect(nativeChannelNames().has('getHeroicVersion')).toBe(true)
  })

  it('every channelSchemas key is registered or declared', async () => {
    const reg = await registered()
    const known = new Set([
      ...reg.invoke,
      ...reg.send,
      ...reg.push,
      ...reg.declared
    ])
    expect(Object.keys(channelSchemas).filter((k) => !known.has(k))).toEqual([])
  })

  it('collidingPushSchemas holds only pushes that share a name with an inbound channel', () => {
    for (const [name, entry] of Object.entries(collidingPushSchemas)) {
      expect(entry.kind).toBe('push')
      expect(channelSchemas[name]).toBeDefined()
      expect(defined(channelSchemas[name], name).kind).not.toBe('push')
    }
    // 98-09 (2026-12-18): `connectivity-changed` leaves the list: its inbound send is a native channel now, so the push no longer shares a name
    // with an inbound sidecar channel and lives in `channelSchemas` as a plain push.
    // 98.2-16 (2026-12-20): `refreshLibrary` leaves it the same way (the invoke is native), so no push collides.
    expect(Object.keys(collidingPushSchemas).sort()).toEqual([])
  })

  it('shell and local entries are invoke or send, and kinds match registration', async () => {
    const reg = await registered()
    for (const [name, entry] of Object.entries(channelSchemas)) {
      // `caller` only describes who sends an inbound frame; a push (backend -> renderer) keeps
      // the default tag and is never parsed (D-12).
      if (entry.caller === 'shell' || entry.caller === 'local') {
        expect(['invoke', 'send']).toContain(entry.kind)
      }
      if (reg.invoke.has(name)) {
        // A name can also be a push (collidingPushSchemas), but never in this map.
        expect(entry.kind).toBe('invoke')
      }
    }
    for (const name of reg.send) {
      if (reg.invoke.has(name)) continue
      expect(channelSchemas[name]?.kind).toBe('send')
    }
  })

  it('no entry is tagged testOnly: the e2e-only channels are gone (D-19)', () => {
    for (const entry of Object.values(channelSchemas)) {
      expect(entry.testOnly).toBe(false)
    }
  })

  it('non-vacuity: the registered set is large enough that a scan miss goes red', async () => {
    const reg = await registered()
    // 90-15: the floor 150 -> 140; eleven Steam invokes went native (157 -> 146 registered), and the floor stays a
    // scan-miss alarm, not an exact count.
    // 90.2-22 (2026-12-05): the floor 140 -> 125; eight Steam invokes go native on the `steamlaunch` slice (142 -> 134
    // registered once the plan's three tasks land).
    // 94-29 (2026-12-07): the floor 125 -> 109; fifteen Humble invokes went native on the `humble` slice and
    // `humbleRunValidation` died (133 -> 118 registered, the same 9-wide scan-miss margin).
    // 91.1-22 (2026-12-09): the floor 109 -> 95; the Epic sign-in reads, the game overrides, SDL and sync toggle, and the eight EOS overlay
    // invokes went native on the `legendary` slice (118 -> 104 registered, the same 9-wide scan-miss margin).
    // 92.1-09 (2026-12-13): the floor 95 -> 86; `syncGOGSaves`, `getAvailableCyberpunkMods` and `setCyberpunkModConfig` went native on the `gog`
    // slice (98 -> 95 registered with the 92.1-04 and 92.1-06 removals counted, the same 9-wide scan-miss margin).
    // 92.3-15 (2026-12-17): the floor 86 -> 72; `getAmazonLoginData`, `authAmazon`, `logoutAmazon`, `getAmazonUserInfo`, `getNileVersion`, `login` and
    // `logoutLegendary` went native on the `nile` and `legendary` slices (88 -> 81 registered, the same 9-wide scan-miss margin).
    // Phase 98 Plan 05 (2026-12-18): the send floor 40 -> 26; `openKofiPage`, `openLoginPage`, `openWinePrefixFAQ`, `openSidInfoPage`,
    // `openWebviewPage`, `notify`, `lock`, `unlock` and `relaunchApp` went native on the `app-shell` slice (44 -> 35 registered, the same
    // 9-wide scan-miss margin).
    // Phase 98 Plan 05 (2026-12-18, D-10): the invoke floor 72 -> 68; `getWebviewPreloadPath`, `devSweepEpicCookieDomain`, `getCometVersion` and `getShellPath` are
    // deleted (75 -> 71 registered).
    // Phase 98 Plan 07 (2026-12-18): the invoke floor 68 -> 58; the nine store-embed invokes went native on the `app-shell` slice (70 -> 61
    // registered, the same 3-wide scan-miss margin). The bounds send went native too (the send floor 26 holds with its margin).
    // Phase 98 Plan 08 (2026-12-18): the invoke floor 58 -> 56; `pathExists` and `checkDiskSpace` went native on the `app-shell` slice (61 -> 59
    // registered, the same 3-wide scan-miss margin).
    // Phase 98 Plan 11 (2026-12-18): the invoke floor 56 -> 52; `getExtraInfo` and `getInstallInfo` went native on the `app-shell` slice (57 -> 55
    // registered, `getGameInfo` of 98-10 counted, the same 3-wide scan-miss margin).
    // Phase 98 Plan 11 (2026-12-18): the invoke floor 52 -> 51; `getLaunchOptions` went native on the `app-shell` slice (55 -> 54 registered, the same
    // 3-wide scan-miss margin).
    // Phase 98 Plan 12 (2026-12-18): the invoke floor 51 -> 48; `isNative`, `isGameAvailable` and `changeInstallPath` went native on the `app-shell`
    // slice (54 -> 51 registered, the same 3-wide scan-miss margin). `changeGameVersionPinnedStatus` went native as a send, so the send floor
    // 26 -> 25 (27 -> 26 registered, the same 1-wide margin).
    // Phase 98.1 Plan 07 (2026-12-19): the invoke floor 48 -> 45; `requestAppSettings`, `requestGameSettings` and `getGameSettings`
    // went native on the `settings` slice (51 -> 48 registered, the same 3-wide scan-miss margin).
    // The same plan's `setSetting` went native as a send: the send floor 25 -> 24 (26 -> 25 registered, the same 1-wide margin).
    // Phase 98.1 Plan 17 (2026-12-19): the invoke floor 45 -> 42; `writeConfig`, `showUpdateSetting` and `hasExecutable` went native on the
    // `settings` slice (48 -> 45 registered, the same 3-wide scan-miss margin).
    // Phase 98.1 Plan 09 (2026-12-19): the send floor 24 -> 22; `changeTrayColor` and `changeLanguage` went native (25 -> 23
    // registered, the same 1-wide margin).
    // Phase 98.1 Plan 10 (2026-12-19): the invoke floor 42 -> 39; `getRunsForMeMap`, `setRunsForMe` and `getCrossoverIndex` went
    // native (45 -> 42 registered, the same 3-wide margin).
    // 39 -> 35 at 98.1-11 (2026-12-19): the invoke floor, `getPlaytimeFromRunner`, `getLegendaryVersion`, `syncSaves` and `getAchievements` went native (42 -> 38 registered, the same 3-wide margin); measured 35.
    // 35 -> 29 at 98.1-12 (2026-12-19): the two other DXVK toggles, the three Winetricks channels and `toggleDXVK` went
    // native (38 -> 32 registered, the same 3-wide margin); measured 32.
    // 29 -> 26 at 98.1-13 (2026-12-19): `getEngineState`, `runWineCommand` and `runWineCommandForGame` went native
    // (32 -> 29 registered, the same 3-wide margin); measured 29.
    // 26 -> 19 at 98.1-15 (2026-12-19): the six shortcut channels went native (28 -> 22 registered, the same 3-wide
    // margin; `callTool` had already left at 98.1-14).
    // 19 -> 15 at 98.2-04 (2026-12-19): the three Steam game-page actions went native; measured 18, the same 3-wide margin.
    // 15 -> 12 at 98.2-11 (2026-12-19): `uninstall` went native; measured 15, the same 3-wide margin.
    // 98.2-20 (2026-12-20): 12 -> 11, `moveInstall` went native; measured 12.
    // 98.2-22 (2026-12-20): 11 -> 10, `checkGameUpdates` went native; measured 11.
    // 10 -> 7 at 98.3-03 (2026-12-21): the last three `steamAuth` channels went native; measured 8.
    // 7 -> 6 at 98.3-08 (2026-12-21): `repair` went native; measured 7.
    // 6 -> 5 at 98.3-10 (2026-12-21): `kill` went native; measured 6.
    // 98.4-08 (2026-12-21): 5 -> 4, `handleProtocolUrl` is deleted; measured 5.
    // 98.4-09 (2026-12-21): 4 -> 1, `appShellFlowRegistration.ts` is deleted (the three app-shell invokes are native); measured 2.
    // 98.4-10 (2026-12-21): 1 -> 0, `oauthCaptureLogin` went native and its registration is deleted; measured 1 (`health`, the sidecar's
    // own liveness handle, the one invoke left on the sidecar).
    expect(reg.invoke.size).toBeGreaterThan(0)
    // The send floor 22 -> 20 at 98.2-04: `abort` and `clearAchievementCache` went native; measured 21.
    // 20 -> 19 at 98.2-17 (2026-12-20): the window-focus frame is deleted; measured 20.
    // 19 -> 18 at 98.2-23 (2026-12-20): `clearCache` went native; measured 19.
    // 18 -> 17 at 98.2-24 (2026-12-20): `resetHeroic` went native; measured 17.
    // 17 -> 15 at 98.3-07 (2026-12-21): the two bridge hand-off frames are deleted; measured 16.
    // 98.3-12 (2026-12-21): 15 -> 12, the TS 32-bit recovery is deleted with its tests; measured 12.
    // 98.3-14 (2026-12-21): 12 -> 10, `steamSignInChanged` and `steamCredentialsMissingChanged` are deleted; measured 11.
    // 98.4-06 (2026-12-21): 10 -> 8, `quit` went native and `processShortcut` is deleted; measured 9.
    // 98.4-09 (2026-12-21): 8 -> 7, `frontendReady` went native; measured 8.
    expect(reg.send.size).toBeGreaterThan(7)
    expect(reg.push.size).toBeGreaterThan(30)
  })
})

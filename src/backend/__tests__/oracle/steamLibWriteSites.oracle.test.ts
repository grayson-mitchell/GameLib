/**
 * The direct write-site oracle (89-04, D-17, D-25): the TypeScript writers that touch the Steam
 * library without going through a Refresh, recorded before any Rust owner code exists. The Rust owner
 * (89-08) replaces each of them, so each is pinned with its exact entry, emits and bytes.
 *
 * The sites (RESEARCH "D-01: every write site", numbered there):
 *   3   `SteamGame.findGameInfo`        the persisted-store fallback fills the Map on a Map miss,
 *   4   `SteamGame.forceUninstall`      keep-entry flip to not installed, persisted and pushed,
 *   5   `markBridgeGameInstalled`       installed with `install_size: ''` and platform Windows,
 *   6   `markBridgeGameUninstalled`     keep-entry flip, then the trailing `done` status,
 *   7   `seedMacArchFromKnownFix`       the known-fix seed (and its retraction) propagated to the entry,
 *   14  `pollUninstallOnce`             per source, with and without a surviving copy elsewhere.
 * Each is run with an existing entry and with an absent one: nothing is fabricated for an absent one.
 *
 * Every case runs the real function on the oracle profile. The Rust side is scripted: the ACF reads of
 * `pollUninstallOnce` go through `steampoll_acf_read_state` (one scripted reply per source), and the
 * stop of the uninstall poll through `steampoll_uninstall_stop`. The known-fix directories are moved
 * inside the profile so no catalogue of the machine that records a golden can reach a case, and the
 * notification service is replaced by a recorder (`notification:show` in `emits`).
 *
 * `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-20 candidate in
 * the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import { mkdirSync, writeFileSync } from 'fs'
import { join } from 'path'
import type { SteamGameInfo } from 'common/types/steam'
import {
  RUST_STEAMPOLL_ACF_READ_STATE,
  RUST_STEAMPOLL_UNINSTALL_STOP
} from 'common/types/sidecarTransport'
import * as environment from 'backend/constants/environment'
import type { ManagerDeps } from 'backend/services/types'
import type { SteamMetadataCacheEntry } from 'backend/storeManagers/steam/stores'
import SteamGame from 'backend/storeManagers/steam/games'
import {
  markBridgeGameInstalled,
  markBridgeGameUninstalled
} from 'backend/storeManagers/steam/bridgeInstallState'
import { seedMacArchFromKnownFix } from 'backend/storeManagers/steam/macArchKnownFix'
import { pollUninstallOnce } from 'backend/storeManagers/steam/library/uninstallPolling'
import type { AcfSource } from 'backend/storeManagers/steam/library/installRoot'
import { steamLibraryTestHandle } from 'backend/testUtils/steamLibrarySeed'
import {
  GATE_TAGS,
  PINNED_NOW_MS,
  assertManifest,
  expectEmptyCasesToFail,
  normalisePaths,
  plain,
  recordFiles,
  seedSteamLibraryState,
  steamLibGoldenMode,
  syncManifest,
  withSteamLibOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type SteamLibOracleProfile,
  type SteamLibSeed
} from 'backend/testUtils/steamLibOracle/harness'

const SLICE = 'write_sites'
const MODE = steamLibGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const WRITE_SITES_FLOOR = 24

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

const APP = '1000'

/** What `steampoll_acf_read_state` answers for one source's roots (the Rust `AcfState`). */
type AcfReply =
  | { state: 'absent' }
  | { state: 'unknown' }
  | {
      state: 'installed'
      stateFlags: number
      installPath: string
      sizeOnDisk: string
      buildid: string | null
    }

type Action =
  | { site: 'findGameInfo' }
  | { site: 'forceUninstall' }
  | { site: 'markBridgeGameInstalled'; installPath: string }
  | { site: 'markBridgeGameUninstalled' }
  | { site: 'seedMacArchFromKnownFix' }
  | {
      site: 'pollUninstallOnce'
      source: AcfSource
      /** The scripted reply per root; a root not listed reads `absent`. */
      acf: Partial<Record<AcfSource, AcfReply>>
    }

interface WriteCase {
  id: string
  /** The 90-CONTEXT D-12 gate item the case localises, or `none` (D-14). */
  tag: GateTag
  seed: SteamLibSeed
  /** Drop the entry from the in-memory Map only (the persisted store keeps it). */
  mapMiss?: boolean
  /** Write `<appId>-steam.json` with `macArch: "32"` into the profile's local known fixes. */
  knownFix32?: boolean
  /** The case records a throw out of the function instead of a return (a TS crash, kept as is). */
  throws?: boolean
  action: Action
}

function owned(
  appId: string,
  overrides: Partial<SteamGameInfo> = {}
): SteamGameInfo {
  return {
    runner: 'steam',
    app_name: appId,
    title: `Test Game ${appId}`,
    art_cover: '',
    art_square: '',
    is_installed: false,
    install: {},
    canRunOffline: false,
    ...overrides
  }
}

const INSTALL_PATH: Record<AcfSource, string> = {
  native: '/fake/steam/steamapps/common/TestGame',
  bottle: '/fake/bottle/steamapps/common/TestGame',
  bridge: '/fake/bridge/steamapps/common/TestGame'
}

/** An installed entry whose install came from `source`. */
function installed(source: AcfSource = 'native'): SteamGameInfo {
  return owned(APP, {
    is_installed: true,
    install: {
      install_path: INSTALL_PATH[source],
      install_size: '1 MiB',
      platform: source === 'native' ? 'Mac' : 'Windows',
      version: '100'
    }
  })
}

/** What an ACF read answers for a copy installed on `source`. */
function copyOn(
  source: AcfSource,
  overrides: { sizeOnDisk?: string } = {}
): AcfReply {
  return {
    state: 'installed',
    stateFlags: 4,
    installPath: INSTALL_PATH[source],
    sizeOnDisk: overrides.sizeOnDisk ?? '2097152',
    buildid: '200'
  }
}

function meta(
  extra: Partial<SteamMetadataCacheEntry> = {}
): SteamMetadataCacheEntry {
  return { art_cover: '', art_square: '', extra: { reqs: [] }, ...extra }
}

function seedWith(
  entry: SteamGameInfo | null,
  extra: Partial<SteamLibSeed> = {}
): SteamLibSeed {
  return {
    library: entry ? [entry] : [],
    syncedAt: PINNED_NOW_MS - 60_000,
    ...extra
  }
}

function caseOf(
  id: string,
  seed: SteamLibSeed,
  action: Action,
  extra: Partial<
    Pick<WriteCase, 'tag' | 'mapMiss' | 'knownFix32' | 'throws'>
  > = {}
): WriteCase {
  return {
    id: `write_sites--${id}`,
    tag: extra.tag ?? 'none',
    seed,
    ...(extra.mapMiss ? { mapMiss: true } : {}),
    ...(extra.knownFix32 ? { knownFix32: true } : {}),
    ...(extra.throws ? { throws: true } : {}),
    action
  }
}

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

function writeSiteCases(): WriteCase[] {
  // A cached entry that needs no background fetch: art present, platforms captured.
  const settled = owned(APP, { art_cover: 'https://example.invalid/cover' })
  const settledMeta = {
    [APP]: meta({ platformsCaptured: true, is_windows_native: true })
  }
  const poll = (
    source: AcfSource,
    acf: Partial<Record<AcfSource, AcfReply>> = {}
  ): Action => ({ site: 'pollUninstallOnce', source, acf })
  const known32Seeded = meta({ mac_arch: '32', mac_arch_source: 'known-fix' })

  return [
    // 3: Map miss, store hit: the Map is filled, nothing is written. A double miss fills nothing.
    caseOf(
      'find-game-info-store-fallback',
      seedWith(settled, { metadata: settledMeta }),
      { site: 'findGameInfo' },
      { mapMiss: true }
    ),
    caseOf('find-game-info-double-miss', seedWith(null), {
      site: 'findGameInfo'
    }),
    // 4: forceUninstall.
    caseOf(
      'force-uninstall-existing',
      seedWith(installed()),
      { site: 'forceUninstall' },
      { tag: 'refresh-during-install' }
    ),
    caseOf('force-uninstall-absent', seedWith(null), {
      site: 'forceUninstall'
    }),
    // 5: a completed bridge install: install_size '' and platform Windows.
    caseOf(
      'bridge-installed-existing',
      seedWith(owned(APP)),
      { site: 'markBridgeGameInstalled', installPath: INSTALL_PATH.bridge },
      { tag: 'mac-steam-managed' }
    ),
    caseOf(
      'bridge-installed-absent',
      seedWith(null),
      { site: 'markBridgeGameInstalled', installPath: INSTALL_PATH.bridge },
      { tag: 'mac-steam-managed' }
    ),
    // 6: a bridge uninstall: the keep-entry flip, and the `done` status in both cases.
    caseOf(
      'bridge-uninstalled-existing',
      seedWith(installed('bridge')),
      { site: 'markBridgeGameUninstalled' },
      { tag: 'mac-steam-managed' }
    ),
    caseOf(
      'bridge-uninstalled-absent',
      seedWith(null),
      { site: 'markBridgeGameUninstalled' },
      { tag: 'mac-steam-managed' }
    ),
    // 7: the known-fix seed, its idempotent repeat and its retraction, each propagated to the entry.
    caseOf(
      'known-fix-seed-existing',
      seedWith(owned(APP)),
      { site: 'seedMacArchFromKnownFix' },
      { knownFix32: true }
    ),
    caseOf(
      'known-fix-seed-absent',
      seedWith(null),
      { site: 'seedMacArchFromKnownFix' },
      { knownFix32: true }
    ),
    caseOf(
      'known-fix-seed-already-seeded',
      seedWith(owned(APP, { mac_arch: '32' }), {
        metadata: { [APP]: known32Seeded }
      }),
      { site: 'seedMacArchFromKnownFix' },
      { knownFix32: true }
    ),
    caseOf(
      'known-fix-retraction-existing',
      seedWith(owned(APP, { mac_arch: '32' }), {
        metadata: { [APP]: known32Seeded }
      }),
      { site: 'seedMacArchFromKnownFix' }
    ),
    caseOf(
      'known-fix-retraction-absent',
      seedWith(null, { metadata: { [APP]: known32Seeded } }),
      { site: 'seedMacArchFromKnownFix' }
    ),
    // 14: pollUninstallOnce, per source, with and without a surviving copy on another root.
    caseOf(
      'poll-uninstall-native-no-survivor',
      seedWith(installed('native')),
      poll('native'),
      { tag: 'refresh-during-install' }
    ),
    caseOf(
      'poll-uninstall-native-survivor',
      seedWith(installed('native')),
      poll('native', { bottle: copyOn('bottle') }),
      { tag: 'refresh-during-install' }
    ),
    caseOf(
      'poll-uninstall-bottle-no-survivor',
      seedWith(installed('bottle')),
      poll('bottle'),
      { tag: 'refresh-during-install' }
    ),
    caseOf(
      'poll-uninstall-bottle-survivor',
      seedWith(installed('bottle')),
      poll('bottle', { native: copyOn('native') }),
      { tag: 'refresh-during-install' }
    ),
    caseOf(
      'poll-uninstall-bridge-no-survivor',
      seedWith(installed('bridge')),
      poll('bridge'),
      { tag: 'mac-steam-managed' }
    ),
    caseOf(
      'poll-uninstall-bridge-survivor',
      seedWith(installed('bridge')),
      poll('bridge', { native: copyOn('native') }),
      { tag: 'mac-steam-managed' }
    ),
    // A SizeOnDisk that is not a number: whether getFileSize(Number(...)) throws or coerces.
    caseOf(
      'poll-uninstall-size-not-numeric',
      seedWith(installed('native')),
      poll('native', {
        bottle: copyOn('bottle', { sizeOnDisk: 'not-a-size' })
      }),
      { throws: true }
    ),
    // A confirmed-absent bottle tick clears the forced-Windows verdict in steam_metadata.
    caseOf(
      'poll-uninstall-forced-windows-cleared',
      seedWith(installed('bottle'), {
        metadata: { [APP]: meta({ forcedWindowsViaBottle: true }) }
      }),
      poll('bottle')
    ),
    // Still on disk and uninstalling (StateFlags 0x800 set): a status update, no write.
    caseOf(
      'poll-uninstall-still-uninstalling',
      seedWith(installed('native')),
      poll('native', {
        native: {
          state: 'installed',
          stateFlags: 2052,
          installPath: INSTALL_PATH.native,
          sizeOnDisk: '1048576',
          buildid: '100'
        }
      })
    ),
    // The read failed: this tick learned nothing, nothing is written.
    caseOf(
      'poll-uninstall-read-unknown',
      seedWith(installed('native')),
      poll('native', { native: { state: 'unknown' } })
    ),
    // Confirmed absent with no library entry: no entry is fabricated, the toast title is empty.
    caseOf('poll-uninstall-native-no-entry', seedWith(null), poll('native'))
  ]
}

const CASES: WriteCase[] = writeSiteCases()

// ---------------------------------------------------------------------------------------------
// Running a case
// ---------------------------------------------------------------------------------------------

/**
 * The deps a case runs over: the profile's, with the known-fix directories inside the profile (so no
 * catalogue of the recording machine reaches a case) and the notification service recording.
 */
function depsFor(p: SteamLibOracleProfile): ManagerDeps {
  const fixes = join(p.home, 'fixes')
  return {
    ...p.deps,
    paths: {
      ...p.deps.paths,
      fixesPath: fixes,
      localFixesPath: join(fixes, 'local'),
      bundledFixesPath: join(fixes, 'bundled')
    },
    notifications: {
      show: (options: { title?: string; body?: string }) => {
        p.emits.push({ channel: 'notification:show', args: [plain(options)] })
      }
    }
  } as ManagerDeps
}

/** Lets fire-and-forget work (the uninstall poll stop) run to its first await. */
async function settle(): Promise<void> {
  for (let i = 0; i < 5; i++) {
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
}

async function runAction(deps: ManagerDeps, action: Action): Promise<unknown> {
  const steamGame = new SteamGame(APP, deps)
  switch (action.site) {
    case 'findGameInfo':
      return steamGame.findGameInfo()
    case 'forceUninstall':
      return steamGame.forceUninstall()
    case 'markBridgeGameInstalled':
      return markBridgeGameInstalled(steamGame, action.installPath)
    case 'markBridgeGameUninstalled':
      return markBridgeGameUninstalled(steamGame)
    case 'seedMacArchFromKnownFix':
      return seedMacArchFromKnownFix(deps, APP)
    case 'pollUninstallOnce':
      return pollUninstallOnce(deps, APP, action.source)
  }
}

async function runWriteCase(c: WriteCase): Promise<unknown> {
  return withSteamLibOracleProfile(async (p: SteamLibOracleProfile) => {
    // The known-fix seed reads Apple silicon: the host is injected, as the platform is.
    const appleSilicon = jest.replaceProperty(
      environment,
      'isAppleSiliconMac',
      true
    )
    try {
      const deps = depsFor(p)
      if (c.knownFix32) {
        const dir = join(p.home, 'fixes', 'local')
        mkdirSync(dir, { recursive: true })
        writeFileSync(join(dir, `${APP}-steam.json`), '{"macArch":"32"}')
      }
      deps.config.setSetting('defaultSteamPath', join(p.home, 'Steam'), {
        configStore: deps.stores.kvs.configStore
      })
      p.scriptRust(RUST_STEAMPOLL_UNINSTALL_STOP, null)
      if (c.action.site === 'pollUninstallOnce') {
        const { acf } = c.action
        p.scriptRust(
          RUST_STEAMPOLL_ACF_READ_STATE,
          (args: unknown[]): AcfReply => {
            const { source } = args[0] as { source: AcfSource }
            return acf[source] ?? { state: 'absent' }
          }
        )
      }

      seedSteamLibraryState(deps, c.seed)
      const live = steamLibraryTestHandle(deps.steamSession.libraryState)
      if (c.mapMiss) live.delete(APP)
      p.takeRecorded()

      let returned: unknown
      try {
        returned = await runAction(deps, c.action)
      } catch (error) {
        if (!c.throws) throw error
        const e = error as Error
        returned = { threw: { name: e.name, message: e.message } }
      }
      await settle()
      const { emits, rust, storeWrites } = p.takeRecorded()
      const step = {
        input: c.action,
        entryAfter: plain(live.get(APP)) ?? null,
        emits,
        reply: plain(returned) ?? null,
        rust,
        storeWrites,
        ...recordFiles(p.userData, p.home)
      }
      return normalisePaths(
        { tag: c.tag, seed: c.seed, mapMiss: !!c.mapMiss, steps: [step] },
        p.home
      )
    } finally {
      appleSilicon.restore()
    }
  })
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

interface Recorded {
  steps: {
    entryAfter: SteamGameInfo | null
    emits: { channel: string; args: unknown[] }[]
    reply: unknown
    storeWrites: { store: string; key?: string }[]
    fileSha256: Record<string, string | null>
  }[]
}

async function recordedOf(id: string): Promise<Recorded['steps'][number]> {
  const c = CASES.find((x) => x.id === `write_sites--${id}`)
  expect(c).toBeDefined()
  const step = ((await runWriteCase(c as WriteCase)) as Recorded).steps[0]
  expect(step).toBeDefined()
  return step as Recorded['steps'][number]
}

/** The value writes (not the `__timestamp.` bookkeeping frames) a step made to one store. */
const valueWrites = (step: Recorded['steps'][number], store: string) =>
  step.storeWrites.filter(
    (w) => w.store === store && !w.key?.startsWith('__timestamp.')
  )

describe('steam write sites oracle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    writeOrCompareGolden(SLICE, c.id, await runWriteCase(c), MODE)
  })

  it('has a case list at or above the floor, one golden per case, and a manifest that agrees', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, WRITE_SITES_FLOOR, MODE)
    assertManifest(SLICE, ids, WRITE_SITES_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(SLICE, WRITE_SITES_FLOOR)
  })

  it('tags every case with a D-12 gate item or none', () => {
    for (const c of CASES) expect(GATE_TAGS).toContain(c.tag)
  })

  it('names all six sites, each with an existing and an absent entry', () => {
    const sites = new Set(CASES.map((c) => c.action.site))
    expect([...sites].sort()).toEqual([
      'findGameInfo',
      'forceUninstall',
      'markBridgeGameInstalled',
      'markBridgeGameUninstalled',
      'pollUninstallOnce',
      'seedMacArchFromKnownFix'
    ])
    for (const site of sites) {
      const withEntry = CASES.some(
        (c) => c.action.site === site && c.seed.library.length > 0
      )
      const without = CASES.some(
        (c) => c.action.site === site && c.seed.library.length === 0
      )
      expect([site, withEntry, without]).toEqual([site, true, true])
    }
  })

  it('records no entry and no steam_library change for an absent entry', async () => {
    for (const id of [
      'force-uninstall-absent',
      'bridge-installed-absent',
      'bridge-uninstalled-absent',
      'known-fix-seed-absent',
      'known-fix-retraction-absent',
      'poll-uninstall-native-no-entry'
    ]) {
      const step = await recordedOf(id)
      expect([id, step.entryAfter]).toEqual([id, null])
      expect([id, valueWrites(step, 'store_cache/steam_library')]).toEqual([
        id,
        []
      ])
    }
  })

  it('fills the Map from the persisted store on a Map miss and writes nothing', async () => {
    const step = await recordedOf('find-game-info-store-fallback')
    expect(step.entryAfter?.app_name).toBe(APP)
    expect(step.storeWrites).toEqual([])
    expect(step.emits).toEqual([])
  })

  it('marks a bridge install with an empty size and platform Windows', async () => {
    const step = await recordedOf('bridge-installed-existing')
    expect(step.entryAfter?.install).toEqual({
      install_path: INSTALL_PATH.bridge,
      install_size: '',
      platform: 'Windows'
    })
  })

  it('sends the trailing done status on a bridge uninstall with and without an entry', async () => {
    for (const id of [
      'bridge-uninstalled-existing',
      'bridge-uninstalled-absent'
    ]) {
      const step = await recordedOf(id)
      expect(step.emits.at(-1)).toEqual({
        channel: 'gameStatusUpdate',
        args: [{ appName: APP, runner: 'steam', status: 'done' }]
      })
    }
  })

  it('keeps the install on a surviving copy and flips it off without one', async () => {
    const survivor = await recordedOf('poll-uninstall-native-survivor')
    expect(survivor.entryAfter?.is_installed).toBe(true)
    expect(survivor.entryAfter?.install.platform).toBe('Windows')
    const alone = await recordedOf('poll-uninstall-native-no-survivor')
    expect(alone.entryAfter?.is_installed).toBe(false)
    expect(alone.entryAfter?.install).toEqual({})
  })

  it('applies the same known-fix seed twice without a second write', async () => {
    const step = await recordedOf('known-fix-seed-already-seeded')
    expect(step.storeWrites).toEqual([])
  })
})

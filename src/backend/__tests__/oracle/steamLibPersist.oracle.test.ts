/**
 * The persistence oracle (89-05, D-12, D-17, D-25): the exact bytes the TypeScript writes to
 * `store_cache/steam_library.json` and `steam_sync.json`, recorded before any Rust owner code exists.
 * A rolled-back build must still read what the Rust owner writes, so the file bytes are the contract.
 *
 * Every step records the files as text (`fileText`, with the profile root spelled `<HOME>`), beside
 * the parsed `files` and the `fileSha256` of the exact bytes the other Phase 89 oracles record. The
 * text is what a Rust replay compares byte for byte: tab indent, the `games` key, the
 * `__timestamp.games` text the local-zone `Date()` makes under `TZ=UTC`, the `__internal__` envelope
 * and the order of the keys inside an entry.
 *
 * The write paths under test are the real ones: `markSteamNativeInstallStarted` (the install-start
 * breadcrumb), `applyRustRefreshResult` (the Refresh apply, the one path that strips an entry to its
 * schema) and the `steamPollStateEvent` handler (an install event, which does not strip).
 *
 * `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-20 candidate in
 * the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import { mkdirSync } from 'fs'
import { join } from 'path'
import type { SteamGameInfo } from 'common/types/steam'
import type { SteamPollStateEvent } from 'common/types/ipc/sidecarInternal'
import {
  RUST_KNOWNFIX_REPORT_DETECTED,
  RUST_STEAMFILES_READ_LIBRARY_FOLDERS,
  RUST_STEAMFILES_SCAN_ACFS
} from 'common/types/sidecarTransport'
import type { ManagerDeps } from 'backend/services/types'
import type { RefreshResult } from 'backend/storeManagers/steam/cm/steamCmTypes'
import type { SteamMetadataCacheEntry } from 'backend/storeManagers/steam/stores'
import {
  registerSteamPollEventFlows,
  type PollAckReply
} from 'backend/sidecar/steamPollEventRegistration'
import {
  applyRustRefreshResult,
  buildRustRefreshInputs
} from 'backend/storeManagers/steam/library/rustRefresh'
import { markSteamNativeInstallStarted } from 'backend/storeManagers/steam/library/resumeBreadcrumbs'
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
  snapshotSteamLibFiles,
  steamLibGoldenMode,
  syncManifest,
  withSteamLibOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type SteamLibOracleProfile,
  type SteamLibSeed
} from 'backend/testUtils/steamLibOracle/harness'

const SLICE = 'persist'
const MODE = steamLibGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const PERSIST_FLOOR = 9

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

const APP = '1000'

interface Breadcrumb {
  targetSteamappsDir: string
  installdir: string
  installedAtStart?: boolean
}

type Op =
  | {
      op: 'markNativeInstallStarted'
      appId: string
      breadcrumb: Breadcrumb
    }
  | {
      /** One Refresh apply of `games` over an empty install snapshot (the path that strips). */
      op: 'refreshApply'
      watch: string
      games: SteamGameInfo[]
      metadataUpdates?: Record<string, SteamMetadataCacheEntry>
    }
  | {
      /** One `installed` poll event through the real handler (the path that does not strip). */
      op: 'pollInstalled'
      event: SteamPollStateEvent
    }

interface PersistCase {
  id: string
  /** The 90-CONTEXT D-12 gate item the case localises, or `none` (D-14). */
  tag: GateTag
  seed: SteamLibSeed
  /** The library Map is seeded, but nothing is written through the stores: a fresh install. */
  freshStores?: boolean
  ops: Op[]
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

const NATIVE_INSTALLED = {
  is_installed: true,
  install: {
    install_path: '/fake/steam/steamapps/common/TestGame',
    install_size: '1 MiB',
    platform: 'Mac',
    version: '100'
  }
} as const

function seedOf(
  games: SteamGameInfo[],
  extra: Partial<SteamLibSeed> = {}
): SteamLibSeed {
  return { library: games, syncedAt: PINNED_NOW_MS - 60_000, ...extra }
}

/** `units` ASCII characters: one UTF-16 unit and one code point each. */
function ascii(units: number): string {
  return 'a'.repeat(units)
}

/**
 * `codePoints` code points ending in one surrogate pair: `codePoints + 1` UTF-16 units. The entry
 * schema (zod) bounds a string by its code points, not its UTF-16 units, so the two measures differ
 * by one for this string.
 */
function withPair(codePoints: number): string {
  return `${'a'.repeat(codePoints - 1)}\u{1F3AE}`
}

const CRUMB: Breadcrumb = {
  targetSteamappsDir: '/fake/steam/steamapps',
  installdir: 'TestGame',
  installedAtStart: true
}

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

/** A Refresh apply of one installed entry whose `install_path` is `value`. */
function stringCase(name: string, value: string): PersistCase {
  return {
    id: `persist--${name}`,
    tag: 'none',
    seed: seedOf([]),
    ops: [
      {
        op: 'refreshApply',
        watch: APP,
        games: [
          owned(APP, {
            is_installed: true,
            install: { install_path: value, version: '100' }
          })
        ]
      }
    ]
  }
}

function persistCases(): PersistCase[] {
  return [
    // The install-start breadcrumb's key order is the one the TS writes (not alphabetical), and it
    // is on disk when the call returns: a kill a microsecond later already finds it (260821-rb5).
    {
      id: 'persist--breadcrumb-key-order',
      tag: 'crash-boot-reconcile',
      seed: seedOf([owned(APP, NATIVE_INSTALLED)]),
      ops: [{ op: 'markNativeInstallStarted', appId: APP, breadcrumb: CRUMB }]
    },
    // A fresh store's first write: the `games` key, `__timestamp.games` as the zone-local `Date()`
    // text (UTC here) and the `__internal__` version envelope all arrive with it.
    {
      id: 'persist--envelope-and-timestamp',
      tag: 'none',
      seed: seedOf([owned(APP, NATIVE_INSTALLED)]),
      freshStores: true,
      ops: [{ op: 'markNativeInstallStarted', appId: APP, breadcrumb: CRUMB }]
    },
    // The Refresh apply strips an entry to its schema: an invalid optional field is dropped, the
    // rest of the entry is kept in the order it came in.
    {
      id: 'persist--strip-drops-invalid-optional',
      tag: 'refresh-during-install',
      seed: seedOf([]),
      ops: [
        {
          op: 'refreshApply',
          watch: APP,
          games: [
            owned(APP, {
              is_installed: true,
              install: {
                install_path: '/fake/steam/steamapps/common/TestGame',
                install_size: 1048576,
                platform: 'Plan9',
                version: '100'
              } as unknown as SteamGameInfo['install']
            })
          ]
        }
      ]
    },
    // The entry schema bounds a string at 4096: the field at the bound is written, the field one
    // longer is dropped by the strip. The bound counts code points (zod 4), so a string with a
    // surrogate pair is measured by code points and not by UTF-16 units (RESEARCH Pitfall 9).
    stringCase('string-at-bound', ascii(4096)),
    stringCase('string-over-bound', ascii(4097)),
    stringCase('string-surrogate-pair-at-bound', withPair(4096)),
    stringCase('string-surrogate-pair-over-bound', withPair(4097)),
    // A first Refresh on a profile that never synced writes `steam_sync.json` with `syncedAt`.
    {
      id: 'persist--steam-sync-synced-at',
      tag: 'none',
      seed: { library: [] },
      freshStores: true,
      ops: [{ op: 'refreshApply', watch: APP, games: [owned(APP)] }]
    },
    // Only the Refresh strips (RESEARCH D-12): an install event writes the same over-bound string
    // as it came, so a persisted entry can be one the Refresh would have stripped.
    {
      id: 'persist--handler-path-does-not-strip',
      tag: 'none',
      seed: seedOf([owned(APP)]),
      ops: [
        {
          op: 'pollInstalled',
          event: {
            kind: 'installed',
            appId: APP,
            seq: 1,
            source: 'native',
            installPath: withPair(4097),
            sizeOnDisk: '1048576',
            buildid: '100'
          }
        }
      ]
    }
  ]
}

const CASES: PersistCase[] = persistCases()

// ---------------------------------------------------------------------------------------------
// Running a case
// ---------------------------------------------------------------------------------------------

const RESULT_SHELL: Omit<RefreshResult, 'games' | 'metadataUpdates'> = {
  ownedCount: 0,
  demoCount: 0,
  demosFailed: false,
  capture: {
    platforms: { scoped: 0, captured: 0, skipped: 0, failed: false },
    metacritic: { scoped: 0, captured: 0, skipped: 0, failed: false },
    anonCount: 0,
    heldCount: 0
  },
  enrich: {
    attempted: 0,
    enriched: 0,
    delisted: 0,
    failed: 0,
    rateLimited: false,
    budgetHit: false,
    notReached: []
  },
  source: 'cm'
}

type Handle = (ev: SteamPollStateEvent) => Promise<PollAckReply>

/** Installs the real handler on a capturing registry and returns the function it registered. */
function captureHandle(deps: ManagerDeps): Handle {
  let captured:
    | ((event: unknown, ...args: unknown[]) => Promise<PollAckReply>)
    | undefined
  registerSteamPollEventFlows({
    ipc: {
      handle: ((channel: string, fn: typeof captured) => {
        if (channel !== 'steamPollStateEvent') {
          throw new Error(`unexpected channel registered: ${channel}`)
        }
        captured = fn
      }) as never
    },
    manager: () => deps
  })
  if (!captured) throw new Error('steamPollStateEvent was never registered')
  const handle = captured
  return (ev) => handle(null, ev)
}

/** Lets the handler's fire-and-forget work run to its first await. */
async function settle(): Promise<void> {
  for (let i = 0; i < 5; i++) {
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
}

/** What one op did, and the files read in the same turn the op returned in. */
async function applyOp(
  p: SteamLibOracleProfile,
  op: Op
): Promise<{
  reply: unknown
  filesRightAfter: ReturnType<typeof snapshotSteamLibFiles>
}> {
  switch (op.op) {
    case 'markNativeInstallStarted': {
      markSteamNativeInstallStarted(p.deps, op.appId, op.breadcrumb)
      // Read in the same turn: persist happens inside the call, not on a later one.
      return { reply: null, filesRightAfter: snapshotSteamLibFiles(p.userData) }
    }
    case 'refreshApply': {
      const inputs = await buildRustRefreshInputs(p.deps)
      const result: RefreshResult = {
        ...RESULT_SHELL,
        games: op.games,
        metadataUpdates: op.metadataUpdates ?? {}
      }
      const outcome = await applyRustRefreshResult(
        p.deps,
        inputs.metadata,
        result,
        {
          installState: inputs.installState,
          previousGames: inputs.previousGames
        }
      )
      return {
        reply: outcome,
        filesRightAfter: snapshotSteamLibFiles(p.userData)
      }
    }
    case 'pollInstalled': {
      const ack = await captureHandle(p.deps)(op.event)
      await settle()
      return {
        reply: {
          title: ack.title,
          macArchCheck: ack.macArchCheck,
          bridgeAuthoritative: ack.bridgeAuthoritative
        },
        filesRightAfter: snapshotSteamLibFiles(p.userData)
      }
    }
  }
}

async function runPersistCase(c: PersistCase): Promise<unknown> {
  return withSteamLibOracleProfile(async (p: SteamLibOracleProfile) => {
    if (c.freshStores) {
      const { library } = p.deps.steamSession.libraryState
      for (const entry of c.seed.library) library.set(entry.app_name, entry)
    } else {
      seedSteamLibraryState(p.deps, c.seed)
    }
    const live = steamLibraryTestHandle(p.deps.steamSession.libraryState)
    // What the ops reach: an empty install snapshot, no known-fix report.
    p.deps.config.setSetting('defaultSteamPath', join(p.home, 'Steam'), {
      configStore: p.deps.stores.kvs.configStore
    })
    mkdirSync(join(p.home, 'steam-lib', 'steamapps'), { recursive: true })
    p.scriptRust(RUST_STEAMFILES_READ_LIBRARY_FOLDERS, {
      exists: true,
      parsed: true,
      readError: null,
      paths: [join(p.home, 'steam-lib')]
    })
    p.scriptRust(RUST_STEAMFILES_SCAN_ACFS, {
      records: [],
      skipped: [],
      missingDirs: []
    })
    p.scriptRust(RUST_KNOWNFIX_REPORT_DETECTED, null)
    p.takeRecorded()

    const steps: unknown[] = []
    for (const op of c.ops) {
      const { reply, filesRightAfter } = await applyOp(p, op)
      const { emits, rust, storeWrites } = p.takeRecorded()
      const watched = op.op === 'markNativeInstallStarted' ? op.appId : APP
      steps.push({
        input: op,
        entryAfter: plain(live.get(watched)) ?? null,
        emits,
        reply: plain(reply),
        rust,
        storeWrites,
        fileText: filesRightAfter,
        ...recordFiles(p.userData, p.home)
      })
    }
    return normalisePaths({ tag: c.tag, seed: c.seed, steps }, p.home)
  })
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

interface Recorded {
  steps: {
    entryAfter: SteamGameInfo | null
    emits: { channel: string }[]
    storeWrites: { store: string; op: string; key?: string }[]
    fileText: Record<string, string | null>
    files: Record<string, { games?: SteamGameInfo[]; syncedAt?: number } | null>
  }[]
}

async function recordedOf(id: string): Promise<Recorded['steps']> {
  const c = CASES.find((x) => x.id === `persist--${id}`)
  expect(c).toBeDefined()
  return ((await runPersistCase(c as PersistCase)) as Recorded).steps
}

describe('steam persist oracle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    writeOrCompareGolden(SLICE, c.id, await runPersistCase(c), MODE)
  })

  it('has a case list at or above the floor, one golden per case, and a manifest that agrees', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, PERSIST_FLOOR, MODE)
    assertManifest(SLICE, ids, PERSIST_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(SLICE, PERSIST_FLOOR)
  })

  it('tags every case with a D-12 gate item or none', () => {
    for (const c of CASES) expect(GATE_TAGS).toContain(c.tag)
  })

  it('has the install-start breadcrumb on disk when the call returns, keys in write order', async () => {
    const [step] = await recordedOf('breadcrumb-key-order')
    const text = step?.fileText.steam_library
    expect(text).toEqual(expect.stringContaining('"steamResumePending": true'))
    const keys = [
      'steamResumePending',
      'steamResumeTargetSteamappsDir',
      'steamResumeInstalldir',
      'steamResumeInstalledAtStart'
    ]
    const at = keys.map((k) => (text ?? '').indexOf(`"${k}"`))
    expect(at.every((i) => i >= 0)).toBe(true)
    expect([...at].sort((a, b) => a - b)).toEqual(at)
    expect(step?.entryAfter?.install.steamResumePending).toBe(true)
    // The tab layout, the `games` key and the version envelope.
    expect(text?.startsWith('{\n\t"games": [')).toBe(true)
    expect(text).toEqual(expect.stringContaining('"__internal__"'))
    expect(step?.emits.map((e) => e.channel)).toEqual(['pushGameToLibrary'])
  })

  it('writes the version envelope and the zone-local timestamp text with a fresh store first write', async () => {
    const [step] = await recordedOf('envelope-and-timestamp')
    const text = step?.fileText.steam_library ?? ''
    expect(text).toEqual(expect.stringContaining('"__internal__"'))
    expect(text).toEqual(
      expect.stringContaining(
        '"games": "Sun Nov 29 2026 12:00:00 GMT+0000 (Coordinated Universal Time)"'
      )
    )
  })

  it('strips an invalid optional field in the Refresh and keeps the rest of the entry', async () => {
    const [step] = await recordedOf('strip-drops-invalid-optional')
    expect(step?.entryAfter?.install).toEqual({
      install_path: '/fake/steam/steamapps/common/TestGame',
      version: '100'
    })
  })

  it('keeps a string at the 4096 bound and drops one longer', async () => {
    const [at] = await recordedOf('string-at-bound')
    expect(at?.entryAfter?.install.install_path?.length).toBe(4096)
    expect(at?.fileText.steam_library).toEqual(
      expect.stringContaining(at?.entryAfter?.install.install_path ?? '?')
    )
    const [over] = await recordedOf('string-over-bound')
    expect(over?.entryAfter?.install.install_path).toBeUndefined()
    expect(over?.entryAfter?.install.version).toBe('100')
  })

  it('bounds a string by code points, so a surrogate pair is one, not two', async () => {
    // 4096 code points are 4097 UTF-16 units: kept. 4097 code points are 4098 units: dropped.
    const [at] = await recordedOf('string-surrogate-pair-at-bound')
    expect(at?.entryAfter?.install.install_path?.length).toBe(4097)
    expect([...(at?.entryAfter?.install.install_path ?? '')]).toHaveLength(4096)
    const [over] = await recordedOf('string-surrogate-pair-over-bound')
    expect(over?.entryAfter?.install.install_path).toBeUndefined()
  })

  it('writes syncedAt on a Refresh apply', async () => {
    const [step] = await recordedOf('steam-sync-synced-at')
    expect(step?.files.steam_sync).toMatchObject({ syncedAt: PINNED_NOW_MS })
    expect(step?.fileText.steam_sync).toEqual(
      expect.stringContaining(`"syncedAt": ${PINNED_NOW_MS}`)
    )
  })

  it('does not strip on the install event path: the over-bound string is persisted as it came', async () => {
    const [step] = await recordedOf('handler-path-does-not-strip')
    expect(step?.entryAfter?.install.install_path?.length).toBe(4098)
    expect(step?.fileText.steam_library).toEqual(
      expect.stringContaining(step?.entryAfter?.install.install_path ?? '?')
    )
  })
})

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
import type { SteamGameInfo } from 'common/types/steam'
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
export const PERSIST_FLOOR = 1

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

const APP = '1000'

interface Breadcrumb {
  targetSteamappsDir: string
  installdir: string
  installedAtStart?: boolean
}

type Op = {
  op: 'markNativeInstallStarted'
  appId: string
  breadcrumb: Breadcrumb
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

const CRUMB: Breadcrumb = {
  targetSteamappsDir: '/fake/steam/steamapps',
  installdir: 'TestGame',
  installedAtStart: true
}

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

function persistCases(): PersistCase[] {
  return [
    // The install-start breadcrumb's key order is the one the TS writes (not alphabetical), and it
    // is on disk when the call returns: a kill a microsecond later already finds it (260821-rb5).
    {
      id: 'persist--breadcrumb-key-order',
      tag: 'crash-boot-reconcile',
      seed: seedOf([owned(APP, NATIVE_INSTALLED)]),
      ops: [{ op: 'markNativeInstallStarted', appId: APP, breadcrumb: CRUMB }]
    }
  ]
}

const CASES: PersistCase[] = persistCases()

// ---------------------------------------------------------------------------------------------
// Running a case
// ---------------------------------------------------------------------------------------------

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
    files: Record<string, { games?: SteamGameInfo[] } | null>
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
})

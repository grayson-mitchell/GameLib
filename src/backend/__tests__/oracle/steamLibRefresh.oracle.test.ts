/**
 * The Refresh-apply oracle (89-04, D-17, D-25): how the TypeScript applies one `steamcm_refresh`
 * result to the library, recorded before any Rust owner code exists. These are the inputs to the
 * D-10 field-group merge the Rust owner implements in 89-08.
 *
 * The code under test is the real one: `buildRustRefreshInputs` reads the install snapshot the op is
 * built from (the ACF scan, scripted through `steamfiles_scan_acfs`), the case then moves state while
 * "the Refresh runs" (an install lands, a breadcrumb is written, a verdict lands in `steam_metadata`),
 * and `applyRustRefreshResult` applies the scripted result, with the install overlay that patches the
 * snapshot's staleness (`overlayLiveInstallState`, the 79 WR-01 shape). What a step records is
 * everything the apply leaves behind:
 *   - `input`        the snapshot scan, the live scan, the live edits and the result applied,
 *   - `entryAfter`   the library entry for the case's watched app after the step (or `null`),
 *   - `emits`        the ordered `sendFrontendMessage` calls,
 *   - `reply`        what `applyRustRefreshResult` returned (`written`, `staleSkipped`),
 *   - `rust`         the scripted Rust requests the step made (the snapshot and live scans),
 *   - `storeWrites`  every store write, in order (which store, which op, which key),
 *   - `files`        `steam_library.json`, `steam_sync.json` and `steam_metadata.json` after the step
 *                    (parsed), and `fileSha256` (the digest of the exact bytes).
 *
 * The enrichment slice (`golden/enrichment`) drives `fetchMetadataIfNeeded` the same way: one
 * `steamcm_store_enrich` reply per attempt is scripted, and a reply can move the live install state
 * or `steam_metadata` while "the fetch runs" (RESEARCH Pitfall 3). It records the same fields; the
 * TypeScript persists no `steam_library` bytes for enrichment (site 2), and the step's `storeWrites`
 * and `fileSha256` show that.
 *
 * `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-20 candidate in
 * the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import { mkdirSync } from 'fs'
import { join } from 'path'
import type { SteamGameInfo } from 'common/types/steam'
import {
  RUST_STEAMCM_STORE_ENRICH,
  RUST_STEAMFILES_READ_LIBRARY_FOLDERS,
  RUST_STEAMFILES_SCAN_ACFS
} from 'common/types/sidecarTransport'
import type { RefreshResult } from 'backend/storeManagers/steam/cm/steamCmTypes'
import { fetchMetadataIfNeeded } from 'backend/storeManagers/steam/gameMetadata'
import type SteamGame from 'backend/storeManagers/steam/games'
import type { SteamMetadataCacheEntry } from 'backend/storeManagers/steam/stores'
import type { ScannedAcf } from 'backend/storeManagers/steam/localFiles/steamFilesTypes'
import {
  applyRustRefreshResult,
  buildRustRefreshInputs
} from 'backend/storeManagers/steam/library/rustRefresh'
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
  type OraclePlatform,
  type SteamLibOracleProfile,
  type SteamLibSeed
} from 'backend/testUtils/steamLibOracle/harness'

const MODE = steamLibGoldenMode()

/**
 * The floors the test itself carries (82 D-05): lowering a `MANIFEST.json` alone cannot weaken them.
 * The recorded count is the floor.
 */
export const REFRESH_APPLY_FLOOR = 11
export const ENRICHMENT_FLOOR = 8

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

const APP = '1000'

/** One native ACF on disk, as the scan reports it. Plain data, so the golden can rebuild it. */
interface AcfSpec {
  appId: string
  installdir: string
  sizeOnDisk: string
  buildid: string | null
  stateFlags: number
}

/** One Refresh apply: the world when the inputs were built, the world when the result lands. */
interface RefreshStep {
  /** The ACFs on disk when `buildRustRefreshInputs` reads the snapshot. */
  snapshot: AcfSpec[]
  /** The ACFs on disk when the result is applied (an install poll may have landed). */
  live: AcfSpec[]
  /** Library entries written to the live Map between the two (a breadcrumb, an install). */
  liveEntries?: SteamGameInfo[]
  /** `steam_metadata` entries written between the two (a verdict, a lazy enrichment). */
  liveMetadata?: Record<string, SteamMetadataCacheEntry>
  result: {
    games: SteamGameInfo[]
    metadataUpdates?: Record<string, SteamMetadataCacheEntry>
  }
}

interface RefreshCase {
  id: string
  /** The 90-CONTEXT D-12 gate item the case localises, or `none` (D-14). */
  tag: GateTag
  seed: SteamLibSeed
  platform?: OraclePlatform
  /** The app whose entry each step records after the apply. */
  watch: string
  steps: RefreshStep[]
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

function meta(
  extra: Partial<SteamMetadataCacheEntry> = {}
): SteamMetadataCacheEntry {
  return { art_cover: '', art_square: '', extra: { reqs: [] }, ...extra }
}

const acf = (appId: string, overrides: Partial<AcfSpec> = {}): AcfSpec => ({
  appId,
  installdir: 'TestGame',
  sizeOnDisk: '1048576',
  buildid: '100',
  stateFlags: 4,
  ...overrides
})

function seedOf(
  games: SteamGameInfo[],
  extra: Partial<SteamLibSeed> = {}
): SteamLibSeed {
  return { library: games, syncedAt: PINNED_NOW_MS - 60_000, ...extra }
}

function caseOf(
  id: string,
  seed: SteamLibSeed,
  steps: RefreshStep[],
  extra: Partial<Pick<RefreshCase, 'tag' | 'platform' | 'watch'>> = {}
): RefreshCase {
  return {
    id: `refresh_apply--${id}`,
    tag: extra.tag ?? 'refresh-during-install',
    seed,
    ...(extra.platform ? { platform: extra.platform } : {}),
    watch: extra.watch ?? APP,
    steps
  }
}

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

function refreshCases(): RefreshCase[] {
  const NATIVE_INSTALLED = {
    is_installed: true,
    install: {
      install_path: '/fake/steam/steamapps/common/TestGame',
      install_size: '1 MiB',
      platform: 'Mac',
      version: '100'
    }
  } as const
  const crumb = {
    steamResumePending: true,
    steamResumeTargetSteamappsDir: '/fake/steam/steamapps',
    steamResumeInstalldir: 'TestGame'
  }
  const emptyRefresh = (games: SteamGameInfo[]): RefreshStep => ({
    snapshot: [],
    live: [],
    result: { games }
  })
  // 409 synthetic entries (the size of a real large library), ids 5000 to 5408.
  const large = Array.from({ length: 409 }, (_, i) => owned(String(5000 + i)))

  return [
    // The tracer: Rust assembled the entry from a snapshot that saw nothing installed; the install
    // landed during the op. The overlay keeps the live install fields.
    caseOf(
      'install-moved-during-refresh',
      seedOf([owned(APP)], { metadata: { [APP]: meta() } }),
      [
        {
          snapshot: [],
          live: [acf(APP)],
          result: {
            games: [owned(APP, { art_cover: 'https://example.invalid/cover' })],
            metadataUpdates: {
              [APP]: meta({ art_cover: 'https://example.invalid/cover' })
            }
          }
        }
      ]
    ),
    // The reverse: the snapshot saw an install, the uninstall landed during the op.
    caseOf(
      'uninstalled-during-refresh',
      seedOf([owned(APP, NATIVE_INSTALLED)]),
      [
        {
          snapshot: [acf(APP)],
          live: [],
          result: { games: [owned(APP, NATIVE_INSTALLED)] }
        }
      ]
    ),
    // An install that was cancelled halfway during the op: the live ACF is not fully installed.
    caseOf('install-incomplete-during-refresh', seedOf([owned(APP)]), [
      {
        snapshot: [],
        live: [acf(APP, { stateFlags: 1026 })],
        result: { games: [owned(APP)] }
      }
    ]),
    // Nothing moved: Rust's install fields (here a size Rust formatted itself) are kept untouched.
    caseOf(
      'install-unchanged-keeps-rust-fields',
      seedOf([owned(APP, NATIVE_INSTALLED)]),
      [
        {
          snapshot: [acf(APP)],
          live: [acf(APP)],
          result: {
            games: [
              owned(APP, {
                ...NATIVE_INSTALLED,
                install: { ...NATIVE_INSTALLED.install, install_size: '2 MiB' }
              })
            ]
          }
        }
      ]
    ),
    // A brand-new owned game: absent from the library, present in the result.
    caseOf(
      'new-entry',
      seedOf([owned(APP)]),
      [emptyRefresh([owned(APP), owned('2000')])],
      { watch: '2000' }
    ),
    // Absent from the result: today's `library.clear()` drops it.
    caseOf(
      'entry-removed',
      seedOf([owned(APP), owned('2000')], {
        metadata: { [APP]: meta() }
      }),
      [emptyRefresh([owned('2000')])]
    ),
    // A live install-start breadcrumb survives the Refresh.
    caseOf('breadcrumb-carried', seedOf([owned(APP)]), [
      {
        snapshot: [],
        live: [],
        liveEntries: [owned(APP, { install: crumb })],
        result: { games: [owned(APP)] }
      }
    ]),
    // A mac_arch verdict lands in steam_metadata during the op: Rust's update for that app is stale.
    caseOf(
      'mac-arch-during-refresh',
      seedOf([owned(APP, NATIVE_INSTALLED)], { metadata: { [APP]: meta() } }),
      [
        {
          snapshot: [acf(APP)],
          live: [acf(APP)],
          liveMetadata: {
            [APP]: meta({ mac_arch: '32', mac_arch_source: 'macho' })
          },
          result: {
            games: [owned(APP, NATIVE_INSTALLED)],
            metadataUpdates: {
              [APP]: meta({ art_cover: 'https://example.invalid/cover' })
            }
          }
        }
      ]
    ),
    // A game Steam no longer lists.
    caseOf('delisted', seedOf([owned(APP)], { metadata: { [APP]: meta() } }), [
      {
        snapshot: [],
        live: [],
        result: {
          games: [owned(APP, { is_delisted: true })],
          metadataUpdates: { [APP]: meta({ is_delisted: true }) }
        }
      }
    ]),
    // Idempotency: the same result applied twice leaves the same bytes.
    caseOf(
      'unchanged-entry',
      seedOf([owned(APP)], { metadata: { [APP]: meta() } }),
      [
        {
          snapshot: [],
          live: [],
          result: {
            games: [owned(APP, { art_cover: 'https://example.invalid/cover' })],
            metadataUpdates: {
              [APP]: meta({ art_cover: 'https://example.invalid/cover' })
            }
          }
        },
        {
          snapshot: [],
          live: [],
          result: {
            games: [owned(APP, { art_cover: 'https://example.invalid/cover' })],
            metadataUpdates: {
              [APP]: meta({ art_cover: 'https://example.invalid/cover' })
            }
          }
        }
      ]
    ),
    // 409 entries: one steam_library write and one steam_sync write, not one per entry.
    caseOf('large-library-409', seedOf([]), [emptyRefresh(large)], {
      watch: '5000'
    })
  ]
}

const CASES: RefreshCase[] = refreshCases()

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

/** The scan reply for `specs`, every record in the library folder inside the profile. */
function scanRecords(specs: AcfSpec[], steamappsDir: string): ScannedAcf[] {
  return specs.map((s) => ({
    steamappsDir,
    fileName: `appmanifest_${s.appId}.acf`,
    record: {
      appid: s.appId,
      name: `Test Game ${s.appId}`,
      installdir: s.installdir,
      stateFlags: s.stateFlags,
      stateFlagsRaw: String(s.stateFlags),
      sizeOnDisk: s.sizeOnDisk,
      buildid: s.buildid,
      lastOwner: null,
      bytesDownloaded: null,
      bytesToDownload: null,
      bytesStaged: null,
      bytesToStage: null,
      targetBuildId: null,
      scheduledAutoUpdate: null,
      betaKey: null,
      installedDepots: []
    }
  }))
}

async function runRefreshCase(c: RefreshCase): Promise<unknown> {
  return withSteamLibOracleProfile(
    async (p: SteamLibOracleProfile) => {
      const library = join(p.home, 'steam-lib')
      const steamappsDir = join(library, 'steamapps')
      mkdirSync(steamappsDir, { recursive: true })
      p.deps.config.setSetting('defaultSteamPath', join(p.home, 'Steam'), {
        configStore: p.deps.stores.kvs.configStore
      })
      p.scriptRust(RUST_STEAMFILES_READ_LIBRARY_FOLDERS, {
        exists: true,
        parsed: true,
        readError: null,
        paths: [library]
      })
      let onDisk: AcfSpec[] = []
      p.scriptRust(RUST_STEAMFILES_SCAN_ACFS, () => ({
        records: scanRecords(onDisk, steamappsDir),
        skipped: [],
        missingDirs: []
      }))

      seedSteamLibraryState(p.deps, c.seed)
      const live = steamLibraryTestHandle(p.deps.steamSession.libraryState)
      p.takeRecorded()

      const steps: unknown[] = []
      for (const step of c.steps) {
        onDisk = step.snapshot
        const inputs = await buildRustRefreshInputs(p.deps)
        // The Refresh runs for up to 150 s. What lands meanwhile:
        onDisk = step.live
        for (const entry of step.liveEntries ?? []) {
          live.set(entry.app_name, entry)
        }
        for (const [id, entry] of Object.entries(step.liveMetadata ?? {})) {
          p.deps.stores.steam.steamMetadataStore.set(id, entry)
        }
        const result: RefreshResult = {
          ...RESULT_SHELL,
          games: step.result.games,
          metadataUpdates: step.result.metadataUpdates ?? {}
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
        const { emits, rust, storeWrites } = p.takeRecorded()
        steps.push({
          input: {
            snapshot: step.snapshot,
            live: step.live,
            ...(step.liveEntries ? { liveEntries: step.liveEntries } : {}),
            ...(step.liveMetadata ? { liveMetadata: step.liveMetadata } : {}),
            result: {
              games: step.result.games,
              metadataUpdates: step.result.metadataUpdates ?? {}
            }
          },
          entryAfter: plain(live.get(c.watch)) ?? null,
          emits,
          reply: outcome,
          rust,
          storeWrites,
          ...recordFiles(p.userData, p.home)
        })
      }
      return normalisePaths({ tag: c.tag, seed: c.seed, steps }, p.home)
    },
    { platform: c.platform }
  )
}

// ---------------------------------------------------------------------------------------------
// The enrichment slice
// ---------------------------------------------------------------------------------------------

/** One `steamcm_store_enrich` reply, and what lands while that fetch runs. */
interface EnrichReply {
  reply: unknown
  /** Library entries written to the live Map during the fetch (an install poll landing). */
  liveEntries?: SteamGameInfo[]
  /** `steam_metadata` entries written during the fetch (a Refresh capture, a verdict). */
  liveMetadata?: Record<string, SteamMetadataCacheEntry>
}

interface EnrichCase {
  id: string
  tag: GateTag
  seed: SteamLibSeed
  platform?: OraclePlatform
  appId: string
  /** The entry `fetchMetadataIfNeeded` is handed (the caller's view of the game). */
  current: SteamGameInfo
  /** One per `steamcm_store_enrich` call, consumed in order. */
  replies: EnrichReply[]
}

const enrichCase = (
  id: string,
  seed: SteamLibSeed,
  current: SteamGameInfo,
  replies: EnrichReply[],
  tag: GateTag = 'none'
): EnrichCase => ({
  id: `enrichment--${id}`,
  tag,
  seed,
  appId: current.app_name,
  current,
  replies
})

const COVER = 'https://example.invalid/enriched-cover'

function enrichCases(): EnrichCase[] {
  const installedEntry = owned(APP, {
    is_installed: true,
    install: {
      install_path: '/fake/steam/steamapps/common/TestGame',
      install_size: '1 MiB',
      platform: 'Mac',
      version: '100'
    }
  })
  const enriched = (
    game: SteamGameInfo,
    entry = meta({ art_cover: COVER })
  ) => ({
    ok: true,
    result: {
      kind: 'enriched',
      entry,
      game: { ...game, art_cover: COVER }
    }
  })
  const base = owned(APP)
  return [
    enrichCase('existing-entry', seedOf([base]), base, [
      { reply: enriched(base) }
    ]),
    // RESEARCH Pitfall 3: the install lands during the fetch; the merge was built from the entry
    // read before it, and the TS writes that whole entry over the live one.
    enrichCase(
      'install-moved-during-fetch',
      seedOf([base]),
      base,
      [{ reply: enriched(base), liveEntries: [installedEntry] }],
      'refresh-during-install'
    ),
    // No library entry: the caller still hands one in.
    enrichCase('absent-entry', seedOf([]), base, [{ reply: enriched(base) }]),
    // A concurrent metadata write makes the merge stale: re-run on the fresh entry, then write.
    enrichCase(
      'metadata-written-during-fetch',
      seedOf([base], { metadata: { [APP]: meta() } }),
      base,
      [
        {
          reply: enriched(base),
          liveMetadata: { [APP]: meta({ mac_arch: '64' }) }
        },
        { reply: enriched(base, meta({ art_cover: COVER, mac_arch: '64' })) }
      ]
    ),
    // Stale on both attempts: nothing is written and the next enrichment picks it up.
    enrichCase(
      'stale-twice',
      seedOf([base], { metadata: { [APP]: meta() } }),
      base,
      [
        {
          reply: enriched(base),
          liveMetadata: { [APP]: meta({ mac_arch: '64' }) }
        },
        {
          reply: enriched(base),
          liveMetadata: { [APP]: meta({ mac_arch: '32' }) }
        }
      ]
    ),
    enrichCase('delisted', seedOf([base]), base, [
      {
        reply: {
          ok: true,
          result: {
            kind: 'delisted',
            entry: meta({ is_delisted: true }),
            game: { ...base, is_delisted: true }
          }
        }
      }
    ]),
    enrichCase('no-data', seedOf([base]), base, [
      { reply: { ok: true, result: { kind: 'noData' } } }
    ]),
    enrichCase('fetch-failed', seedOf([base]), base, [
      { reply: { ok: false, kind: 'http' } }
    ])
  ]
}

const ENRICH_CASES: EnrichCase[] = enrichCases()

async function runEnrichCase(c: EnrichCase): Promise<unknown> {
  return withSteamLibOracleProfile(
    async (p: SteamLibOracleProfile) => {
      seedSteamLibraryState(p.deps, c.seed)
      const live = steamLibraryTestHandle(p.deps.steamSession.libraryState)
      let call = 0
      p.scriptRust(RUST_STEAMCM_STORE_ENRICH, () => {
        const scripted = c.replies[call]
        call++
        if (!scripted) throw new Error(`unscripted enrich call ${call}`)
        // What lands while the fetch runs.
        for (const entry of scripted.liveEntries ?? []) {
          live.set(entry.app_name, entry)
        }
        for (const [id, entry] of Object.entries(scripted.liveMetadata ?? {})) {
          p.deps.stores.steam.steamMetadataStore.set(id, entry)
        }
        return scripted.reply
      })
      p.takeRecorded()

      // The known-fix directories move inside the profile: no catalogue of the machine that records a
      // golden may decide the `knownFixMac32` argument sent to Rust.
      const fixes = join(p.home, 'fixes')
      const deps = {
        ...p.deps,
        paths: {
          ...p.deps.paths,
          fixesPath: fixes,
          localFixesPath: join(fixes, 'local'),
          bundledFixesPath: join(fixes, 'bundled')
        }
      }
      const steamGame = { appId: c.appId, deps } as unknown as SteamGame
      await fetchMetadataIfNeeded(steamGame, c.current)
      const { emits, rust, storeWrites } = p.takeRecorded()
      const step = {
        input: { appId: c.appId, current: c.current, replies: c.replies },
        entryAfter: plain(live.get(c.appId)) ?? null,
        emits,
        reply: null,
        rust,
        storeWrites,
        ...recordFiles(p.userData, p.home)
      }
      return normalisePaths({ tag: c.tag, seed: c.seed, steps: [step] }, p.home)
    },
    { platform: c.platform }
  )
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

describe('steam refresh apply oracle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    writeOrCompareGolden('refresh_apply', c.id, await runRefreshCase(c), MODE)
  })

  it('has a case list at or above the floor, one golden per case, and a manifest that agrees', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest('refresh_apply', ids, REFRESH_APPLY_FLOOR, MODE)
    assertManifest('refresh_apply', ids, REFRESH_APPLY_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('refresh_apply', REFRESH_APPLY_FLOOR)
  })

  it('tags every case with a D-12 gate item or none', () => {
    for (const c of CASES) expect(GATE_TAGS).toContain(c.tag)
  })

  it('keeps the install that landed during the Refresh (the overlay)', async () => {
    const c = CASES.find(
      (x) => x.id === 'refresh_apply--install-moved-during-refresh'
    )
    expect(c).toBeDefined()
    const recorded = (await runRefreshCase(c as RefreshCase)) as {
      steps: {
        entryAfter: { is_installed: boolean } | null
        files: { steam_sync: { syncedAt?: number } | null }
        emits: { channel: string }[]
      }[]
    }
    const [step] = recorded.steps
    expect(step?.entryAfter?.is_installed).toBe(true)
    expect(step?.files.steam_sync?.syncedAt).toBe(PINNED_NOW_MS)
    expect(step?.emits.map((e) => e.channel)).toEqual(['pushGameToLibrary'])
  })

  it('applies the same result twice to byte-identical files', async () => {
    const c = CASES.find((x) => x.id === 'refresh_apply--unchanged-entry')
    const recorded = (await runRefreshCase(c as RefreshCase)) as {
      steps: { fileSha256: unknown; entryAfter: unknown }[]
    }
    expect(recorded.steps).toHaveLength(2)
    expect(recorded.steps[1]?.fileSha256).toEqual(recorded.steps[0]?.fileSha256)
    expect(recorded.steps[1]?.entryAfter).toEqual(recorded.steps[0]?.entryAfter)
  })

  it('writes steam_library once and steam_sync once for 409 entries', async () => {
    const c = CASES.find((x) => x.id === 'refresh_apply--large-library-409')
    const recorded = (await runRefreshCase(c as RefreshCase)) as {
      steps: {
        emits: { channel: string }[]
        storeWrites: { store: string; key?: string }[]
      }[]
    }
    const [step] = recorded.steps
    // Each write is followed by its `__timestamp.<key>` bookkeeping frame; count the value writes.
    const valueWrites = (store: string) =>
      (step?.storeWrites ?? []).filter(
        (w) => w.store === store && !w.key?.startsWith('__timestamp.')
      )
    expect(valueWrites('store_cache/steam_library')).toHaveLength(1)
    expect(valueWrites('store_cache/steam_sync')).toHaveLength(1)
    expect(step?.emits).toHaveLength(409)
  })

  it('records a stale-snapshot install overlay for each of the three install moves', async () => {
    const after = async (id: string) =>
      (
        (await runRefreshCase(
          CASES.find((x) => x.id === id) as RefreshCase
        )) as { steps: { entryAfter: SteamGameInfo | null }[] }
      ).steps[0]?.entryAfter
    expect(
      (await after('refresh_apply--uninstalled-during-refresh'))?.is_installed
    ).toBe(false)
    expect(
      (await after('refresh_apply--install-incomplete-during-refresh'))?.install
    ).toMatchObject({ steamResumePending: true })
    expect(
      (await after('refresh_apply--breadcrumb-carried'))?.install
    ).toMatchObject({ steamResumePending: true })
  })

  it('removes an entry the result does not carry', async () => {
    const c = CASES.find((x) => x.id === 'refresh_apply--entry-removed')
    const recorded = (await runRefreshCase(c as RefreshCase)) as {
      steps: { entryAfter: unknown }[]
    }
    expect(recorded.steps[0]?.entryAfter).toBeNull()
  })

  it('skips the metadata update a verdict made stale', async () => {
    const c = CASES.find(
      (x) => x.id === 'refresh_apply--mac-arch-during-refresh'
    )
    const recorded = (await runRefreshCase(c as RefreshCase)) as {
      steps: { reply: { written: number; staleSkipped: number } }[]
    }
    expect(recorded.steps[0]?.reply).toEqual({ written: 0, staleSkipped: 1 })
  })
})

describe('steam enrichment oracle', () => {
  it.each(ENRICH_CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    writeOrCompareGolden('enrichment', c.id, await runEnrichCase(c), MODE)
  })

  it('has a case list at or above the floor, one golden per case, and a manifest that agrees', () => {
    const ids = ENRICH_CASES.map((c) => c.id)
    syncManifest('enrichment', ids, ENRICHMENT_FLOOR, MODE)
    assertManifest('enrichment', ids, ENRICHMENT_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('enrichment', ENRICHMENT_FLOOR)
  })

  it('tags every case with a D-12 gate item or none', () => {
    for (const c of ENRICH_CASES) expect(GATE_TAGS).toContain(c.tag)
  })

  it('persists no steam_library bytes for enrichment (site 2)', async () => {
    for (const c of ENRICH_CASES) {
      const recorded = (await runEnrichCase(c)) as {
        steps: { storeWrites: { store: string }[] }[]
      }
      expect(
        recorded.steps[0]?.storeWrites.filter(
          (w) => w.store === 'store_cache/steam_library'
        )
      ).toEqual([])
    }
  })

  it('overwrites an install that landed during the fetch with the stale snapshot entry (Pitfall 3)', async () => {
    const c = ENRICH_CASES.find(
      (x) => x.id === 'enrichment--install-moved-during-fetch'
    )
    const recorded = (await runEnrichCase(c as EnrichCase)) as {
      steps: { entryAfter: SteamGameInfo | null }[]
    }
    expect(recorded.steps[0]?.entryAfter?.is_installed).toBe(false)
  })
})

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
 * `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-20 candidate in
 * the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import { mkdirSync } from 'fs'
import { join } from 'path'
import type { SteamGameInfo } from 'common/types/steam'
import {
  RUST_STEAMFILES_READ_LIBRARY_FOLDERS,
  RUST_STEAMFILES_SCAN_ACFS
} from 'common/types/sidecarTransport'
import type { RefreshResult } from 'backend/storeManagers/steam/cm/steamCmTypes'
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
export const REFRESH_APPLY_FLOOR = 1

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
    )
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
})

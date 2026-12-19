/**
 * Phase 68 D-01 ratchet: every persisted-store construction in production backend
 * code declares `kind: 'cache' | 'user-state'` at the call site.
 *
 * The required constructor parameter makes omission a compile error; this test is the
 * other half. It scans COMMENT-STRIPPED source (the `fakeHomeIsolation.test.ts` idiom),
 * so a docstring that mentions `kind: 'cache'` cannot satisfy it, and it compares the
 * scanned name -> kind table to EXPECTED_KINDS in both directions, so adding, removing
 * or reclassifying a store forces an explicit kind decision here.
 */
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { join, relative, sep } from 'node:path'

import { stripSourceComments } from '../testUtils/stripSourceComments'

type Kind = 'cache' | 'user-state'

const REPO_ROOT = join(__dirname, '..', '..', '..')
const BACKEND_ROOT = join(REPO_ROOT, 'src', 'backend')
const FRONTEND_STORES = join(
  REPO_ROOT,
  'src',
  'frontend',
  'helpers',
  'stores.ts'
)
const PRUNED_DIRS = new Set([
  '__tests__',
  '__mocks__',
  'testUtils',
  'node_modules',
  'build',
  'dist'
])

/** The class definitions construct `new Store` themselves; they are not call sites. */
const EXEMPT_FILES: readonly { file: string; reason: string }[] = [
  {
    file: 'src/backend/typed_store.ts',
    reason: 'defines TypeCheckedStoreBackend; no store construction of its own'
  },
  {
    file: 'src/backend/cache.ts',
    reason: 'defines CacheStore; no store construction of its own'
  }
]

/** `StoreStructure` entries with no backend construction at all. */
const EXEMPT_NAMES: readonly { name: string; reason: string }[] = [
  {
    name: 'fontsStore',
    reason:
      'has a StoreStructure entry but no construction (see sidecar/storeRegistration.ts)'
  }
]

// 51 -> 50 at Phase 86 plan 86-17 (2026-11-23): the walk found 52 constructions at the start of the
// plan; deleting storeSearch/stores.ts removed exactly two (itad_prices, itad_steam_gids), leaving 50.
// The floor tracks the construction list that plan shrank; it is not lowered to turn a run green.
// 50 -> 47 at Phase 86 plan 86-24 (2026-11-23): deleting wiki_game_info/stores.ts (umu, wikigameinfo) and
// crossover_index/stores.ts (crossover_index) removed exactly three constructions, leaving 47. The floor
// tracks the construction list that plan shrank; it is not lowered to turn a run green.
// 47 -> 46 at Phase 87 plan 87-37 (2026-11-24): deleting wine/manager/stores.ts removed exactly one construction
// (wineDownloaderInfoStore), leaving 46. The floor tracks the construction list that plan shrank; it is not
// lowered to turn a run green.
// 46 -> 45 at Phase 87 plan 87-56c (2026-11-24): deleting engine/engineNoticeStore.ts removed exactly one construction
// (steam_engine_notices), leaving 45. The floor tracks the construction list that plan shrank; it is not lowered to turn a
// run green.
// 45 -> 43 at Phase 88.1 plan 88.1-18 (2026-11-26): deleting utils/systeminfo/gpu/pci_ids.ts removed exactly two
// constructions (pci_ids_device, pci_ids_vendor), leaving 43. The floor tracks the construction list that plan shrank;
// it is not lowered to turn a run green.
// 43 -> 41 at Phase 89 plan 89-20 (2026-11-29): deleting the steam_library and steam_sync CacheStore constructions in
// steam/stores.ts removed exactly two, leaving 41; the file keeps its other constructions, so the file floor stays. The
// floor tracks the construction list that plan shrank; it is not lowered to turn a run green.
// 41 -> 40 at Phase 90.1 plan 90.1-26 (2026-12-04): deleting the steam_update_prompt_ack CacheStore construction in
// steam/stores.ts removed exactly one, leaving 40; the file keeps its other constructions, so the file floor stays.
// 40 -> 39 at Phase 90.2 plan 90.2-25 (2026-12-05): deleting the steam_pending_adoption CacheStore construction in
// steam/stores.ts removed exactly one, leaving 39; the file keeps its other constructions, so the file floor stays.
// 39 -> 29 at Phase 94 plan 94-30 (2026-12-07): deleting humble/stores.ts removed ten CacheStore constructions
// (humble_library, humble_sync, humble_revealed, humble_ownership_override, humble_gifted_at, humble_audit,
// humble_local_redeemed, humble_notified_expiration, humble_settle_declined, humble_steam_appid), leaving 29; the
// humbleConfigStore construction moved with its factory to stores/humbleConfigStore.ts, so the file floor stays.
// 29 -> 25 at Phase 91.2 plan 91.2-14 (2026-12-10): deleting the four Epic CacheStore constructions in legendary/stores.ts
// (legendary_library, legendary_install_info, legendary_games_override, legendary_gameinfo) removed exactly four, leaving 25; the
// file keeps legendaryConfigStore, so the file floor stays. The floor tracks the construction list that plan shrank; it is not
// lowered to turn a run green.
// 25 -> 17 at Phase 92.1 plan 92.1-16 (2026-12-14): deleting the eight GOG constructions in gog/stores.ts (gogInstalledGamesStore,
// gogSyncStore, gogPrivateBranches and the gog_library, gog_api_info, gog_achievements, gog_install_info and gog_playtime_sync_queue
// CacheStores) removed exactly eight, leaving 17; gogConfigStore moved with its factory to stores/gogConfigStore.ts, so the file floor
// stays. The floor tracks the construction list that plan shrank; it is not lowered to turn a run green.
// 17 -> 13 at Phase 92.3 plan 92.3-20 (2026-12-17): deleting the four config store constructions (gogConfigStore in stores/gogConfigStore.ts,
// humbleConfigStore in stores/humbleConfigStore.ts, legendaryConfigStore in legendary/stores.ts and nileConfigStore in nile/stores.ts) removed
// exactly four, leaving 13. The three files whose only construction it was are deleted, so the file floor drops with them below. The floor tracks
// the construction list that plan shrank; it is not lowered to turn a run green.
// 13 -> 12 at Phase 93 plan 93-21 (2026-12-17): deleting downloadmanager/stores.ts removed exactly one construction (downloadManager),
// leaving 12. The floor tracks the construction list that plan shrank; it is not lowered to turn a run green.
// 12 -> 11 at Phase 98.1 plan 98.1-10 (2026-12-19): deleting runsForMe/stores.ts removed exactly one construction (runsForMeStore).
// 11 -> 9 at Phase 98.2 plan 98.2-23 (2026-12-20): deleting nile/stores.ts removed exactly two constructions (nile_library and
// nile_install_info).
const MIN_CONSTRUCTIONS = 9
// 15 -> 13 at Phase 86 plan 86-24 (2026-11-23): the same two deleted files, wiki_game_info/stores.ts and
// crossover_index/stores.ts, were two of the files holding a construction.
// 13 -> 12 at Phase 87 plan 87-37 (2026-11-24): wine/manager/stores.ts was one of the files holding a construction.
// 12 -> 11 at Phase 87 plan 87-56c (2026-11-24): engine/engineNoticeStore.ts was one of the files holding a construction.
// 11 -> 10 at Phase 88.1 plan 88.1-18 (2026-11-26): utils/systeminfo/gpu/pci_ids.ts was one of the files holding a construction.
// 10 -> 7 at Phase 92.3 plan 92.3-20 (2026-12-17): stores/gogConfigStore.ts, stores/humbleConfigStore.ts and legendary/stores.ts were three of
// the files holding a construction (nile/stores.ts keeps its two CacheStores).
// 7 -> 6 at Phase 93 plan 93-21 (2026-12-17): downloadmanager/stores.ts was one of the files holding a construction.
// 6 -> 5 at Phase 98.1 plan 98.1-10 (2026-12-19): runsForMe/stores.ts was one of the files holding a construction.
// 5 -> 4 at Phase 98.2 plan 98.2-23 (2026-12-20): nile/stores.ts was one of the files holding a construction.
const MIN_FILES_WITH_CONSTRUCTION = 4
const MIN_MIRRORS = 10

// This is a shrink-and-grow equality ratchet. Never widen it to admit a failing case
// without making the kind decision: cache = discarded on a shape-changing version bump,
// user-state = migrated, never discarded (D-01).
const EXPECTED_KINDS: Record<string, Kind> = {
  // TypeCheckedStoreBackend (7)
  // 93-21: `downloadManager` (user-state) lost its TS registration with the TS download queue; its `storeTable.json` row stays for
  // the Rust host (`EXTRA_ROWS`).
  configStore: 'user-state',
  timestampStore: 'user-state',
  steamConfigStore: 'user-state',
  steamBottleConfigStore: 'user-state',
  sideloadedStore: 'user-state',
  macArchStore: 'user-state',
  // CacheStore (29)
  steam_metadata: 'cache',
  steam_known_fix_reports: 'user-state',
  // quick 261117-p38: a derivable "Launch without Steam" eligibility verdict (appId ->
  // verdict), recomputed from the install on demand, so cache, not user state.
  steam_direct_launch_verdict: 'cache'
  // 87-56c: `steam_engine_notices` (user-state) lost its TS store with the engine directory; its `storeTable.json` row stays for
  // the Rust host (`EXTRA_ROWS`), so it is no longer a TS declaration named here.
  // 90.1-26: `steam_update_prompt_ack` (user-state, Phase 74 D-06) lost its TS store the same way, with updatePromptAck.ts.
  // 98.2-23: `nile_library` (user-state) and `nile_install_info` (cache) lost their TS stores with `utils.ts` `clearCache`;
  // their `storeTable.json` rows stay for the Rust host (`EXTRA_ROWS`).
  // 92.1-16: the eight GOG stores bar `gogConfigStore` (gogInstalledGamesStore, gogSyncStore, gogPrivateBranches, gog_library,
  // gog_api_info, gog_achievements, gog_install_info, gog_playtime_sync_queue) lost their TS stores with the GOG TypeScript; their
  // `storeTable.json` rows stay for the Rust host (`EXTRA_ROWS`), so they are no longer TS declarations named here.
  // 92.3-20: the four account config stores (gogConfigStore, humbleConfigStore, legendaryConfigStore, nileConfigStore) lost their TS
  // registrations with the TS sign-in probe pass; their `storeTable.json` rows stay for the Rust host (`EXTRA_ROWS`).
  // 94-30: the ten `humble_*` caches (library, sync, revealed, ownership_override, gifted_at, audit, local_redeemed,
  // notified_expiration, settle_declined, steam_appid) lost their TS stores with src/backend/humble/; their
  // `storeTable.json` rows stay for the Rust host (`EXTRA_ROWS`), so they are no longer TS declarations named here.
}

// 92.3-20: `humbleConfigStore` lost its TS registration (Rust opens `humble_store/config.json`; its `storeTable.json` row stays token-bearing).
const EXPECTED_TOKEN_BEARING = ['steamBottleConfigStore', 'steamConfigStore']

interface Construction {
  file: string
  line: number
  name: string
  kind: Kind | undefined
  tokenBearing: boolean
}

function walk(dir: string, out: string[] = []): string[] {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.isDirectory()) {
      if (!PRUNED_DIRS.has(entry.name)) walk(join(dir, entry.name), out)
    } else if (entry.name.endsWith('.ts') && !entry.name.endsWith('.test.ts')) {
      out.push(join(dir, entry.name))
    }
  }
  return out
}

/** Text between the opening paren at `open` and its balanced close, string-aware. */
function balancedArgs(src: string, open: number): string {
  let depth = 0
  let quote: string | null = null
  for (let i = open; i < src.length; i++) {
    const c = src[i]
    if (quote) {
      if (c === '\\') i++
      else if (c === quote) quote = null
      continue
    }
    if (c === "'" || c === '"' || c === '`') quote = c
    else if (c === '(') depth++
    else if (c === ')' && --depth === 0) return src.slice(open + 1, i)
  }
  return src.slice(open + 1)
}

const CONSTRUCTION =
  /new\s+(?:CacheStore|TypeCheckedStoreBackend)\s*(?:<[^()]*?>)?\s*\(/g

function scan(): { constructions: Construction[]; filesScanned: number } {
  const exempt = new Set(EXEMPT_FILES.map((e) => e.file))
  const constructions: Construction[] = []
  const files = walk(BACKEND_ROOT)
  for (const abs of files) {
    const rel = relative(REPO_ROOT, abs).split(sep).join('/')
    if (exempt.has(rel)) continue
    const src = stripSourceComments(readFileSync(abs, 'utf8'))
    for (const m of src.matchAll(CONSTRUCTION)) {
      const open = (m.index ?? 0) + m[0].length - 1
      const args = balancedArgs(src, open)
      const name = /^\s*['"]([^'"]+)['"]/.exec(args)?.[1] ?? '<non-literal>'
      const kind = /kind:\s*'(cache|user-state)'/.exec(args)?.[1] as
        | Kind
        | undefined
      constructions.push({
        file: rel,
        line: src.slice(0, m.index).split('\n').length,
        name,
        kind,
        tokenBearing: /tokenBearing:\s*true/.test(args)
      })
    }
  }
  return { constructions, filesScanned: files.length }
}

const { constructions, filesScanned } = scan()
const scannedKinds: Record<string, Kind> = {}
for (const c of constructions) if (c.kind) scannedKinds[c.name] = c.kind

describe('store kind declarations (D-01)', () => {
  test('no construction lacks a valid kind', () => {
    const offenders = constructions
      .filter((c) => !c.kind)
      .map((c) => `${c.file}:${c.line} (${c.name})`)
    expect(offenders).toEqual([])
  })

  test('anti-vacuity: the walk found the constructions it should', () => {
    expect(filesScanned).toBeGreaterThan(100)
    expect(constructions.length).toBeGreaterThanOrEqual(MIN_CONSTRUCTIONS)
    expect(
      new Set(constructions.map((c) => c.file)).size
    ).toBeGreaterThanOrEqual(MIN_FILES_WITH_CONSTRUCTION)
  })

  test('no two constructions share a name', () => {
    const names = constructions.map((c) => c.name)
    expect(names.filter((n, i) => names.indexOf(n) !== i)).toEqual([])
  })

  test('the scanned name -> kind table equals EXPECTED_KINDS exactly', () => {
    expect(scannedKinds).toEqual(EXPECTED_KINDS)
  })

  test('exempt files still exist', () => {
    for (const e of EXEMPT_FILES) {
      expect({
        file: e.file,
        exists: existsSync(join(REPO_ROOT, e.file))
      }).toEqual({ file: e.file, exists: true })
    }
  })

  test('fontsStore is exempt by name because it really has no construction', () => {
    for (const e of EXEMPT_NAMES) {
      expect(constructions.map((c) => c.name)).not.toContain(e.name)
      expect(Object.keys(EXPECTED_KINDS)).not.toContain(e.name)
    }
  })
})

describe('classification (D-02, D-13, D-14)', () => {
  test('tokenBearing is declared on exactly the steam and humble config stores (D-13)', () => {
    expect(
      constructions
        .filter((c) => c.tokenBearing)
        .map((c) => c.name)
        .sort()
    ).toEqual(EXPECTED_TOKEN_BEARING)
  })

  test.each(['sideloadedStore'])(
    'D-02 library store %s is user-state',
    (name) => {
      expect(scannedKinds[name]).toBe('user-state')
    }
  )

  test.each(['steam_known_fix_reports', 'macArchStore'])(
    'D-14 store %s is user-state',
    (name) => {
      expect(scannedKinds[name]).toBe('user-state')
    }
  )

  test('steamConfigStore and steamBottleConfigStore share a file and a kind', () => {
    expect(scannedKinds.steamConfigStore).toBe(
      scannedKinds.steamBottleConfigStore
    )
  })
})

describe('renderer mirror parity (D-02)', () => {
  const src = stripSourceComments(readFileSync(FRONTEND_STORES, 'utf8'))
  const mirrors = [
    ...src.matchAll(
      /new\s+(?:CacheStore|TypeCheckedStoreFrontend)\s*(?:<[^()]*?>)?\s*\(\s*['"]([^'"]+)['"]/g
    )
  ].map((m) => m[1] ?? '')

  test('anti-vacuity: mirrors were parsed', () => {
    expect(mirrors.length).toBeGreaterThanOrEqual(MIN_MIRRORS)
  })

  // A store whose TS registration a Phase 86 plan deleted (86-11: `gameOverridesStore`) keeps its
  // renderer mirror, and its kind now lives only on its `storeTable.json` row (D-29 row 5).
  const tableKinds = new Map<string, Kind>(
    (
      JSON.parse(
        readFileSync(
          join(REPO_ROOT, 'src', 'common', 'types', 'ipc', 'storeTable.json'),
          'utf8'
        )
      ) as { rows: { tsNames: string[]; kind: Kind }[] }
    ).rows.flatMap((row) =>
      row.tsNames.map((name): [string, Kind] => [name, row.kind])
    )
  )

  test('every mirror maps to a backend declaration or a store-table row with a kind', () => {
    expect(
      mirrors.filter((n) => !(n in EXPECTED_KINDS) && !tableKinds.has(n))
    ).toEqual([])
  })

  test('a mirror with no backend declaration is a store-table row of a known kind', () => {
    const rustOwned = mirrors.filter((n) => !(n in EXPECTED_KINDS))
    expect(rustOwned).toContain('gameOverridesStore')
    expect(tableKinds.get('gameOverridesStore')).toBe('user-state')
    for (const name of rustOwned) {
      expect(['cache', 'user-state']).toContain(tableKinds.get(name))
    }
  })

  // 98.2-23: the Amazon library mirror has no TS construction any more; its kind is its store-table row's.
  test.each(['nile_library'])(
    'library mirror %s exists and is user-state',
    (name) => {
      expect(mirrors).toContain(name)
      expect(tableKinds.get(name)).toBe('user-state')
    }
  )

  // 89-20 (D-28): the TS constructions of steam_library and steam_sync are deleted; the rows stay for the Rust host.
  // 90.2-25: steam_pending_adoption the same way (the adoption watch list is Rust's).
  // 94-30: the ten `humble_*` caches the same way (Rust's `gamelib-humble` owns every file).
  // 92.1-16: the eight GOG stores bar `gogConfigStore` the same way (Rust's `gamelib-gog` owns every file).
  test.each([
    ['gog_library', 'user-state'],
    ['gog_api_info', 'cache'],
    ['gog_achievements', 'cache'],
    ['gog_install_info', 'cache'],
    ['gog_playtime_sync_queue', 'user-state'],
    ['gogInstalledGamesStore', 'user-state'],
    ['gogSyncStore', 'user-state'],
    ['gogPrivateBranches', 'user-state'],
    ['steam_library', 'user-state'],
    ['steam_sync', 'cache'],
    ['steam_pending_adoption', 'user-state'],
    ['humble_library', 'user-state'],
    ['humble_sync', 'cache'],
    ['humble_revealed', 'user-state'],
    ['humble_ownership_override', 'user-state'],
    ['humble_gifted_at', 'user-state'],
    ['humble_audit', 'user-state'],
    ['humble_local_redeemed', 'user-state'],
    ['humble_notified_expiration', 'user-state'],
    ['humble_settle_declined', 'user-state'],
    ['humble_steam_appid', 'cache'],
    ['nile_library', 'user-state'],
    ['nile_install_info', 'cache']
  ])(
    '%s has no TS construction and stays a %s store-table row',
    (name, kind) => {
      expect(EXPECTED_KINDS[name]).toBeUndefined()
      expect(scannedKinds[name]).toBeUndefined()
      expect(tableKinds.get(name)).toBe(kind)
    }
  )
})

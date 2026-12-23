/**
 * Phase 68 D-01/D-02: the renderer's store mirrors stay tied to the Rust store table.
 *
 * Every `new TypeCheckedStoreFrontend` / `new CacheStore` mirror in `src/frontend/helpers/stores.ts` must name a
 * `storeTable.json` row, and the row's `kind` ('cache' is discarded on a shape-changing version bump, 'user-state'
 * is migrated and never discarded) is pinned here for the stores whose loss would matter.
 *
 * 98.5-11 (2026-12-22): this file also scanned the backend's own store constructions for a `kind` declaration and held
 * them to an EXPECTED_KINDS ratchet. Every construction, and the two classes that defined them, is deleted with the
 * sidecar backend, so those checks went with their subject; Rust is the sole owner of every store file.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import { stripSourceComments } from 'common/testUtils/stripSourceComments'

type Kind = 'cache' | 'user-state'

const REPO_ROOT = join(__dirname, '..', '..', '..', '..')
const FRONTEND_STORES = join(
  REPO_ROOT,
  'src',
  'frontend',
  'helpers',
  'stores.ts'
)
const MIN_MIRRORS = 10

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

  test('every mirror maps to a store-table row with a kind', () => {
    expect(mirrors.filter((n) => !tableKinds.has(n))).toEqual([])
  })

  test('every mirror row is of a known kind', () => {
    expect(mirrors).toContain('gameOverridesStore')
    expect(tableKinds.get('gameOverridesStore')).toBe('user-state')
    for (const name of mirrors) {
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
  ])('%s stays a %s store-table row', (name, kind) => {
    expect(tableKinds.get(name)).toBe(kind)
  })
})

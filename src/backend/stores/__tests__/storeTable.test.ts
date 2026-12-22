/**
 * The generated store table (Phase 85, D-11) cannot drift from the TS registry.
 *
 * `src/common/types/ipc/storeTable.json` is what the Rust store reads. This suite regenerates it in memory
 * and fails on any difference. 98.5-11 (2026-12-22): no TS store is constructed any more, so the tie to the TS kind
 * decisions went with them (storeKinds.test.ts holds the renderer mirrors to this table). The chains are the shell's: the table's
 * `chainVersions` is held equal to `Chains::baseline` by cargo (`table_chain_versions_equal_the_shell_
 * chains`), and here every row's chain and the test sink's stamped versions (`storeSchemaVersions.ts`)
 * are held equal to `chainVersions` (85-24, after the TS migration registry was deleted).
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import {
  buildStoreTable,
  familyOf,
  TABLE_REL,
  type Row,
  type StoreTable
} from '../../../../meta/genStoreTable'
import { storeSchemaVersionOf } from '../../testUtils/storeSchemaVersions'

const root = join(__dirname, '..', '..', '..', '..')

const committed = (): StoreTable =>
  JSON.parse(readFileSync(join(root, TABLE_REL), 'utf8')) as StoreTable

describe('storeTable.json', () => {
  it('equals what the generator produces now', () => {
    expect(committed()).toEqual(buildStoreTable())
  })

  it('puts steamConfigStore and steamBottleConfigStore in one row', () => {
    const rows = committed().rows.filter(
      (r) =>
        r.tsNames.includes('steamConfigStore') ||
        r.tsNames.includes('steamBottleConfigStore')
    )
    expect(rows).toHaveLength(1)
    expect(rows[0]).toMatchObject({
      key: 'steam_store/config',
      tokenBearing: true,
      family: 'account'
    })
    expect(rows[0]?.tsNames).toEqual([
      'steamBottleConfigStore',
      'steamConfigStore'
    ])
  })

  it('excludes store/migrations: Rust never opens it (D-07)', () => {
    const excluded = committed().rows.filter((r) => r.family === 'excluded')
    expect(excluded.map((r) => r.key)).toEqual(['store/migrations'])
  })

  it('has unique, sorted keys and the family the rule gives', () => {
    const rows = committed().rows
    const keys = rows.map((r) => r.key)
    expect(new Set(keys).size).toBe(keys.length)
    expect([...keys].sort()).toEqual(keys)
    for (const r of rows)
      expect([r.key, familyOf(r)]).toEqual([r.key, r.family])
  })

  it('treats the special stores as decided', () => {
    const byKey = (k: string): Row => {
      const r = committed().rows.find((x) => x.key === k)
      if (!r) throw new Error(`no row ${k}`)
      return r
    }
    expect(byKey('store/uploadedLogs')).toMatchObject({
      family: 'native',
      kind: 'cache',
      dotPaths: false
    })
    expect(byKey('store/config').family).toBe('settings')
    for (const k of [
      'gog_store/config',
      'nile_store/config',
      'legendary_store/config',
      'humble_store/config'
    ])
      expect(byKey(k).family).toBe('account')
    for (const k of [
      'steam_update_prompt_ack',
      'steam_engine_notices',
      'steam_pending_adoption'
    ])
      expect(byKey(`store_cache/${k}`)).toMatchObject({
        kind: 'user-state',
        family: 'user-state'
      })
    expect(byKey('settings/global')).toMatchObject({
      dir: '',
      name: 'config',
      flavour: 'settings',
      chain: 'settings/global'
    })
    expect(byKey('settings/game')).toMatchObject({
      dir: 'GamesConfig',
      name: null,
      flavour: 'settings',
      chain: 'settings/game'
    })
    // Only the settings documents use the settings codec.
    for (const r of committed().rows)
      expect([r.key, r.flavour]).toEqual([
        r.key,
        r.key.startsWith('settings/') ? 'settings' : 'store'
      ])
  })

  it('carries a chain exactly where chainVersions has one, and every chain names a row', () => {
    const { chainVersions, rows } = committed()
    const chainKeys = Object.keys(chainVersions)
    // Not vacuous: the two settings chains and the seven library chains.
    expect(chainKeys).toHaveLength(9)
    for (const r of rows)
      expect([r.key, r.chain]).toEqual([
        r.key,
        chainKeys.includes(r.key) ? r.key : null
      ])
    const rowKeys = new Set(rows.map((r) => r.key))
    expect(chainKeys.filter((k) => !rowKeys.has(k))).toEqual([])
  })

  // Orchestrator amendment (85-24): the test sink stamps a store with storeSchemaVersions.ts (85-23),
  // a hand-written mirror of the shell's chains. Held equal to chainVersions here (and chainVersions
  // to the shell by cargo), so it cannot drift.
  it('storeSchemaVersions.ts stamps every row at the version chainVersions gives it', () => {
    const { chainVersions, rows } = committed()
    const off: string[] = []
    for (const r of rows) {
      const want = chainVersions[r.key] ?? 1
      const got = storeSchemaVersionOf(r.key)
      if (got !== want) off.push(`${r.key}: ${got} != ${want}`)
    }
    expect(off).toEqual([])
    // Every chain is a row (above), so this also covers every chain key.
    for (const [k, v] of Object.entries(chainVersions))
      expect([k, storeSchemaVersionOf(k)]).toEqual([k, v])
  })
})

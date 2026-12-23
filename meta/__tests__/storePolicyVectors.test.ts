// Phase 85 plan 03: the renderer store policy held as shared vectors (FND-06).
//
// `common/__fixtures__/storePolicyVectors.json` carries the read, write, key-path, cache-name and
// read-only-area rules as `{input, expected}` rows. This suite asserts the read, write, keyPath and
// cacheName rows against today's TS (`isAllowedStoreField`, `isWritableStoreField`, `isSafeKeyPath`,
// `CACHE_STORE_NAME_PATTERN` plus `RECOGNIZED_CACHE_STORE_NAMES`) on every run; plan 85-16's Rust
// `store_policy.rs` asserts the same file, so the two sides cannot drift apart.
//
// The `area` section has no TS implementation since 85-24 deleted the TS read-only aggregate: the
// Rust `area_for_store_key` (85-16) is the only one, and cargo's `store_policy` test asserts every
// area row against it. This suite keeps the section in the file (non-empty) and never rewrites it.
//
// Two modes:
//   - compare (default): the committed read, write, keyPath and cacheName sections must equal the
//     ones built from the inputs below and today's TS results, row for row.
//   - write (`GAMELIB_WRITE_STORE_GOLDEN=1`): rewrite those four sections from the TS code under
//     test, carrying the committed `area` section over unchanged. The INPUTS are the hand-curated
//     constants in this file; no expected value is ever typed by hand.

import { readFileSync, writeFileSync } from 'fs'
import { resolve } from 'path'

import {
  CACHE_STORE_NAME_PATTERN,
  RECOGNIZED_CACHE_STORE_NAMES,
  STORE_ALLOWLIST,
  isAllowedStoreField,
  isSafeKeyPath,
  isWritableStoreField
} from '../../src/common/types/storePolicy'

const FIXTURE = resolve(
  __dirname,
  '../../src/common/__fixtures__/storePolicyVectors.json'
)
const WRITE_MODE = process.env['GAMELIB_WRITE_STORE_GOLDEN'] === '1'

type StoreKeyInput = { store: string; key: string }

/** One allowed top-level key per allow-listed store (hand-curated; `'*'` stores accept any key). */
const ALLOWED_KEY_BY_STORE: Record<string, string> = {
  configStore: 'theme',
  wineDownloaderInfoStore: 'wine-releases',
  gogInstalledGamesStore: 'installed',
  timestampStore: '480',
  fontsStore: 'fonts',
  gogConfigStore: 'isLoggedIn',
  steamConfigStore: 'isLoggedIn',
  steamBottleConfigStore: 'bottleName',
  nileConfigStore: 'expired',
  legendaryConfigStore: 'expired',
  humbleConfigStore: 'isLoggedIn',
  sideloadedStore: 'games',
  downloadManager: 'queue',
  gogSyncStore: 'someGame',
  gogPrivateBranches: 'someGame',
  wikigameinfo: 'someGame',
  gameOverridesStore: 'overrides'
}

const READ_INPUTS: StoreKeyInput[] = [
  ...Object.entries(ALLOWED_KEY_BY_STORE).flatMap(([store, key]) => [
    { store, key },
    { store, key: 'notAField' }
  ]),
  // a dot-notation sub-path of an allowed field is allowed, of a secret it is not
  { store: 'configStore', key: 'settings.wineVersion.bin' },
  { store: 'steamConfigStore', key: 'refreshToken' },
  { store: 'steamConfigStore', key: 'refreshToken.x' },
  { store: 'humbleConfigStore', key: 'sessionCookie' },
  { store: 'humbleConfigStore', key: 'csrfToken' },
  { store: 'gogConfigStore', key: 'credentials' },
  // `__internal__` is the store-version namespace: never readable, on any store
  { store: 'timestampStore', key: '__internal__.gamelib.schemaVersion' },
  { store: 'steam_library', key: '__internal__' },
  // cache stores: recognized is open, denied and unknown are closed
  { store: 'steam_library', key: 'games' },
  { store: 'legendary_library', key: 'library' },
  { store: 'humble_library', key: 'games' },
  { store: 'humble_revealed', key: 'anything' },
  { store: 'custom_cache', key: 'anything' },
  // prototype-chain store names fail closed (CR-02)
  { store: 'constructor', key: 'x' },
  { store: 'toString', key: 'x' },
  { store: '__proto__', key: 'x' },
  { store: '', key: 'x' }
]

const WRITE_INPUTS: StoreKeyInput[] = [
  ...Object.entries(ALLOWED_KEY_BY_STORE).flatMap(([store, key]) => [
    { store, key },
    { store, key: 'notAField' }
  ]),
  // write-denied fields on stores whose read is allowed
  { store: 'configStore', key: 'settings' },
  { store: 'configStore', key: 'settings.wrapperOptions' },
  { store: 'configStore', key: 'userHome' },
  { store: 'configStore', key: 'userInfo' },
  { store: 'gogConfigStore', key: 'userData' },
  { store: 'steamConfigStore', key: 'userData' },
  { store: 'nileConfigStore', key: 'userData' },
  { store: 'humbleConfigStore', key: 'userData' },
  // secrets stay denied on the write side too
  { store: 'steamConfigStore', key: 'refreshToken' },
  { store: 'humbleConfigStore', key: 'sessionCookie' },
  { store: 'humbleConfigStore', key: 'csrfToken' },
  { store: 'gogConfigStore', key: 'credentials' },
  // hostile key paths on writable stores (CR-01)
  { store: 'timestampStore', key: '__proto__.polluted' },
  { store: 'timestampStore', key: 'a.constructor.b' },
  { store: 'configStore', key: 'theme.prototype' },
  { store: 'timestampStore', key: '__internal__.gamelib' },
  // cache stores
  { store: 'steam_library', key: 'games' },
  { store: 'humble_library', key: 'games' },
  { store: 'custom_cache', key: 'x' },
  { store: 'constructor', key: 'x' }
]

const KEY_PATH_INPUTS: string[] = [
  'theme',
  'a.b.c',
  '480',
  'a.__proto__.b',
  '__proto__',
  'constructor',
  'prototype.x',
  'x.prototype',
  'a.constructor',
  'a..b',
  '',
  '.',
  'a.',
  '.a',
  '__internal__.gamelib',
  'a.__proto__x',
  'protoTYPE',
  'Constructor'
]

const CACHE_NAME_INPUTS: string[] = [
  'steam_library',
  'gog_library',
  'legendary_library',
  'nile_library',
  'humble_library',
  'custom_cache',
  'name-with-dash_9',
  'x'.repeat(64),
  'x'.repeat(65),
  '',
  '../x',
  'a/b',
  'a.b',
  'a b',
  'steam_library\n',
  'ünïcode'
]

type VectorDoc = {
  read: (StoreKeyInput & { allowed: boolean })[]
  write: (StoreKeyInput & { allowed: boolean })[]
  keyPath: { key: string; safe: boolean }[]
  cacheName: { name: string; accepted: boolean }[]
  area: { storeKey: string; area: string }[]
}

/** The sections today's TS computes; `area` is Rust's alone (cargo `store_policy`). */
type TsSections = Omit<VectorDoc, 'area'>

const readCommitted = (): VectorDoc =>
  JSON.parse(readFileSync(FIXTURE, 'utf8')) as VectorDoc

function buildTsSections(): TsSections {
  return {
    read: READ_INPUTS.map((i) => ({
      ...i,
      allowed: isAllowedStoreField(i.store, i.key)
    })),
    write: WRITE_INPUTS.map((i) => ({
      ...i,
      allowed: isWritableStoreField(i.store, i.key)
    })),
    keyPath: KEY_PATH_INPUTS.map((key) => ({
      key,
      safe: isSafeKeyPath(key)
    })),
    cacheName: CACHE_NAME_INPUTS.map((name) => ({
      name,
      accepted:
        CACHE_STORE_NAME_PATTERN.test(name) &&
        RECOGNIZED_CACHE_STORE_NAMES.includes(name)
    }))
  }
}

if (WRITE_MODE) {
  const doc: VectorDoc = { ...buildTsSections(), area: readCommitted().area }
  writeFileSync(FIXTURE, JSON.stringify(doc, null, 2) + '\n')
}

describe('store policy vectors (today TS policy -> committed vectors)', () => {
  const committed = readCommitted()

  it('covers every allow-listed store, so a new store cannot skip the vectors', () => {
    expect(Object.keys(ALLOWED_KEY_BY_STORE).sort()).toEqual(
      Object.keys(STORE_ALLOWLIST).sort()
    )
  })

  it('has every section non-empty and at least 40 vectors in total', () => {
    const sizes = [
      committed.read.length,
      committed.write.length,
      committed.keyPath.length,
      committed.cacheName.length,
      committed.area.length
    ]
    expect(sizes.every((n) => n > 0)).toBe(true)
    expect(sizes.reduce((a, b) => a + b, 0)).toBeGreaterThanOrEqual(40)
  })

  it('denies a renderer write of steamConfigStore.refreshToken, explicitly', () => {
    expect(
      committed.write.find(
        (v) => v.store === 'steamConfigStore' && v.key === 'refreshToken'
      )?.allowed
    ).toBe(false)
    expect(isWritableStoreField('steamConfigStore', 'refreshToken')).toBe(false)
  })

  it.each(['read', 'write'] as const)(
    '%s vectors equal what today TS computes',
    (section) => {
      expect(committed[section]).toEqual(buildTsSections()[section])
    }
  )

  it('keyPath vectors equal isSafeKeyPath', () => {
    expect(committed.keyPath).toEqual(buildTsSections().keyPath)
  })

  it('cacheName vectors equal the pattern plus the recognized list', () => {
    expect(committed.cacheName).toEqual(buildTsSections().cacheName)
  })

  it('carries exactly the five sections, the TS four being the exact rows the inputs produce', () => {
    expect(Object.keys(committed).sort()).toEqual([
      'area',
      'cacheName',
      'keyPath',
      'read',
      'write'
    ])
    const { area: _area, ...tsSections } = committed
    expect(tsSections).toEqual(buildTsSections())
  })
})

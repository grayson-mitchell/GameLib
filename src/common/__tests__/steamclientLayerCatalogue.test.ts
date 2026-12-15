/**
 * Drift test for `src/common/steamclientLayerCatalogue.json` (Phase 97.1, 97.1-03, D-09).
 *
 * The Rust `gamelib-steambridge` crate reads this one file (`drm/catalogue.rs`, `include_str!`) for the `lsteamclient`
 * component pins: which archive and which six files the installer trusts, fixed by size and sha256. The TS
 * `STEAMCLIENT_LAYER_CATALOGUE` is built from the same file, so this test proves the exported view equals the JSON field
 * for field. The two URL shapes are pinned here as literals and the Rust crate pins the same two strings, so neither
 * side can change what a download is checked against alone.
 */
import {
  STEAMCLIENT_LAYER_CATALOGUE,
  STEAMCLIENT_LAYER_RELEASE_REPO,
  STEAMWORKS_LICENSE_SHA256,
  lookupSteamclientLayer,
  steamclientLayerArchiveUrl,
  steamclientLayerFileNames,
  steamclientLayerLicenceFor,
  steamclientLayerReleasePageUrl
} from '../steamclientLayerCatalogue'
import catalogueJson from '../steamclientLayerCatalogue.json'

const BUILD = '26.3.0.39832'
const ARCHIVE_URL =
  'https://github.com/grayson-mitchell/GameLib/releases/download/steamclient-layer-cx26.3.0.39832/steamclient-layer-cx26.3.0.39832-p58c.tar.gz'
const RELEASE_PAGE_URL =
  'https://github.com/grayson-mitchell/GameLib/releases/tag/steamclient-layer-cx26.3.0.39832'

describe('steamclientLayerCatalogue.json', () => {
  it('equals the TS catalogue entry for entry and field for field', () => {
    expect(Object.values(STEAMCLIENT_LAYER_CATALOGUE)).toEqual(
      catalogueJson.entries
    )
    expect(Object.keys(STEAMCLIENT_LAYER_CATALOGUE)).toEqual(
      catalogueJson.entries.map((entry) => entry.crossoverBuild)
    )
  })

  it('anti-vacuity: a copy with one changed file sha256 is not equal', () => {
    const tampered = structuredClone(catalogueJson)
    const file = tampered.entries[0]?.files[0]
    expect(file).toBeDefined()
    if (!file) return
    file.sha256 = file.sha256.replace(/^./, (c) => (c === '0' ? '1' : '0'))
    expect(tampered.entries).not.toEqual(
      Object.values(STEAMCLIENT_LAYER_CATALOGUE)
    )
  })

  it('anti-vacuity: the file carries the pinned component for the one allowlisted build', () => {
    expect(catalogueJson.entries).toHaveLength(1)
    const entry = catalogueJson.entries[0]
    expect(entry?.id).toBe(`steamclient-layer-cx${BUILD}`)
    expect(entry?.crossoverBuild).toBe(BUILD)
    expect(entry?.release.asset).toBe(
      'steamclient-layer-cx26.3.0.39832-p58c.tar.gz'
    )
    expect(entry?.archiveSize).toBe(5381345)
    expect(entry?.archiveSha256).toBe(
      '330076c412724b37712da42ea86dadf1990a02476dba83844273c80760ed8a78'
    )
    expect(entry?.files).toHaveLength(6)
    for (const file of entry?.files ?? []) {
      expect(file.sha256).toMatch(/^[0-9a-f]{64}$/)
      expect(file.size).toBeGreaterThan(0)
    }
  })

  it('keeps every exported name and its value', () => {
    const entry = lookupSteamclientLayer(BUILD)
    expect(entry).toBeDefined()
    if (!entry) return
    expect(STEAMCLIENT_LAYER_RELEASE_REPO).toBe('grayson-mitchell/GameLib')
    expect(entry.release.repo).toBe(STEAMCLIENT_LAYER_RELEASE_REPO)
    expect(STEAMWORKS_LICENSE_SHA256).toBe(
      '80fda9147f8ee707cd18d1d6d71b307063fa3a02057a7c789de47f7c003510f1'
    )
    expect(
      entry.files.find((f) => f.path === 'LICENSE.lsteamclient')?.sha256
    ).toBe(STEAMWORKS_LICENSE_SHA256)
    // The six archive members, in byte order, and the licence each one carries.
    expect(entry.files.map((f) => f.path)).toEqual([
      ...steamclientLayerFileNames(BUILD)
    ])
    for (const file of entry.files) {
      expect(steamclientLayerLicenceFor(file.path, BUILD)).toBe(file.licence)
    }
    expect(steamclientLayerLicenceFor('other.dll', BUILD)).toBeUndefined()
  })

  it('builds the archive and release page URLs the Rust crate pins as the same literals', () => {
    const entry = lookupSteamclientLayer(BUILD)
    expect(entry).toBeDefined()
    if (!entry) return
    expect(steamclientLayerArchiveUrl(entry)).toBe(ARCHIVE_URL)
    expect(steamclientLayerReleasePageUrl(entry)).toBe(RELEASE_PAGE_URL)
  })

  it('looks up own builds only', () => {
    expect(lookupSteamclientLayer('__proto__')).toBeUndefined()
    expect(lookupSteamclientLayer('constructor')).toBeUndefined()
    expect(lookupSteamclientLayer(`${BUILD} `)).toBeUndefined()
    expect(lookupSteamclientLayer('26.4.0.1')).toBeUndefined()
    expect(lookupSteamclientLayer(42)).toBeUndefined()
  })
})

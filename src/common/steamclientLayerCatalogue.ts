/**
 * GameLib-owned catalogue of the on-demand `lsteamclient` component (Phase 56
 * D-18).
 *
 * The release coordinates and EVERY sum are pinned in `steamclientLayerCatalogue.json`
 * beside this module, in a file that ships in the signed app. They are never fetched.
 * There is one entry per allowlisted CrossOver build. When a rebuild changes any
 * output, the operator re-pins there and in the THIRD-PARTY-NOTICES.md table (56-15).
 *
 * Pure data and helpers: no node or electron imports. The JSON import is bundled, not read at run time.
 */

import catalogueJson from './steamclientLayerCatalogue.json'

export type SteamclientLayerFileLicence =
  | 'Steamworks-SDK-License'
  | 'GPL-3.0'
  | 'BSD-3-Clause'
  | 'licence-text'

export interface SteamclientLayerCatalogueEntry {
  id: string
  crossoverBuild: string
  platform: { os: 'darwin'; arch: 'x86_64'; wine: 'crossover' }
  release: { repo: string; tag: string; asset: string }
  archiveSha256: string
  archiveSize: number
  files: ReadonlyArray<{
    path: string
    sha256: string
    size: number
    licence: SteamclientLayerFileLicence
  }>
}

export const STEAMCLIENT_LAYER_RELEASE_REPO = 'grayson-mitchell/GameLib'

export const STEAMWORKS_LICENSE_SHA256 =
  '80fda9147f8ee707cd18d1d6d71b307063fa3a02057a7c789de47f7c003510f1'

/** The six archive members for a build, sorted by byte order. */
export function steamclientLayerFileNames(
  crossoverBuild: string
): readonly string[] {
  return [
    'LICENSE.lsteamclient',
    'NOTICE',
    `detour-cx${crossoverBuild}.bin`,
    'lsteamclient.dll',
    'lsteamclient.so',
    'steam.exe'
  ].sort()
}

export function steamclientLayerLicenceFor(
  path: string,
  crossoverBuild: string
): SteamclientLayerFileLicence | undefined {
  switch (path) {
    case 'lsteamclient.dll':
    case 'lsteamclient.so':
      return 'Steamworks-SDK-License'
    case `detour-cx${crossoverBuild}.bin`:
      return 'GPL-3.0'
    case 'steam.exe':
      return 'BSD-3-Clause'
    case 'LICENSE.lsteamclient':
    case 'NOTICE':
      return 'licence-text'
    default:
      return undefined
  }
}

/**
 * The pins live in `steamclientLayerCatalogue.json`, the one file the Rust `gamelib-steambridge` crate compiles in too
 * (`drm::catalogue`, Phase 97.1-03), so the two sides cannot name different archives. The meta script that builds the
 * archive reads this module, not the file. `steamclientLayerCatalogue.test.ts` proves this view equals the file.
 */
const CATALOGUE_ENTRIES =
  catalogueJson.entries as ReadonlyArray<SteamclientLayerCatalogueEntry>

export const STEAMCLIENT_LAYER_CATALOGUE: Readonly<
  Record<string, SteamclientLayerCatalogueEntry>
> = Object.fromEntries(
  CATALOGUE_ENTRIES.map((entry) => [entry.crossoverBuild, entry])
)

/** Own-property lookup only, so `__proto__` and `constructor` miss. */
export function lookupSteamclientLayer(
  crossoverBuild: unknown
): SteamclientLayerCatalogueEntry | undefined {
  if (typeof crossoverBuild !== 'string') return undefined
  return Object.prototype.hasOwnProperty.call(
    STEAMCLIENT_LAYER_CATALOGUE,
    crossoverBuild
  )
    ? STEAMCLIENT_LAYER_CATALOGUE[crossoverBuild]
    : undefined
}

export function steamclientLayerArchiveUrl(
  entry: SteamclientLayerCatalogueEntry
) {
  const { repo, tag, asset } = entry.release
  return `https://github.com/${repo}/releases/download/${tag}/${asset}`
}

export function steamclientLayerReleasePageUrl(
  entry: SteamclientLayerCatalogueEntry
) {
  const { repo, tag } = entry.release
  return `https://github.com/${repo}/releases/tag/${tag}`
}

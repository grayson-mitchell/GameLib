/**
 * quick 261230-l5r: reading `getSteamInstallCopies`, the one list of a title's
 * Steam installs. The "Remove all Steam installs" button, its confirmation and
 * the sweep all work from this list, so a reply is taken whole or not at all: a
 * half-read list could show the button, or name fewer folders than there are.
 */
import type { SteamInstallCopy } from 'common/types/steam'

const SOURCES: ReadonlyArray<SteamInstallCopy['source']> = [
  'native',
  'bottle',
  'bridge'
]

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null

function parseInstall(entry: unknown): SteamInstallCopy | undefined {
  if (!isRecord(entry)) return undefined
  const { installPath, bottle, folderShared, steamAsks } = entry
  const source = SOURCES.find((known) => known === entry.source)
  if (!source) return undefined
  if (typeof installPath !== 'string' || installPath === '') return undefined
  if (bottle !== null && (typeof bottle !== 'string' || bottle === ''))
    return undefined
  if (typeof folderShared !== 'boolean' || typeof steamAsks !== 'boolean')
    return undefined
  return { source, installPath, bottle, folderShared, steamAsks }
}

/**
 * The installs of a good reply; `[]` for anything else. A title has at most one
 * install per source, so more than three, or a source twice, is not the list.
 */
export function parseSteamInstalls(reply: unknown): SteamInstallCopy[] {
  if (!isRecord(reply) || !Array.isArray(reply.copies)) return []
  if (reply.copies.length > SOURCES.length) return []
  const installs: SteamInstallCopy[] = []
  for (const entry of reply.copies) {
    const install = parseInstall(entry)
    if (!install || installs.some((seen) => seen.source === install.source))
      return []
    installs.push(install)
  }
  return installs
}

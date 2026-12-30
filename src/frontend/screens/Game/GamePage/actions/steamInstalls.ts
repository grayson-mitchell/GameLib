/**
 * quick 261230-l5r: reading `getSteamInstallCopies`, the one list of a title's
 * Steam installs. The "Remove all Steam installs" button, its confirmation and
 * the sweep all work from this list, so a reply is taken whole or not at all: a
 * half-read list could show the button, or name fewer folders than there are.
 */
import type { SteamInstallCopy } from 'common/types/steam'
import { parseBottleContents } from './bridgeBottle'

const SOURCES: ReadonlyArray<SteamInstallCopy['source']> = [
  'native',
  'bottle',
  'bridge'
]

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null

function parseInstall(entry: unknown): SteamInstallCopy | undefined {
  if (!isRecord(entry)) return undefined
  const { installPath, bottle, bottleContents, folderShared, steamAsks } = entry
  const source = SOURCES.find((known) => known === entry.source)
  if (!source) return undefined
  if (typeof installPath !== 'string' || installPath === '') return undefined
  if (bottle !== null && (typeof bottle !== 'string' || bottle === ''))
    return undefined
  if (typeof folderShared !== 'boolean' || typeof steamAsks !== 'boolean')
    return undefined
  // The report is there exactly when a bottle goes, and one that cannot be read whole is no list.
  const contents = bottle === null ? null : parseBottleContents(bottleContents)
  if (bottle === null ? bottleContents !== null : contents === null)
    return undefined
  return {
    source,
    installPath,
    bottle,
    bottleContents: contents,
    folderShared,
    steamAsks
  }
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

// i18n-gate-exempt: the shell's IPC error words, compared and never rendered.
const NOTICED_ERRORS = ['busy', 'game running', 'running check failed']

/**
 * Whether a "Remove all Steam installs" answer shows the row's failure line.
 * `refused` above zero means that something the box listed is still there. An
 * `error` shows it too, unless the shell has already said why in a notice of
 * its own. An install handed to Steam is no failure: Steam's own box decides
 * it. A bottle that stayed (`bottleLeft`, counted once in `refused`) has its
 * own notice, and Retry cannot reach it, so alone it shows no line.
 */
export function removeAllFailed(result: {
  removed: number
  refused: number
  bottleLeft?: true
  error?: string
}): boolean {
  if (result.refused > (result.bottleLeft ? 1 : 0)) return true
  return result.error !== undefined && !NOTICED_ERRORS.includes(result.error)
}

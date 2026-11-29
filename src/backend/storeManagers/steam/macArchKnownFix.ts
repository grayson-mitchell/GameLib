/**
 * Curated `macArch: "32"` known-fix hint for Steam titles (quick 261027-bqe,
 * spec todo 2026-10-26-known-fix-key-marks-a-mac-build-32-bit-before-install,
 * host-gate lineage 260821-le0).
 *
 * A tier-1 known-fix file may say a title's macOS build is 32-bit (i386). On
 * Apple silicon that seeds `mac_arch: '32'` / `mac_arch_source: 'known-fix'`
 * into steamMetadataStore BEFORE install routing reads it, so install() takes
 * the existing Windows (bridge/bottle) branch and never downloads the
 * unrunnable Mac build. The seed NEVER sets `mac_arch_verified`: the post-install
 * Mach-O check keeps the last word.
 *
 * MUST NOT import games.ts or library.ts (import cycle).
 */

import { readdirSync } from 'graceful-fs'
import {
  readKnownFixes,
  type KnownFixPathsDeps
} from 'backend/launchrust/knownFixTwins'
import { isAppleSiliconMac } from 'backend/constants/environment'
import { logWarning, LogPrefix } from 'backend/logger'

import type { SteamMetadataCacheEntry } from './stores'
import type { SteamLibraryStateDeps } from 'backend/services/types'
import type { RustInvokeDeps } from '../../host/rustInvokeDeps'
import type { SteamStoresDeps } from './library/installRoot'
import { steamlibMacArch } from './mirror/libraryShims'

/**
 * True only on confirmed Apple silicon (i386 still runs on an Intel Mac, so
 * never the retired Intel-Mac predicate negated, or a bare `isMac` -- 260821-le0), when the title is not
 * already Mach-O verified, and the known fix says macArch "32".
 */
export function knownFixSaysMac32(
  deps: KnownFixPathsDeps,
  appId: string,
  existing: SteamMetadataCacheEntry | undefined
): boolean {
  if (!isAppleSiliconMac) return false
  if (existing?.mac_arch_verified === true) return false
  try {
    return readKnownFixes(deps, appId, 'steam')?.macArch === '32'
  } catch (error) {
    logWarning(
      `Steam: could not read known fixes for appId ${appId} while checking macArch: ${String(error)}`,
      LogPrefix.Steam
    )
    return false
  }
}

/**
 * The Steam app ids whose tier-1 known fix says macArch "32" on this host, judged with no cached
 * metadata entry (the verified-Mach-O override stays with the consumer). Walks the three
 * readKnownFixes layers; an unreadable layer is skipped. False-safe: empty off Apple silicon.
 * Handed to the Rust Refresh as data because the catalogue is TS-owned.
 */
export function listKnownFixMac32AppIds(deps: KnownFixPathsDeps): string[] {
  if (!isAppleSiliconMac) return []
  const ids = new Set<string>()
  for (const dir of [
    deps.paths.localFixesPath,
    deps.paths.bundledFixesPath,
    deps.paths.fixesPath
  ]) {
    let names: string[]
    try {
      names = readdirSync(dir)
    } catch {
      continue
    }
    for (const name of names) {
      const m = /^(\d+)-steam\.json$/.exec(name)
      if (m?.[1]) ids.add(m[1])
    }
  }
  return [...ids].filter((id) => knownFixSaysMac32(deps, id, undefined))
}

/**
 * The known-fix seed and its retraction (quick 261027-bqe), run by the owner (D-04, D-28): this reads the curated catalogue
 * (TS until Phase 90) and sends `steamlibMacArch({ op: 'seedKnownFix', saysMac32 })`. A hint seeds `mac_arch: '32'` with
 * source 'known-fix' (never verified) and an already-seeded app is left alone; no hint retracts an unverified seed. Both
 * propagate to the library entry, whose reply is applied to the mirror before this resolves, so a caller that awaits it
 * routes on the seed.
 *
 * The one branch that stays TS only logs: a verified Mach-O verdict that disagrees with a curated '32' (the owner takes a
 * bool, which does not carry the catalogue's raw value). It sends nothing. Idempotent, never rejects.
 */
export async function seedMacArchFromKnownFix(
  deps: SteamStoresDeps &
    SteamLibraryStateDeps &
    RustInvokeDeps &
    KnownFixPathsDeps,
  appId: string
): Promise<void> {
  const { steamMetadataStore } = deps.stores.steam
  try {
    const existing = steamMetadataStore.get(appId)
    const hint = knownFixSaysMac32(deps, appId, existing)

    if (
      !hint &&
      isAppleSiliconMac &&
      existing?.mac_arch_verified === true &&
      existing.mac_arch !== '32' &&
      readKnownFixesSafe(deps, appId) === '32'
    ) {
      logWarning(
        `Steam: curated known fix for appId ${appId} says macArch "32" but the verified Mach-O verdict is '${existing.mac_arch}'; the entry should be corrected`,
        LogPrefix.Steam
      )
      return
    }

    await steamlibMacArch(deps, appId, { op: 'seedKnownFix', saysMac32: hint })
  } catch (error) {
    logWarning(
      `Steam: seedMacArchFromKnownFix failed for appId ${appId}: ${String(error)}`,
      LogPrefix.Steam
    )
  }
}

function readKnownFixesSafe(
  deps: KnownFixPathsDeps,
  appId: string
): string | undefined {
  try {
    return readKnownFixes(deps, appId, 'steam')?.macArch
  } catch {
    return undefined
  }
}

/** Paste-ready text for the known-fixes repo. */
export function formatMacArch32KnownFixEntry(
  appId: string,
  title: string | undefined
): string {
  return `Steam: Mach-O ground truth says appId ${appId} is 32-bit. Add to ${appId}-steam.json in the grayson-mitchell/known-fixes repo: ${JSON.stringify({ title: title ?? appId, macArch: '32' })}`
}

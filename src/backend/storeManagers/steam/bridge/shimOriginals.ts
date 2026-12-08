/**
 * The shim filename constants, the GameLib-shim byte check and the read-only probe of a game-original
 * `.gamelib-orig` backup. The backup writer, the restore, the fingerprints and the shim placement live in Rust
 * (`gamelib-steambridge`, Phase 95); what remains is what the DRM restore, the direct-launch scan, the original
 * restore and the update follow-ups still import until 97 and 95.3 port them.
 */

import { lstatSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { isContainedWithin } from './bridgeScan'

export const BRIDGE_SHIM_FILENAME = 'steam_api.dll'
export const BRIDGE_SHIM64_FILENAME = 'steam_api64.dll'

// Phase 51 Plan 07: a file at the target path is OURS (a GameLib shim --
// either the current one or an older release) iff its bytes contain
// either the native generator's marker string (meta/gen_vtables.ts,
// `g_gamelib_shim_marker`, `.includes` so a version suffix like "/2" never
// breaks the match on a future bump) or the ASCII loopback address the
// shim's helper-socket connect call embeds literally (24-UAT.md L337-344's
// `grep -ac 127.0.0.1` secondary check: 1 on the bridge shim, 0 on a
// game's own depot-shipped dll). Either signal alone is sufficient --
// a genuine game dll has no reason to contain either string.
const GAMELIB_SHIM_MARKER = 'GameLibSteamBridgeShim'
const GAMELIB_SHIM_LOOPBACK_MARKER = '127.0.0.1'

/**
 * True iff `buf` is a GameLib-produced bridge shim (current or older
 * release) rather than a game's own original `steam_api(64)?.dll`. See the
 * marker constants above for the two independent signals checked.
 */
export function isGameLibShimBytes(buf: Buffer): boolean {
  const text = buf.toString('latin1')
  return (
    text.includes(GAMELIB_SHIM_MARKER) ||
    text.includes(GAMELIB_SHIM_LOOPBACK_MARKER)
  )
}

/** Quick 261024-br4: Steam CEG DRM found in the game exe. */
export type SteamExeDrmSignal = { kind: 'ceg'; markers: string[] }

// quick 261024-j4l: the game-original steam_api(64) dll is copied here before the shim overwrites it, so the guard
// can restore it. Both walks exclude the backup by construction (exact-name dll match; .exe/.dll-only importer walk).
const ORIGINAL_BACKUP_SUFFIX = '.gamelib-orig'

/**
 * Phase 52 Plan 15: read-only probe of a game-original backup. Runs the containment / lstat / not-shim-bytes checks
 * but never copies and never logs, so the withhold guard can decide BEFORE touching the disk whether every GameLib
 * shim in scope can really be put back (T-52-55). The restore itself is Rust's (`gamelib-steambridge`).
 */
export function probeOriginalBackup(
  bottleDir: string,
  target: string
): 'restorable' | 'no-backup' | 'refused' {
  const backup = target + ORIGINAL_BACKUP_SUFFIX
  try {
    if (
      !isContainedWithin(bottleDir, resolve(target)) ||
      !isContainedWithin(bottleDir, resolve(backup))
    ) {
      return 'refused'
    }
    let backupStat
    try {
      backupStat = lstatSync(backup)
    } catch {
      backupStat = null
    }
    if (!backupStat || backupStat.isSymbolicLink() || !backupStat.isFile()) {
      return 'no-backup'
    }
    return isGameLibShimBytes(readFileSync(backup)) ? 'refused' : 'restorable'
  } catch {
    return 'refused'
  }
}

/**
 * Gap review WR-07: the one way a TypeScript bridge writer puts a file into a bridge bottle.
 *
 * The Rust crate's `originals::write_file_atomically` + `parent_is_within_bottle` are the model, and the TS
 * writers that remain (the `.gamelib-orig` backup in `originalRestore.ts`, the launch config in
 * `bridgeConfig.ts`) now follow the same three rules. A game in a Wine bottle can create symlinks (T-95-27), so
 * a lexical `relative()` check alone does not hold:
 *
 * 1. The directory holding the target is resolved through every link (`realpathSync`) and must sit strictly
 *    inside the bottle's own resolved path. A directory link inside the bottle that points outside it is
 *    refused. A missing directory is refused too; this helper never `mkdir`s.
 * 2. The bytes go to a same-directory temp opened with `wx` (`O_EXCL` never follows a link). A stale entry at
 *    the temp path, a link included, is removed first (`unlink` removes the link, never its referent). The temp
 *    is `fsync`ed, then `rename`d over the target, so the target is, at every instant, its old content or the
 *    whole new one. A crash leaves a `.tmp`, never a truncated target.
 * 3. A target that is itself a link is never written through: `rename` replaces the link, not its referent.
 *    With `replace: false` an existing target of any kind is refused, as the old `wx` write did.
 *
 * A launch secret rides in the config, so `mode` is applied to the open file (`fchmod`), not to a path.
 *
 * Not covered, and said plainly: the Rust per-bottle `PlacementLock` is in-process Rust state, so a TS writer
 * does not take part in it. The temp-then-rename keeps each write whole, which is the property the lock's
 * absence could break; a DRM restore and a `place_shim` for one bottle can still interleave two whole files.
 */
import {
  closeSync,
  fchmodSync,
  fsyncSync,
  lstatSync,
  openSync,
  realpathSync,
  renameSync,
  unlinkSync,
  writeSync
} from 'node:fs'
import { dirname } from 'node:path'
import { isContainedWithin } from './bridgeScan'

export const ATOMIC_TEMP_SUFFIX = '.gamelib-tmp'

/** Thrown for a refusal this helper makes before it writes a byte (not for an I/O failure). */
export class ContainedWriteRefusal extends Error {}

/**
 * True iff the directory holding `target`, resolved through every link, sits strictly inside `bottleDir`
 * resolved through every link. False when either cannot be resolved.
 */
export function parentIsWithinBottle(
  bottleDir: string,
  target: string
): boolean {
  try {
    return isContainedWithin(
      realpathSync(bottleDir),
      realpathSync(dirname(target))
    )
  } catch {
    return false
  }
}

interface ContainedWriteOptions {
  /** Permission bits for the new file (applied to the open descriptor). Default: the process umask's. */
  mode?: number
  /** Temp name suffix. Default `.gamelib-tmp`. */
  tempSuffix?: string
  /** False refuses an existing target of any kind. Default true (atomic replace). */
  replace?: boolean
}

/**
 * Writes `data` to `target` atomically, inside `bottleDir`. Throws `ContainedWriteRefusal` for a refusal made
 * before any write and the underlying error for an I/O failure; on any throw the temp is removed and `target`
 * is untouched.
 */
export function writeFileAtomicallyWithin(
  bottleDir: string,
  target: string,
  data: string | Uint8Array,
  options: ContainedWriteOptions = {}
): void {
  const { mode, tempSuffix = ATOMIC_TEMP_SUFFIX, replace = true } = options
  if (!parentIsWithinBottle(bottleDir, target)) {
    throw new ContainedWriteRefusal(
      'the target folder resolves outside the bridge bottle'
    )
  }
  if (!replace && lstatOrNull(target) !== null) {
    throw new ContainedWriteRefusal('the target already exists')
  }
  const temp = `${target}${tempSuffix}`
  if (lstatOrNull(temp) !== null) unlinkSync(temp)
  let fd: number | null = openSync(temp, 'wx', mode ?? 0o666)
  try {
    if (mode !== undefined) fchmodSync(fd, mode)
    const bytes = typeof data === 'string' ? Buffer.from(data, 'utf-8') : data
    let written = 0
    while (written < bytes.length) {
      written += writeSync(fd, bytes, written, bytes.length - written)
    }
    fsyncSync(fd)
    closeSync(fd)
    fd = null
    renameSync(temp, target)
  } catch (error) {
    if (fd !== null) {
      try {
        closeSync(fd)
      } catch {
        // already failing
      }
    }
    try {
      unlinkSync(temp)
    } catch {
      // best effort: the real error below is what matters
    }
    throw error
  }
}

function lstatOrNull(path: string): ReturnType<typeof lstatSync> | null {
  try {
    return lstatSync(path)
  } catch {
    return null
  }
}

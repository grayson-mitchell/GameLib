/**
 * Quick 261026-lif: restore the game-original steam_api(64).dll behind every
 * placed GameLib bridge shim that lost its `.gamelib-orig` backup.
 *
 * The original is fetched from the Steam depot into a staging tree INSIDE the
 * bottle (same volume, never the live install), sha1-verified against the
 * manifest, and written ONLY as `<shim>.gamelib-orig`. The live shim is never
 * touched, so a running game is unaffected. Placement reads the backup the
 * next time it runs and rescans (see shimGenerate.ts).
 *
 * Never throws: every failure is a named per-file outcome.
 *
 * 90.1-23: the select-files download is Rust's (`steaminstall_select_files`, 90.1-18; Rust refuses an outside-root
 * path before any job), reached through its shim and narrowed fail-closed. `normalizeDepotPath`, `resolveContainedPath`
 * and `sha1File` are relocated verbatim below as private helpers (this file was their last TS user), so the bridge
 * keeps its own containment and sha1 checks over the staged files (T-90.1-70).
 */
import { createReadStream, lstatSync, readFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { rm } from 'node:fs/promises'
import { isAbsolute, join, relative, resolve, sep } from 'node:path'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RUST_STEAMINSTALL_SELECT_FILES } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import {
  steaminstallCancel,
  steaminstallSelectFiles
} from '../session/installShims'
import { parseSelectFilesReply } from '../session/installReplies'
import { findRuntimeLoadedSteamApiDlls, isContainedWithin } from './bridgeScan'
import { isGameLibShimBytes, probeOriginalBackup } from './shimOriginals'
import {
  ContainedWriteRefusal,
  writeFileAtomicallyWithin
} from './containedWrite'

/** The select-files shim's args (`steaminstall_select_files`); `opts` carries what the TS `DownloadSteamDepotsOpts` did. */
export type SelectFilesArgs = RustInvokeArgsOf<
  typeof RUST_STEAMINSTALL_SELECT_FILES
>[0]

/**
 * Normalised depot path used to select files: backslashes to slashes, leading slashes stripped,
 * lowercased. Shared with bridge/originalRestore.ts; Rust's normalize_depot_path is its port.
 */
function normalizeDepotPath(p: string): string {
  return p.replace(/\\/g, '/').replace(/^\/+/, '').toLowerCase()
}

/** Thrown when a decrypted filename resolves outside the target install root (T-21-01). */
class PathTraversalError extends Error {}

/**
 * Resolve `filename` against `root` and verify containment via relative()
 * BEFORE any fs call — path.join alone is not containment (Phase 18 lesson).
 * A "../"-escaping filename never reaches open()/mkdir(). Backslashes are
 * normalized first so a Windows-style depot path is contained the same way.
 * Since quick 261204-7jd it compares the first `relative()` segment, with its
 * Rust owner `gamelib-depot` `post.rs` `is_contained`, so a file whose own name
 * begins with two dots is inside, while `..`, a `..` segment and an absolute
 * answer still throw.
 */
function resolveContainedPath(root: string, filename: string): string {
  const dest = resolve(root, filename.replace(/\\/g, '/'))
  const rel = relative(root, dest)
  if (rel.split(sep)[0] === '..' || isAbsolute(rel)) {
    throw new PathTraversalError(
      `downloadDepotFiles: rejected path-traversal filename "${filename}" (escapes ${root})`
    )
  }
  return dest
}

/** Streaming whole-file SHA1: a ReadStream piped through createHash, never a
 *  whole-file Buffer read. */
function sha1File(path: string): Promise<string> {
  return new Promise((resolvePromise, reject) => {
    const hash = createHash('sha1')
    const stream = createReadStream(path)
    stream.on('error', reject)
    stream.on('data', (chunk: string | Buffer) => hash.update(chunk))
    stream.on('end', () => resolvePromise(hash.digest('hex')))
  })
}

const BACKUP_SUFFIX = '.gamelib-orig'

type RestoreOutcomeName =
  | 'restored'
  | 'already-backed-up'
  | 'original-in-place'
  | 'not-in-depot'
  | 'refused'
  | 'backup-refused'
  | 'download-failed'

interface RestoreOutcome {
  path: string
  outcome: RestoreOutcomeName
  detail?: string
}

/**
 * The one setting the select-files plan reads (`defaultSteamPath`, the localconfig.vdf beta-key read, as the TS plan
 * read it), typed by the select-files shim's args. Read when the job is sent, never before.
 */
export interface RestoreConfig {
  getSettings(): {
    defaultSteamPath?: SelectFilesArgs['opts']['defaultSteamPath']
  }
}

interface RestoreInput {
  /** The rustInvoke transport the select-files shim sends on. */
  rust: RustInvokeDeps
  config: RestoreConfig
  appId: string
  bottleDir: string
  installRoot: string
  installdir: string
  signal?: AbortSignal
}

interface RestoreResult {
  status: 'ok' | 'partial' | 'error'
  outcomes: RestoreOutcome[]
}

interface RestoreDeps {
  findDlls?: typeof findRuntimeLoadedSteamApiDlls
}

function backupPathState(backup: string): 'absent' | 'regular' | 'refused' {
  try {
    const st = lstatSync(backup)
    return st.isFile() && !st.isSymbolicLink() ? 'regular' : 'refused'
  } catch {
    return 'absent'
  }
}

export async function restoreBridgeSteamApiOriginals(
  input: RestoreInput,
  deps: RestoreDeps = {}
): Promise<RestoreResult> {
  const { appId, installdir, signal } = input
  const bottleDir = resolve(input.bottleDir)
  const installRoot = resolve(input.installRoot)
  if (!/^\d+$/.test(appId) || !isContainedWithin(bottleDir, installRoot)) {
    return { status: 'error', outcomes: [] }
  }
  const findDlls = deps.findDlls ?? findRuntimeLoadedSteamApiDlls
  const stagingRoot = join(bottleDir, '.gamelib-restore', appId)
  const outcomes: RestoreOutcome[] = []

  try {
    const dlls = await findDlls(installRoot, [], {
      isShimBytes: isGameLibShimBytes
    })
    const candidates: string[] = []
    for (const dll of dlls) {
      const path = resolve(dll.path)
      if (!dll.isGameLibShim) {
        outcomes.push({ path, outcome: 'original-in-place' })
        continue
      }
      const backup = path + BACKUP_SUFFIX
      const state = backupPathState(backup)
      if (state === 'refused') {
        outcomes.push({
          path,
          outcome: 'backup-refused',
          detail: 'backup path is a symlink or not a regular file'
        })
      } else if (state === 'regular') {
        if (probeOriginalBackup(bottleDir, path) === 'restorable') {
          outcomes.push({ path, outcome: 'already-backed-up' })
        } else {
          outcomes.push({
            path,
            outcome: 'backup-refused',
            detail: 'existing backup is not a restorable original'
          })
        }
      } else {
        candidates.push(path)
      }
    }
    if (!candidates.length) {
      return { status: 'ok', outcomes }
    }

    const wanted = new Map<string, string>()
    for (const path of candidates) {
      wanted.set(normalizeDepotPath(relative(installRoot, path)), path)
    }
    const stagingSteamapps = join(stagingRoot, 'steamapps')
    // An abort sends `steaminstall_cancel`'s tracked-op cancel for the app; the restore settles on Rust's answer.
    const onAbort = () => {
      void steaminstallCancel(input.rust, appId).catch(() => undefined)
    }
    signal?.addEventListener('abort', onAbort, { once: true })
    let dl: ReturnType<typeof parseSelectFilesReply>
    try {
      dl = signal?.aborted
        ? { status: 'cancelled', files: [] }
        : await steaminstallSelectFiles(input.rust, {
            appId,
            opts: {
              os: 'windows',
              targetSteamappsDir: stagingSteamapps,
              installdir,
              defaultSteamPath: input.config.getSettings().defaultSteamPath
            },
            selectPaths: [...wanted.keys()]
          }).then(parseSelectFilesReply, parseSelectFilesReply)
    } finally {
      signal?.removeEventListener('abort', onAbort)
    }

    if (dl.status !== 'done') {
      const detail =
        dl.status === 'cancelled'
          ? 'cancelled'
          : (dl.error ?? 'download failed')
      for (const path of candidates) {
        outcomes.push({ path, outcome: 'download-failed', detail })
      }
      return { status: 'error', outcomes }
    }

    const stagedInstallRoot = join(stagingSteamapps, 'common', installdir)
    const byPath = new Map(
      dl.files.map((f) => [normalizeDepotPath(f.filename), f])
    )
    for (const [key, path] of wanted) {
      const file = byPath.get(key)
      if (!file) {
        outcomes.push({ path, outcome: 'not-in-depot' })
        continue
      }
      try {
        const staged = resolveContainedPath(stagedInstallRoot, file.filename)
        const sha = await sha1File(staged)
        if (sha.toLowerCase() !== file.sha1) {
          outcomes.push({
            path,
            outcome: 'refused',
            detail: 'staged sha1 does not match the depot manifest'
          })
          continue
        }
        const bytes = readFileSync(staged)
        if (isGameLibShimBytes(bytes)) {
          outcomes.push({
            path,
            outcome: 'refused',
            detail: 'depot file carries GameLib shim markers'
          })
          continue
        }
        const backup = path + BACKUP_SUFFIX
        if (
          !isContainedWithin(bottleDir, path) ||
          !isContainedWithin(bottleDir, resolve(backup)) ||
          backupPathState(backup) !== 'absent'
        ) {
          outcomes.push({ path, outcome: 'backup-refused' })
          continue
        }
        // WR-07: temp (`wx`) + fsync + rename, the target folder resolved through links against the bottle's own
        // real path, no `mkdir` (the shim's folder exists). `replace: false` refuses an existing backup of any kind.
        try {
          writeFileAtomicallyWithin(bottleDir, backup, bytes, {
            replace: false
          })
        } catch (err) {
          if (err instanceof ContainedWriteRefusal) {
            outcomes.push({ path, outcome: 'backup-refused' })
            continue
          }
          throw err
        }
        logInfo(
          `restoreBridgeSteamApiOriginals: appId ${appId} wrote ${backup} (sha1 ${sha})`,
          LogPrefix.Steam
        )
        outcomes.push({ path, outcome: 'restored' })
      } catch (err) {
        outcomes.push({
          path,
          outcome: 'refused',
          detail: err instanceof Error ? err.message : String(err)
        })
      }
    }
    const bad = outcomes.some(
      (o) => o.outcome === 'download-failed' || o.outcome === 'refused'
    )
    return { status: bad ? 'partial' : 'ok', outcomes }
  } catch (err) {
    logWarning(
      `restoreBridgeSteamApiOriginals: appId ${appId} failed: ${err instanceof Error ? err.message : String(err)}`,
      LogPrefix.Steam
    )
    return { status: 'error', outcomes }
  } finally {
    try {
      if (isContainedWithin(bottleDir, stagingRoot)) {
        await rm(stagingRoot, { recursive: true, force: true })
      }
    } catch {
      /* best effort */
    }
  }
}

/**
 * The install-tree scan pieces the DRM stage and restore and the direct-launch scan still call (Phase 97 ports them):
 * the bottle-containment check, the runtime-loaded steam_api dll walk, the Unreal stub-plus-Shipping layout and the
 * walk root. The importer-PE walk, the Mono managed scan, the AnyCPU-aware arch read and the served-families
 * partition live in Rust (`gamelib-steambridge`, `gamelib-scan`) since Phase 95.
 *
 * Boundary: `node:*` only -- no `backend/` alias, no logger, no spawn helpers. Everything environment-specific
 * arrives through `BridgeScanDeps`.
 *
 * Invariants preserved verbatim from the pre-lift walks: depth 4; symlinks skipped (entry type plus an lstat
 * re-check); `.exe`/`.dll` only; exact-name steam_api exclusion; a `.gamelib-orig` backup is never a candidate;
 * containment inside the bottle via isContainedWithin.
 */

import { lstat, readdir, readFile } from 'node:fs/promises'
import { dirname, isAbsolute, join, relative, resolve, sep } from 'node:path'

interface BridgeScanDeps {
  /** True iff the bytes are a GameLib shim (backend: isGameLibShimBytes). */
  isShimBytes: (buf: Buffer) => boolean
}

/**
 * True iff `candidateAbsPath` resolves to a location strictly inside
 * `rootAbsPath` (steam-two-install-paths-acf-location / MAC32 lesson:
 * `path.join`/string-prefix checks are NOT containment -- use
 * `path.resolve` + `path.relative` and reject an empty result, a result of
 * exactly `..`, one starting with `..` plus the path separator, or an
 * absolute result). A child named like `..foo` is still contained
 * (53-REVIEW IN-03).
 */
export function isContainedWithin(
  rootAbsPath: string,
  candidateAbsPath: string
): boolean {
  const rel = relative(rootAbsPath, candidateAbsPath)
  return (
    rel !== '' &&
    rel !== '..' &&
    !rel.startsWith('..' + sep) &&
    !isAbsolute(rel)
  )
}

const RUNTIME_WALK_MAX_DEPTH = 4

interface RuntimeSteamApiDll {
  name: 'steam_api.dll' | 'steam_api64.dll'
  path: string
  /** True when the file at `path` is already a GameLib shim (quick 261023-oq7). */
  isGameLibShim: boolean
}

/**
 * CR-04 / T-51-45: bounded walk of the game's install tree for
 * steam_api(64).dll files -- the game's own AND, since quick 261023-oq7
 * (the shim is placed over a runtime-loaded dll), GameLib shims, flagged
 * `isGameLibShim`. Async fs only, depth-limited, never follows symlinks.
 */
export async function findRuntimeLoadedSteamApiDlls(
  root: string,
  extraRoots: string[],
  deps: BridgeScanDeps
): Promise<RuntimeSteamApiDll[]> {
  const found: RuntimeSteamApiDll[] = []
  const walk = async (dir: string, depth: number): Promise<void> => {
    let entries
    try {
      entries = await readdir(dir, { withFileTypes: true })
    } catch {
      return
    }
    for (const entry of entries) {
      if (entry.isSymbolicLink()) continue
      const full = join(dir, entry.name)
      if (entry.isDirectory()) {
        if (depth < RUNTIME_WALK_MAX_DEPTH) await walk(full, depth + 1)
        continue
      }
      if (!entry.isFile()) continue
      const lower = entry.name.toLowerCase()
      // Exact names only: `<dll>.gamelib-orig` backups never match (j4l).
      if (lower !== 'steam_api.dll' && lower !== 'steam_api64.dll') continue
      let isShim: boolean
      try {
        if ((await lstat(full)).isSymbolicLink()) continue
        isShim = deps.isShimBytes(await readFile(full))
      } catch {
        continue
      }
      found.push({ name: lower, path: full, isGameLibShim: isShim })
    }
  }
  await walk(root, 0)
  // quick 261024-ir1: extra roots (the Unreal Steamworks dir) get the same
  // bounded walk; dedupe by resolved path since they overlap the main walk.
  for (const extra of extraRoots) await walk(extra, 0)
  const seenPaths = new Set<string>()
  return found.filter((d) => {
    const key = resolve(d.path)
    if (seenPaths.has(key)) return false
    seenPaths.add(key)
    return true
  })
}

/**
 * quick 261024-ir1: Unreal Engine 4/5 layout probe. UE games launch a
 * bootstrap stub `<P>.exe` that imports nothing from steam_api; the real
 * importer is `<P>/Binaries/Win64/<P>-Win64-Shipping.exe` and the dll lives
 * at `Engine/Binaries/ThirdParty/Steamworks/Steamv*\/Win64/` -- 6 directories
 * below the install root, past RUNTIME_WALK_MAX_DEPTH (field cases: Manor
 * Lords 1363080, Abiotic Factor 427410, Ranch Simulator 1119730). Returns
 * null unless a real `Engine/` dir sits beside the stub. Async fs only,
 * lstat-checked at every segment, contained in the bottle (T-ir1-01..03).
 */
const UE_SHIPPING_EXE = /-shipping\.exe$/
const UE_SHIPPING_MAX = 8

async function isRealDir(path: string): Promise<boolean> {
  try {
    const st = await lstat(path)
    return st.isDirectory() && !st.isSymbolicLink()
  } catch {
    return false
  }
}

export async function findUnrealLayout(
  bottleDir: string,
  ueRoot: string
): Promise<{ steamworksDir: string | null; shippingExes: string[] } | null> {
  if (!(await isRealDir(join(ueRoot, 'Engine')))) return null

  let steamworksDir: string | null = join(
    ueRoot,
    'Engine',
    'Binaries',
    'ThirdParty',
    'Steamworks'
  )
  for (const seg of [
    join(ueRoot, 'Engine', 'Binaries'),
    join(ueRoot, 'Engine', 'Binaries', 'ThirdParty'),
    steamworksDir
  ]) {
    if (!(await isRealDir(seg))) {
      steamworksDir = null
      break
    }
  }
  if (
    steamworksDir !== null &&
    !isContainedWithin(bottleDir, resolve(steamworksDir))
  ) {
    steamworksDir = null
  }

  const shippingExes: string[] = []
  let top
  try {
    top = await readdir(ueRoot, { withFileTypes: true })
  } catch {
    return { steamworksDir, shippingExes }
  }
  for (const entry of top) {
    if (entry.isSymbolicLink() || !entry.isDirectory()) continue
    if (entry.name.toLowerCase() === 'engine') continue
    const win64 = join(ueRoot, entry.name, 'Binaries', 'Win64')
    if (!(await isRealDir(join(ueRoot, entry.name)))) continue
    if (!(await isRealDir(join(ueRoot, entry.name, 'Binaries')))) continue
    if (!(await isRealDir(win64))) continue
    let files
    try {
      files = await readdir(win64, { withFileTypes: true })
    } catch {
      continue
    }
    for (const f of files) {
      if (f.isSymbolicLink() || !f.isFile()) continue
      if (!UE_SHIPPING_EXE.test(f.name.toLowerCase())) continue
      const full = join(win64, f.name)
      try {
        if ((await lstat(full)).isSymbolicLink()) continue
      } catch {
        continue
      }
      if (!isContainedWithin(bottleDir, resolve(full))) continue
      shippingExes.push(full)
    }
  }
  shippingExes.sort()
  return { steamworksDir, shippingExes: shippingExes.slice(0, UE_SHIPPING_MAX) }
}

/**
 * quick 261024-i94: the bottle-contained root both placement branches walk.
 * Containment is T-oq7-03 / T-24-06; the fallback is the exe's own folder.
 */
export function resolveWalkRoot(
  bottleDir: string,
  resolvedExePath: string,
  gameInstallRoot: string | undefined
): string {
  return gameInstallRoot &&
    isContainedWithin(bottleDir, resolve(gameInstallRoot))
    ? resolve(gameInstallRoot)
    : dirname(resolvedExePath)
}

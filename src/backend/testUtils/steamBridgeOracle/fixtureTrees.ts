/**
 * The fixture-tree builders for the Phase 95 Steam bridge oracles (95-02): a real per-game bridge bottle
 * tree inside a fake HOME, synthetic PEs and fake built shims to put in it, and the tree manifest the
 * bridge parity oracle compares.
 *
 * "Same installed layout" (95-RESEARCH, parity oracle) is the set of relative paths under the game
 * folder with their sizes, plus the sha1 of every `steam_api*.dll` and every `*.gamelib-orig` (the two
 * kinds of file the placement rules decide the bytes of). The manifest is what a golden step's `tree`
 * holds, so a Rust replay that builds the same tree is held to the TypeScript's.
 *
 * Nothing here is a real game binary: the PEs come from the in-repo synthetic builders
 * (`buildImportPe`, `buildManagedPe`) and the shims are marker bytes. The bottle path matches
 * `gamelib-steaminstall/src/bridge_facts.rs` (`bottle_dir`, `bottle_steam_root`) so a Rust replay seeds
 * the same tree. Every path is built with `path.join` and stays inside the `home` it is given.
 */
import { createHash } from 'crypto'
import {
  existsSync,
  lstatSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  readlinkSync,
  writeFileSync
} from 'fs'
import { dirname, isAbsolute, join, relative, sep } from 'path'
import {
  BRIDGE_SHIM64_FILENAME,
  BRIDGE_SHIM_FILENAME
} from 'backend/storeManagers/steam/bridge/shimOriginals'
import { buildImportPe } from 'backend/storeManagers/steam/bridge/__tests__/fixtures/importPe'
import { buildManagedPe } from 'backend/storeManagers/steam/bridge/__tests__/fixtures/managedPe'

/** `DEFAULT_BRIDGE_BOTTLE_NAME` of `bridge_facts.rs`: per-game bottles are `<this>-<appId>`. */
const BRIDGE_BOTTLE_PREFIX = 'GameLibSteamBridge'

/** The GameLib shim marker `isGameLibShimBytes` reads (the native generator's `g_gamelib_shim_marker`). */
const SHIM_MARKER = 'GameLibSteamBridgeShim/2'

/**
 * One entry of a tree manifest: a file's relative path, its size, and its sha1 when it is a shim or an
 * original. A symlink is listed as `{ path, size: 0, link: true }`: its own entry, never the size of
 * what it points at (a directory's size is the filesystem's, not the case's).
 */
export interface TreeManifestEntry {
  path: string
  size: number
  sha1?: string
  link?: true
}

export interface BridgeBottleOptions {
  /** The folder name under `steamapps/common` (and the manifest's `installdir`). */
  installdir: string
  /** Files to write into the game folder: relative path to text or bytes. */
  files?: Record<string, string | Buffer>
}

export interface BridgeBottleTree {
  bottleDir: string
  gameDir: string
}

export type GamePeOptions =
  | { kind: 'import'; plus: boolean; dlls: string[]; trailingAscii?: string }
  | ({ kind: 'managed' } & NonNullable<Parameters<typeof buildManagedPe>[0]>)

/** A path segment that is one plain name, never a separator or a traversal. */
function assertPlainSegment(what: string, value: string): void {
  if (
    value.length === 0 ||
    value === '.' ||
    value === '..' ||
    /[\\/\0]/.test(value)
  ) {
    throw new Error(`${what} ${JSON.stringify(value)} is not a plain name`)
  }
}

/** The absolute path of `rel` under `root`, refusing anything that escapes it. */
function insideRoot(root: string, rel: string): string {
  const full = join(root, ...rel.split('/'))
  const back = relative(root, full)
  if (
    rel.length === 0 ||
    back.length === 0 ||
    back.split(sep)[0] === '..' ||
    isAbsolute(back)
  ) {
    throw new Error(`${JSON.stringify(rel)} is not a path inside ${root}`)
  }
  return full
}

function writeFileDeep(file: string, content: string | Buffer): void {
  mkdirSync(dirname(file), { recursive: true })
  writeFileSync(file, content)
}

/**
 * Creates `<home>/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-<appId>/` with its
 * `cxbottle.conf`, `drive_c/Program Files (x86)/Steam/steamapps/appmanifest_<appId>.acf` and the game
 * folder `steamapps/common/<installdir>` holding `files`, the layout `bridge_facts.rs` reads
 * (`is_bridge_bottle_ready`, `find_bridge_install_bottle`).
 */
export function seedBridgeBottle(
  home: string,
  appId: string,
  options: BridgeBottleOptions
): BridgeBottleTree {
  if (!/^\d+$/.test(appId)) {
    throw new Error(
      `seedBridgeBottle: ${JSON.stringify(appId)} is not a numeric app id`
    )
  }
  assertPlainSegment('seedBridgeBottle installdir', options.installdir)
  const bottleDir = join(
    home,
    'Library',
    'Application Support',
    'CrossOver',
    'Bottles',
    `${BRIDGE_BOTTLE_PREFIX}-${appId}`
  )
  const steamapps = join(
    bottleDir,
    'drive_c',
    'Program Files (x86)',
    'Steam',
    'steamapps'
  )
  const gameDir = join(steamapps, 'common', options.installdir)
  writeFileDeep(join(bottleDir, 'cxbottle.conf'), '[Bottle]\n')
  writeFileDeep(
    join(steamapps, `appmanifest_${appId}.acf`),
    [
      '"AppState"',
      '{',
      `\t"appid"\t\t"${appId}"`,
      `\t"installdir"\t\t"${options.installdir}"`,
      '\t"StateFlags"\t\t"4"',
      '}',
      ''
    ].join('\n')
  )
  mkdirSync(gameDir, { recursive: true })
  for (const [rel, content] of Object.entries(options.files ?? {})) {
    writeFileDeep(insideRoot(gameDir, rel), content)
  }
  return { bottleDir, gameDir }
}

/**
 * Writes a synthetic PE at `path` from the in-repo builders and returns its bytes: an import PE
 * (x86 or x64, with named imported DLLs) or a managed PE. Never a real game binary.
 */
export function writeGamePe(path: string, options: GamePeOptions): Buffer {
  const bytes =
    options.kind === 'import'
      ? buildImportPe({
          plus: options.plus,
          dlls: options.dlls,
          trailingAscii: options.trailingAscii
        })
      : buildManagedPe(options)
  writeFileDeep(path, bytes)
  return bytes
}

/**
 * Writes fake built shims for x86 and x64 under `<home>/built-shims` and returns the two source paths a
 * placement call takes (`shimSourcePath`, `shim64SourcePath`). Each carries the GameLib shim marker, so
 * `isGameLibShimBytes` reads them as shims, and the two differ, so a one-arch swap is visible in a hash.
 */
export function writeBuiltShims(home: string): {
  shimSourcePath: string
  shim64SourcePath: string
} {
  const dir = join(home, 'built-shims')
  const shimSourcePath = join(dir, BRIDGE_SHIM_FILENAME)
  const shim64SourcePath = join(dir, BRIDGE_SHIM64_FILENAME)
  writeFileDeep(
    shimSourcePath,
    Buffer.from(`MZ\0\0${SHIM_MARKER} x86 fake built shim\0`, 'latin1')
  )
  writeFileDeep(
    shim64SourcePath,
    Buffer.from(`MZ\0\0${SHIM_MARKER} x64 fake built shim\0`, 'latin1')
  )
  return { shimSourcePath, shim64SourcePath }
}

/** A `steam_api*.dll` or a `*.gamelib-orig`: the files whose bytes the placement rules decide. */
const HASHED = /(^steam_api[^/]*\.dll$|\.gamelib-orig$)/i

function walkFiles(dir: string, out: string[]): void {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name)
    if (entry.isDirectory()) walkFiles(full, out)
    else out.push(full)
  }
}

/**
 * The tree manifest of `gameDir`: every file as `{ path, size }` with a forward-slash path relative to
 * the game folder, sorted by path, plus `sha1` for the `steam_api*.dll` and `*.gamelib-orig` files only.
 * Two trees differing in one shim byte give different manifests.
 */
export function treeManifest(gameDir: string): TreeManifestEntry[] {
  const files: string[] = []
  walkFiles(gameDir, files)
  return files
    .map((full): TreeManifestEntry => {
      const rel = relative(gameDir, full).split(sep).join('/')
      const stat = lstatSync(full)
      if (stat.isSymbolicLink()) return { path: rel, size: 0, link: true }
      const entry: TreeManifestEntry = { path: rel, size: stat.size }
      const name = rel.slice(rel.lastIndexOf('/') + 1)
      if (HASHED.test(name)) {
        entry.sha1 = createHash('sha1').update(readFileSync(full)).digest('hex')
      }
      return entry
    })
    .sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0))
}

/**
 * One entry of a Bottles-root manifest (95.1-05): a file with its size and the sha1 of its bytes, a
 * directory by its path alone, a link with the target it reads (`readlink`, never followed).
 */
export interface BottlesManifestEntry {
  /** Relative to the root, `/`-joined. */
  path: string
  kind: 'file' | 'dir' | 'link'
  size?: number
  sha1?: string
  target?: string
}

function walkEntries(
  root: string,
  dir: string,
  out: BottlesManifestEntry[]
): void {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name)
    const path = relative(root, full).split(sep).join('/')
    // lstat, never stat: a link is its own entry and nothing under its referent is listed through it.
    const stat = lstatSync(full)
    if (stat.isSymbolicLink()) {
      out.push({ path, kind: 'link', target: readlinkSync(full) })
    } else if (stat.isDirectory()) {
      out.push({ path, kind: 'dir' })
      walkEntries(root, full, out)
    } else {
      out.push({
        path,
        kind: 'file',
        size: stat.size,
        sha1: createHash('sha1').update(readFileSync(full)).digest('hex')
      })
    }
  }
}

/**
 * The manifest of a Bottles root: every entry under it (files, directories and links, so an empty
 * directory counts) as `{ path, kind, size?, sha1?, target? }`, sorted by path. Files carry the size and the
 * lowercase-hex sha1 of every file, links carry their `readlink` target and are never followed, so "a removal
 * touched no sibling bottle and followed no link" is a comparison of two manifests. A root that does not
 * exist has an empty manifest.
 */
export function bottlesManifest(bottlesRoot: string): BottlesManifestEntry[] {
  const out: BottlesManifestEntry[] = []
  if (existsSync(bottlesRoot)) walkEntries(bottlesRoot, bottlesRoot, out)
  return out.sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0))
}

/**
 * The 97.2 rig for the overlay's file effects (Phase 97.2-02): the fake-HOME rig the real TypeScript
 * `checkOverlayInputs` (`overlayLaunch.ts`) and `openOverlayWineLog` (`overlayWineLog.ts`) run over. It is the overlay
 * recorders' only rig, a sibling of `drmRig.ts` and `headRig.ts` (neither is edited). The profile underneath is
 * `createFakeHomeProfile()`'s, opened by `withSteamBridgeOracleProfile`; nothing here spawns a process, reaches the
 * network or reads the operator's real profile.
 *
 * What it seeds. Every step of a case gets a fresh "slot", `<HOME>/overlay-files/<slot>/`, so one case can record several
 * trees and none sees another's. Inside a slot the layout is a contract with the Rust replay (`golden_overlay_files.rs`
 * rebuilds it from the recorded seed alone):
 *
 * - `seedSteamDylibDir`: `<slot>/steam-dir/{steamloader,gameoverlayrenderer}.dylib`. Each is one of `file` (a regular file),
 *   `dir` (a directory), `missing`, `symlink-to-file` (a link to the regular file `<slot>/real/<name>`) or
 *   `symlink-dangling` (a link to nothing).
 * - `seedOverlayShim`: `<slot>/shim/overlay_shim.dylib`, the same five kinds.
 * - `seedOverlayTraceRoot`: the app folder `<slot>/app`, whose overlay trace root is
 *   `<slot>/app/steam-bridge/overlay/trace`. The root is `missing`, `dir` (made 0700), `dir-0755`, `symlink-to-dir` (a link
 *   to `<slot>/outside`, made first), `symlink-dangling` or `file`. Its `existing` entries are made through the root's own
 *   path, so beneath a `symlink-to-dir` root they land in `<slot>/outside`. An entry is a `file` (its text is its own
 *   name), a `dir-with-file` (a directory holding `keep.txt`, so a manifest, which lists files, shows it), a
 *   `symlink-to-file` (to `<slot>/real/<name>`) or a `symlink-dangling`.
 * - `manifestOf` is `fixtureTrees.treeManifest`: every file under a slot as `{ path, size }` (a link is
 *   `{ path, size: 0, link: true }`, never what it points at), the tree a step records after the call.
 *
 * A seed is a plain value (`SteamDylibSeed`, `TraceRootSeed`), never an absolute path, so a golden holds what the case
 * built and a Rust replay builds the identical tree.
 */
import {
  chmodSync,
  mkdirSync,
  symlinkSync,
  writeFileSync,
  existsSync
} from 'fs'
import { join } from 'path'
import type { SteamBridgeOracleProfile } from './harness'

export { treeManifest as manifestOf } from './fixtureTrees'

/** What sits at one seeded name. */
export type SeedKind =
  | 'file'
  | 'dir'
  | 'missing'
  | 'symlink-to-file'
  | 'symlink-dangling'

/** What an `existing` entry of the trace root is. */
export type TraceEntryKind =
  | 'file'
  | 'dir-with-file'
  | 'symlink-to-file'
  | 'symlink-dangling'

export interface TraceEntrySeed {
  name: string
  kind: TraceEntryKind
}

/** What the trace root itself is. */
export type TraceRootKind =
  | 'missing'
  | 'dir'
  | 'dir-0755'
  | 'symlink-to-dir'
  | 'symlink-dangling'
  | 'file'

export interface TraceRootSeed {
  root: TraceRootKind
  existing?: TraceEntrySeed[]
}

export interface SteamDylibSeed {
  loader: SeedKind
  renderer: SeedKind
}

export const STEAM_DYLIB_NAMES = [
  'steamloader.dylib',
  'gameoverlayrenderer.dylib'
] as const

/** The overlay trace root's components under an app folder (`overlayPaths.ts`). */
const TRACE_COMPONENTS = ['steam-bridge', 'overlay', 'trace'] as const

/** A path segment that is one plain name. */
function assertPlain(what: string, value: string): void {
  if (
    value.length === 0 ||
    value === '.' ||
    value === '..' ||
    /[\\/\0]/.test(value)
  ) {
    throw new Error(`${what} ${JSON.stringify(value)} is not a plain name`)
  }
}

/** `<HOME>/overlay-files/<slot>`, the directory a step's tree lives in (made when missing). */
export function slotDir(
  profile: SteamBridgeOracleProfile,
  slot: string
): string {
  assertPlain('overlay rig slot', slot)
  const dir = join(profile.home, 'overlay-files', slot)
  mkdirSync(dir, { recursive: true })
  return dir
}

function seedName(
  slot: string,
  dir: string,
  name: string,
  kind: SeedKind
): void {
  const at = join(dir, name)
  if (kind === 'missing') return
  if (kind === 'file') {
    writeFileSync(at, `${name}\n`)
  } else if (kind === 'dir') {
    mkdirSync(at)
  } else if (kind === 'symlink-to-file') {
    const real = join(slot, 'real')
    mkdirSync(real, { recursive: true })
    writeFileSync(join(real, name), `${name}\n`)
    symlinkSync(join(real, name), at)
  } else {
    symlinkSync(join(slot, 'nowhere', name), at)
  }
}

/**
 * Seeds Mac Steam's dylib directory `<slot>/steam-dir` with the two dylibs `checkOverlayInputs` reads and answers the
 * directory.
 */
export function seedSteamDylibDir(
  profile: SteamBridgeOracleProfile,
  spec: SteamDylibSeed,
  slot = 'slot'
): string {
  const root = slotDir(profile, slot)
  const dir = join(root, 'steam-dir')
  mkdirSync(dir, { recursive: true })
  seedName(root, dir, STEAM_DYLIB_NAMES[0], spec.loader)
  seedName(root, dir, STEAM_DYLIB_NAMES[1], spec.renderer)
  return dir
}

/** Seeds the overlay shim `<slot>/shim/overlay_shim.dylib` and answers its path (the path whether or not it exists). */
export function seedOverlayShim(
  profile: SteamBridgeOracleProfile,
  kind: SeedKind,
  slot = 'slot'
): string {
  const root = slotDir(profile, slot)
  const dir = join(root, 'shim')
  mkdirSync(dir, { recursive: true })
  seedName(root, dir, 'overlay_shim.dylib', kind)
  return join(dir, 'overlay_shim.dylib')
}

function seedEntry(slot: string, root: string, entry: TraceEntrySeed): void {
  assertPlain('trace entry name', entry.name)
  const at = join(root, entry.name)
  if (entry.kind === 'file') {
    writeFileSync(at, `${entry.name}\n`)
  } else if (entry.kind === 'dir-with-file') {
    mkdirSync(at)
    writeFileSync(join(at, 'keep.txt'), 'keep\n')
  } else if (entry.kind === 'symlink-to-file') {
    const real = join(slot, 'real')
    mkdirSync(real, { recursive: true })
    writeFileSync(join(real, entry.name), `${entry.name}\n`)
    symlinkSync(join(real, entry.name), at)
  } else {
    symlinkSync(join(slot, 'nowhere', entry.name), at)
  }
}

/**
 * Seeds an overlay trace root in `<slot>/app` and answers the app folder and the trace root (the path whether or not
 * it exists).
 */
export function seedOverlayTraceRoot(
  profile: SteamBridgeOracleProfile,
  spec: TraceRootSeed,
  slot = 'slot'
): { appFolder: string; traceRoot: string } {
  const slotRoot = slotDir(profile, slot)
  const appFolder = join(slotRoot, 'app')
  const traceRoot = join(appFolder, ...TRACE_COMPONENTS)
  mkdirSync(join(appFolder, TRACE_COMPONENTS[0], TRACE_COMPONENTS[1]), {
    recursive: true
  })
  if (spec.root === 'dir' || spec.root === 'dir-0755') {
    mkdirSync(traceRoot)
    chmodSync(traceRoot, spec.root === 'dir' ? 0o700 : 0o755)
  } else if (spec.root === 'symlink-to-dir') {
    const outside = join(slotRoot, 'outside')
    mkdirSync(outside)
    symlinkSync(outside, traceRoot)
  } else if (spec.root === 'symlink-dangling') {
    symlinkSync(join(slotRoot, 'nowhere'), traceRoot)
  } else if (spec.root === 'file') {
    writeFileSync(traceRoot, 'not a directory\n')
  }
  if (spec.existing !== undefined && spec.existing.length > 0) {
    if (!existsSync(traceRoot)) {
      throw new Error('existing entries need a trace root that resolves')
    }
    for (const entry of spec.existing) seedEntry(slotRoot, traceRoot, entry)
  }
  return { appFolder, traceRoot }
}

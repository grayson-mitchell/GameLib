/**
 * Phase 95 plan 12 (G7, Pitfall 10): the headless path to the Rust Steam bridge. `meta/` tools reach the
 * bridge's walks, readers, coverage and verdict reading only through the `gamelib-steambridge-cli` binary
 * built from `src-tauri/crates/gamelib-steambridge-cli`, so a census reads the same logic install and launch
 * use, never a second copy of it.
 *
 * The CLI is spawned argv-form, never via a shell; JSON args are serialised, never interpolated.
 *
 * Fake-HOME convention (gamelib-conventions two-profile rule, isolated half): every `runSteambridgeCliSync`
 * call gets a FRESH `createFakeHomeProfile({ prefix: 'gamelib-steambridge-' })` because the CLI reads no
 * profile: every input is an explicit path in its argument.
 *
 * `cargo build` is NOT run from here. A fake HOME hides ~/.cargo and ~/.rustup, so the build is the
 * package.json `steambridge-cli:build` prefix on the scripts that need the binary, run in the operator's real
 * environment. A missing binary fails with a message naming that command.
 */
import { spawnSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { join } from 'node:path'

import { createFakeHomeProfile } from '../src/backend/testUtils/fakeHomeProfile'

const STEAMBRIDGE_CLI_BUILD_COMMAND =
  'cargo build -p gamelib-steambridge-cli --manifest-path src-tauri/Cargo.toml'

const MAX_BUFFER = 16 * 1024 * 1024

type Arch = 'x86' | 'x64'

export interface CoverageEvaluateArgs {
  arch: Arch
  symbols: string[]
  pool: {
    /** A Mono title's Managed versions: when non-empty they alone form the pool. */
    managedVersions?: string[] | null
    dllVersions?: string[]
    exeVersions?: string[]
  }
  /** Problems the caller wants appended to the missing list, verbatim. */
  versionProblems?: string[]
}

export interface CoverageEvaluateResult {
  /** [family, version] pairs, in the order the families were met. */
  required: Array<[string, string]>
  /** `<family>@unknown-version` and `<family>@ambiguous(...)`: never in `missingSymbols` unasked. */
  problems: string[]
  missingSymbols: string[]
  stubbedInterfaces: string[]
}

interface WalkedRuntimeDll {
  name: 'steam_api.dll' | 'steam_api64.dll'
  path: string
  isGamelibShim: boolean
}

interface WalkedImporterPe {
  path: string
  arch: Arch
  symbols: string[]
  delaySymbols: string[]
}

/** What `managed_scan` answers; `warnings` are fixed reason words (`managed-cap`), never a path. */
type ManagedScanAnswer = { warnings: string[] } & (
  | {
      kind: 'mono'
      assemblies: number
      unparsed: number
      symbols: string[]
      versionStrings: string[]
    }
  | { kind: 'il2cpp'; reason: 'il2cpp: not scanned' }
  | { kind: 'none' }
)

/** `verdict_parse`'s answer: the `.bridge` record as Rust reads it, `null` when it fails the shape. */
export interface ParsedBridgeVerdict {
  scan?: {
    status: 'clean' | 'miss'
    arch: Arch
    missingSymbols: string[]
    interfaceVersions: Record<string, string>
    stubbedInterfaces: string[]
  }
  [member: string]: unknown
}

/** One legacy-P2P evidence event (Phase 58 D-08a): a game-role 1202 / accept / send / read that names a peer. */
interface DrmP2pEvent {
  /** Order of the line among the game's trace events (ascending, from 1). */
  seq: number
  kind: 'request' | 'accept' | 'send' | 'read'
  peer: string
  bytes?: number
  ok?: boolean
}

/** What the census reads out of one app-log segment (`drm::trace::DrmEvidence`, the field names of `drmTrace.ts`). */
export interface DrmEvidence {
  anchored: boolean
  gameInterfaces: string[]
  gameCalls: string[]
  gameCallbacks: number[]
  gameLobbyEnterOk: boolean
  gameConnStates: number[]
  /** D-08a: ordered game-role 1202 / accept / send / read events that name a peer. */
  gameP2p: DrmP2pEvent[]
  helperEvents: number
  pidConflict: boolean
}

/** The flags of the best candidate peer of the legacy-P2P join (`drm::trace::LegacyP2pScore`). */
interface LegacyP2pScore {
  request: boolean
  accepted: boolean
  send: boolean
  read: boolean
  complete: boolean
}

/** Where a DRM launch segment starts: an index into the files as given, and the line of the last anchor in that file. */
export interface DrmSegmentLocation {
  fileIndex: number
  lineIndex: number
}

/**
 * `drm_evidence`'s arguments: the census's app-log files (at most 12, absolute paths, the mtime it observed and the size
 * it read to), never log text. The op reads each file itself, `O_NOFOLLOW`, as a regular file, from the trailing bytes
 * ending at `size`. `from` starts the segment at a location instead of locating it.
 */
interface DrmEvidenceArgs {
  appId: string
  files: Array<{ path: string; mtimeMs: number; size: number }>
  from?: DrmSegmentLocation
}

/** `drm_evidence`'s answer: the segment (`null` when no file holds an anchor), the evidence over it, and the P2P score. */
export interface DrmEvidenceResult {
  segment: DrmSegmentLocation | null
  evidence: DrmEvidence
  legacyP2p: LegacyP2pScore
}

/** Every CLI op: `[arguments, answer]`. */
interface SteambridgeCliContract {
  coverage_evaluate: [CoverageEvaluateArgs, CoverageEvaluateResult]
  drm_evidence: [DrmEvidenceArgs, DrmEvidenceResult]
  effective_arch: [{ path: string }, { arch: Arch | null }]
  importer_pes: [
    {
      root: string
      excludePath: string
      appId: string
      priorityPaths?: string[]
    },
    { importers: WalkedImporterPe[]; warnings: string[] }
  ]
  interface_versions: [
    { path: string; managed?: boolean },
    { versions: string[] }
  ]
  managed_partition: [
    { names: string[]; arch: Arch },
    { required: string[]; unservedFamilyCount: number }
  ]
  managed_scan: [
    { bottleDir: string; exePath: string; arch: Arch },
    ManagedScanAnswer
  ]
  runtime_dlls: [
    { root: string; extraRoots?: string[] },
    { dlls: WalkedRuntimeDll[] }
  ]
  runtime_lookup: [{ symbols: string[] }, { runtimeLookup: boolean }]
  shim_exports: [
    { arch: Arch; symbols?: string[] },
    { count: number; exported: string[] }
  ]
  unreal_layout: [
    { bottleDir: string; dir: string },
    { steamworksDir: string | null; shippingExes: string[] } | null
  ]
  verdict_parse: [{ record: unknown }, ParsedBridgeVerdict | null]
  walk_root: [
    { bottleDir: string; exePath: string; installPath?: string },
    { root: string }
  ]
}

export type SteambridgeCliOp = keyof SteambridgeCliContract
export type SteambridgeCliArgsFor<Op extends SteambridgeCliOp> =
  SteambridgeCliContract[Op][0]
export type SteambridgeCliResultFor<Op extends SteambridgeCliOp> =
  SteambridgeCliContract[Op][1]

/** One CLI call as a function: the seam the census injects, so its unit tests need no binary. */
export type SteambridgeCliRun = <Op extends SteambridgeCliOp>(
  op: Op,
  args: SteambridgeCliArgsFor<Op>
) => SteambridgeCliResultFor<Op>

export function resolveSteambridgeCliPath(
  env: NodeJS.ProcessEnv = process.env,
  cwd: string = process.cwd()
): string {
  const targetDir = env.CARGO_TARGET_DIR || join(cwd, 'src-tauri', 'target')
  const exe = process.platform === 'win32' ? '.exe' : ''
  return join(targetDir, 'debug', `gamelib-steambridge-cli${exe}`)
}

function missingBinaryError(cli: string): Error {
  return new Error(
    `gamelib-steambridge-cli not found at ${cli}. Build it with: ${STEAMBRIDGE_CLI_BUILD_COMMAND} (is cargo on PATH?)`
  )
}

/**
 * Throws the missing-binary error up front when the CLI is not built. Callers that swallow per-title
 * failures (the census) call this once first, so a missing binary aborts the run instead of reading every
 * title as "no evidence".
 */
export function assertSteambridgeCliPresent(
  cli: string = resolveSteambridgeCliPath()
): void {
  if (!existsSync(cli)) throw missingBinaryError(cli)
}

/** Pure: the single-shot stdout contract (0 = one JSON value; 2 = op refusal; 64 = usage). */
export function parseCliResult(
  op: string,
  status: number | null,
  stdout: string,
  stderr: string
): unknown {
  if (status !== 0) {
    throw new Error(
      `gamelib-steambridge-cli ${op} exited with status ${status}: ${stderr.trim()}`
    )
  }
  try {
    return JSON.parse(stdout)
  } catch {
    throw new Error(
      `gamelib-steambridge-cli ${op} printed unparseable output: ${stdout.slice(0, 200)}`
    )
  }
}

export const runSteambridgeCliSync: SteambridgeCliRun = (op, args) => {
  const cli = resolveSteambridgeCliPath()
  assertSteambridgeCliPresent(cli)
  const profile = createFakeHomeProfile({ prefix: 'gamelib-steambridge-' })
  try {
    const r = spawnSync(cli, [op, JSON.stringify(args)], {
      env: profile.childEnv(process.env),
      encoding: 'utf-8',
      maxBuffer: MAX_BUFFER
    })
    if (r.error) throw r.error
    return parseCliResult(
      op,
      r.status,
      r.stdout,
      r.stderr
    ) as SteambridgeCliResultFor<typeof op>
  } finally {
    try {
      profile.dispose()
    } catch {
      /* best effort */
    }
  }
}

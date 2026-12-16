/**
 * 92.2-03 (D-05, D-15, D-18): capture real transcripts of the bundled nile for the Rust port's replay tests, redact
 * them in memory, give each an OS twin, and write them as fixtures of the `gamelib-nile` crate.
 *
 *   pnpm capture:nile -- --list                      the case ids
 *   pnpm capture:nile -- --case <id>                 one case (`library-sync-network-down` is run only by name,
 *                                                    with the network off for that one command)
 *   pnpm capture:nile -- --read-only                 `version`, then every read-only case
 *   pnpm capture:nile -- --synthetic-network-down    builds `library-sync-network-down` from the real line shapes;
 *                                                    only for an operator who declined the live capture
 *   pnpm capture:nile -- --lifecycle [--steps a,b]   the state-changing cases (92.2-06) on the title named in
 *                                                    `transcripts/CAPTURE_TITLE.json`, in a scratch install base
 *
 * THE REAL-PROFILE ARM (D-05, D-18, the two-profile rule in CLAUDE.md). This tool is the one named, justified place
 * where a transcript can only come from a POPULATED profile: nile's output for a signed-in account is what the
 * parsers must match, and an empty profile cannot produce it. So each case
 *   1. makes a fresh `createFakeHomeProfile()` (all eight home/config/state variables inside it),
 *   2. copies the operator's real `nile_config` directory (only `current_user.json`, `installed.json`,
 *      `library.json`, the `.enc` token file and `SDK`) into `<profile>/nile_config` with `fs.cpSync` and only READS
 *      `current_user.json`, `library.json` and `installed.json` there: the real directory is never written, moved or
 *      locked (a source scan in `nileRedact.test.ts` pins that every use of the real path is a read or the `cpSync`
 *      source). The `.enc` token file is copied, never opened,
 *   3. runs the bundled nile with `NILE_CONFIG_PATH=<profile>/nile_config` and `LANG=C`, stdin ignored, so a token
 *      refresh lands in the copy, and
 *   4. disposes the profile (copy included) in a `finally`.
 * A case that needs no account (`version`, and `auth-login-data`, which only prints on a SIGNED-OUT config) copies
 * nothing, or only `SDK`.
 * Raw output exists only in memory: it passes `redactChunks` and the per-regex match-count check before a case is
 * written, and every byte about to be written is scanned for the in-memory literals, then the whole tree is scanned
 * again after the write, for the literals and for the hashes (T-92.2-06). Output names labels only, never a value.
 *
 * Cases record the Node `data` events of stdout and stderr in arrival order (`chunks.json`
 * `{ pipe, text, delayMs }`), never a shell redirect: a parser accumulates across chunk boundaries. Every real case
 * also gets `<id>--win32` and `<id>--linux` twins, labelled `synthetic` and owed a live capture (D-15).
 *
 * Guarded `require.main === module && !process.env.JEST_WORKER_ID`: importing this module never runs it.
 * macOS only (the operator's signed-in profile and the bundled darwin binary).
 */
import { execFileSync, spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { lookup } from 'node:dns/promises'
import {
  cpSync,
  existsSync,
  lstatSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  realpathSync,
  rmSync,
  statSync,
  statfsSync,
  writeFileSync
} from 'node:fs'
import { get as httpsGet } from 'node:https'
import { homedir, userInfo } from 'node:os'
import {
  basename,
  dirname,
  isAbsolute,
  join,
  relative,
  resolve,
  sep
} from 'node:path'

import { createFakeHomeProfile } from '../src/backend/testUtils/fakeHomeProfile'
import {
  MARKER_LIBRARY_SYNC_SUCCESS,
  MARKER_NO_GAMES_INSTALLED,
  MARKER_REFRESH_FAILURE,
  chunkMatchCounts,
  joinPipe,
  leakHashesOf,
  leftoverLiterals,
  matchCountDifferences,
  redactArgv,
  redactChunks,
  scanForLeaks,
  twinFor,
  type Chunk,
  type RedactLiterals,
  type RedactRoots,
  type TwinOs
} from './nileRedact'

// process.cwd(), NOT __dirname: this script is bundled by esbuild into a private tmpdir by meta/runTs.cjs,
// so __dirname lies outside the repo. `pnpm` runs package scripts from the repo root.
const REPO_ROOT = process.cwd()
const FIXTURES = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-nile',
  'tests',
  'fixtures'
)
const TRANSCRIPTS = join(FIXTURES, 'transcripts')
const REAL_CONFIG = join(
  homedir(),
  'Library',
  'Application Support',
  'gamelib',
  'nile_config'
)
const CASE_TIMEOUT_MS = 120_000
const HARD_KILL_MS = 10_000
const TWIN_OSES: readonly TwinOs[] = ['win32', 'linux']

/**
 * The ONLY place the real config path is used. `nileRedact.test.ts` scans this file's source: every call of this
 * function must be the first argument of a read verb or of `cpSync`, so nothing here can write the real config.
 */
function realConfigPath(...parts: string[]): string {
  return join(REAL_CONFIG, ...parts)
}

/** A JSON file of the real config, read (never written). */
function readRealJson<T>(...parts: string[]): T {
  return JSON.parse(readFileSync(realConfigPath(...parts), 'utf8')) as T
}

/** How a case's `nile_config` copy is made. */
type ConfigMode =
  /** No config at all: the case needs no account. */
  | 'none'
  /** Only `SDK`: nile is signed out, as `auth --login` requires. */
  | 'signed-out'
  /** `current_user.json`, `installed.json`, `library.json`, the `.enc` token file and `SDK`. */
  | 'signed-in'

interface CaseDef {
  /** The id the operator types after `--case`, and the directory under `transcripts/`. */
  id: string
  argv: string[]
  config: ConfigMode
  /** Part of `--read-only`. `library-sync-network-down` is run only by name. */
  inReadOnly: boolean
  /** Changes the COPY (never the real config) before the run. */
  prepare?: (nileDir: string) => void
  /** Refuse the run (return a label) when its output is not the shape the case exists to record. */
  check?: (
    stdout: string,
    output: string,
    exitCode: number | null
  ) => string | undefined
  /** The run is refused unless the network is really down. */
  needsNetworkDown?: boolean
}

const nowDate = (): string => new Date().toISOString().slice(0, 10)

function readJson<T>(path: string): T {
  return JSON.parse(readFileSync(path, 'utf8')) as T
}

function nileBin(): string {
  const arch = process.arch === 'arm64' ? 'arm64' : 'x64'
  return join(REPO_ROOT, 'public', 'bin', arch, 'darwin', 'nile', 'nile')
}

/** The nile build the bundle holds, without the `v` the release tag carries (`1.2.0`). */
function nileVersion(): string {
  const tags = readJson<Record<string, string>>(
    join(REPO_ROOT, 'public', 'bin', '.release_tags')
  )
  const tag = tags.nile
  if (tag === undefined) throw new Error('.release_tags names no nile')
  return tag.replace(/^v/, '')
}

interface Session {
  literals: RedactLiterals
  /** The id of the first library entry that is not installed (a public product id), when there is one. */
  uninstalledProductId?: string
}

/** What identifies the operator's account, read from the real config; never printed or committed. */
function readSession(): Session {
  const literals: RedactLiterals = { emails: [] }
  if (existsSync(realConfigPath('nile', 'current_user.json'))) {
    const user = readRealJson<{ name?: string; user_id?: string }>(
      'nile',
      'current_user.json'
    )
    literals.username = user.name
    literals.userId = user.user_id
    if (user.user_id !== undefined) {
      literals.accountHash = createHash('md5')
        .update(user.user_id, 'utf8')
        .digest('hex')
    }
  }
  const installedIds = new Set<string>()
  if (existsSync(realConfigPath('nile', 'installed.json'))) {
    for (const entry of readRealJson<{ id?: string }[]>(
      'nile',
      'installed.json'
    )) {
      if (entry.id !== undefined) installedIds.add(entry.id)
    }
  }
  let uninstalledProductId: string | undefined
  if (existsSync(realConfigPath('nile', 'library.json'))) {
    for (const entry of readRealJson<{ product?: { id?: string } }[]>(
      'nile',
      'library.json'
    )) {
      const id = entry.product?.id
      if (id !== undefined && !installedIds.has(id)) {
        uninstalledProductId = id
        break
      }
    }
  }
  return { literals, uninstalledProductId }
}

/** Every file of the real config with its mtime, to print before and after: the tool never writes it. */
function realConfigMtimes(): Record<string, number> {
  const out: Record<string, number> = {}
  const visit = (rel: string[]): void => {
    for (const entry of readdirSync(realConfigPath(...rel), {
      withFileTypes: true
    })) {
      const next = [...rel, entry.name]
      if (entry.isDirectory()) visit(next)
      else out[next.join('/')] = statSync(realConfigPath(...next)).mtimeMs
    }
  }
  if (existsSync(realConfigPath())) visit([])
  return out
}

interface Recorded {
  chunks: Chunk[]
  exit: { code: number | null; signal: string | null }
}

/** Signal a whole process group (the child is spawned `detached`, so its pid leads one); never throws. */
function signalGroup(pid: number | undefined, signal: NodeJS.Signals): void {
  if (pid === undefined) return
  try {
    process.kill(-pid, signal)
  } catch {
    // The group is already gone.
  }
}

/** How a recorded run is started, watched and stopped. */
interface RunOptions {
  timeoutMs?: number
  /**
   * Stop the run (the group is sent SIGTERM, then SIGKILL 10 s later) once this is true of everything printed so
   * far.
   */
  killWhen?: (printed: string) => boolean
  /** Run this binary instead of nile (a CrossOver helper: `cxbottle`, `wineserver`). */
  bin?: string
  /**
   * A run that starts a GAME (the launch step). Its stdout and stderr are inherited by the game's own processes, which
   * outlive nile and leave its process group, so `close` may never come: such a run (1) stops recording the moment it
   * is stopped, so nothing the game prints after the cap is in the transcript, (2) ends on nile's `exit` (after a short
   * grace for the last chunk) and not on `close`, and (3) is force-ended, its pipes destroyed, `HARD_KILL_MS` + 5 s
   * after the stop whatever the game does. The caller reaps the game's processes by the scratch profile.
   */
  game?: boolean
}

/** The process groups of runs still going: a SIGINT or SIGTERM of this tool ends them (the children are detached). */
const activeGroups = new Set<number>()
type Profile = ReturnType<typeof createFakeHomeProfile>
/**
 * The scratch profiles not yet disposed. `process.exit` skips every `finally`, so a SIGINT or SIGTERM disposes them
 * itself: a profile holds a copy of the signed-in nile config (92.2 review WR-24).
 */
const liveProfiles = new Set<Profile>()
let signalHandlersInstalled = false

function installSignalHandlers(): void {
  if (signalHandlersInstalled) return
  signalHandlersInstalled = true
  for (const signal of ['SIGINT', 'SIGTERM'] as const) {
    process.on(signal, () => {
      for (const pid of activeGroups) signalGroup(pid, 'SIGKILL')
      disposeLiveProfiles()
      process.exit(130)
    })
  }
}

/** Ends what still runs under each live profile (a bottle's wineserver is in no run's group), then disposes it. */
export function disposeLiveProfiles(): void {
  for (const profile of [...liveProfiles]) {
    try {
      for (const pid of profilePids(profile.root)) {
        try {
          process.kill(pid, 'SIGKILL')
        } catch {
          // Gone already.
        }
      }
    } catch {
      // No pgrep: the dispose below still removes the copy.
    }
    try {
      profile.dispose()
    } catch {
      // Best effort on the way out; the next profile is still disposed.
    }
  }
}

/** `createFakeHomeProfile`, registered so a SIGINT or SIGTERM disposes it; its own `dispose` unregisters it. */
export function liveProfile(prefix: string): Profile {
  installSignalHandlers()
  const profile = createFakeHomeProfile({ prefix })
  liveProfiles.add(profile)
  const dispose = profile.dispose.bind(profile)
  profile.dispose = () => {
    liveProfiles.delete(profile)
    dispose()
  }
  return profile
}

/** How many profiles are live: the self-test's window on the registry. */
export const liveProfileCount = (): number => liveProfiles.size

/**
 * Run nile with stdin closed, recording each `data` event with the delay since the previous one. The child leads its
 * own process group (`detached: true`), so a timeout reaches whatever it started: SIGTERM to the group, SIGKILL 10 s
 * later. Every timer is cleared when the child closes.
 */
export function runRecorded(
  argv: string[],
  env: NodeJS.ProcessEnv,
  cwd: string,
  options: RunOptions = {}
): Promise<Recorded> {
  return new Promise((resolveRun, reject) => {
    const chunks: Chunk[] = []
    let last = Date.now()
    let printed = ''
    let stopping = false
    const timers: NodeJS.Timeout[] = []
    const child = spawn(options.bin ?? nileBin(), argv, {
      env,
      cwd,
      detached: true,
      stdio: ['ignore', 'pipe', 'pipe']
    })
    installSignalHandlers()
    if (child.pid !== undefined) activeGroups.add(child.pid)
    let finished = false
    const finish = (code: number | null, signal: string | null): void => {
      if (finished) return
      finished = true
      for (const timer of timers) clearTimeout(timer)
      if (child.pid !== undefined) activeGroups.delete(child.pid)
      if (options.game === true) {
        child.stdout.destroy()
        child.stderr.destroy()
      }
      resolveRun({ chunks, exit: { code, signal } })
    }
    const stop = (): void => {
      if (stopping) return
      stopping = true
      signalGroup(child.pid, 'SIGTERM')
      timers.push(
        setTimeout(() => signalGroup(child.pid, 'SIGKILL'), HARD_KILL_MS)
      )
      if (options.game === true) {
        timers.push(
          setTimeout(
            () => finish(child.exitCode, child.signalCode),
            HARD_KILL_MS + 5000
          )
        )
      }
    }
    timers.push(setTimeout(stop, options.timeoutMs ?? CASE_TIMEOUT_MS))
    let scheduled = false
    const record = (pipe: Chunk['pipe']) => (text: string) => {
      if (options.game === true && stopping) return
      const at = Date.now()
      chunks.push({ pipe, text, delayMs: at - last })
      last = at
      printed += text
      if (!scheduled && options.killWhen?.(printed) === true) {
        scheduled = true
        timers.push(setTimeout(stop, 0))
      }
    }
    child.stdout.setEncoding('utf8')
    child.stderr.setEncoding('utf8')
    child.stdout.on('data', record('stdout'))
    child.stderr.on('data', record('stderr'))
    child.on('error', (error) => {
      finished = true
      for (const timer of timers) clearTimeout(timer)
      if (child.pid !== undefined) activeGroups.delete(child.pid)
      reject(error)
    })
    if (options.game === true) {
      child.on('exit', (code, signal) => {
        timers.push(setTimeout(() => finish(code, signal), 500))
      })
    }
    child.on('close', (code, signal) => finish(code, signal))
  })
}

function walk(dir: string): string[] {
  const out: string[] = []
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name)
    if (entry.isDirectory()) out.push(...walk(full))
    else out.push(full)
  }
  return out
}

/**
 * `MANIFEST.json`: the REAL case ids (a case directory without `--`; the twins ride along), their count and the floor
 * the Rust replay holds the count to. The floor only rises, so editing the JSON alone cannot lower the bar.
 */
function updateManifest(): void {
  mkdirSync(TRANSCRIPTS, { recursive: true })
  const ids = readdirSync(TRANSCRIPTS, { withFileTypes: true })
    .filter(
      (entry) =>
        entry.isDirectory() &&
        !entry.name.includes('--') &&
        existsSync(join(TRANSCRIPTS, entry.name, 'meta.json'))
    )
    .map((entry) => entry.name)
    .sort()
  const path = join(TRANSCRIPTS, 'MANIFEST.json')
  const previous = existsSync(path)
    ? (readJson<{ floor?: number }>(path).floor ?? 0)
    : 0
  const floor = Math.max(previous, ids.length)
  writeFileSync(
    path,
    `${JSON.stringify({ ids, count: ids.length, floor }, null, 2)}\n`
  )
}

function writeCase(
  dir: string,
  chunks: readonly Chunk[],
  meta: Record<string, unknown>
): void {
  const out = join(TRANSCRIPTS, dir)
  mkdirSync(out, { recursive: true })
  writeFileSync(
    join(out, 'chunks.json'),
    `${JSON.stringify(chunks, null, 2)}\n`
  )
  writeFileSync(join(out, 'meta.json'), `${JSON.stringify(meta, null, 2)}\n`)
  updateManifest()
}

/** The hashes the leak test compares every run of every fixture against; the values themselves are never written. */
function writeLeakHashes(literals: RedactLiterals): void {
  const hashes = leakHashesOf(literals)
  if (hashes.userIdSha256 === undefined) return
  mkdirSync(FIXTURES, { recursive: true })
  writeFileSync(
    join(FIXTURES, 'leak-hashes.json'),
    `${JSON.stringify(hashes, null, 2)}\n`
  )
}

/**
 * After a write: every file of the fixtures tree searched again for the in-memory literals and for the hashes.
 * Throws, naming the file and the label, never the value.
 */
function rescanTree(session: Session, roots: RedactRoots): void {
  if (!existsSync(FIXTURES)) return
  const bad: string[] = []
  const tree: Record<string, string> = {}
  for (const file of walk(FIXTURES)) {
    const text = readFileSync(file, 'utf8')
    const rel = relative(FIXTURES, file).split('\\').join('/')
    tree[rel] = text
    for (const label of leftoverLiterals(text, session.literals, roots))
      bad.push(`${rel}: ${label}`)
  }
  bad.push(...scanForLeaks(tree, leakHashesOf(session.literals)))
  if (bad.length > 0) {
    throw new Error(
      `the written fixtures still hold an identity or a secret:\n${bad.join('\n')}`
    )
  }
}

/**
 * Run `write` then `check`; when either throws, put every path of `paths` back as it was before (a file or a directory
 * tree, or nothing when it did not exist) and rethrow. The post-write rescan is the last line of defence, so a
 * failure must not leave what was just written in the working tree for the next `git add` (92.2 review WR-25).
 */
export function writeOrRollBack(
  paths: readonly string[],
  write: () => void,
  check: () => void
): void {
  const before = paths.map((path) => {
    if (!existsSync(path)) return { path, kind: 'absent' as const }
    if (!statSync(path).isDirectory())
      return { path, kind: 'file' as const, bytes: readFileSync(path) }
    const files = walk(path).map((file) => ({
      rel: relative(path, file),
      bytes: readFileSync(file)
    }))
    return { path, kind: 'dir' as const, files }
  })
  try {
    write()
    check()
  } catch (error) {
    for (const saved of before) {
      rmSync(saved.path, { recursive: true, force: true })
      if (saved.kind === 'file') {
        mkdirSync(dirname(saved.path), { recursive: true })
        writeFileSync(saved.path, saved.bytes)
      } else if (saved.kind === 'dir') {
        mkdirSync(saved.path, { recursive: true })
        for (const file of saved.files) {
          const out = join(saved.path, file.rel)
          mkdirSync(dirname(out), { recursive: true })
          writeFileSync(out, file.bytes)
        }
      }
    }
    throw error
  }
}

/** A run the tool refused; carries up to 20 redacted lines of what nile printed, for the operator's report. */
class Refusal extends Error {
  constructor(
    message: string,
    readonly lines: string[] = []
  ) {
    super(message)
  }
}

interface FinishArgs {
  id: string
  argv: string[]
  run: Recorded
  session: Session
  /** The scratch profile the run lived in, replaced by `<SCRATCH>`. */
  profileRoot: string
  /** A synthetic case (built from real line shapes, never run): labelled so and owed a live capture. */
  synthetic?: boolean
  /** Extra `meta.json` keys (labels, sizes, parameter names; never a secret). */
  extraMeta?: Record<string, unknown>
}

function rootsFor(profileRoot: string): RedactRoots {
  return {
    home: [homedir()],
    userName: userInfo().username,
    scratch: [...new Set([profileRoot, realpathSync(profileRoot)])],
    repo: [...new Set([REPO_ROOT, realpathSync(REPO_ROOT)])]
  }
}

/** Up to 20 lines of a redacted run, each cut to 160 characters; withheld if any identity is left in them. */
function refusalLines(
  run: Recorded,
  session: Session,
  roots: RedactRoots
): string[] {
  const redacted = redactChunks(run.chunks, session.literals, roots)
  const text = redacted.chunks.map((chunk) => chunk.text).join('')
  if (
    leftoverLiterals(text, session.literals, roots).length > 0 ||
    scanForLeaks({ run: text }, leakHashesOf(session.literals)).length > 0
  ) {
    return ['(withheld: the output still holds an identity)']
  }
  return text
    .split(/\r?\n/)
    .filter((line) => line.trim().length > 0)
    .slice(0, 20)
    .map((line) => line.slice(0, 160))
}

/**
 * Redact one recorded run, refuse it on a parser match-count change or a surviving literal, and write it with its
 * two OS twins. Throws, naming labels only, when a check refuses it.
 */
function finishCase(a: FinishArgs): void {
  const { run, session } = a
  const roots = rootsFor(a.profileRoot)
  const redacted = redactChunks(run.chunks, session.literals, roots)

  const differing = matchCountDifferences(
    chunkMatchCounts(run.chunks),
    chunkMatchCounts(redacted.chunks)
  )
  if (differing.length > 0) {
    throw new Error(
      `${a.id}: redaction changed the parser match counts for ${differing.join(', ')}. Nothing was written.`
    )
  }

  const argvCounts = { ...redacted.replaced }
  const argv = redactArgv(a.argv, session.literals, roots, argvCounts)
  const synthetic = a.synthetic === true
  const meta = {
    nileVersion: nileVersion(),
    exitCode: run.exit.code,
    argv,
    os: 'darwin',
    label: synthetic ? 'synthetic' : 'real',
    owedLive: synthetic,
    capturedOn: `macos-${process.arch}`,
    capturedDate: nowDate(),
    env: { LANG: 'C', NILE_CONFIG_PATH: '<SCRATCH>/nile_config' },
    redaction: { version: 1, replaced: argvCounts },
    parserMatchCounts: chunkMatchCounts(redacted.chunks),
    exit: run.exit,
    ...a.extraMeta
  }

  // The twins, built before anything is written so a refused twin leaves nothing behind.
  const twins = TWIN_OSES.map((os) => {
    const chunks = redacted.chunks.map((chunk) => ({
      ...chunk,
      text: twinFor(os, chunk.text)
    }))
    const twinDiff = matchCountDifferences(
      chunkMatchCounts(redacted.chunks),
      chunkMatchCounts(chunks)
    )
    if (twinDiff.length > 0) {
      throw new Error(
        `${a.id}: the ${os} twin changed the parser match counts for ${twinDiff.join(', ')}. Nothing was written.`
      )
    }
    return {
      os,
      chunks,
      meta: {
        ...meta,
        os,
        label: 'synthetic',
        owedLive: true,
        twinOf: a.id,
        argv: meta.argv.map((arg) => twinFor(os, arg)),
        env: {
          ...meta.env,
          NILE_CONFIG_PATH: twinFor(os, meta.env.NILE_CONFIG_PATH)
        },
        note: `the ${a.id} transcript with its paths rewritten for ${os}; owed a live capture on that OS (Phase 99)`
      }
    }
  })

  // The final gate: every byte about to be written, scanned for the in-memory literals and the hashes.
  const bytes = [
    joinPipe(redacted.chunks, 'stdout'),
    joinPipe(redacted.chunks, 'stderr'),
    JSON.stringify(meta),
    ...twins.map((twin) => JSON.stringify([twin.chunks, twin.meta]))
  ].join('\n')
  const left = [
    ...leftoverLiterals(bytes, session.literals, roots),
    ...scanForLeaks({ bytes }, leakHashesOf(session.literals)).map((line) =>
      line.replace(/^bytes: /, '')
    )
  ]
  if (left.length > 0) {
    throw new Error(
      `${a.id}: the redacted text still holds ${left.join(', ')}. Nothing was written.`
    )
  }

  // What this call writes, put back as it was if the rescan refuses the tree: the case, its twins, the manifest (whose
  // floor only rises, so it is restored rather than recomputed) and the hash file.
  const touched = [
    join(TRANSCRIPTS, a.id),
    ...twins.map((twin) => join(TRANSCRIPTS, `${a.id}--${twin.os}`)),
    join(TRANSCRIPTS, 'MANIFEST.json'),
    join(FIXTURES, 'leak-hashes.json')
  ]
  writeOrRollBack(
    touched,
    () => {
      writeCase(a.id, redacted.chunks, meta)
      for (const twin of twins)
        writeCase(`${a.id}--${twin.os}`, twin.chunks, twin.meta)
      writeLeakHashes(session.literals)
    },
    () => {
      try {
        rescanTree(session, roots)
      } catch (error) {
        throw new Error(
          `${a.id}: ${(error as Error).message}\nThe case, its twins, MANIFEST.json and leak-hashes.json were put back as they were.`
        )
      }
    }
  )
}

/** The names a copy keeps; every other file of the real config (`manifests`, `syncpoint.raw`) is left behind. */
const SIGNED_IN_FILES = new Set([
  'current_user.json',
  'installed.json',
  'library.json'
])

/**
 * Make the `nile_config` copy a case runs against. The real directory is only the source of a `cpSync`. The
 * filter reads names, never contents; the `.enc` token file is copied byte for byte and never opened here.
 */
function copyConfig(mode: ConfigMode, dest: string): void {
  mkdirSync(join(dest, 'nile'), { recursive: true })
  if (mode === 'none') return
  cpSync(realConfigPath(), dest, {
    recursive: true,
    filter: (src: string): boolean => {
      const name = basename(src)
      // `nile/backup-*` holds an OLD login moved aside by hand (its token and user data); never part of a copy.
      if (name.startsWith('backup-')) return false
      if (name === 'nile_config' || name === 'nile') return true
      if (src.split(sep).includes('SDK')) return true
      if (mode === 'signed-out') return false
      return SIGNED_IN_FILES.has(name) || name.endsWith('.enc')
    }
  })
}

/** Run one case against a fresh profile and write it. Throws, naming labels only, when a check refuses it. */
async function captureCase(
  def: CaseDef,
  session: Session,
  options: { write: boolean } = { write: true }
): Promise<Recorded> {
  const profile = liveProfile('gamelib-nile-capture-')
  try {
    const configDir = join(profile.root, 'nile_config')
    copyConfig(def.config, configDir)
    def.prepare?.(join(configDir, 'nile'))
    const env = {
      ...profile.childEnv({ PATH: process.env.PATH ?? '' }),
      NILE_CONFIG_PATH: configDir,
      LANG: 'C'
    }
    const run = await runRecorded(def.argv, env, profile.root)
    const roots = rootsFor(profile.root)

    const stdout = joinPipe(run.chunks, 'stdout')
    const output = run.chunks.map((chunk) => chunk.text).join('')
    const refused = def.check?.(stdout, output, run.exit.code)
    if (refused !== undefined) {
      throw new Refusal(
        `${def.id}: ${refused}. Nothing was written.`,
        refusalLines(run, session, roots)
      )
    }

    if (options.write) {
      finishCase({
        id: def.id,
        argv: def.argv,
        run,
        session,
        profileRoot: profile.root
      })
    }
    return run
  } finally {
    profile.dispose()
  }
}

const isJson = (text: string, shape: 'array' | 'object'): boolean => {
  try {
    const parsed: unknown = JSON.parse(text.trim())
    return shape === 'array'
      ? Array.isArray(parsed)
      : typeof parsed === 'object' && parsed !== null && !Array.isArray(parsed)
  } catch {
    return false
  }
}

/** A run that died in nile's own decrypt or token code, not one that spoke to Amazon. */
const NO_USABLE_LOGIN =
  'nile could not use the stored login (it printed a traceback); sign in to Amazon again in GameLib, then re-run'

/** The cases, in the order `--read-only` runs them. */
function buildCases(session: Session): CaseDef[] {
  const cases: CaseDef[] = [
    {
      id: 'version',
      argv: ['--version'],
      config: 'none',
      inReadOnly: true,
      check: (stdout, output) =>
        stdout.trim().split(/\s+/)[0] === nileVersion() &&
        output.trim() === stdout.trim()
          ? undefined
          : 'the bundled nile does not print the version .release_tags names'
    },
    {
      id: 'auth-login-data',
      argv: ['auth', '--login', '--non-interactive'],
      config: 'signed-out',
      inReadOnly: true,
      check: (stdout) => {
        try {
          const data = JSON.parse(stdout.trim()) as Record<string, unknown>
          return ['client_id', 'code_verifier', 'serial', 'url'].every(
            (key) => typeof data[key] === 'string'
          )
            ? undefined
            : 'the login data lacks one of client_id, code_verifier, serial, url'
        } catch {
          return 'stdout is not the login-data JSON'
        }
      }
    },
    {
      id: 'library-sync',
      argv: ['library', 'sync'],
      config: 'signed-in',
      inReadOnly: true,
      check: (_stdout, output) =>
        output.includes('Traceback (most recent call last)')
          ? NO_USABLE_LOGIN
          : output.includes(MARKER_LIBRARY_SYNC_SUCCESS)
            ? undefined
            : 'the run did not print the library-sync success marker'
    },
    {
      id: 'list-updates',
      argv: ['list-updates', '--json'],
      config: 'signed-in',
      inReadOnly: true,
      check: (stdout, output) =>
        output.includes('Traceback (most recent call last)')
          ? NO_USABLE_LOGIN
          : isJson(stdout, 'array')
            ? undefined
            : 'stdout is not a JSON array'
    },
    {
      id: 'list-updates-none-installed',
      argv: ['list-updates', '--json'],
      config: 'signed-in',
      inReadOnly: true,
      // The copy's installed.json becomes `[]`, so nile exits before any auth call and prints `No games installed`.
      prepare: (nileDir) =>
        writeFileSync(join(nileDir, 'installed.json'), '[]'),
      check: (stdout, output) =>
        output.includes(MARKER_NO_GAMES_INSTALLED) && isJson(stdout, 'array')
          ? undefined
          : 'the run did not print `No games installed` and an empty JSON array'
    },
    {
      id: 'install-info',
      argv: [
        'install',
        '--info',
        '--json',
        session.uninstalledProductId ?? '<none>'
      ],
      config: 'signed-in',
      inReadOnly: true,
      check: (stdout, output) =>
        session.uninstalledProductId === undefined
          ? 'the library holds no entry that is not installed'
          : output.includes('Traceback (most recent call last)')
            ? NO_USABLE_LOGIN
            : isJson(stdout, 'object')
              ? undefined
              : 'stdout is not a JSON object'
    },
    {
      id: 'auth-expired',
      argv: ['list-updates', '--json'],
      config: 'signed-in',
      inReadOnly: true,
      // D-05: an expired login is a COPY with a corrupted token. The last byte of the copy's `.enc` file is flipped;
      // the real file is never touched, and nothing here opens it for anything else.
      prepare: (nileDir) => {
        const file = readdirSync(nileDir).find((name) => name.endsWith('.enc'))
        if (file === undefined) throw new Error('the copy holds no .enc file')
        const bytes = readFileSync(join(nileDir, file))
        const last = bytes.length - 1
        bytes[last] = (bytes[last] ?? 0) ^ 0xff
        writeFileSync(join(nileDir, file), bytes)
      },
      check: (_stdout, output, exitCode) =>
        exitCode !== 0 || output.includes(MARKER_REFRESH_FAILURE)
          ? undefined
          : 'a corrupted token did not make nile fail'
    },
    {
      id: 'library-sync-network-down',
      argv: ['library', 'sync'],
      config: 'signed-in',
      inReadOnly: false,
      needsNetworkDown: true,
      check: (_stdout, output) =>
        output.includes('Padding is incorrect')
          ? NO_USABLE_LOGIN
          : output.includes(MARKER_LIBRARY_SYNC_SUCCESS)
            ? 'the sync succeeded: the network was not down'
            : /ConnectionError|Max retries exceeded|nodename nor servname|Failed to refresh the token/.test(
                  output
                )
              ? undefined
              : 'the run did not print a connection failure'
    }
  ]
  return cases
}

/** The hosts nile talks to; the network is down only when none resolves. */
const AMAZON_HOSTS = ['api.amazon.com', 'gaming.amazon.com'] as const

/** Whether Amazon is really unreachable: no host resolves AND an HTTPS request fails within 3 s. */
async function networkIsDown(): Promise<boolean> {
  for (const host of AMAZON_HOSTS) {
    const resolves = await lookup(host).then(
      () => true,
      () => false
    )
    if (resolves) return false
  }
  return new Promise<boolean>((resolve) => {
    const request = httpsGet(
      `https://${AMAZON_HOSTS[0]}/`,
      { timeout: 3000 },
      (response) => {
        response.resume()
        resolve(false)
      }
    )
    request.on('timeout', () => {
      request.destroy()
      resolve(true)
    })
    request.on('error', () => resolve(true))
  })
}

/**
 * `--synthetic-network-down` (the operator declined the live capture): `library-sync-network-down` built from the
 * line shapes nile 1.2.0's source prints for an unreachable Amazon (`logging` format
 * `%(levelname)s [%(name)s]:\t %(message)s`; `Failed to refresh the token {requests ConnectionError}`), labelled
 * synthetic and owed live.
 */
function writeSyntheticNetworkDown(session: Session): void {
  const host = AMAZON_HOSTS[0]
  const cause = `HTTPSConnectionPool(host='${host}', port=443): Max retries exceeded with url: /auth/token (Caused by NameResolutionError("<urllib3.connection.HTTPSConnection object>: Failed to resolve '${host}' ([Errno 8] nodename nor servname provided, or not known)"))`
  const chunks: Chunk[] = [
    {
      pipe: 'stderr',
      text: 'INFO [AUTH_MANAGER]:\t Refreshing token\n',
      delayMs: 0
    },
    {
      pipe: 'stderr',
      text: `ERROR [AUTH_MANAGER]:\t ${MARKER_REFRESH_FAILURE} ${cause}\n`,
      delayMs: 0
    },
    {
      pipe: 'stderr',
      text: 'INFO [LIBRARY]:\t Synchronizing library\n',
      delayMs: 0
    }
  ]
  const profile = liveProfile('gamelib-nile-capture-')
  try {
    finishCase({
      id: 'library-sync-network-down',
      argv: ['library', 'sync'],
      run: { chunks, exit: { code: 1, signal: null } },
      session,
      profileRoot: profile.root,
      synthetic: true,
      extraMeta: {
        note: 'built from the line shapes of nile 1.2.0 for an unreachable Amazon (a refresh failure without `<Response [`, then the library sync); replaced by `pnpm capture:nile -- --case library-sync-network-down` (the operator declined the live capture)'
      }
    })
  } finally {
    profile.dispose()
  }
}

// ---------------------------------------------------------------------------------------------------------
// 92.2-06: the lifecycle arm (D-05, D-06, D-18)
// ---------------------------------------------------------------------------------------------------------

/** The fixed label of every `assertInsideProfile` refusal: a path, a value or a title is never named. */
const OUTSIDE_PROFILE = 'outside-profile'

/**
 * Throws `outside-profile` unless `path` resolves inside `root`: the root itself or something under it, compared on
 * real paths (the nearest existing ancestor is resolved through symlinks), at a path boundary, so a prefix sibling
 * (`<root>-x`), a `..` escape and a symlink that leads out are all refused. A dangling symlink is refused too.
 * Returns `path` so a call can wrap an argument.
 */
export function assertInsideProfile(path: string, root: string): string {
  const realRoot = realpathSync(root)
  const rest: string[] = []
  let probe = resolve(path)
  for (;;) {
    try {
      lstatSync(probe)
      break
    } catch {
      const parent = dirname(probe)
      if (parent === probe) throw new Error(OUTSIDE_PROFILE)
      rest.unshift(basename(probe))
      probe = parent
    }
  }
  let real: string
  try {
    real = realpathSync(probe)
  } catch {
    throw new Error(OUTSIDE_PROFILE)
  }
  const full = join(real, ...rest)
  if (full !== realRoot && !full.startsWith(realRoot + sep)) {
    throw new Error(OUTSIDE_PROFILE)
  }
  return path
}

/**
 * Every absolute path argument of a run must sit inside the scratch profile (T-92.2-13). `readOnly` names the
 * absolute paths that may sit outside it, exactly: the CrossOver `wine` binary a launch runs, which is executed and
 * never written. Anything else outside, next to one of those, is still refused.
 */
export function assertArgvInsideProfile(
  argv: readonly string[],
  root: string,
  readOnly: readonly string[] = []
): void {
  for (const arg of argv) {
    // `--flag=/abs/path` carries its path after the `=`.
    const value =
      arg.startsWith('-') && arg.includes('=') ? arg.split('=')[1] : arg
    if (value === undefined || !isAbsolute(value)) continue
    if (readOnly.includes(value)) continue
    assertInsideProfile(value, root)
  }
}

/** The steps, in the order a full lifecycle runs them. */
export const LIFECYCLE_STEPS = [
  'install',
  'interrupted',
  'verify',
  'update',
  'import',
  'launch',
  'uninstall'
] as const
export type LifecycleStep = (typeof LIFECYCLE_STEPS)[number]

/** `CAPTURE_TITLE.json`: which title the lifecycle cases are of, and whether it may be launched once. */
export interface CaptureTitle {
  appName: string
  launch: boolean
}

/** A nile app id: the `amzn1.adg.product.<uuid>` shape, and never anything that could be read as a flag. */
const APP_NAME_PATTERN = /^[A-Za-z0-9][A-Za-z0-9._-]*$/

export function parseCaptureTitle(
  text: string
): CaptureTitle | { error: string } {
  let parsed: unknown
  try {
    parsed = JSON.parse(text)
  } catch {
    return { error: 'CAPTURE_TITLE.json is not JSON' }
  }
  const record = (
    typeof parsed === 'object' && parsed !== null ? parsed : {}
  ) as Record<string, unknown>
  const { appName, launch } = record
  if (typeof appName !== 'string' || !APP_NAME_PATTERN.test(appName)) {
    return { error: 'CAPTURE_TITLE.json needs an appName id' }
  }
  if (typeof launch !== 'boolean') {
    return { error: 'CAPTURE_TITLE.json needs launch: true or false' }
  }
  return { appName, launch }
}

export interface LifecycleOptions {
  title: CaptureTitle
  steps: LifecycleStep[]
}

/**
 * `--lifecycle [--steps a,b]`. The title comes only from CAPTURE_TITLE.json: any other flag is refused, so no flag
 * can name an install of the operator's (T-92.2-13).
 */
export function parseLifecycleArgs(
  argv: readonly string[],
  title: CaptureTitle
): LifecycleOptions | { error: string } {
  const stepsAt = argv.indexOf('--steps')
  const stepsValue = stepsAt >= 0 ? argv[stepsAt + 1] : undefined
  for (const [index, arg] of argv.entries()) {
    if (arg === '--' || arg === '--lifecycle' || arg === '--steps') continue
    if (index === stepsAt + 1 && stepsAt >= 0) continue
    if (arg.startsWith('-') || isAbsolute(arg)) {
      return {
        error:
          '--lifecycle takes only --steps; the title comes from CAPTURE_TITLE.json'
      }
    }
  }
  if (stepsAt >= 0 && stepsValue === undefined) {
    return { error: '--steps needs a list' }
  }
  let steps: LifecycleStep[] = [...LIFECYCLE_STEPS]
  if (stepsValue !== undefined) {
    const wanted = stepsValue.split(',').map((step) => step.trim())
    const unknown = wanted.filter(
      (step) => !(LIFECYCLE_STEPS as readonly string[]).includes(step)
    )
    if (unknown.length > 0) {
      return {
        error: `--steps names no such step; known: ${LIFECYCLE_STEPS.join(', ')}`
      }
    }
    steps = LIFECYCLE_STEPS.filter((step) => wanted.includes(step))
  }
  return { title, steps }
}

/** Refuse (return a label) when the install base holds less than twice the title's download size (T-92.2-14). */
export function diskSpaceRefusal(
  freeBytes: number,
  downloadSize: number | undefined
): string | undefined {
  if (downloadSize === undefined || !(downloadSize > 0)) {
    return 'install --info named no download_size'
  }
  if (freeBytes < 2 * downloadSize) {
    const gib = (bytes: number): string => (bytes / 2 ** 30).toFixed(1)
    return `the install base has ${gib(freeBytes)} GiB free, less than twice the ${gib(downloadSize)} GiB download`
  }
  return undefined
}

/** The case ids the lifecycle arm writes (`--list` names them; `--lifecycle` records them). */
const LIFECYCLE_CASE_IDS = [
  'install',
  'install-interrupted',
  'install-resumed',
  'verify',
  'update',
  'import',
  'launch',
  'uninstall'
] as const

const INSTALL_TIMEOUT_MS = 1_800_000
const STEP_TIMEOUT_MS = 600_000

interface LifecycleCtx {
  profile: ReturnType<typeof createFakeHomeProfile>
  session: Session
  options: LifecycleOptions
  /** `<profile>/nile_config`, the copy `NILE_CONFIG_PATH` names. */
  configDir: string
  /** The install base, `<profile>/installs`. */
  installs: string
  env: NodeJS.ProcessEnv
  /** What the steps hand to later steps. */
  state: { installPath?: string }
}

const sleep = (ms: number): Promise<void> =>
  new Promise((done) => setTimeout(done, ms))

/**
 * The pids of every process of the scratch profile: those whose command line names the profile root (either spelling
 * of it), those whose ENVIRONMENT does (`ps -E`: every child inherits `HOME=<profile>`, so a wine process whose command
 * line is only a Windows path is still found) and those whose working directory is under it (`lsof -d cwd`).
 */
export function profilePids(root: string): number[] {
  const pids = new Set<number>()
  const spellings = new Set([root, realpathSync(root)])
  for (const spelling of spellings) {
    try {
      const out = execFileSync(
        'pgrep',
        ['-f', '--', spelling.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')],
        { encoding: 'utf8' }
      )
      for (const line of out.split('\n')) {
        const pid = Number(line.trim())
        if (Number.isInteger(pid) && pid > 0 && pid !== process.pid) {
          pids.add(pid)
        }
      }
    } catch {
      // pgrep exits 1 when nothing matches.
    }
  }
  try {
    const out = execFileSync('ps', ['-axeww', '-o', 'pid=,command='], {
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024
    })
    for (const line of out.split('\n')) {
      const match = /^\s*(\d+)\s/.exec(line)
      const pid = match ? Number(match[1]) : 0
      if (pid <= 0 || pid === process.pid) continue
      for (const spelling of spellings) {
        if (line.includes(`HOME=${spelling}`)) pids.add(pid)
      }
    }
  } catch {
    // ps unavailable: the pgrep result stands.
  }
  try {
    // `lsof -d cwd`: processes whose working directory is under the profile (`-F pn`: `p<pid>` then `n<path>`).
    const out = execFileSync('lsof', ['-a', '-d', 'cwd', '-F', 'pn'], {
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024
    })
    let current = 0
    for (const line of out.split('\n')) {
      if (line.startsWith('p')) current = Number(line.slice(1))
      else if (
        line.startsWith('n') &&
        current > 0 &&
        current !== process.pid &&
        [...spellings].some(
          (spelling) =>
            line.slice(1) === spelling || line.startsWith(`n${spelling}${sep}`)
        )
      ) {
        pids.add(current)
      }
    }
  } catch {
    // lsof exits 1 when it lists nothing, and may be absent: the other sources stand.
  }
  // The `ps` and `pgrep` above name the root in their own command line; they are gone by now.
  pids.delete(process.pid)
  return [...pids]
}

/** SIGTERM every process of the profile, then SIGKILL what is left after `graceMs`; returns how many were reaped. */
export async function reapProfileProcesses(
  root: string,
  graceMs = 5000
): Promise<number> {
  const first = profilePids(root)
  for (const pid of first) {
    try {
      process.kill(pid, 'SIGTERM')
    } catch {
      // Gone already.
    }
  }
  for (let waited = 0; waited < graceMs; waited += 250) {
    if (profilePids(root).length === 0) return first.length
    await sleep(250)
  }
  for (const pid of profilePids(root)) {
    signalGroup(pid, 'SIGKILL')
    try {
      process.kill(pid, 'SIGKILL')
    } catch {
      // Gone already.
    }
  }
  return first.length
}

/**
 * After a step and before `dispose()`: nothing of the scratch profile may still run. A short grace first (a group
 * kill returns before the last grandchild is reaped); anything left is SIGKILLed and the step fails.
 */
async function assertNoProcessesLeft(
  root: string,
  label: string
): Promise<void> {
  for (let waited = 0; waited < 3000; waited += 250) {
    if (profilePids(root).length === 0) return
    await sleep(250)
  }
  for (const pid of profilePids(root)) {
    signalGroup(pid, 'SIGKILL')
    try {
      process.kill(pid, 'SIGKILL')
    } catch {
      // Gone already.
    }
  }
  throw new Refusal(
    `${label}: a process of the scratch profile outlived the step`
  )
}

/** One recorded nile run in the lifecycle profile; every absolute path argument must sit inside it. */
async function lifecycleRun(
  ctx: LifecycleCtx,
  label: string,
  argv: string[],
  options: RunOptions = {}
): Promise<Recorded> {
  assertArgvInsideProfile(argv, ctx.profile.root)
  const run = await runRecorded(argv, ctx.env, ctx.profile.root, {
    timeoutMs: STEP_TIMEOUT_MS,
    ...options
  })
  await assertNoProcessesLeft(ctx.profile.root, label)
  return run
}

function refusal(ctx: LifecycleCtx, message: string, run: Recorded): Refusal {
  return new Refusal(
    `${message}. Nothing was written.`,
    refusalLines(run, ctx.session, rootsFor(ctx.profile.root))
  )
}

/** Redact and write one recorded lifecycle run; throws, naming labels only, when a check refuses it. */
function writeLifecycleCase(
  ctx: LifecycleCtx,
  id: string,
  argv: string[],
  run: Recorded,
  extraMeta: Record<string, unknown> = {}
): void {
  finishCase({
    id,
    argv,
    run,
    session: ctx.session,
    profileRoot: ctx.profile.root,
    extraMeta
  })
}

/** What the scratch `installed.json` says about the capture title, or undefined. */
function installedEntry(
  ctx: LifecycleCtx
): { path?: string; version?: string } | undefined {
  const file = join(ctx.configDir, 'nile', 'installed.json')
  if (!existsSync(file)) return undefined
  const list =
    readJson<{ id?: string; path?: string; version?: string }[]>(file)
  return list.find((entry) => entry.id === ctx.options.title.appName)
}

/**
 * `install`: `install --base-path <profile>/installs <appName>`, exactly as `games.ts` builds it (no
 * `--max-workers`), every progress line kept. An `install --info --json` run comes first (not written: `install-info`
 * is already a case) to size the disk check.
 */
async function stepInstall(ctx: LifecycleCtx): Promise<string[]> {
  const { appName } = ctx.options.title
  const info = await lifecycleRun(ctx, 'install', [
    'install',
    '--info',
    '--json',
    appName
  ])
  let downloadSize: number | undefined
  try {
    downloadSize = (
      JSON.parse(joinPipe(info.chunks, 'stdout').trim()) as {
        download_size?: number
      }
    ).download_size
  } catch {
    throw refusal(ctx, 'install: install --info did not print JSON', info)
  }
  const free = statfsSync(ctx.profile.root)
  const tooSmall = diskSpaceRefusal(free.bavail * free.bsize, downloadSize)
  if (tooSmall !== undefined) throw new Refusal(`install: ${tooSmall}`)

  const argv = ['install', '--base-path', ctx.installs, appName]
  const run = await lifecycleRun(ctx, 'install', argv, {
    timeoutMs: INSTALL_TIMEOUT_MS
  })
  if (run.exit.code !== 0) {
    throw refusal(ctx, 'install: the download did not succeed', run)
  }
  const installPath = installedEntry(ctx)?.path
  if (installPath === undefined) {
    throw refusal(
      ctx,
      'install: the scratch installed.json holds no entry',
      run
    )
  }
  assertInsideProfile(installPath, ctx.profile.root)
  if (!existsSync(installPath)) {
    throw refusal(ctx, 'install: no install folder appeared', run)
  }
  const text = run.chunks.map((chunk) => chunk.text).join('')
  if (!text.includes('PROGRESS')) {
    throw refusal(ctx, 'install: nile printed no PROGRESS line', run)
  }
  ctx.state.installPath = installPath
  writeLifecycleCase(ctx, 'install', argv, run, {
    title: { appName },
    downloadSize
  })
  return ['install']
}

/** A nile_config copy of its own (the interrupted run must not see the capture title as installed). */
function freshConfig(ctx: LifecycleCtx, name: string): string {
  const dir = join(ctx.profile.root, name)
  copyConfig('signed-in', dir)
  writeFileSync(join(dir, 'nile', 'installed.json'), '[]')
  return dir
}

/** The text a run printed, both pipes in arrival order. */
const printedBy = (run: Recorded): string =>
  run.chunks.map((chunk) => chunk.text).join('')

/** The last `Progress: NN.NN` percent in `printed`, or 0. */
function lastPercent(printed: string): number {
  const all = [...printed.matchAll(/Progress: (\d+\.\d+) /g)]
  return Number(all[all.length - 1]?.[1] ?? 0)
}

/** The install folder a later step works on; those steps need `install` in the same invocation. */
function installedPath(ctx: LifecycleCtx, step: string): string {
  if (ctx.state.installPath === undefined) {
    throw new Refusal(`${step}: needs the install step in the same run`)
  }
  return ctx.state.installPath
}

/**
 * `install-interrupted` and `install-resumed`: the install argv on a fresh base and a nile_config copy of its own,
 * stopped (SIGTERM to the run's group) once the progress reaches 5 %, then run again to completion. The scratch base is removed at
 * the end of the step.
 */
async function stepInterrupted(ctx: LifecycleCtx): Promise<string[]> {
  const { appName } = ctx.options.title
  const base = join(ctx.profile.root, 'installs-interrupted')
  assertInsideProfile(base, ctx.profile.root)
  mkdirSync(base, { recursive: true })
  const configDir = freshConfig(ctx, 'nile_config-interrupted')
  const env = { ...ctx.env, NILE_CONFIG_PATH: configDir }
  const argv = ['install', '--base-path', base, appName]
  const stepCtx = { ...ctx, env, configDir }
  try {
    const first = await lifecycleRun(stepCtx, 'install-interrupted', argv, {
      timeoutMs: INSTALL_TIMEOUT_MS,
      killWhen: (printed) => lastPercent(printed) >= 5
    })
    if (first.exit.code === 0) {
      throw refusal(
        ctx,
        'install-interrupted: the download finished before it could be stopped',
        first
      )
    }
    if (lastPercent(printedBy(first)) < 5) {
      throw refusal(
        ctx,
        'install-interrupted: the run ended before any progress',
        first
      )
    }
    const second = await lifecycleRun(stepCtx, 'install-resumed', argv, {
      timeoutMs: INSTALL_TIMEOUT_MS
    })
    if (second.exit.code !== 0) {
      throw refusal(
        ctx,
        'install-resumed: the resumed download did not succeed',
        second
      )
    }
    writeLifecycleCase(ctx, 'install-interrupted', argv, first, {
      stoppedAtPercent: lastPercent(printedBy(first))
    })
    writeLifecycleCase(ctx, 'install-resumed', argv, second, {
      resumeOf: 'install-interrupted'
    })
    return ['install-interrupted', 'install-resumed']
  } finally {
    rmSync(base, { recursive: true, force: true })
  }
}

/** `verify --path <install> <appName>`, as `games.ts` `repair` builds it. */
async function stepVerify(ctx: LifecycleCtx): Promise<string[]> {
  const installPath = installedPath(ctx, 'verify')
  const argv = ['verify', '--path', installPath, ctx.options.title.appName]
  const run = await lifecycleRun(ctx, 'verify', argv, {
    timeoutMs: INSTALL_TIMEOUT_MS
  })
  if (run.exit.code !== 0) {
    throw refusal(ctx, 'verify: nile did not succeed', run)
  }
  writeLifecycleCase(ctx, 'verify', argv, run)
  return ['verify']
}

/** `update <appName>`, as `games.ts` `update` builds it (no `--max-workers`); an up-to-date title's answer is the case. */
async function stepUpdate(ctx: LifecycleCtx): Promise<string[]> {
  installedPath(ctx, 'update')
  const argv = ['update', ctx.options.title.appName]
  const run = await lifecycleRun(ctx, 'update', argv, {
    timeoutMs: INSTALL_TIMEOUT_MS
  })
  if (run.exit.code !== 0) {
    throw refusal(ctx, 'update: nile did not succeed', run)
  }
  writeLifecycleCase(ctx, 'update', argv, run)
  return ['update']
}

/**
 * `import --path <install> <appName>` on a copy whose `installed.json` lacks the title: the install of the `install`
 * step is made "not installed" and imported back.
 */
async function stepImport(ctx: LifecycleCtx): Promise<string[]> {
  const installPath = installedPath(ctx, 'import')
  writeFileSync(join(ctx.configDir, 'nile', 'installed.json'), '[]')
  const argv = ['import', '--path', installPath, ctx.options.title.appName]
  const run = await lifecycleRun(ctx, 'import', argv)
  if (run.exit.code !== 0) {
    throw refusal(ctx, 'import: nile did not succeed', run)
  }
  if (installedEntry(ctx)?.path === undefined) {
    throw refusal(ctx, 'import: the scratch installed.json holds no entry', run)
  }
  writeLifecycleCase(ctx, 'import', argv, run)
  return ['import']
}

/** `uninstall <appName>`, as `games.ts` `uninstall` builds it. */
async function stepUninstall(ctx: LifecycleCtx): Promise<string[]> {
  const installPath = installedPath(ctx, 'uninstall')
  const argv = ['uninstall', ctx.options.title.appName]
  const run = await lifecycleRun(ctx, 'uninstall', argv)
  if (run.exit.code !== 0) {
    throw refusal(ctx, 'uninstall: nile did not succeed', run)
  }
  if (installedEntry(ctx) !== undefined) {
    throw refusal(ctx, 'uninstall: the title is still in installed.json', run)
  }
  writeLifecycleCase(ctx, 'uninstall', argv, run, {
    installFolderRemoved: !existsSync(installPath)
  })
  ctx.state.installPath = undefined
  return ['uninstall']
}

/** CrossOver's `bin` directory: where the app is installed, system-wide first, then the operator's `~/Applications`. */
function crossoverBinDir(): string | undefined {
  const tail = join(
    'CrossOver.app',
    'Contents',
    'SharedSupport',
    'CrossOver',
    'bin'
  )
  return [
    join('/Applications', tail),
    join(homedir(), 'Applications', tail)
  ].find((dir) => existsSync(join(dir, 'wine')))
}

const LAUNCH_BOTTLE = 'GameLib-nile-capture'
const LAUNCH_CAP_MS = 60_000

const SYNTHETIC_LAUNCH_BASIS =
  'built from the `launch` argv `runnerLaunchArgv.ts` composes; CAPTURE_TITLE.json said `launch: false` (or CrossOver is missing), so no real launch line was recorded and its exact shape is owed live (92.3 gate item 2)'

/** A launch case with no real run behind it: labelled synthetic and owed live. */
function writeSyntheticLaunch(ctx: LifecycleCtx, argv: string[]): string[] {
  finishCase({
    id: 'launch',
    argv,
    run: {
      chunks: [
        {
          pipe: 'stderr',
          text: 'INFO [LAUNCH]:\t Launching the game\n',
          delayMs: 0
        }
      ],
      exit: { code: null, signal: 'SIGTERM' }
    },
    session: ctx.session,
    profileRoot: ctx.profile.root,
    synthetic: true,
    extraMeta: {
      basis: SYNTHETIC_LAUNCH_BASIS,
      owedLiveGate: '92.3 gate item 2'
    }
  })
  return ['launch (synthetic)']
}

/**
 * The argv of nile's `launch` subcommand, as the TypeScript manager's `nileLaunchCommandParts` composed it (92.3-18 moved it
 * here, its one remaining caller, when that manager was deleted). Only the three inputs this tool passes are kept: the wine flags,
 * the title id and the passthrough game args, which go behind a `--` end-of-options marker (and only when there are any), so
 * the runner can never parse one as its own option. The user's launcher args and a launch option's parameters had no caller here.
 */
function nileLaunchCommandParts({
  wineFlag,
  id,
  args
}: {
  wineFlag: string[]
  id: string
  args: string[]
}): string[] {
  return ['launch', ...wineFlag, id, ...(args.length ? ['--', ...args] : [])]
}

/**
 * `launch`: the TypeScript's `nileLaunchCommandParts` on a CrossOver bottle made inside the profile
 * (`cxbottle --create --template win10_64`, HOME inside the profile so the bottle is too), capped at 60 s and then
 * ended: the run's group gets SIGTERM, the bottle's wineserver is killed, and nothing of the profile may outlive the
 * step. Real only when CAPTURE_TITLE.json says `launch: true`.
 */
async function stepLaunch(ctx: LifecycleCtx): Promise<string[]> {
  installedPath(ctx, 'launch')
  const { appName, launch } = ctx.options.title
  const binDir = crossoverBinDir()
  const bottleDir = join(
    ctx.profile.root,
    'Library',
    'Application Support',
    'CrossOver',
    'Bottles',
    LAUNCH_BOTTLE
  )
  const argv = nileLaunchCommandParts({
    wineFlag: [
      '--wine',
      join(binDir ?? '<CROSSOVER>/bin', 'wine'),
      '--wine-prefix',
      bottleDir
    ],
    id: appName,
    args: []
  })
  if (!launch || binDir === undefined) return writeSyntheticLaunch(ctx, argv)

  const cxEnv = {
    ...ctx.env,
    CX_ROOT: dirname(binDir),
    CX_BOTTLE: LAUNCH_BOTTLE
  }
  assertInsideProfile(bottleDir, ctx.profile.root)
  assertArgvInsideProfile(argv, ctx.profile.root, [join(binDir, 'wine')])
  let run: Recorded | undefined
  let reaped = 0
  try {
    const created = await runRecorded(
      ['--create', '--bottle', LAUNCH_BOTTLE, '--template', 'win10_64'],
      cxEnv,
      ctx.profile.root,
      { bin: join(binDir, 'cxbottle'), timeoutMs: 240_000 }
    )
    if (
      created.exit.code !== 0 ||
      !existsSync(join(bottleDir, 'cxbottle.conf'))
    ) {
      throw refusal(
        ctx,
        'launch: CrossOver could not create the scratch bottle',
        created
      )
    }
    run = await runRecorded(argv, cxEnv, ctx.profile.root, {
      timeoutMs: LAUNCH_CAP_MS,
      game: true
    })
  } finally {
    // The bottle's wineserver first, scoped to the scratch prefix alone (WINEPREFIX = the scratch bottle; it ends every
    // client of that bottle and no other server), then anything of the profile still alive, found by environment,
    // command line and working directory. Never a name-based kill.
    await runRecorded(
      ['-k'],
      { ...cxEnv, WINEPREFIX: bottleDir },
      ctx.profile.root,
      {
        bin: join(binDir, 'wineserver'),
        timeoutMs: 30_000
      }
    ).catch(() => undefined)
    reaped = await reapProfileProcesses(ctx.profile.root)
    await assertNoProcessesLeft(ctx.profile.root, 'launch')
  }
  writeLifecycleCase(ctx, 'launch', argv, run, {
    engine: 'crossover',
    capMs: LAUNCH_CAP_MS,
    processesReapedAfterCap: reaped
  })
  return ['launch']
}

/**
 * The lifecycle cases on the title CAPTURE_TITLE.json names, in one fresh profile with a scratch copy of the real
 * `nile_config` whose `installed.json` is emptied at once (the real one names the operator's own install folder; the
 * copy must never point at it). The profile, installs included, is disposed in the `finally`.
 */
async function runLifecycle(
  options: LifecycleOptions,
  session: Session
): Promise<string[]> {
  const profile = liveProfile('gamelib-nile-lifecycle-')
  try {
    const configDir = join(profile.root, 'nile_config')
    copyConfig('signed-in', configDir)
    writeFileSync(join(configDir, 'nile', 'installed.json'), '[]')
    const installs = join(profile.root, 'installs')
    mkdirSync(installs, { recursive: true })
    const ctx: LifecycleCtx = {
      profile,
      session,
      options,
      configDir,
      installs,
      env: {
        ...profile.childEnv({ PATH: process.env.PATH ?? '' }),
        NILE_CONFIG_PATH: configDir,
        LANG: 'C'
      },
      state: {}
    }
    const written: string[] = []
    for (const step of options.steps) {
      if (step === 'install') written.push(...(await stepInstall(ctx)))
      else if (step === 'interrupted')
        written.push(...(await stepInterrupted(ctx)))
      else if (step === 'verify') written.push(...(await stepVerify(ctx)))
      else if (step === 'update') written.push(...(await stepUpdate(ctx)))
      else if (step === 'import') written.push(...(await stepImport(ctx)))
      else if (step === 'launch') written.push(...(await stepLaunch(ctx)))
      else if (step === 'uninstall') written.push(...(await stepUninstall(ctx)))
    }
    return written
  } finally {
    profile.dispose()
  }
}

const refusalText = (error: unknown): string =>
  `refused: ${error instanceof Error ? error.message : 'unknown error'}`

async function main(argv: string[]): Promise<number> {
  if (process.platform !== 'darwin') {
    console.error('capture:nile runs on macOS only.')
    return 2
  }
  const session = readSession()
  if (argv.includes('--list')) {
    for (const def of buildCases(session)) console.log(def.id)
    for (const id of LIFECYCLE_CASE_IDS) console.log(`${id} (--lifecycle)`)
    return 0
  }

  // Result lines are printed after the real-config line, so the last line is the one the operator reports.
  const results: string[] = []
  const details: string[] = []
  let failed = false
  const before = realConfigMtimes()

  const runCase = async (def: CaseDef): Promise<void> => {
    try {
      if (def.needsNetworkDown === true && !(await networkIsDown())) {
        results.push('network is up; nothing was captured')
        failed = true
        return
      }
      const run = await captureCase(def, session)
      details.push(
        `case ${def.id}: label real, exit ${run.exit.code ?? run.exit.signal ?? 'unknown'}`
      )
      results.push(`captured ${def.id}`)
    } catch (error) {
      failed = true
      results.push(refusalText(error))
      if (error instanceof Refusal) {
        for (const line of error.lines) details.push(`  | ${line}`)
      }
    }
  }

  const caseFlag = argv.indexOf('--case')
  if (argv.includes('--lifecycle')) {
    try {
      const title = parseCaptureTitle(
        readFileSync(join(TRANSCRIPTS, 'CAPTURE_TITLE.json'), 'utf8')
      )
      if ('error' in title) throw new Error(title.error)
      const options = parseLifecycleArgs(argv, title)
      if ('error' in options) throw new Error(options.error)
      for (const id of await runLifecycle(options, session)) {
        details.push(`case ${id}: label real`)
        results.push(`captured ${id}`)
      }
    } catch (error) {
      failed = true
      results.push(refusalText(error))
      if (error instanceof Refusal) {
        for (const line of error.lines) details.push(`  | ${line}`)
      }
    }
  } else if (argv.includes('--read-only')) {
    for (const def of buildCases(session).filter((c) => c.inReadOnly)) {
      await runCase(def)
    }
  } else if (argv.includes('--synthetic-network-down')) {
    try {
      writeSyntheticNetworkDown(session)
      results.push('captured library-sync-network-down (synthetic)')
    } catch (error) {
      failed = true
      results.push(refusalText(error))
    }
  } else if (caseFlag >= 0 && argv[caseFlag + 1] !== undefined) {
    const def = buildCases(session).find((c) => c.id === argv[caseFlag + 1])
    if (def === undefined) {
      console.error('No such case; see --list.')
      return 2
    }
    await runCase(def)
  } else {
    console.error(
      'Usage: pnpm capture:nile -- --list | --case <id> | --read-only | --synthetic-network-down | --lifecycle [--steps a,b]'
    )
    return 2
  }

  const after = realConfigMtimes()
  const unchanged = JSON.stringify(before) === JSON.stringify(after)
  for (const line of details) console.log(line)
  console.log(`real config mtimes unchanged: ${unchanged ? 'yes' : 'NO'}`)
  for (const line of results) console.log(line)
  return failed || !unchanged ? 1 : 0
}

if (require.main === module && !process.env.JEST_WORKER_ID) {
  main(process.argv.slice(2)).then(
    (code) => process.exit(code),
    (error: unknown) => {
      console.error(
        `capture:nile failed: ${error instanceof Error ? error.message : 'unknown error'}`
      )
      process.exit(1)
    }
  )
}

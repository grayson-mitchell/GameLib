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
import { spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { lookup } from 'node:dns/promises'
import {
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  realpathSync,
  statSync,
  writeFileSync
} from 'node:fs'
import { get as httpsGet } from 'node:https'
import { homedir, userInfo } from 'node:os'
import { basename, join, relative, sep } from 'node:path'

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

/**
 * Run nile with stdin closed, recording each `data` event with the delay since the previous one. The child leads its
 * own process group (`detached: true`), so a timeout reaches whatever it started: SIGTERM to the group, SIGKILL 10 s
 * later. Every timer is cleared when the child closes.
 */
function runRecorded(
  argv: string[],
  env: NodeJS.ProcessEnv,
  cwd: string
): Promise<Recorded> {
  return new Promise((resolve, reject) => {
    const chunks: Chunk[] = []
    let last = Date.now()
    const timers: NodeJS.Timeout[] = []
    const child = spawn(nileBin(), argv, {
      env,
      cwd,
      detached: true,
      stdio: ['ignore', 'pipe', 'pipe']
    })
    timers.push(
      setTimeout(() => {
        signalGroup(child.pid, 'SIGTERM')
        timers.push(
          setTimeout(() => signalGroup(child.pid, 'SIGKILL'), HARD_KILL_MS)
        )
      }, CASE_TIMEOUT_MS)
    )
    const record = (pipe: Chunk['pipe']) => (text: string) => {
      const at = Date.now()
      chunks.push({ pipe, text, delayMs: at - last })
      last = at
    }
    child.stdout.setEncoding('utf8')
    child.stderr.setEncoding('utf8')
    child.stdout.on('data', record('stdout'))
    child.stderr.on('data', record('stderr'))
    child.on('error', (error) => {
      for (const timer of timers) clearTimeout(timer)
      reject(error)
    })
    child.on('close', (code, signal) => {
      for (const timer of timers) clearTimeout(timer)
      resolve({ chunks, exit: { code, signal } })
    })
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

  writeCase(a.id, redacted.chunks, meta)
  for (const twin of twins)
    writeCase(`${a.id}--${twin.os}`, twin.chunks, twin.meta)
  writeLeakHashes(session.literals)
  rescanTree(session, roots)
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
  const profile = createFakeHomeProfile({ prefix: 'gamelib-nile-capture-' })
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
  const profile = createFakeHomeProfile({ prefix: 'gamelib-nile-capture-' })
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
  if (argv.includes('--read-only')) {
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
      'Usage: pnpm capture:nile -- --list | --case <id> | --read-only | --synthetic-network-down'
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

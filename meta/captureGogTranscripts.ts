/**
 * 92-05 (D-05, D-15, D-18): capture real transcripts of the bundled gogdl and the library GETs for the Rust
 * port's replay tests, redact them in memory, give each an OS twin, and write them as fixtures of the
 * `gamelib-gog` crate.
 *
 *   pnpm capture:gog -- --list                       the case ids
 *   pnpm capture:gog -- --case <id>                  one case (`auth-network-down` is run only by name, with
 *                                                    the network off for that one command)
 *   pnpm capture:gog -- --read-only                  `version`, then every read-only case and the library GETs
 *   pnpm capture:gog -- --synthetic-network-down     builds `auth-network-down` from the real line shapes; only
 *                                                    for an operator who declined the live capture
 *   pnpm capture:gog -- --check-real-token           a forced refresh on a fresh copy of the real token; prints
 *                                                    `real token: survived` or `real token: rotated`
 *   pnpm capture:gog -- --lifecycle --title <id> [--backup-title <id>] [--saves-title <id>|none] [--launch]
 *                       [--steps <a,b>]              92-07: the state-changing arm (see below)
 *
 * THE REAL-PROFILE ARM (D-05, D-18, the two-profile rule in CLAUDE.md). This tool is the one named, justified
 * place where a transcript can only come from a POPULATED profile: gogdl's output for a signed-in account is
 * what the parsers must match, and an empty profile cannot produce it. So each case
 *   1. makes a fresh `createFakeHomeProfile()` (all eight home/config/state variables inside it),
 *   2. copies the operator's real `auth.json` out of `~/Library/Application Support/gamelib/gog_store` into that
 *      profile with `fs.cpSync`, and only READS `config.json` and `installed.json` there: the real directory is
 *      never written, moved or locked (a source scan in `gogRedact.test.ts` pins that every use of the real
 *      store path is a read or the `cpSync` source),
 *   3. runs the bundled gogdl with `--auth-config-path <copy>`, `GOGDL_CONFIG_PATH` and `LANG` set, stdin ignored,
 *      so a token refresh lands in the copy, and
 *   4. disposes the profile (copy included) in a `finally`.
 * The credentials a forced refresh leaves in a copy are carried forward IN MEMORY to the later cases of the run
 * (a refresh may invalidate the token the real file still holds), and are never written.
 * Raw output exists only in memory: it passes `redactChunks` and the per-regex match-count check before a case is
 * written, and every byte about to be written is scanned for the in-memory literals, then the whole tree is
 * scanned again after the write (T-92-17). Output names labels only, never a value.
 *
 * Cases record the Node `data` events of stdout and stderr in arrival order (`chunks.json`
 * `{ pipe, text, delayMs }`), never a shell redirect: a parser accumulates across chunk boundaries. Every real
 * case also gets `<id>--win32` and `<id>--linux` twins, labelled `synthetic` and owed a live capture (D-15).
 *
 * Guarded `require.main === module && !process.env.JEST_WORKER_ID`: importing this module never runs it.
 * macOS only (the operator's signed-in profile and the bundled darwin binary).
 */
import { execFileSync, spawn } from 'node:child_process'
import { inflateSync } from 'node:zlib'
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
  chmodSync,
  rmSync,
  statSync,
  statfsSync,
  utimesSync,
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
  MARKER_REFRESH_FAILURE,
  PLACEHOLDERS,
  chunkMatchCounts,
  emptyCounts,
  joinPipe,
  leftoverLiterals,
  matchCountDifferences,
  redactArgv,
  redactChunks,
  redactExchange,
  twinFor,
  type Chunk,
  type RawExchange,
  type RedactLiterals,
  type RedactRoots,
  type TwinOs
} from './gogRedact'

// process.cwd(), NOT __dirname: this script is bundled by esbuild into a private tmpdir by meta/runTs.cjs,
// so __dirname lies outside the repo. `pnpm` runs package scripts from the repo root.
const REPO_ROOT = process.cwd()
const FIXTURES = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-gog',
  'tests',
  'fixtures'
)
const TRANSCRIPTS = join(FIXTURES, 'transcripts')
const RECORDED_REAL = join(FIXTURES, 'recorded', 'real')
const REAL_STORE = join(
  homedir(),
  'Library',
  'Application Support',
  'gamelib',
  'gog_store'
)
const CASE_TIMEOUT_MS = 180_000
const INVALID_TOKEN = 'gamelib-capture-invalid-token'
const TWIN_OSES: readonly TwinOs[] = ['win32', 'linux']

/**
 * The ONLY place the real store path is used. `gogRedact.test.ts` scans this file's source: every call of this
 * function must be the first argument of a read verb or of `cpSync`, so nothing here can write the real store.
 */
function realStorePath(...parts: string[]): string {
  return join(REAL_STORE, ...parts)
}

/** A JSON file of the real store, read (never written). */
function readRealJson<T>(name: string): T {
  return JSON.parse(readFileSync(realStorePath(name), 'utf8')) as T
}

/** How a case's `auth.json` copy is made. */
type AuthMode =
  /** The real file as it is. */
  | 'real'
  /** The real file with `loginTime` 0, so gogdl refreshes. */
  | 'forced-refresh'
  /** The credentials a forced refresh left earlier in this run: no refresh is due. */
  | 'carried'
  /** The real file with `refresh_token` replaced and `loginTime` 0. */
  | 'invalid-refresh'

interface CaseDef {
  /** The id the operator types after `--case`, and the directory under `transcripts/`. */
  id: string
  /** The arguments after `--auth-config-path <copy>`. */
  argv: string[]
  auth: AuthMode
  /** Part of `--read-only`. `auth-network-down` is run only by name. */
  inReadOnly: boolean
  /** Keep the credentials this run leaves in its copy for the later cases (the forced refresh). */
  carry?: boolean
  /** The import folder to make in the scratch profile, appended to argv. */
  importFolder?: { from?: string }
  /** Refuse the run (return a label) when its output is not the shape the case exists to record. */
  check?: (stdout: string, output: string) => string | undefined
  /** The run is refused unless the network is really down and the output holds the marker. */
  needsNetworkDown?: boolean
}

interface InstalledPick {
  appName: string
  platform: string
  installPath: string
}

const sha256 = (text: string): string =>
  createHash('sha256').update(text).digest('hex')

const nowDate = (): string => new Date().toISOString().slice(0, 10)

function readJson<T>(path: string): T {
  return JSON.parse(readFileSync(path, 'utf8')) as T
}

function gogdlBin(): string {
  const arch = process.arch === 'arm64' ? 'arm64' : 'x64'
  return join(REPO_ROOT, 'public', 'bin', arch, 'darwin', 'gogdl', 'gogdl')
}

/** The gogdl build the bundle holds, without the `v` the release tag carries (`1.3.0`). */
function gogdlVersion(): string {
  const tags = readJson<Record<string, string>>(
    join(REPO_ROOT, 'public', 'bin', '.release_tags')
  )
  const tag = tags.gogdl
  if (tag === undefined) throw new Error('.release_tags names no gogdl')
  return tag.replace(/^v/, '')
}

interface Session {
  literals: RedactLiterals
  /** Token and session values of the real and carried `auth.json`; in memory only, checked for as a last gate. */
  secrets: string[]
  /** The first two installed games, from the real `installed.json` (read only). */
  picks: InstalledPick[]
  /** The `auth.json` text a forced refresh left in a copy; in memory only. */
  carriedAuth?: string
}

type AuthFile = Record<string, Record<string, unknown>>

/** The token and session values of an `auth.json` text, for the last-gate scan. */
function secretsOf(auth: AuthFile): string[] {
  const out: string[] = []
  for (const entry of Object.values(auth)) {
    for (const key of ['access_token', 'refresh_token', 'session_id']) {
      const value = entry[key]
      if (typeof value === 'string' && value.length >= 8) out.push(value)
    }
  }
  return out
}

/** What identifies the operator's account, read from the real store; never printed or committed. */
function readSession(): Session {
  const literals: RedactLiterals = { emails: [] }
  let secrets: string[] = []
  const picks: InstalledPick[] = []
  if (existsSync(realStorePath('config.json'))) {
    const config = readRealJson<{
      userData?: {
        userId?: string
        galaxyUserId?: string
        username?: string
      }
    }>('config.json')
    literals.userId = config.userData?.userId
    literals.galaxyUserId = config.userData?.galaxyUserId
    literals.username = config.userData?.username
  }
  if (existsSync(realStorePath('auth.json'))) {
    const auth = readRealJson<AuthFile>('auth.json')
    secrets = secretsOf(auth)
    for (const entry of Object.values(auth)) {
      const user = entry.user_id
      if (typeof user === 'string' && literals.userId === undefined)
        literals.userId = user
    }
  }
  if (existsSync(realStorePath('installed.json'))) {
    const installed = readRealJson<{
      installed?: {
        appName?: string
        platform?: string
        install_path?: string
        is_dlc?: boolean
      }[]
    }>('installed.json')
    for (const entry of installed.installed ?? []) {
      if (
        entry.appName !== undefined &&
        entry.platform !== undefined &&
        entry.install_path !== undefined &&
        entry.is_dlc !== true
      ) {
        picks.push({
          appName: entry.appName,
          platform: entry.platform,
          installPath: entry.install_path
        })
      }
    }
  }
  return { literals, secrets, picks: picks.slice(0, 2) }
}

/** The real store's file mtimes, to print before and after: the tool never writes it. */
function storeMtimes(): Record<string, number> {
  const out: Record<string, number> = {}
  for (const name of readdirSync(realStorePath()).sort()) {
    out[name] = statSync(realStorePath(name)).mtimeMs
  }
  return out
}

interface Recorded {
  chunks: Chunk[]
  exit: { code: number | null; signal: string | null }
}

/** How a recorded run is started, watched and stopped. */
interface RunOptions {
  /** The binary to run; gogdl when absent. */
  bin?: string
  timeoutMs?: number
  /**
   * Stop the run (the group is sent SIGTERM, then SIGKILL 10 s later) once this is true of everything printed so
   * far.
   */
  killWhen?: (printed: string) => boolean
  /**
   * Stop only what the run started: after `afterMs`, SIGTERM every pid `pids()` returns except the run's own, so
   * the run ends the way it does when a game is quit (gogdl then prints its buffered output and exits). The group
   * stop follows 10 s later if the run is still going, and at once when there is nothing to stop.
   */
  gentleStop?: { afterMs: number; pids: () => number[] }
  /** Filled in at spawn: lets the caller stop the run's whole process group (`stop`) before it ends by itself. */
  control?: { pid?: number; stop?: () => void }
}

const HARD_KILL_MS = 10_000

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
 * Run a binary with stdin closed, recording each `data` event with the delay since the previous one. The child
 * leads its own process group (`detached: true`), so a kill or a timeout reaches whatever it started (a game, a
 * helper): SIGTERM to the group, SIGKILL to it 10 s later.
 */
function runRecorded(
  argv: string[],
  env: NodeJS.ProcessEnv,
  cwd: string,
  options: RunOptions = {}
): Promise<Recorded> {
  return new Promise((resolve, reject) => {
    const chunks: Chunk[] = []
    let last = Date.now()
    let printed = ''
    let stopping = false
    const timers: NodeJS.Timeout[] = []
    const child = spawn(options.bin ?? gogdlBin(), argv, {
      env,
      cwd,
      detached: true,
      stdio: ['ignore', 'pipe', 'pipe']
    })
    const stop = (): void => {
      if (stopping) return
      stopping = true
      signalGroup(child.pid, 'SIGTERM')
      timers.push(
        setTimeout(() => signalGroup(child.pid, 'SIGKILL'), HARD_KILL_MS)
      )
    }
    if (options.control !== undefined) {
      options.control.pid = child.pid
      options.control.stop = stop
    }
    timers.push(setTimeout(stop, options.timeoutMs ?? CASE_TIMEOUT_MS))
    if (options.gentleStop !== undefined) {
      const { afterMs, pids } = options.gentleStop
      timers.push(
        setTimeout(() => {
          const victims = pids().filter((pid) => pid !== child.pid)
          for (const pid of victims) {
            try {
              process.kill(pid, 'SIGTERM')
            } catch {
              // Gone already.
            }
          }
          timers.push(setTimeout(stop, victims.length === 0 ? 0 : HARD_KILL_MS))
        }, afterMs)
      )
    }
    let scheduled = false
    const record = (pipe: Chunk['pipe']) => (text: string) => {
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
      for (const timer of timers) clearTimeout(timer)
      reject(error)
    })
    child.on('close', (code, signal) => {
      for (const timer of timers) clearTimeout(timer)
      resolve({ chunks, exit: { code, signal } })
    })
  })
}

function updateManifest(): void {
  mkdirSync(TRANSCRIPTS, { recursive: true })
  const count = readdirSync(TRANSCRIPTS, { withFileTypes: true }).filter(
    (entry) =>
      entry.isDirectory() &&
      existsSync(join(TRANSCRIPTS, entry.name, 'meta.json'))
  ).length
  const path = join(TRANSCRIPTS, 'MANIFEST.json')
  const previous = existsSync(path)
    ? (readJson<{ floor?: number }>(path).floor ?? 0)
    : 0
  const floor = Math.max(previous, count)
  writeFileSync(path, `${JSON.stringify({ count, floor }, null, 2)}\n`)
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

/** The hashes the leak test compares every 8+ digit run against; the ids themselves are never written. */
function writeLeakHashes(literals: RedactLiterals): void {
  if (literals.userId === undefined) return
  mkdirSync(FIXTURES, { recursive: true })
  writeFileSync(
    join(FIXTURES, 'leak-hashes.json'),
    `${JSON.stringify(
      {
        userIdSha256: sha256(literals.userId),
        galaxyUserIdSha256: sha256(literals.galaxyUserId ?? literals.userId)
      },
      null,
      2
    )}\n`
  )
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

/** The labels of the secrets (tokens, session ids) that appear in `text`; never the values. */
function leftoverSecrets(text: string, secrets: readonly string[]): string[] {
  return secrets.some((secret) => text.includes(secret)) ? ['token'] : []
}

/**
 * After a write: every file of the fixtures tree searched again for the in-memory literals and secrets. Throws,
 * naming the file and the label, never the value.
 */
function rescanTree(session: Session, roots: RedactRoots): void {
  if (!existsSync(FIXTURES)) return
  const bad: string[] = []
  for (const file of walk(FIXTURES)) {
    const text = readFileSync(file, 'utf8')
    const labels = [
      ...leftoverLiterals(text, session.literals, roots),
      ...leftoverSecrets(text, session.secrets)
    ]
    const rel = relative(FIXTURES, file).split('\\').join('/')
    for (const label of labels) bad.push(`${rel}: ${label}`)
  }
  if (bad.length > 0) {
    throw new Error(
      `the written fixtures still hold an identity or a secret:\n${bad.join('\n')}`
    )
  }
}

/** A run the tool refused; carries up to 20 redacted lines of what gogdl printed, for the operator's report. */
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
    leftoverSecrets(text, session.secrets).length > 0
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
    gogdlVersion: gogdlVersion(),
    capturedOn: `macos-${process.arch}`,
    capturedDate: nowDate(),
    source: synthetic ? 'synthetic' : 'real',
    owedLive: synthetic,
    argv,
    env: { LANG: 'en_US.UTF-8', GOGDL_CONFIG_PATH: '<SCRATCH>/gogdlConfig' },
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
        source: 'synthetic',
        owedLive: true,
        twinOf: a.id,
        platform: os,
        argv: meta.argv.map((arg) => twinFor(os, arg)),
        env: {
          ...meta.env,
          GOGDL_CONFIG_PATH: twinFor(os, meta.env.GOGDL_CONFIG_PATH)
        },
        note: `the ${a.id} transcript with its paths rewritten for ${os}; owed a live capture on that OS (Phase 99)`
      }
    }
  })

  // The final gate: every byte about to be written, scanned for the in-memory literals and secrets.
  const bytes = [
    joinPipe(redacted.chunks, 'stdout'),
    joinPipe(redacted.chunks, 'stderr'),
    JSON.stringify(meta),
    ...twins.map((twin) => JSON.stringify([twin.chunks, twin.meta]))
  ].join('\n')
  const left = [
    ...leftoverLiterals(bytes, session.literals, roots),
    ...leftoverSecrets(bytes, session.secrets)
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

/** Make the `auth.json` copy a case runs against. The real file is only the source of a `cpSync`. */
function writeAuthCopy(mode: AuthMode, session: Session, dest: string): void {
  if (mode === 'carried') {
    if (session.carriedAuth === undefined) {
      throw new Error('no carried credentials: run auth-refresh first')
    }
    writeFileSync(dest, session.carriedAuth)
    return
  }
  cpSync(realStorePath('auth.json'), dest)
  if (mode === 'real') return
  const auth = readJson<AuthFile>(dest)
  for (const entry of Object.values(auth)) {
    entry.loginTime = 0
    if (mode === 'invalid-refresh') entry.refresh_token = INVALID_TOKEN
  }
  writeFileSync(dest, JSON.stringify(auth))
}

/** The `goggame-*.info` files under `root`, to four levels, as paths relative to it. Names only; never game data. */
function infoFilesUnder(root: string, depth = 0): string[] {
  if (depth > 4 || !existsSync(root)) return []
  const out: string[] = []
  for (const entry of readdirSync(root, { withFileTypes: true })) {
    const full = join(root, entry.name)
    if (entry.isDirectory()) {
      out.push(...infoFilesUnder(full, depth + 1))
    } else if (/^goggame-.*\.info$/.test(entry.name)) {
      out.push(full)
    }
  }
  return out
}

/** Run one case against a fresh profile and write it. Throws, naming labels only, when a check refuses it. */
async function captureCase(
  def: CaseDef,
  session: Session,
  options: { write: boolean } = { write: true }
): Promise<Recorded> {
  const profile = createFakeHomeProfile({ prefix: 'gamelib-gog-capture-' })
  try {
    const storeDir = join(
      profile.root,
      'Library',
      'Application Support',
      'gamelib',
      'gog_store'
    )
    mkdirSync(storeDir, { recursive: true })
    const authCopy = join(storeDir, 'auth.json')
    writeAuthCopy(def.auth, session, authCopy)
    const gogdlConfig = join(profile.root, 'gogdlConfig')
    mkdirSync(gogdlConfig, { recursive: true })

    const tail = [...def.argv]
    if (def.importFolder !== undefined) {
      const folder = join(profile.root, def.id)
      mkdirSync(folder, { recursive: true })
      const from = def.importFolder.from
      if (from !== undefined) {
        for (const file of infoFilesUnder(from)) {
          const target = join(folder, relative(from, file))
          mkdirSync(dirname(target), { recursive: true })
          cpSync(file, target)
        }
      }
      tail.push(folder)
    }
    const argv = ['--auth-config-path', authCopy, ...tail]
    const env = {
      ...profile.childEnv({ PATH: process.env.PATH ?? '' }),
      GOGDL_CONFIG_PATH: gogdlConfig,
      LANG: 'en_US.UTF-8'
    }
    const run = await runRecorded(argv, env, profile.root)
    const roots = rootsFor(profile.root)

    if (def.carry === true && existsSync(authCopy)) {
      const after = readFileSync(authCopy, 'utf8')
      const parsed = JSON.parse(after) as AuthFile
      session.carriedAuth = after
      session.secrets.push(...secretsOf(parsed))
    }

    const stdout = joinPipe(run.chunks, 'stdout')
    const output = run.chunks.map((chunk) => chunk.text).join('')
    if (
      def.needsNetworkDown === true &&
      !output.includes(MARKER_REFRESH_FAILURE)
    ) {
      throw new Refusal(
        `${def.id}: the run did not print the refresh-failure marker; the marker may differ. Nothing was written.`,
        refusalLines(run, session, roots)
      )
    }
    const refused = def.check?.(stdout, output)
    if (refused !== undefined) {
      throw new Refusal(
        `${def.id}: ${refused}. Nothing was written.`,
        refusalLines(run, session, roots)
      )
    }

    if (options.write) {
      finishCase({
        id: def.id,
        argv,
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

const printsAccessToken = (stdout: string): boolean =>
  stdout.includes('access_token')

/** The cases, in the order `--read-only` runs them. */
function buildCases(session: Session): CaseDef[] {
  const cases: CaseDef[] = [
    {
      id: 'version',
      argv: ['--version'],
      auth: 'real',
      inReadOnly: true,
      check: (stdout, output) =>
        stdout.trim() === gogdlVersion() && output.trim() === stdout.trim()
          ? undefined
          : 'the bundled gogdl does not print the version .release_tags names'
    },
    {
      id: 'auth-refresh',
      argv: ['auth'],
      auth: 'forced-refresh',
      inReadOnly: true,
      carry: true,
      check: (stdout) =>
        printsAccessToken(stdout)
          ? undefined
          : 'the forced refresh printed no access_token'
    },
    {
      id: 'auth-cached',
      argv: ['auth'],
      auth: 'carried',
      inReadOnly: true,
      check: (stdout) =>
        printsAccessToken(stdout)
          ? undefined
          : 'the cached credentials printed no access_token'
    }
  ]
  for (const pick of session.picks) {
    cases.push({
      id: `info-${pick.appName}-${pick.platform}`,
      argv: ['info', pick.appName, '--os', pick.platform],
      auth: 'carried',
      inReadOnly: true
    })
  }
  cases.push({
    id: 'info-unknown-app',
    argv: ['info', 'gamelibunknownapp', '--os', 'windows'],
    auth: 'carried',
    inReadOnly: true
  })
  const first = session.picks[0]
  if (first !== undefined) {
    cases.push({
      id: 'import-scratch-copy',
      argv: ['import'],
      auth: 'carried',
      inReadOnly: true,
      importFolder: { from: first.installPath }
    })
  }
  cases.push(
    {
      id: 'import-empty-folder',
      argv: ['import'],
      auth: 'carried',
      inReadOnly: true,
      importFolder: {}
    },
    {
      id: 'auth-expired',
      argv: ['auth'],
      auth: 'invalid-refresh',
      inReadOnly: true,
      check: (stdout) =>
        printsAccessToken(stdout)
          ? 'the invalid token was accepted: the run printed an access_token'
          : undefined
    },
    {
      id: 'auth-network-down',
      argv: ['auth'],
      auth: 'forced-refresh',
      inReadOnly: false,
      needsNetworkDown: true
    }
  )
  return cases
}

/** Whether auth.gog.com is really unreachable: the DNS lookup fails AND an HTTPS request fails within 3 s. */
async function networkIsDown(): Promise<boolean> {
  const dnsFails = await lookup('auth.gog.com').then(
    () => false,
    () => true
  )
  if (!dnsFails) return false
  return new Promise<boolean>((resolve) => {
    const request = httpsGet(
      'https://auth.gog.com/',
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

/** Carried credentials for a lone `--case`: a forced refresh run that writes nothing. */
async function ensureCarried(session: Session): Promise<void> {
  if (session.carriedAuth !== undefined) return
  const refresh = buildCases(session).find((c) => c.id === 'auth-refresh')
  if (refresh === undefined) throw new Error('no auth-refresh case')
  await captureCase(refresh, session, { write: false })
}

/**
 * `--synthetic-network-down` (the operator declined the live capture): `auth-network-down` built from the first
 * stderr line of the real `auth-refresh` transcript, the refresh-failure marker and a `null` stdout, labelled
 * synthetic and owed live.
 */
function writeSyntheticNetworkDown(session: Session): void {
  const real = join(TRANSCRIPTS, 'auth-refresh', 'chunks.json')
  if (!existsSync(real)) {
    throw new Error('the real auth-refresh transcript is needed first')
  }
  const head =
    readJson<Chunk[]>(real)
      .find((chunk) => chunk.pipe === 'stderr')
      ?.text.split('\n')[0] ?? '[gogdl] INFO: Refreshing credentials'
  const chunks: Chunk[] = [
    { pipe: 'stderr', text: `${head}\n`, delayMs: 0 },
    { pipe: 'stderr', text: `${MARKER_REFRESH_FAILURE}\n`, delayMs: 0 },
    { pipe: 'stdout', text: 'null\n', delayMs: 0 }
  ]
  const profile = createFakeHomeProfile({ prefix: 'gamelib-gog-capture-' })
  try {
    finishCase({
      id: 'auth-network-down',
      argv: [
        '--auth-config-path',
        join(
          profile.root,
          'Library',
          'Application Support',
          'gamelib',
          'gog_store',
          'auth.json'
        ),
        'auth'
      ],
      run: { chunks, exit: { code: 0, signal: null } },
      session,
      profileRoot: profile.root,
      synthetic: true,
      extraMeta: {
        note: 'built from the real auth-refresh line shapes, the refresh-failure marker and a null stdout; replaced by `pnpm capture:gog -- --case auth-network-down` (the operator declined the live capture)'
      }
    })
  } finally {
    profile.dispose()
  }
}

/**
 * `--check-real-token`: a forced refresh on a fresh copy of the real `auth.json`. It writes no fixture. A
 * refresh that prints an `access_token` means the real token survived the earlier refresh; a refusal means the
 * real file's refresh token no longer works (GameLib will ask for a GOG sign-in).
 */
async function checkRealToken(session: Session): Promise<string> {
  if (await networkIsDown()) return 'network is down; nothing was checked'
  const run = await captureCase(
    {
      id: 'check-real-token',
      argv: ['auth'],
      auth: 'forced-refresh',
      inReadOnly: false
    },
    session,
    { write: false }
  )
  return printsAccessToken(joinPipe(run.chunks, 'stdout'))
    ? 'real token: survived'
    : 'real token: rotated'
}

interface Fetched {
  status: number
  headers: Record<string, string>
  body: string
}

async function fetchGet(
  url: string,
  headers: Record<string, string>
): Promise<Fetched> {
  const response = await fetch(url, { headers, redirect: 'follow' })
  const out: Record<string, string> = {}
  response.headers.forEach((value, name) => {
    out[name] = value
  })
  return {
    status: response.status,
    headers: out,
    body: await response.text()
  }
}

interface GalaxyPage {
  items?: { external_id?: string; platform_id?: string; certificate?: string }[]
  next_page_token?: string
  [key: string]: unknown
}

/**
 * `library-refresh` (D-05): the GETs `refreshPass` makes for the two picked ids, never a POST, from the carried
 * credentials: the galaxy library (every page, merged, trimmed to the picked ids, no `next_page_token`) and one
 * gamesdb release per picked id. Written in `Replay` format through `redactExchange`.
 */
async function captureLibraryRefresh(session: Session): Promise<void> {
  if (session.carriedAuth === undefined) {
    throw new Error('no carried credentials: run auth-refresh first')
  }
  const credentials = Object.values(
    JSON.parse(session.carriedAuth) as AuthFile
  )[0]
  const accessToken = credentials?.access_token
  const userId = credentials?.user_id
  if (typeof accessToken !== 'string' || typeof userId !== 'string') {
    throw new Error('the carried credentials hold no access token or user id')
  }
  const bearer = { Authorization: `Bearer ${accessToken}` }
  const base = `https://galaxy-library.gog.com/users/${userId}/releases`

  let firstPage: Fetched | undefined
  const items: NonNullable<GalaxyPage['items']> = []
  let first: GalaxyPage = {}
  let url = base
  for (let page = 0; page < 20; page += 1) {
    const fetched = await fetchGet(url, bearer)
    if (fetched.status !== 200) {
      throw new Error(
        `library-refresh: the galaxy library answered ${fetched.status}. Nothing was written.`
      )
    }
    const parsed = JSON.parse(fetched.body) as GalaxyPage
    if (page === 0) {
      firstPage = fetched
      first = parsed
    }
    items.push(...(parsed.items ?? []))
    if (parsed.next_page_token === undefined) break
    url = `${base}?page_token=${encodeURIComponent(parsed.next_page_token)}`
  }
  if (firstPage === undefined) throw new Error('library-refresh: no page')

  const ids = session.picks.map((pick) => pick.appName)
  const kept = items.filter(
    (item) => item.platform_id === 'gog' && ids.includes(item.external_id ?? '')
  )
  const trimmed: GalaxyPage = { ...first, items: kept }
  delete trimmed.next_page_token

  const raw: RawExchange[] = [
    {
      id: 'ex-1',
      request: { method: 'GET', url: base, headers: bearer },
      response: {
        status: firstPage.status,
        headers: firstPage.headers,
        body: JSON.stringify(trimmed)
      }
    }
  ]
  for (const item of kept) {
    const headers: Record<string, string> = {
      ...bearer,
      ...(item.certificate === undefined
        ? {}
        : { 'X-GOG-Library-Cert': item.certificate })
    }
    const gamesdb = `https://gamesdb.gog.com/platforms/gog/external_releases/${item.external_id}`
    const fetched = await fetchGet(gamesdb, headers)
    if (fetched.status !== 200) {
      throw new Error(
        `library-refresh: gamesdb answered ${fetched.status} for a picked id. Nothing was written.`
      )
    }
    raw.push({
      id: `ex-${raw.length + 1}`,
      request: { method: 'GET', url: gamesdb, headers },
      response: {
        status: fetched.status,
        headers: fetched.headers,
        body: fetched.body
      }
    })
  }

  const profile = createFakeHomeProfile({ prefix: 'gamelib-gog-capture-' })
  try {
    const roots = rootsFor(profile.root)
    const counts = emptyCounts()
    const redacted = raw.map((exchange) =>
      redactExchange(exchange, session.literals, roots, counts)
    )
    const files: Record<string, string> = {}
    const exchanges = redacted.map((exchange, index) => {
      JSON.parse(exchange.response.body)
      const bodyFile = `body-${index + 1}.json`
      files[bodyFile] = exchange.response.body
      return {
        id: exchange.id,
        request: exchange.request,
        response: {
          status: exchange.response.status,
          headers: exchange.response.headers,
          bodyFile
        }
      }
    })
    const meta = {
      source: 'real',
      owedLive: false,
      capturedOn: `macos-${process.arch}`,
      capturedDate: nowDate(),
      derived: { kept: kept.length, total: items.length },
      redaction: { version: 1, replaced: counts }
    }
    const written = [
      JSON.stringify(exchanges),
      JSON.stringify(meta),
      ...Object.values(files)
    ].join('\n')
    const left = [
      ...leftoverLiterals(written, session.literals, roots),
      ...leftoverSecrets(written, session.secrets)
    ]
    if (left.length > 0) {
      throw new Error(
        `library-refresh: the redacted text still holds ${left.join(', ')}. Nothing was written.`
      )
    }
    const out = join(RECORDED_REAL, 'library-refresh')
    mkdirSync(out, { recursive: true })
    writeFileSync(
      join(out, 'exchanges.json'),
      `${JSON.stringify(exchanges, null, 2)}\n`
    )
    for (const [name, body] of Object.entries(files)) {
      writeFileSync(join(out, name), body)
    }
    writeFileSync(join(out, 'meta.json'), `${JSON.stringify(meta, null, 2)}\n`)
    writeLeakHashes(session.literals)
    rescanTree(session, roots)
  } finally {
    profile.dispose()
  }
}

// ---------------------------------------------------------------------------------------------------------
// 92-07: the lifecycle arm
// ---------------------------------------------------------------------------------------------------------

/** The fixed label of every `assertInsideProfile` refusal: a path, a value or a title is never named. */
const OUTSIDE_PROFILE = 'outside-profile'

/**
 * Throws `outside-profile` unless `path` resolves inside `root`: the root itself or something under it, compared
 * on real paths (the nearest existing ancestor is resolved through symlinks), at a path boundary, so a prefix
 * sibling (`<root>-x`), a `..` escape and a symlink that leads out are all refused. A dangling symlink is refused
 * too. Returns `path` so a call can wrap an argument.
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

/** The steps, in the order a full lifecycle runs them. */
const LIFECYCLE_STEPS = [
  'info',
  'builds',
  'install',
  'update',
  'repair',
  'launch',
  'uninstall',
  'interrupted',
  'save-sync'
] as const
type LifecycleStep = (typeof LIFECYCLE_STEPS)[number]

interface LifecycleOptions {
  /** The capture title's GOG id. */
  title: string
  backupTitle?: string
  /** The save-sync title's id; `none` (or absent) makes the save-sync cases synthetic. */
  savesTitle?: string
  launch: boolean
  steps: LifecycleStep[]
}

interface BuildItem {
  build_id?: string
  os?: string
  branch?: string | null
  public?: boolean
  date_published?: string
}

/**
 * The build the capture title is first installed at, so `update` has something to do: the newest PUBLIC
 * default-branch (`branch` null) build after the current one. `items` is the builds list of `library.ts` `getBuilds`.
 * Private builds and other branches are skipped, and a single eligible build gives `undefined` (the update is then a
 * recorded no-op).
 */
export function pickOlderBuild(
  items: readonly BuildItem[],
  platform: string
): string | undefined {
  const eligible = items
    .filter(
      (item) =>
        item.build_id !== undefined &&
        item.public === true &&
        (item.branch === null || item.branch === undefined) &&
        (item.os === undefined || item.os === platform)
    )
    .sort((a, b) =>
      (b.date_published ?? '').localeCompare(a.date_published ?? '')
    )
  return eligible[1]?.build_id
}

interface RemoteConfig {
  content?: Record<
    string,
    | {
        cloudStorage?: {
          enabled?: boolean
          locations?: { name?: string; location?: string }[]
        }
      }
    | undefined
  >
}

/**
 * The save location `library.ts` `getSaveSyncLocation` hands to save-sync: `osx` reads the `MacOS` block of the
 * remote config and `windows` the `Windows` one. Cloud storage that is disabled, or has no location, gives
 * `undefined`; otherwise the first location's `name`.
 */
export function pickSaveLocation(
  config: RemoteConfig,
  os: string
): string | undefined {
  const block =
    os === 'osx' ? 'MacOS' : os === 'windows' ? 'Windows' : undefined
  if (block === undefined) return undefined
  const storage = config.content?.[block]?.cloudStorage
  if (storage?.enabled !== true) return undefined
  return storage.locations?.[0]?.name
}

const ID_PATTERN = /^[A-Za-z0-9_-]+$/

/** `--lifecycle`'s flags, or the usage error. */
export function parseLifecycleArgs(
  argv: readonly string[]
): LifecycleOptions | { error: string } {
  const value = (flag: string): string | undefined => {
    const at = argv.indexOf(flag)
    return at >= 0 ? argv[at + 1] : undefined
  }
  const title = value('--title')
  if (title === undefined || !ID_PATTERN.test(title)) {
    return { error: '--lifecycle needs --title <id>' }
  }
  const backupTitle = value('--backup-title')
  if (backupTitle !== undefined && !ID_PATTERN.test(backupTitle)) {
    return { error: '--backup-title needs an id' }
  }
  const savesTitle = value('--saves-title')
  if (savesTitle !== undefined && !ID_PATTERN.test(savesTitle)) {
    return { error: '--saves-title needs an id or none' }
  }
  const stepsText = value('--steps')
  let steps: LifecycleStep[] = [...LIFECYCLE_STEPS]
  if (stepsText !== undefined) {
    const wanted = stepsText.split(',').map((step) => step.trim())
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
  return {
    title,
    backupTitle,
    savesTitle,
    launch: argv.includes('--launch'),
    steps
  }
}

const INSTALL_TIMEOUT_MS = 1_800_000
const STEP_TIMEOUT_MS = 600_000
const LANGUAGE = 'en-US'

interface TitleInfo {
  size?: Record<string, { download_size?: number; disk_size?: number }>
  folder_name?: string
  buildId?: string
}

type LifecyclePlatform = 'osx' | 'windows'

interface Choice {
  appName: string
  platform: LifecyclePlatform
  info: TitleInfo
  /** The pre-check `info` run, kept for the `info-capture-title` case. */
  argv: string[]
  run: Recorded
}

interface LifecycleCtx {
  profile: ReturnType<typeof createFakeHomeProfile>
  session: Session
  options: LifecycleOptions
  authCopy: string
  /** `GOGDL_CONFIG_PATH`, as `deriveGogPaths` makes it: `<appFolder>/gogdlConfig`. */
  gogdlConfig: string
  /** `<gogdlConfig>/heroic_gogdl/gog-support`. */
  support: string
  /** The install base, `<profile>/installs`. */
  installs: string
  env: NodeJS.ProcessEnv
  /** What the steps hand to later steps. */
  state: { installPath?: string; olderBuild?: string }
}

/** The pids of every process whose command line names the profile root (either spelling of it). */
function profilePids(root: string): number[] {
  const pids = new Set<number>()
  for (const spelling of new Set([root, realpathSync(root)])) {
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
  return [...pids]
}

const sleep = (ms: number): Promise<void> =>
  new Promise((done) => setTimeout(done, ms))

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

/** Keep the credentials gogdl leaves in the profile's `auth.json` in memory, as secrets to scan for. */
function absorbSecrets(ctx: LifecycleCtx): void {
  if (!existsSync(ctx.authCopy)) return
  const text = readFileSync(ctx.authCopy, 'utf8')
  try {
    ctx.session.secrets.push(...secretsOf(JSON.parse(text) as AuthFile))
    ctx.session.carriedAuth = text
  } catch {
    // An unreadable file is not a credential.
  }
}

/** One recorded gogdl run in the lifecycle profile; every absolute path argument must sit inside it. */
async function lifecycleRun(
  ctx: LifecycleCtx,
  label: string,
  tail: string[],
  options: RunOptions = {}
): Promise<{ argv: string[]; run: Recorded }> {
  const argv = ['--auth-config-path', ctx.authCopy, ...tail]
  for (const arg of argv) {
    if (isAbsolute(arg)) assertInsideProfile(arg, ctx.profile.root)
  }
  const run = await runRecorded(argv, ctx.env, ctx.profile.root, {
    timeoutMs: STEP_TIMEOUT_MS,
    ...options
  })
  absorbSecrets(ctx)
  await assertNoProcessesLeft(ctx.profile.root, label)
  return { argv, run }
}

/** The pre-check: `info` for the title (and the backup), the first with a non-empty `folder_name`. */
async function chooseTitle(ctx: LifecycleCtx): Promise<Choice> {
  const candidates = [ctx.options.title, ctx.options.backupTitle].filter(
    (id): id is string => id !== undefined
  )
  let reason = 'no usable info'
  for (const appName of candidates) {
    for (const platform of ['osx', 'windows'] as const) {
      const { argv, run } = await lifecycleRun(
        ctx,
        'info-capture-title',
        ['info', appName, '--os', platform],
        { timeoutMs: 120_000 }
      )
      if (run.exit.code !== 0) continue
      let info: TitleInfo
      try {
        info = JSON.parse(joinPipe(run.chunks, 'stdout')) as TitleInfo
      } catch {
        continue
      }
      if (info.folder_name === undefined || info.folder_name === '') {
        // Pitfall 11: the TypeScript refuses a title with no folder name.
        reason = 'empty folder_name'
        continue
      }
      return { appName, platform, info, argv, run }
    }
  }
  throw new Refusal(`capture title refused: ${reason}`)
}

/** `CAPTURE_TITLE.json`: which title the lifecycle cases are of; ids and flags only. */
function writeCaptureTitle(choice: Choice, ctx: LifecycleCtx): void {
  const savesTitle = ctx.options.savesTitle
  mkdirSync(TRANSCRIPTS, { recursive: true })
  writeFileSync(
    join(TRANSCRIPTS, 'CAPTURE_TITLE.json'),
    `${JSON.stringify(
      {
        appName: choice.appName,
        platform: choice.platform,
        savesAppName:
          savesTitle === undefined || savesTitle === 'none' ? null : savesTitle,
        launch: ctx.options.launch && choice.platform === 'osx'
      },
      null,
      2
    )}\n`
  )
}

/** The `download` argv of `games.ts` `install` (:468-482), for a base folder. */
function downloadArgv(
  ctx: LifecycleCtx,
  choice: Choice,
  base: string,
  build?: string
): string[] {
  return [
    'download',
    choice.appName,
    '--platform',
    choice.platform,
    '--path',
    base,
    '--support',
    join(ctx.support, choice.appName),
    '--skip-dlcs',
    '--lang',
    LANGUAGE,
    ...(build === undefined ? [] : ['--build', build])
  ]
}

/** Redact and write one recorded lifecycle run; throws a `Refusal` (labels and redacted lines only). */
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

function refusal(ctx: LifecycleCtx, message: string, run: Recorded): Refusal {
  return new Refusal(
    `${message}. Nothing was written.`,
    refusalLines(run, ctx.session, rootsFor(ctx.profile.root))
  )
}

/** `install-capture-title`: a real `gogdl download` of the capture title into the profile's install base. */
async function stepInstall(
  ctx: LifecycleCtx,
  choice: Choice
): Promise<string[]> {
  const { argv, run } = await lifecycleRun(
    ctx,
    'install-capture-title',
    downloadArgv(ctx, choice, ctx.installs, ctx.state.olderBuild),
    { timeoutMs: INSTALL_TIMEOUT_MS }
  )
  if (run.exit.code !== 0) {
    throw refusal(
      ctx,
      'install-capture-title: the download did not succeed',
      run
    )
  }
  const installPath = join(ctx.installs, choice.info.folder_name ?? '')
  if (!existsSync(installPath)) {
    throw refusal(ctx, 'install-capture-title: no install folder appeared', run)
  }
  ctx.state.installPath = installPath
  writeLifecycleCase(ctx, 'install-capture-title', argv, run, {
    title: { appName: choice.appName, platform: choice.platform },
    buildChoice: ctx.state.olderBuild === undefined ? 'current' : 'older',
    macosBinariesWithoutExecBit: binariesWithoutExecBit(installPath).length
  })
  return ['install-capture-title']
}

/** The install folder a later step works on; those steps need `install` in the same invocation. */
function installedPath(ctx: LifecycleCtx, step: string): string {
  if (ctx.state.installPath === undefined) {
    throw new Refusal(`${step}: needs the install step in the same run`)
  }
  return ctx.state.installPath
}

/** `info-capture-title`: the pre-check `info` run, written as a case. */
function stepInfo(ctx: LifecycleCtx, choice: Choice): string[] {
  writeLifecycleCase(ctx, 'info-capture-title', choice.argv, choice.run)
  return ['info-capture-title']
}

interface RecordedFile {
  exchanges: unknown[]
  files: Record<string, string>
  meta: Record<string, unknown>
}

/**
 * Write `recorded/real/<name>/` (`Replay` format) from raw GETs through `redactExchange`, after the same final gate
 * as `captureLibraryRefresh`: every byte scanned for the in-memory literals and secrets, then the tree again.
 */
function writeRecordedReal(
  ctx: LifecycleCtx,
  name: string,
  raw: RawExchange[],
  derived: Record<string, unknown>
): void {
  const roots = rootsFor(ctx.profile.root)
  const counts = emptyCounts()
  const redacted = raw.map((exchange) =>
    redactExchange(exchange, ctx.session.literals, roots, counts)
  )
  const out: RecordedFile = { exchanges: [], files: {}, meta: {} }
  redacted.forEach((exchange, index) => {
    JSON.parse(exchange.response.body)
    const bodyFile = `body-${index + 1}.json`
    out.files[bodyFile] = exchange.response.body
    out.exchanges.push({
      id: exchange.id,
      request: exchange.request,
      response: {
        status: exchange.response.status,
        headers: exchange.response.headers,
        bodyFile
      }
    })
  })
  out.meta = {
    source: 'real',
    owedLive: false,
    capturedOn: `macos-${process.arch}`,
    capturedDate: nowDate(),
    derived,
    redaction: { version: 1, replaced: counts }
  }
  const written = [
    JSON.stringify(out.exchanges),
    JSON.stringify(out.meta),
    ...Object.values(out.files)
  ].join('\n')
  const left = [
    ...leftoverLiterals(written, ctx.session.literals, roots),
    ...leftoverSecrets(written, ctx.session.secrets)
  ]
  if (left.length > 0) {
    throw new Refusal(
      `${name}: the redacted text still holds ${left.join(', ')}. Nothing was written.`
    )
  }
  const dir = join(RECORDED_REAL, name)
  mkdirSync(dir, { recursive: true })
  writeFileSync(
    join(dir, 'exchanges.json'),
    `${JSON.stringify(out.exchanges, null, 2)}\n`
  )
  for (const [file, body] of Object.entries(out.files)) {
    writeFileSync(join(dir, file), body)
  }
  writeFileSync(
    join(dir, 'meta.json'),
    `${JSON.stringify(out.meta, null, 2)}\n`
  )
  writeLeakHashes(ctx.session.literals)
  rescanTree(ctx.session, roots)
}

/** The bearer header from the credentials gogdl last left in the profile (in memory). */
function bearerOf(ctx: LifecycleCtx): Record<string, string> {
  const carried = ctx.session.carriedAuth
  const entry =
    carried === undefined
      ? undefined
      : Object.values(JSON.parse(carried) as AuthFile)[0]
  const token = entry?.access_token
  if (typeof token !== 'string') throw new Refusal('no access token to send')
  return { Authorization: `Bearer ${token}` }
}

/** The builds URL of `library.ts` `getBuilds` (:1255). */
const buildsUrl = (appName: string, platform: string): string =>
  `https://content-system.gog.com/products/${appName}/os/${platform}/builds?generation=2&_version=2`

/** `builds-capture-title`: the builds GET, and the older build `install` and `update` use. */
async function stepBuilds(
  ctx: LifecycleCtx,
  choice: Choice
): Promise<string[]> {
  const bearer = bearerOf(ctx)
  const url = buildsUrl(choice.appName, choice.platform)
  const fetched = await fetchGet(url, bearer)
  if (fetched.status !== 200) {
    throw new Refusal(
      `builds-capture-title: GOG answered ${fetched.status}. Nothing was written.`
    )
  }
  const items =
    (JSON.parse(fetched.body) as { items?: BuildItem[] }).items ?? []
  ctx.state.olderBuild = pickOlderBuild(items, choice.platform)
  writeRecordedReal(
    ctx,
    'builds-capture-title',
    [
      {
        id: 'ex-1',
        request: { method: 'GET', url, headers: bearer },
        response: {
          status: fetched.status,
          headers: fetched.headers,
          body: fetched.body
        }
      }
    ],
    {
      builds: items.length,
      olderBuildFound: ctx.state.olderBuild !== undefined
    }
  )
  return ['builds-capture-title']
}

/** The `update`/`repair` argv tail shared with `games.ts` (:1545-1560, :1078-1091). */
function maintenanceArgv(
  ctx: LifecycleCtx,
  choice: Choice,
  verb: 'update' | 'repair',
  installPath: string
): string[] {
  return [
    verb,
    choice.appName,
    '--platform',
    choice.platform,
    '--path',
    installPath,
    '--support',
    join(ctx.support, choice.appName),
    '--skip-dlcs',
    '--lang',
    LANGUAGE
  ]
}

/** `update-capture-title`: `older-to-current` when `builds` found an older build to install first, else a no-op. */
async function stepUpdate(
  ctx: LifecycleCtx,
  choice: Choice
): Promise<string[]> {
  const installPath = installedPath(ctx, 'update-capture-title')
  const { argv, run } = await lifecycleRun(
    ctx,
    'update-capture-title',
    maintenanceArgv(ctx, choice, 'update', installPath),
    { timeoutMs: INSTALL_TIMEOUT_MS }
  )
  if (run.exit.code !== 0) {
    throw refusal(ctx, 'update-capture-title: the update did not succeed', run)
  }
  writeLifecycleCase(ctx, 'update-capture-title', argv, run, {
    updateKind:
      ctx.state.olderBuild === undefined ? 'no-op' : 'older-to-current',
    macosBinariesWithoutExecBit: binariesWithoutExecBit(installPath).length
  })
  return ['update-capture-title']
}

/** Every file under `root` (symlinks counted, not followed), as `{ path, bytes }`, paths relative and `/`-separated. */
function listFiles(
  root: string,
  skipTop?: string
): { path: string; bytes: number }[] {
  const out: { path: string; bytes: number }[] = []
  const visit = (dir: string): void => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = join(dir, entry.name)
      const rel = relative(root, full).split(sep).join('/')
      if (skipTop !== undefined && rel === skipTop) continue
      if (entry.isDirectory()) visit(full)
      else out.push({ path: rel, bytes: lstatSync(full).size })
    }
  }
  if (existsSync(root)) visit(root)
  return out.sort((a, b) => a.path.localeCompare(b.path))
}

/**
 * The files directly in an `.app`'s `Contents/MacOS` that carry no execute bit (full paths; only the count is ever
 * recorded). gogdl leaves some titles' binaries that way, and `gogdl launch` then fails with a `PermissionError`.
 */
function binariesWithoutExecBit(installPath: string): string[] {
  const dir = join(installPath, 'Contents', 'MacOS')
  if (!existsSync(dir)) return []
  return readdirSync(dir, { withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => join(dir, entry.name))
    .filter((file) => (statSync(file).mode & 0o111) === 0)
}

/** Remove a file or folder, only after `assertInsideProfile`: the one removal in this tool. */
function removeInsideProfile(ctx: LifecycleCtx, path: string): void {
  assertInsideProfile(path, ctx.profile.root)
  rmSync(path, { recursive: true, force: true })
}

/** `repair-capture-title`: delete the smallest install file that is not a `goggame-*` file, then repair. */
async function stepRepair(
  ctx: LifecycleCtx,
  choice: Choice
): Promise<string[]> {
  const installPath = installedPath(ctx, 'repair-capture-title')
  const buildId = choice.info.buildId
  if (buildId === undefined) {
    throw new Refusal('repair-capture-title: info named no buildId')
  }
  const candidates = listFiles(installPath).filter(
    (file) => !basename(file.path).startsWith('goggame-')
  )
  const victim =
    [...candidates]
      .filter((file) => file.bytes > 0)
      .sort((a, b) => a.bytes - b.bytes)[0] ?? candidates[0]
  if (victim === undefined) {
    throw new Refusal(
      'repair-capture-title: the install holds no file to remove'
    )
  }
  removeInsideProfile(ctx, join(installPath, victim.path))
  const { argv, run } = await lifecycleRun(
    ctx,
    'repair-capture-title',
    [...maintenanceArgv(ctx, choice, 'repair', installPath), `-b=${buildId}`],
    { timeoutMs: INSTALL_TIMEOUT_MS }
  )
  if (run.exit.code !== 0) {
    throw refusal(ctx, 'repair-capture-title: the repair did not succeed', run)
  }
  if (!existsSync(join(installPath, victim.path))) {
    throw refusal(
      ctx,
      'repair-capture-title: the removed file was not restored',
      run
    )
  }
  writeLifecycleCase(ctx, 'repair-capture-title', argv, run, {
    repair: { removedBytes: victim.bytes },
    macosBinariesWithoutExecBit: binariesWithoutExecBit(installPath).length
  })
  return ['repair-capture-title']
}

const cometBin = (): string =>
  join(
    REPO_ROOT,
    'public',
    'bin',
    process.arch === 'arm64' ? 'arm64' : 'x64',
    'darwin',
    'comet'
  )

/** Replace each secret literal by `<TOKEN>` (the TypeScript's `redactSecrets` split/join). */
const scrub = (text: string, secrets: readonly string[]): string =>
  secrets.reduce(
    (out, secret) =>
      secret.length >= 8 ? out.split(secret).join(PLACEHOLDERS.token) : out,
    text
  )

/** Whether a process group still has a member. */
function groupAlive(pid: number | undefined): boolean {
  if (pid === undefined) return false
  try {
    process.kill(-pid, 0)
    return true
  } catch {
    return false
  }
}

const SYNTHETIC_LAUNCH_BASIS =
  'built from the `Launch command:` line `games.ts` :833-844 reads; no real launch line was recorded (the operator declined the launch or the title is not native), so its exact shape is owed live (92.2 gate item 2)'
const SYNTHETIC_COMET_BASIS =
  'comet is started at games.ts :974-1013 with the carried tokens, `--user-id`, the config `username` and `--quit`; no real comet run was recorded, so its output is owed live (92.2 gate item 2; comet by goldens, D-07)'

/** Synthetic `launch-capture-title` and `comet-session`, labelled and owed live. */
function writeSyntheticLaunch(ctx: LifecycleCtx, choice: Choice): string[] {
  const install = `<SCRATCH>/installs/${choice.info.folder_name ?? ''}`
  const cometArgv = [
    '--access-token',
    PLACEHOLDERS.token,
    '--refresh-token',
    PLACEHOLDERS.token,
    '--user-id',
    PLACEHOLDERS.userId,
    '--username',
    PLACEHOLDERS.username,
    '--quit'
  ]
  finishCase({
    id: 'launch-capture-title',
    argv: [
      '--auth-config-path',
      join(ctx.authCopy),
      'launch',
      join(ctx.installs, choice.info.folder_name ?? ''),
      choice.appName,
      '--platform',
      choice.platform
    ],
    run: {
      chunks: [
        { pipe: 'stderr', text: `Launch command: ${install}\n`, delayMs: 0 }
      ],
      exit: { code: null, signal: 'SIGTERM' }
    },
    session: ctx.session,
    profileRoot: ctx.profile.root,
    synthetic: true,
    extraMeta: { basis: SYNTHETIC_LAUNCH_BASIS }
  })
  finishCase({
    id: 'comet-session',
    argv: cometArgv,
    run: {
      chunks: [{ pipe: 'stderr', text: 'comet started\n', delayMs: 0 }],
      exit: { code: null, signal: 'SIGTERM' }
    },
    session: ctx.session,
    profileRoot: ctx.profile.root,
    synthetic: true,
    extraMeta: { basis: SYNTHETIC_COMET_BASIS, cometVersion: 'unknown' }
  })
  return ['launch-capture-title (synthetic)', 'comet-session (synthetic)']
}

/**
 * `comet-session` and `launch-capture-title`: comet started as `games.ts` :974-1013 starts it, then the game for
 * 15 s, then the game is terminated (gogdl prints its `Launch command:` line and exits), then comet's group. Real only when the operator allowed a
 * launch and the title is the macOS build; otherwise both are synthetic and owed live.
 */
async function stepLaunch(
  ctx: LifecycleCtx,
  choice: Choice
): Promise<string[]> {
  if (!ctx.options.launch || choice.platform !== 'osx') {
    return writeSyntheticLaunch(ctx, choice)
  }
  const installPath = installedPath(ctx, 'launch-capture-title')
  // A finding of the first live run: gogdl left this title's macOS binary without its execute bit, and the launch
  // then died with a PermissionError. The launch is recorded with the bit set, as the operator's own installs have
  // it, and the count is kept in the meta.
  const bitless = binariesWithoutExecBit(installPath)
  for (const file of bitless) {
    assertInsideProfile(file, ctx.profile.root)
    chmodSync(file, 0o755)
  }
  const carried = ctx.session.carriedAuth
  const credentials =
    carried === undefined
      ? undefined
      : Object.values(JSON.parse(carried) as AuthFile)[0]
  const accessToken = credentials?.access_token
  const refreshToken = credentials?.refresh_token
  const userId = credentials?.user_id
  const username = ctx.session.literals.username
  if (
    typeof accessToken !== 'string' ||
    typeof refreshToken !== 'string' ||
    typeof userId !== 'string' ||
    username === undefined
  ) {
    throw new Refusal('comet-session: the credentials hold no tokens or user')
  }
  const secrets = [accessToken, refreshToken]
  ctx.session.secrets.push(...secrets)

  const versionRun = await runRecorded(
    ['--version'],
    ctx.env,
    ctx.profile.root,
    {
      bin: cometBin(),
      timeoutMs: 15_000
    }
  )
  const cometVersion =
    /\d+\.\d+\.\d+\S*/.exec(
      versionRun.chunks.map((chunk) => chunk.text).join('')
    )?.[0] ?? 'unknown'

  const cometArgv = [
    '--access-token',
    accessToken,
    '--refresh-token',
    refreshToken,
    '--user-id',
    userId,
    '--username',
    username,
    '--quit'
  ]
  const control: NonNullable<RunOptions['control']> = {}
  const cometDone = runRecorded(cometArgv, ctx.env, ctx.profile.root, {
    bin: cometBin(),
    timeoutMs: 180_000,
    control
  })
  let launched: { argv: string[]; run: Recorded } | undefined
  try {
    await sleep(2000)
    launched = await lifecycleRun(
      ctx,
      'launch-capture-title',
      ['launch', installPath, choice.appName, '--platform', choice.platform],
      {
        timeoutMs: 120_000,
        // gogdl buffers its stdout (the `Launch command:` line) until the game ends, so the stop cannot wait for
        // that line: after 15 s the game itself is terminated, gogdl then prints it and exits.
        gentleStop: {
          afterMs: 15_000,
          pids: () => profilePids(ctx.profile.root)
        }
      }
    )
  } finally {
    control.stop?.()
  }
  const cometRun = await cometDone
  for (
    let waited = 0;
    waited < 3000 && groupAlive(control.pid);
    waited += 250
  ) {
    await sleep(250)
  }
  if (groupAlive(control.pid)) {
    signalGroup(control.pid, 'SIGKILL')
    throw new Refusal('comet-session: comet outlived the step')
  }
  const launchOutput = launched.run.chunks.map((chunk) => chunk.text).join('')
  if (!launchOutput.includes('Launch command:')) {
    throw refusal(
      ctx,
      'launch-capture-title: no Launch command line was printed',
      launched.run
    )
  }

  const scrubbed = (run: Recorded): Recorded => ({
    ...run,
    chunks: run.chunks.map((chunk) => ({
      ...chunk,
      text: scrub(chunk.text, ctx.session.secrets)
    }))
  })
  writeLifecycleCase(
    ctx,
    'launch-capture-title',
    launched.argv,
    scrubbed(launched.run),
    { macosBinariesMadeExecutable: bitless.length }
  )
  finishCase({
    id: 'comet-session',
    argv: cometArgv.map((arg) => scrub(arg, secrets)),
    run: scrubbed(cometRun),
    session: ctx.session,
    profileRoot: ctx.profile.root,
    extraMeta: { binary: 'comet', cometVersion }
  })
  return ['comet-session', 'launch-capture-title']
}

type LayoutRoot = 'install' | 'support' | 'gogdlConfig'
interface LayoutEntry {
  root: LayoutRoot
  path: string
  bytes: number
}

const LAYOUT_COLLAPSE_ABOVE = 500

/** A root holding more than 500 files is recorded as its depth-2 folders with summed bytes. */
function collapseEntries(
  entries: LayoutEntry[],
  collapsed: Partial<Record<LayoutRoot, number>>
): LayoutEntry[] {
  const byRoot = new Map<LayoutRoot, LayoutEntry[]>()
  for (const entry of entries) {
    byRoot.set(entry.root, [...(byRoot.get(entry.root) ?? []), entry])
  }
  const out: LayoutEntry[] = []
  for (const [root, list] of byRoot) {
    if (list.length <= LAYOUT_COLLAPSE_ABOVE) {
      out.push(...list)
      continue
    }
    collapsed[root] = list.length
    const folders = new Map<string, number>()
    for (const entry of list) {
      const folder = entry.path.split('/').slice(0, 2).join('/')
      folders.set(folder, (folders.get(folder) ?? 0) + entry.bytes)
    }
    for (const [path, bytes] of folders) out.push({ root, path, bytes })
  }
  return out
}

/** The files of the three roots a title occupies. */
function layoutOf(
  ctx: LifecycleCtx,
  appName: string,
  installPath: string
): LayoutEntry[] {
  const roots: [LayoutRoot, string, string?][] = [
    ['install', installPath],
    ['support', join(ctx.support, appName)],
    ['gogdlConfig', join(ctx.gogdlConfig, 'heroic_gogdl'), 'gog-support']
  ]
  return roots.flatMap(([root, dir, skip]) =>
    listFiles(dir, skip).map((file) => ({ root, ...file }))
  )
}

/**
 * `layouts/uninstall-capture-title.json`: what the `games.ts` :1373-1406 removals take away, for a title with no
 * `unins000.exe`: the install folder, the support folder and the gogdl manifest. Paths relative, no contents. A
 * present `unins000.exe` is recorded and never run.
 */
function stepUninstall(ctx: LifecycleCtx, choice: Choice): string[] {
  const installPath = installedPath(ctx, 'uninstall-capture-title')
  const collapsed: Partial<Record<LayoutRoot, number>> = {}
  const uninstallerPresent = existsSync(join(installPath, 'unins000.exe'))
  const before = collapseEntries(
    layoutOf(ctx, choice.appName, installPath),
    collapsed
  )
  removeInsideProfile(ctx, installPath)
  removeInsideProfile(ctx, join(ctx.support, choice.appName))
  removeInsideProfile(
    ctx,
    join(ctx.gogdlConfig, 'heroic_gogdl', 'manifests', choice.appName)
  )
  const after = collapseEntries(
    layoutOf(ctx, choice.appName, installPath),
    collapsed
  )
  const layout = {
    gogdlVersion: gogdlVersion(),
    source: 'real',
    uninstallerPresent,
    ...(Object.keys(collapsed).length > 0 ? { collapsed } : {}),
    before,
    after
  }
  const text = `${JSON.stringify(layout, null, 2)}\n`
  const roots = rootsFor(ctx.profile.root)
  const left = [
    ...leftoverLiterals(text, ctx.session.literals, roots),
    ...leftoverSecrets(text, ctx.session.secrets)
  ]
  if (left.length > 0) {
    throw new Refusal(
      `uninstall-capture-title: the layout still holds ${left.join(', ')}. Nothing was written.`
    )
  }
  const dir = join(FIXTURES, 'layouts')
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'uninstall-capture-title.json'), text)
  rescanTree(ctx.session, roots)
  ctx.state.installPath = undefined
  return ['uninstall-capture-title (layout)']
}

/** The last `Progress: NN.NN` percent in `printed`, or 0. */
function lastPercent(printed: string): number {
  const all = [...printed.matchAll(/Progress: (\d+\.\d+) /g)]
  return Number(all[all.length - 1]?.[1] ?? 0)
}

/**
 * `install-interrupted` and `install-resumed`: the Task 2 argv on a fresh base, killed at the first `Progress:` of
 * 20 or more, then run again. The resume is refused unless it prints `Attempting to continue the download`.
 */
async function stepInterrupted(
  ctx: LifecycleCtx,
  choice: Choice
): Promise<string[]> {
  const base = join(ctx.profile.root, 'installs-interrupted')
  assertInsideProfile(base, ctx.profile.root)
  mkdirSync(base, { recursive: true })
  const tail = downloadArgv(ctx, choice, base)
  const first = await lifecycleRun(ctx, 'install-interrupted', tail, {
    timeoutMs: INSTALL_TIMEOUT_MS,
    killWhen: (printed) => lastPercent(printed) >= 20
  })
  if (first.run.exit.code === 0) {
    throw refusal(
      ctx,
      'install-interrupted: the download finished before it could be stopped',
      first.run
    )
  }
  const second = await lifecycleRun(ctx, 'install-resumed', tail, {
    timeoutMs: INSTALL_TIMEOUT_MS
  })
  const output = second.run.chunks.map((chunk) => chunk.text).join('')
  if (second.run.exit.code !== 0) {
    throw refusal(
      ctx,
      'install-resumed: the resumed download did not succeed',
      second.run
    )
  }
  if (!output.includes('Attempting to continue the download')) {
    throw refusal(
      ctx,
      'install-resumed: gogdl did not report continuing the download',
      second.run
    )
  }
  writeLifecycleCase(ctx, 'install-interrupted', first.argv, first.run, {
    stoppedAtPercent: lastPercent(
      first.run.chunks.map((chunk) => chunk.text).join('')
    )
  })
  writeLifecycleCase(ctx, 'install-resumed', second.argv, second.run, {
    resumeOf: 'install-interrupted'
  })
  return ['install-interrupted', 'install-resumed']
}

async function fetchBuffer(url: string): Promise<Buffer> {
  const response = await fetch(url, { redirect: 'follow' })
  if (response.status !== 200)
    throw new Refusal('save-sync: a build meta GET failed')
  return Buffer.from(await response.arrayBuffer())
}

const SYNTHETIC_SAVES_BASIS =
  'games.ts :1145-1190 passes `save-sync <path> <id> --os <os> --ts <ts> --name <name> --skip-upload|--skip-download` and stores the trimmed stdout as the next timestamp; no cloud-save game was named (`--saves-title none`), so the stderr lines are invented and owed live (92.2 gate item 4)'

function writeSyntheticSaves(ctx: LifecycleCtx, choice: Choice): string[] {
  const saves = join(ctx.profile.root, 'saves', 'saves')
  const os = choice.platform
  const make = (
    id: string,
    verb: string,
    timestamp: string,
    flag: string
  ): void => {
    finishCase({
      id,
      argv: [
        '--auth-config-path',
        ctx.authCopy,
        'save-sync',
        saves,
        choice.appName,
        '--os',
        os,
        '--ts',
        timestamp,
        '--name',
        'saves',
        flag
      ],
      run: {
        chunks: [
          {
            pipe: 'stderr',
            text: `[SAVES] INFO: ${verb} saves for ${choice.appName}\n`,
            delayMs: 0
          },
          { pipe: 'stdout', text: '1767225600.000000\n', delayMs: 0 }
        ],
        exit: { code: 0, signal: null }
      },
      session: ctx.session,
      profileRoot: ctx.profile.root,
      synthetic: true,
      extraMeta: { basis: SYNTHETIC_SAVES_BASIS }
    })
  }
  make('save-sync-download', 'Downloading', '0', '--skip-upload')
  make('save-sync-upload', 'Uploading', '1767225600.000000', '--skip-download')
  return ['save-sync-download (synthetic)', 'save-sync-upload (synthetic)']
}

/**
 * D-03: save-sync both ways on the throwaway title. The remote-config GET gives the save location; the download
 * writes into `<profile>/saves/<name>`; the upload is the one write to GOG (a re-sent file, or a 16-byte marker).
 * With `--saves-title none` both cases are synthetic and owed live.
 */
async function stepSaveSync(
  ctx: LifecycleCtx,
  choice: Choice
): Promise<string[]> {
  const saves = ctx.options.savesTitle
  if (saves === undefined || saves === 'none')
    return writeSyntheticSaves(ctx, choice)
  const os = choice.platform

  let clientId: string | undefined
  const manifest = join(ctx.gogdlConfig, 'heroic_gogdl', 'manifests', saves)
  if (saves === choice.appName && existsSync(manifest)) {
    clientId = (
      JSON.parse(readFileSync(manifest, 'utf8')) as { clientId?: string }
    ).clientId
  } else {
    // The build meta the builds list links to: inflated in memory and never written; its client secret joins the
    // token literals.
    const builds = await fetchGet(buildsUrl(saves, os), bearerOf(ctx))
    const link = (
      JSON.parse(builds.body) as {
        items?: { link?: string; public?: boolean }[]
      }
    ).items?.find(
      (item) => item.public === true && item.link !== undefined
    )?.link
    if (link === undefined)
      throw new Refusal('save-sync: the saves title has no build meta')
    const meta = JSON.parse(
      inflateSync(await fetchBuffer(link)).toString('utf8')
    ) as {
      clientId?: string
      clientSecret?: string
    }
    if (typeof meta.clientSecret === 'string')
      ctx.session.secrets.push(meta.clientSecret)
    clientId = meta.clientId
  }
  if (clientId === undefined)
    throw new Refusal('save-sync: no client id for the saves title')

  const configUrl = `https://remote-config.gog.com/components/galaxy_client/clients/${clientId}?component_version=2.0.45`
  const remote = await fetchGet(configUrl, {})
  if (remote.status !== 200)
    throw new Refusal('save-sync: the remote config answered an error')
  const config = JSON.parse(remote.body) as RemoteConfig
  const name = pickSaveLocation(config, os)
  if (name === undefined)
    throw new Refusal('save-sync: the saves title has no cloud storage here')
  writeRecordedReal(
    ctx,
    'save-locations',
    [
      {
        id: 'ex-1',
        request: { method: 'GET', url: configUrl, headers: {} },
        response: {
          status: remote.status,
          headers: remote.headers,
          body: remote.body
        }
      }
    ],
    { name: 'picked' }
  )

  const folder = join(ctx.profile.root, 'saves', name)
  assertInsideProfile(folder, ctx.profile.root)
  mkdirSync(folder, { recursive: true })
  const syncArgv = (timestamp: string, flag: string): string[] => [
    'save-sync',
    folder,
    saves,
    '--os',
    os,
    '--ts',
    timestamp,
    '--name',
    name,
    flag
  ]
  const download = await lifecycleRun(
    ctx,
    'save-sync-download',
    syncArgv('0', '--skip-upload'),
    {
      timeoutMs: STEP_TIMEOUT_MS
    }
  )
  const downloadOut = joinPipe(download.run.chunks, 'stdout').trim()
  if (
    download.run.exit.code !== 0 ||
    !/^[0-9]+(\.[0-9]+)?$/.test(downloadOut)
  ) {
    throw refusal(
      ctx,
      'save-sync-download: no sync timestamp came back',
      download.run
    )
  }
  // The upload re-sends the newest downloaded file, or one 16-byte marker if the cloud was empty.
  const files = listFiles(folder)
  const newest = files
    .map((file) => ({ file, at: statSync(join(folder, file.path)).mtimeMs }))
    .sort((a, b) => b.at - a.at)[0]
  if (newest === undefined) {
    writeFileSync(
      join(folder, 'gamelib-capture-marker.bin'),
      Buffer.alloc(16, 7)
    )
  } else {
    const now = new Date()
    utimesSync(join(folder, newest.file.path), now, now)
  }
  const upload = await lifecycleRun(
    ctx,
    'save-sync-upload',
    syncArgv(downloadOut, '--skip-download'),
    {
      timeoutMs: STEP_TIMEOUT_MS
    }
  )
  if (upload.run.exit.code !== 0) {
    throw refusal(
      ctx,
      'save-sync-upload: the upload did not succeed',
      upload.run
    )
  }
  writeLifecycleCase(ctx, 'save-sync-download', download.argv, download.run, {
    savesTitle: saves
  })
  writeLifecycleCase(ctx, 'save-sync-upload', upload.argv, upload.run, {
    savesTitle: saves,
    uploadedMarker: newest === undefined
  })
  return ['save-sync-download', 'save-sync-upload']
}

interface LifecycleReport {
  details: string[]
  results: string[]
  failed: boolean
}

/** One lifecycle step; returns the cases it wrote. */
async function runStep(
  step: LifecycleStep,
  ctx: LifecycleCtx,
  choice: Choice
): Promise<string[]> {
  switch (step) {
    case 'info':
      return stepInfo(ctx, choice)
    case 'builds':
      return stepBuilds(ctx, choice)
    case 'install':
      return stepInstall(ctx, choice)
    case 'update':
      return stepUpdate(ctx, choice)
    case 'repair':
      return stepRepair(ctx, choice)
    case 'launch':
      return stepLaunch(ctx, choice)
    case 'uninstall':
      return stepUninstall(ctx, choice)
    case 'interrupted':
      return stepInterrupted(ctx, choice)
    case 'save-sync':
      return stepSaveSync(ctx, choice)
  }
}

/**
 * `--lifecycle`: every step of `options.steps`, in one fresh profile. The profile is disposed in a `finally`, and
 * nothing of it may still run when it is.
 */
async function runLifecycle(
  session: Session,
  options: LifecycleOptions
): Promise<LifecycleReport> {
  const report: LifecycleReport = { details: [], results: [], failed: false }
  await ensureCarried(session)
  const carried = session.carriedAuth
  if (carried === undefined) throw new Error('no carried credentials')

  const profile = createFakeHomeProfile({ prefix: 'gamelib-gog-capture-' })
  const name = basename(profile.root)
  try {
    const storeDir = join(
      profile.root,
      'Library',
      'Application Support',
      'gamelib',
      'gog_store'
    )
    mkdirSync(storeDir, { recursive: true })
    const gogdlConfig = join(profile.root, 'gogdlConfig')
    const installs = join(profile.root, 'installs')
    const support = join(gogdlConfig, 'heroic_gogdl', 'gog-support')
    for (const dir of [gogdlConfig, installs, support]) {
      assertInsideProfile(dir, profile.root)
      mkdirSync(dir, { recursive: true })
    }
    const authCopy = join(storeDir, 'auth.json')
    writeFileSync(authCopy, carried)
    const ctx: LifecycleCtx = {
      profile,
      session,
      options,
      authCopy,
      gogdlConfig,
      support,
      installs,
      env: {
        ...profile.childEnv({ PATH: process.env.PATH ?? '' }),
        GOGDL_CONFIG_PATH: gogdlConfig,
        LANG: 'en_US.UTF-8'
      },
      state: {}
    }

    try {
      const choice = await chooseTitle(ctx)
      const info =
        choice.info.size?.[LANGUAGE] ?? Object.values(choice.info.size ?? {})[0]
      const free = statfsSync(profile.root)
      if (free.bavail * free.bsize < 3 * (info?.disk_size ?? 0)) {
        throw new Refusal(
          'owed: disk (less than three times the title size is free)'
        )
      }
      writeCaptureTitle(choice, ctx)
      report.details.push(
        `capture title: platform ${choice.platform}, disk ${info?.disk_size ?? 0} bytes, download ${info?.download_size ?? 0} bytes`
      )

      for (const step of options.steps) {
        const ids = await runStep(step, ctx, choice)
        for (const id of ids) {
          report.details.push(`case ${id}`)
          report.results.push(`captured ${id}`)
        }
      }
    } catch (error) {
      report.failed = true
      report.results.push(refusalText(error))
      if (error instanceof Refusal) {
        for (const line of error.lines) report.details.push(`  | ${line}`)
      }
    }
    await assertNoProcessesLeft(profile.root, 'lifecycle')
  } catch (error) {
    report.failed = true
    report.results.push(refusalText(error))
  } finally {
    profile.dispose()
    report.details.push(`disposed scratch profile ${name}`)
    if (existsSync(profile.root)) {
      report.failed = true
      report.results.push(`scratch profile ${name} was not removed`)
    }
  }
  return report
}

const refusalText = (error: unknown): string =>
  `refused: ${error instanceof Error ? error.message : 'unknown error'}`

async function main(argv: string[]): Promise<number> {
  if (process.platform !== 'darwin') {
    console.error('capture:gog runs on macOS only.')
    return 2
  }
  const session = readSession()
  if (argv.includes('--list')) {
    for (const def of buildCases(session)) console.log(def.id)
    console.log('library-refresh')
    return 0
  }

  // Result lines are printed after the real-store line, so the last line is the one the operator reports.
  const results: string[] = []
  const details: string[] = []
  let failed = false
  const before = storeMtimes()

  const runCase = async (def: CaseDef): Promise<void> => {
    try {
      if (def.needsNetworkDown === true && !(await networkIsDown())) {
        results.push('network is up; nothing was captured')
        failed = true
        return
      }
      if (def.auth === 'carried') await ensureCarried(session)
      const run = await captureCase(def, session)
      details.push(
        `case ${def.id}: source real, exit ${run.exit.code ?? run.exit.signal ?? 'unknown'}`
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
  const runLibrary = async (): Promise<void> => {
    try {
      if (session.carriedAuth === undefined) await ensureCarried(session)
      await captureLibraryRefresh(session)
      results.push('captured library-refresh')
    } catch (error) {
      failed = true
      results.push(refusalText(error))
    }
  }

  const caseFlag = argv.indexOf('--case')
  if (argv.includes('--read-only')) {
    for (const def of buildCases(session).filter((c) => c.inReadOnly)) {
      await runCase(def)
    }
    await runLibrary()
  } else if (argv.includes('--lifecycle')) {
    const parsed = parseLifecycleArgs(argv)
    if ('error' in parsed) {
      console.error(parsed.error)
      return 2
    }
    const report = await runLifecycle(session, parsed)
    details.push(...report.details)
    results.push(...report.results)
    if (report.failed) failed = true
  } else if (argv.includes('--synthetic-network-down')) {
    try {
      writeSyntheticNetworkDown(session)
      results.push('captured auth-network-down (synthetic)')
    } catch (error) {
      failed = true
      results.push(refusalText(error))
    }
  } else if (argv.includes('--check-real-token')) {
    try {
      results.push(await checkRealToken(session))
    } catch (error) {
      failed = true
      results.push(refusalText(error))
    }
  } else if (caseFlag >= 0 && argv[caseFlag + 1] === 'library-refresh') {
    await runLibrary()
  } else if (caseFlag >= 0 && argv[caseFlag + 1] !== undefined) {
    const def = buildCases(session).find((c) => c.id === argv[caseFlag + 1])
    if (def === undefined) {
      console.error('No such case; see --list.')
      return 2
    }
    await runCase(def)
  } else {
    console.error(
      'Usage: pnpm capture:gog -- --list | --case <id> | --read-only | --synthetic-network-down | --check-real-token | --lifecycle --title <id> [--backup-title <id>] [--saves-title <id>|none] [--launch] [--steps <a,b>]'
    )
    return 2
  }

  const after = storeMtimes()
  const unchanged = JSON.stringify(before) === JSON.stringify(after)
  for (const line of details) console.log(line)
  console.log(`real store mtimes unchanged: ${unchanged ? 'yes' : 'NO'}`)
  for (const line of results) console.log(line)
  return failed || !unchanged ? 1 : 0
}

if (require.main === module && !process.env.JEST_WORKER_ID) {
  main(process.argv.slice(2)).then(
    (code) => process.exit(code),
    (error: unknown) => {
      console.error(
        `capture:gog failed: ${error instanceof Error ? error.message : 'unknown error'}`
      )
      process.exit(1)
    }
  )
}

/**
 * 92-05 (D-05, D-15, D-18): capture real transcripts of the bundled gogdl for the Rust port's replay tests,
 * redact them in memory, and write them as fixtures of the `gamelib-gog` crate.
 *
 *   pnpm capture:gog -- --list                  the case ids
 *   pnpm capture:gog -- --case <id>             one case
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
 * Raw output exists only in memory: it passes `redactChunks` and the per-regex match-count check before a case is
 * written, and every byte about to be written is scanned for the in-memory literals, then the whole tree is
 * scanned again after the write (T-92-17). Output names labels only, never a value.
 *
 * Cases record the Node `data` events of stdout and stderr in arrival order (`chunks.json`
 * `{ pipe, text, delayMs }`), never a shell redirect: a parser accumulates across chunk boundaries.
 *
 * Guarded `require.main === module && !process.env.JEST_WORKER_ID`: importing this module never runs it.
 * macOS only (the operator's signed-in profile and the bundled darwin binary).
 */
import { spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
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
import { homedir, userInfo } from 'node:os'
import { join, relative } from 'node:path'

import { createFakeHomeProfile } from '../src/backend/testUtils/fakeHomeProfile'
import {
  chunkMatchCounts,
  joinPipe,
  leftoverLiterals,
  matchCountDifferences,
  redactArgv,
  redactChunks,
  type Chunk,
  type RedactLiterals,
  type RedactRoots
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
const REAL_STORE = join(
  homedir(),
  'Library',
  'Application Support',
  'gamelib',
  'gog_store'
)
const CASE_TIMEOUT_MS = 180_000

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

interface CaseDef {
  /** The id the operator types after `--case`, and the directory under `transcripts/`. */
  id: string
  /** The arguments after `--auth-config-path <copy>`. */
  argv: string[]
}

const CASES: CaseDef[] = [{ id: 'version', argv: ['--version'] }]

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
  /** Token and session values of the real `auth.json`; in memory only, checked for as a last gate. */
  secrets: string[]
}

/** What identifies the operator's account, read from the real store; never printed or committed. */
function readSession(): Session {
  const secrets: string[] = []
  const emails: string[] = []
  const literals: RedactLiterals = { emails }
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
    const auth =
      readRealJson<Record<string, Record<string, unknown>>>('auth.json')
    for (const entry of Object.values(auth)) {
      for (const key of ['access_token', 'refresh_token', 'session_id']) {
        const value = entry[key]
        if (typeof value === 'string' && value.length >= 8) secrets.push(value)
      }
      const user = entry.user_id
      if (typeof user === 'string' && literals.userId === undefined)
        literals.userId = user
    }
  }
  return { literals, secrets }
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

/** Run gogdl with stdin closed, recording each `data` event with the delay since the previous one. */
function runRecorded(
  argv: string[],
  env: NodeJS.ProcessEnv,
  cwd: string
): Promise<Recorded> {
  return new Promise((resolve, reject) => {
    const chunks: Chunk[] = []
    let last = Date.now()
    const child = spawn(gogdlBin(), argv, {
      env,
      cwd,
      stdio: ['ignore', 'pipe', 'pipe']
    })
    const timer = setTimeout(() => child.kill('SIGKILL'), CASE_TIMEOUT_MS)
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
      clearTimeout(timer)
      reject(error)
    })
    child.on('close', (code, signal) => {
      clearTimeout(timer)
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

interface FinishArgs {
  id: string
  argv: string[]
  run: Recorded
  session: Session
  /** The scratch profile the run lived in, replaced by `<SCRATCH>`. */
  profileRoot: string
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

/**
 * Redact one recorded run, refuse it on a parser match-count change or a surviving literal, and write it.
 * Throws, naming labels only, when a check refuses it.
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
  const meta = {
    gogdlVersion: gogdlVersion(),
    capturedOn: `macos-${process.arch}`,
    capturedDate: nowDate(),
    source: 'real',
    owedLive: false,
    argv,
    env: { LANG: 'en_US.UTF-8', GOGDL_CONFIG_PATH: '<SCRATCH>/gogdlConfig' },
    redaction: { version: 1, replaced: argvCounts },
    parserMatchCounts: chunkMatchCounts(redacted.chunks),
    exit: run.exit,
    ...a.extraMeta
  }

  // The final gate: every byte about to be written, scanned for the in-memory literals and secrets.
  const bytes = [
    joinPipe(redacted.chunks, 'stdout'),
    joinPipe(redacted.chunks, 'stderr'),
    JSON.stringify(meta)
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
  writeLeakHashes(session.literals)
  rescanTree(session, roots)
}

/** Run one case against a fresh profile and write it. Throws, naming labels only, when a check refuses it. */
async function captureCase(def: CaseDef, session: Session): Promise<void> {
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
    cpSync(realStorePath('auth.json'), authCopy)
    const gogdlConfig = join(profile.root, 'gogdlConfig')
    mkdirSync(gogdlConfig, { recursive: true })

    const argv = ['--auth-config-path', authCopy, ...def.argv]
    const env = {
      ...profile.childEnv({ PATH: process.env.PATH ?? '' }),
      GOGDL_CONFIG_PATH: gogdlConfig,
      LANG: 'en_US.UTF-8'
    }
    const run = await runRecorded(argv, env, profile.root)

    if (def.id === 'version') {
      const printed = joinPipe(run.chunks, 'stdout').trim()
      if (printed !== gogdlVersion() || run.exit.code !== 0) {
        throw new Error(
          `${def.id}: the bundled gogdl does not print the version .release_tags names. Nothing was written.`
        )
      }
    }

    finishCase({
      id: def.id,
      argv,
      run,
      session,
      profileRoot: profile.root
    })
  } finally {
    profile.dispose()
  }
}

async function main(argv: string[]): Promise<number> {
  if (process.platform !== 'darwin') {
    console.error('capture:gog runs on macOS only.')
    return 2
  }
  if (argv.includes('--list')) {
    for (const def of CASES) console.log(def.id)
    return 0
  }
  const caseFlag = argv.indexOf('--case')
  const wanted =
    caseFlag >= 0 && argv[caseFlag + 1] !== undefined
      ? CASES.filter((def) => def.id === argv[caseFlag + 1])
      : []
  if (wanted.length === 0) {
    console.error('Usage: pnpm capture:gog -- --list | --case <id>')
    return 2
  }
  const before = storeMtimes()
  const session = readSession()
  let failed = false
  for (const def of wanted) {
    try {
      await captureCase(def, session)
      console.log(`captured ${def.id}`)
    } catch (error) {
      failed = true
      console.error(
        `refused: ${error instanceof Error ? error.message : 'unknown error'}`
      )
    }
  }
  const after = storeMtimes()
  const unchanged = JSON.stringify(before) === JSON.stringify(after)
  console.log(`real store mtimes unchanged: ${unchanged ? 'yes' : 'NO'}`)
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

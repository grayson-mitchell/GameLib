/**
 * 91-03 (D-01, D-02, D-03, D-04, D-18): capture real transcripts of the bundled legendary 0.21.0 for the
 * Rust port's oracle and parser tests, redact them in memory, and write them as fixtures of the
 * `gamelib-legendary` crate.
 *
 *   pnpm capture:legendary -- --list                 the case ids
 *   pnpm capture:legendary -- --case <id>            one case (`network-down` replaces the synthetic
 *                                                    `list-network-down`, run with the network off)
 *   pnpm capture:legendary -- --read-only            every read-only and failure case, then the capture
 *                                                    title (CAPTURE_TITLE.json)
 *
 * THE REAL-PROFILE ARM (D-01, D-18, the two-profile rule in CLAUDE.md). This tool is the one named, justified
 * place where a defect or a transcript can only come from a POPULATED profile: legendary's output for a
 * signed-in account is what the parsers must match, and an empty profile cannot produce it. So each run
 *   1. makes a fresh `createFakeHomeProfile()` (all eight home/config/state variables inside it),
 *   2. copies the operator's real `~/Library/Application Support/gamelib/legendaryConfig/legendary` into that
 *      profile ONCE, skipping `tmp/`, with `fs.cpSync`: the real directory is only ever read,
 *   3. runs the bundled legendary with `LEGENDARY_CONFIG_PATH` set to the COPY and `LANG=en_US.UTF-8`, so a
 *      token refresh lands in the copy, and
 *   4. disposes the profile (copy included) in a `finally`.
 * Nothing in this file writes, moves or locks anything under the real directory. Raw output exists only in
 * memory: it passes `redactChunks` and the per-regex match-count check before a case is written, and every
 * byte about to be written is scanned for the in-memory literals (T-91-06..T-91-09). A refreshed token is
 * carried forward in memory between this invocation's cases (a refresh may invalidate the one the real
 * config still holds); it is never written either.
 *
 * Cases record the Node `data` events of stdout and stderr in arrival order (`chunks.json`
 * `{ pipe, text, delayMs }`), never a shell redirect, with stdin closed: 91-RESEARCH Pitfall 1, because the
 * parsers accumulate across chunk boundaries.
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
  writeFileSync
} from 'node:fs'
import { homedir, userInfo } from 'node:os'
import { join } from 'node:path'

import { createFakeHomeProfile } from '../src/backend/testUtils/fakeHomeProfile'
import {
  MARKER_NETWORK_FAILURE,
  chunkMatchCounts,
  joinPipe,
  leftoverLiterals,
  matchCountDifferences,
  redactChunks,
  redactText,
  type Chunk,
  type RedactLiterals,
  type RedactRoots,
  type ReplaceCounts
} from './legendaryRedact'

// process.cwd(), NOT __dirname: this script is bundled by esbuild into a private tmpdir by meta/runTs.cjs,
// so __dirname lies outside the repo. `pnpm` runs package scripts from the repo root.
const REPO_ROOT = process.cwd()
const FIXTURES = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-legendary',
  'tests',
  'fixtures'
)
const TRANSCRIPTS = join(FIXTURES, 'transcripts')
const REAL_CONFIG = join(
  homedir(),
  'Library',
  'Application Support',
  'gamelib',
  'legendaryConfig',
  'legendary'
)
const CASE_TIMEOUT_MS = 180_000
const MIB = 1024 ** 2
const GIB = 1024 ** 3

type ConfigMode = 'copy' | 'empty' | 'corrupt-token' | 'throwaway'

interface CaseDef {
  /** The id the operator types after `--case`. */
  id: string
  /** The directory under `transcripts/`; defaults to `id`. */
  dir?: string
  argv: string[]
  config: ConfigMode
  /** Part of `--read-only`. A case that is not (the live network-down one) is run only by name. */
  inReadOnly: boolean
  /** The run must contain this text, or the capture is refused (the network really was down). */
  mustContain?: string
}

const STATIC_CASES: CaseDef[] = [
  {
    id: 'status-offline-json',
    argv: ['status', '--offline', '--json'],
    config: 'copy',
    inReadOnly: true
  },
  {
    id: 'status-json',
    argv: ['status', '--json'],
    config: 'copy',
    inReadOnly: true
  },
  {
    id: 'list-third-party',
    argv: ['list', '--third-party'],
    config: 'copy',
    inReadOnly: true
  },
  {
    id: 'info-json-unknown-app',
    argv: ['info', 'gamelibunknownapp', '--json', '--platform', 'Windows'],
    config: 'copy',
    inReadOnly: true
  },
  {
    id: 'launch-dry-run-not-installed',
    argv: ['launch', 'gamelibunknownapp', '--dry-run'],
    config: 'copy',
    inReadOnly: true
  },
  {
    id: 'eos-overlay-info',
    argv: ['eos-overlay', 'info'],
    config: 'copy',
    inReadOnly: true
  },
  // The Pitfall 3 traceback: a `list` with no credentials at all.
  {
    id: 'list-empty-config',
    argv: ['list'],
    config: 'empty',
    inReadOnly: true
  },
  {
    id: 'status-json-expired-token',
    argv: ['status', '--json'],
    config: 'corrupt-token',
    inReadOnly: true
  },
  {
    id: 'list-third-party-expired-token',
    argv: ['list', '--third-party'],
    config: 'corrupt-token',
    inReadOnly: true
  },
  // Local-only effects, on a throwaway copy.
  {
    id: 'auth-delete',
    argv: ['auth', '--delete'],
    config: 'throwaway',
    inReadOnly: true
  },
  { id: 'cleanup', argv: ['cleanup'], config: 'throwaway', inReadOnly: true },
  // D-04, 91-HUMAN-UAT item 5: the operator runs this with the network off; it replaces the synthetic case.
  {
    id: 'network-down',
    dir: 'list-network-down',
    argv: ['list', '--third-party'],
    config: 'copy',
    inReadOnly: false,
    mustContain: MARKER_NETWORK_FAILURE
  }
]

interface Candidate {
  appName: string
  title: string
  platform: 'Mac' | 'Windows'
}

const nowDate = (): string => new Date().toISOString().slice(0, 10)

const sha256 = (text: string): string =>
  createHash('sha256').update(text).digest('hex')

function readJson<T>(path: string): T {
  return JSON.parse(readFileSync(path, 'utf8')) as T
}

function legendaryBin(): string {
  const arch = process.arch === 'arm64' ? 'arm64' : 'x64'
  return join(
    REPO_ROOT,
    'public',
    'bin',
    arch,
    'darwin',
    'legendary',
    'legendary'
  )
}

function legendaryVersion(): string {
  const tags = readJson<Record<string, string>>(
    join(REPO_ROOT, 'public', 'bin', '.release_tags')
  )
  const version = tags.legendary
  if (version === undefined) throw new Error('.release_tags names no legendary')
  return version
}

/** What identifies the operator's account, read from the real user.json; never printed or committed. */
function readLiterals(): { literals: RedactLiterals; hasUser: boolean } {
  const path = join(REAL_CONFIG, 'user.json')
  if (!existsSync(path)) return { literals: { emails: [] }, hasUser: false }
  const user = readJson<Record<string, unknown>>(path)
  const emails = Object.values(user).filter(
    (value): value is string => typeof value === 'string' && value.includes('@')
  )
  return {
    hasUser: true,
    literals: {
      accountId:
        typeof user.account_id === 'string' ? user.account_id : undefined,
      displayName:
        typeof user.displayName === 'string' ? user.displayName : undefined,
      emails
    }
  }
}

/** The owned base games a capture title can come from, by the same skips as `library.ts` `loadFile`. */
function candidateTitles(): Candidate[] {
  const dir = join(REAL_CONFIG, 'metadata')
  if (!existsSync(dir)) return []
  const installed = existsSync(join(REAL_CONFIG, 'installed.json'))
    ? Object.keys(
        readJson<Record<string, unknown>>(join(REAL_CONFIG, 'installed.json'))
      )
    : []
  const out: Candidate[] = []
  for (const file of readdirSync(dir).sort()) {
    if (!file.endsWith('.json')) continue
    let data: {
      app_name?: string
      app_title?: string
      metadata?: {
        namespace?: string
        categories?: { path: string }[]
        mainGameItem?: unknown
        releaseInfo?: { platform?: string[] }[]
        customAttributes?: Record<string, { value?: string } | undefined>
      }
    }
    try {
      data = readJson(join(dir, file))
    } catch {
      continue
    }
    const meta = data.metadata
    const appName = data.app_name
    if (meta === undefined || typeof appName !== 'string') continue
    const categories = (meta.categories ?? []).map((c) => c.path)
    const isUe =
      meta.namespace === 'ue' ||
      categories.some((c) =>
        ['assets', 'asset-format', 'plugins', 'projects'].includes(c)
      )
    const platforms = (meta.releaseInfo ?? []).flatMap((r) => r.platform ?? [])
    const thirdParty =
      meta.customAttributes?.ThirdPartyManagedApp?.value ??
      meta.customAttributes?.ThirdPartyManagedProvider?.value
    if (
      isUe ||
      categories.includes('mods') ||
      meta.mainGameItem !== undefined ||
      thirdParty ||
      installed.includes(appName)
    )
      continue
    const platform = platforms.includes('Mac')
      ? 'Mac'
      : platforms.includes('Windows')
        ? 'Windows'
        : undefined
    if (platform === undefined) continue
    out.push({ appName, title: data.app_title ?? appName, platform })
  }
  return out.slice(0, 8)
}

function buildCases(): CaseDef[] {
  const info = candidateTitles().map(
    (c): CaseDef => ({
      id: `info-json-${c.appName}`,
      argv: ['info', c.appName, '--json', '--platform', c.platform],
      config: 'copy',
      inReadOnly: true
    })
  )
  const at = STATIC_CASES.findIndex((c) => c.id === 'info-json-unknown-app')
  return [...STATIC_CASES.slice(0, at), ...info, ...STATIC_CASES.slice(at)]
}

interface Recorded {
  chunks: Chunk[]
  exit: { code: number | null; signal: string | null }
}

/** Run legendary with stdin closed, recording each `data` event with the delay since the previous one. */
function runRecorded(
  argv: string[],
  env: NodeJS.ProcessEnv,
  cwd: string
): Promise<Recorded> {
  return new Promise((resolve, reject) => {
    const chunks: Chunk[] = []
    let last = Date.now()
    const child = spawn(legendaryBin(), argv, {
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

interface CaseOutcome {
  id: string
  dir: string
  source: 'real' | 'synthetic'
  exit: Recorded['exit']
  /** Parsed `info --json` stdout of this run, kept in memory for the title pick only. */
  stdout: string
  appName?: string
  platform?: string
}

interface Session {
  literals: RedactLiterals
  hasUser: boolean
  /** The user.json a refresh left in a previous case's copy; in memory only. */
  carriedUser?: string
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

/** Run one case against a fresh profile and write it. Throws, naming labels only, when a check refuses it. */
async function captureCase(
  def: CaseDef,
  session: Session
): Promise<CaseOutcome> {
  const profile = createFakeHomeProfile({
    prefix: 'gamelib-legendary-capture-'
  })
  try {
    const cfg = join(profile.root, 'legendary-config')
    // Synthetic fallback (D-32a): with no signed-in config, an account-dependent case is recorded from the
    // empty-config run and labelled, not skipped.
    const needsAccount = def.config !== 'empty'
    const synthetic = needsAccount && !session.hasUser
    const mode: ConfigMode = synthetic ? 'empty' : def.config

    if (mode === 'empty') {
      mkdirSync(cfg, { recursive: true })
    } else {
      cpSync(REAL_CONFIG, cfg, {
        recursive: true,
        filter: (src) =>
          !/[\\/]tmp([\\/]|$)/.test(src.slice(REAL_CONFIG.length))
      })
      const userPath = join(cfg, 'user.json')
      if (mode === 'copy' && session.carriedUser !== undefined) {
        writeFileSync(userPath, session.carriedUser)
      }
      if (mode === 'corrupt-token') {
        const user = readJson<Record<string, unknown>>(userPath)
        user.access_token = 'gamelib-capture-invalid-token'
        user.refresh_token = 'gamelib-capture-invalid-token'
        writeFileSync(userPath, JSON.stringify(user))
      }
    }
    const userBefore =
      mode === 'copy' ? readFileSync(join(cfg, 'user.json'), 'utf8') : undefined

    const env = {
      ...profile.childEnv({ PATH: process.env.PATH ?? '' }),
      LEGENDARY_CONFIG_PATH: cfg,
      LANG: 'en_US.UTF-8'
    }
    const run = await runRecorded(def.argv, env, profile.root)

    if (userBefore !== undefined && existsSync(join(cfg, 'user.json'))) {
      const after = readFileSync(join(cfg, 'user.json'), 'utf8')
      if (after !== userBefore) session.carriedUser = after
    }

    const rawText = run.chunks.map((c) => c.text).join('')
    if (def.mustContain !== undefined && !rawText.includes(def.mustContain)) {
      throw new Error(
        `${def.id}: the run did not print the expected failure line; the network appears to be on. Nothing was written.`
      )
    }

    const roots: RedactRoots = {
      home: [homedir()],
      userName: userInfo().username,
      scratch: [...new Set([profile.root, realpathSync(profile.root)])],
      repo: [...new Set([REPO_ROOT, realpathSync(REPO_ROOT)])]
    }
    const redacted = redactChunks(run.chunks, session.literals, roots)

    const rawCounts = chunkMatchCounts(run.chunks)
    const redactedCounts = chunkMatchCounts(redacted.chunks)
    const differing = matchCountDifferences(rawCounts, redactedCounts)
    if (differing.length > 0) {
      throw new Error(
        `${def.id}: redaction changed the parser match counts for ${differing.join(', ')}. Nothing was written.`
      )
    }

    const replaced: ReplaceCounts = redacted.replaced
    const argvCounts: ReplaceCounts = { ...replaced }
    const argv = def.argv.map((arg) =>
      redactText(arg, session.literals, roots, argvCounts)
    )
    const meta = {
      legendaryVersion: legendaryVersion(),
      capturedOn: `macos-${process.arch}`,
      capturedDate: nowDate(),
      source: synthetic ? 'synthetic' : 'real',
      owedLive: synthetic,
      argv,
      env: { LANG: 'en_US.UTF-8' },
      redaction: { version: 1, replaced: argvCounts },
      parserMatchCounts: redactedCounts,
      exit: run.exit
    }

    // The final gate: every byte about to be written, scanned for the in-memory literals.
    const bytes = [
      joinPipe(redacted.chunks, 'stdout'),
      joinPipe(redacted.chunks, 'stderr'),
      JSON.stringify(meta)
    ].join('\n')
    const left = leftoverLiterals(bytes, session.literals, roots)
    if (left.length > 0) {
      throw new Error(
        `${def.id}: the redacted text still holds ${left.join(', ')}. Nothing was written.`
      )
    }

    const dir = def.dir ?? def.id
    writeCase(dir, redacted.chunks, meta)
    return {
      id: def.id,
      dir,
      source: synthetic ? 'synthetic' : 'real',
      exit: run.exit,
      stdout: joinPipe(run.chunks, 'stdout'),
      appName: def.argv[0] === 'info' ? def.argv[1] : undefined,
      platform:
        def.argv[0] === 'info' ? def.argv[def.argv.length - 1] : undefined
    }
  } finally {
    profile.dispose()
  }
}

/**
 * D-04: the network-down case is synthetic until the live capture replaces it. It is built from the line
 * shapes the real captures show: the first line of a real expired-token run, then the network failure line.
 */
function writeSyntheticNetworkDown(
  template: readonly Chunk[] | undefined
): void {
  const head =
    template?.find((c) => c.pipe === 'stderr')?.text.split('\n')[0] ??
    '[cli] INFO: Logging in...'
  const text = `${head}\n[Core] ERROR: ${MARKER_NETWORK_FAILURE}: ConnectionError('network is unreachable'). Please try again later.\n`
  const chunks: Chunk[] = [{ pipe: 'stderr', text, delayMs: 0 }]
  writeCase('list-network-down', chunks, {
    legendaryVersion: legendaryVersion(),
    capturedOn: `macos-${process.arch}`,
    capturedDate: nowDate(),
    source: 'synthetic',
    owedLive: true,
    argv: ['list', '--third-party'],
    env: { LANG: 'en_US.UTF-8' },
    redaction: { version: 1, replaced: {} },
    parserMatchCounts: chunkMatchCounts(chunks),
    exit: { code: 1, signal: null },
    note: 'built from the real line shapes; replaced by `pnpm capture:legendary -- --case network-down` (91-HUMAN-UAT item 5)'
  })
}

/** D-02: the owned base game with the smallest download at or under 1 GiB, a Mac build preferred. */
function pickTitle(outcomes: readonly CaseOutcome[]): void {
  const sized: { appName: string; platform: string; bytes: number }[] = []
  for (const o of outcomes) {
    if (o.appName === undefined || o.platform === undefined) continue
    try {
      const info = JSON.parse(o.stdout) as {
        manifest?: { download_size?: number }
      }
      const bytes = info.manifest?.download_size
      if (typeof bytes === 'number' && bytes >= MIB && bytes <= GIB)
        sized.push({ appName: o.appName, platform: o.platform, bytes })
    } catch {
      // not JSON (the app has no build for that platform): not a candidate
    }
  }
  const mac = sized.filter((s) => s.platform === 'Mac')
  const pool = mac.length > 0 ? mac : sized
  const best = [...pool].sort((a, b) => a.bytes - b.bytes)[0]
  if (best === undefined) {
    console.error(
      'No owned base game with a download of at most 1 GiB was found; CAPTURE_TITLE.json was not written.'
    )
    return
  }
  writeFileSync(
    join(TRANSCRIPTS, 'CAPTURE_TITLE.json'),
    `${JSON.stringify(
      {
        appName: best.appName,
        platform: best.platform,
        downloadSizeBytes: best.bytes,
        rule: 'owned base game (not DLC, third-party managed or a UE asset, not installed) with the smallest manifest.download_size between 1 MiB (a smaller one is a content shell, not a game: the first run chose a 1130-byte one) and 1 GiB from up to eight candidates; a Mac build preferred when one is under the cap',
        chosenAt: nowDate()
      },
      null,
      2
    )}\n`
  )
  console.log(
    `capture title: ${best.appName} (${best.platform}, ${best.bytes} bytes)`
  )
}

/** The hash the leak test compares every 32-hex token against; the id itself is never written. */
function writeLeakHashes(literals: RedactLiterals): void {
  if (literals.accountId === undefined) return
  writeFileSync(
    join(FIXTURES, 'leak-hashes.json'),
    `${JSON.stringify({ accountIdSha256: sha256(literals.accountId.toLowerCase()) }, null, 2)}\n`
  )
}

async function main(argv: string[]): Promise<number> {
  if (process.platform !== 'darwin') {
    console.error('capture:legendary runs on macOS only.')
    return 2
  }
  if (!existsSync(legendaryBin())) {
    console.error(`The bundled legendary is missing: ${legendaryBin()}`)
    return 2
  }
  const cases = buildCases()
  if (argv.includes('--list')) {
    for (const c of cases) console.log(c.id)
    return 0
  }
  const caseFlag = argv.indexOf('--case')
  const wanted =
    caseFlag >= 0
      ? cases.filter((c) => c.id === argv[caseFlag + 1])
      : argv.includes('--read-only')
        ? cases.filter((c) => c.inReadOnly)
        : []
  if (wanted.length === 0) {
    console.error(
      'Usage: pnpm capture:legendary -- --list | --case <id> | --read-only'
    )
    return 2
  }

  const { literals, hasUser } = readLiterals()
  if (!hasUser) {
    console.error(
      'No signed-in legendary config: account-dependent cases are written synthetic with owedLive true.'
    )
  }
  const session: Session = { literals, hasUser }
  mkdirSync(FIXTURES, { recursive: true })
  writeLeakHashes(literals)

  const outcomes: CaseOutcome[] = []
  let failed = 0
  for (const def of wanted) {
    try {
      const outcome = await captureCase(def, session)
      outcomes.push(outcome)
      console.log(
        `captured ${outcome.dir} (${outcome.source}, exit ${String(outcome.exit.code ?? outcome.exit.signal)})`
      )
    } catch (error) {
      failed += 1
      console.error(error instanceof Error ? error.message : 'capture failed')
    }
  }
  if (argv.includes('--read-only')) {
    const expired = join(
      TRANSCRIPTS,
      'list-third-party-expired-token',
      'chunks.json'
    )
    const template = existsSync(expired)
      ? readJson<Chunk[]>(expired)
      : undefined
    if (!existsSync(join(TRANSCRIPTS, 'list-network-down', 'meta.json'))) {
      writeSyntheticNetworkDown(template)
    }
    pickTitle(outcomes)
  }
  return failed === 0 ? 0 : 1
}

if (require.main === module && !process.env.JEST_WORKER_ID) {
  main(process.argv.slice(2)).then(
    (code) => process.exit(code),
    (error: unknown) => {
      console.error(error instanceof Error ? error.message : 'capture failed')
      process.exit(1)
    }
  )
}

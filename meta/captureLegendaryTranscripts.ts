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
 *   pnpm capture:legendary -- --synthetic            rebuild the labelled synthetic cases from the real ones
 *   pnpm capture:legendary -- --lifecycle            91-04: install, info, dry-run, repair, update, move,
 *                                                    uninstall, import, sync-saves, an aborted install and the
 *                                                    EOS size probe of the capture title, in one scratch profile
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
  renameSync,
  statfsSync,
  writeFileSync
} from 'node:fs'
import { homedir, userInfo } from 'node:os'
import { basename, join } from 'node:path'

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

interface RunOptions {
  timeoutMs?: number
  /**
   * Kill the run (SIGTERM, SIGKILL after 10 s) the first time this is true of everything printed so far.
   * This is what the TypeScript observers do through `aborts.call` (the EOS size probe) or what an operator
   * does to an install in progress (`install-aborted`).
   */
  killWhen?: (printed: string) => boolean
  /**
   * Stop recording at the chunk that tripped `killWhen`. The TypeScript observer aborts at its first match,
   * so what arrives after it (a prompt, a shutdown warning) is a timing artefact of the kill, not output.
   */
  stopAtKill?: boolean
}

/** Run legendary with stdin closed, recording each `data` event with the delay since the previous one. */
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
    let killed = false
    let hardKill: NodeJS.Timeout | undefined
    const child = spawn(legendaryBin(), argv, {
      env,
      cwd,
      stdio: ['ignore', 'pipe', 'pipe']
    })
    const timer = setTimeout(
      () => child.kill('SIGKILL'),
      options.timeoutMs ?? CASE_TIMEOUT_MS
    )
    const record = (pipe: Chunk['pipe']) => (text: string) => {
      if (killed && options.stopAtKill === true) return
      const at = Date.now()
      chunks.push({ pipe, text, delayMs: at - last })
      last = at
      printed += text
      if (!killed && options.killWhen?.(printed) === true) {
        killed = true
        child.kill('SIGTERM')
        hardKill = setTimeout(() => child.kill('SIGKILL'), 10_000)
      }
    }
    child.stdout.setEncoding('utf8')
    child.stderr.setEncoding('utf8')
    child.stdout.on('data', record('stdout'))
    child.stderr.on('data', record('stderr'))
    child.on('error', (error) => {
      clearTimeout(timer)
      clearTimeout(hardKill)
      reject(error)
    })
    child.on('close', (code, signal) => {
      clearTimeout(timer)
      clearTimeout(hardKill)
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
  /** Everything the run printed, unredacted; in memory only, never written. */
  raw: string
  /** The redacted chunks that were written. */
  chunks: Chunk[]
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

interface FinishArgs {
  id: string
  dir: string
  argv: string[]
  run: Recorded
  session: Session
  /** The scratch profile the run lived in, replaced by `<SCRATCH>`. */
  profileRoot: string
  synthetic: boolean
  /** Extra `meta.json` keys (labels, sizes, parameter names; never a secret). */
  extraMeta?: Record<string, unknown>
}

/**
 * Redact one recorded run, refuse it on a parser match-count change or a surviving literal, and write it.
 * Throws, naming labels only, when a check refuses it.
 */
function finishCase(a: FinishArgs): CaseOutcome {
  const { run, session } = a
  const roots: RedactRoots = {
    home: [homedir()],
    userName: userInfo().username,
    scratch: [...new Set([a.profileRoot, realpathSync(a.profileRoot)])],
    repo: [...new Set([REPO_ROOT, realpathSync(REPO_ROOT)])]
  }
  const redacted = redactChunks(run.chunks, session.literals, roots)

  const rawCounts = chunkMatchCounts(run.chunks)
  const redactedCounts = chunkMatchCounts(redacted.chunks)
  const differing = matchCountDifferences(rawCounts, redactedCounts)
  if (differing.length > 0) {
    throw new Error(
      `${a.id}: redaction changed the parser match counts for ${differing.join(', ')}. Nothing was written.`
    )
  }

  const argvCounts: ReplaceCounts = { ...redacted.replaced }
  const argv = a.argv.map((arg) =>
    redactText(arg, session.literals, roots, argvCounts)
  )
  const meta = {
    legendaryVersion: legendaryVersion(),
    capturedOn: `macos-${process.arch}`,
    capturedDate: nowDate(),
    source: a.synthetic ? 'synthetic' : 'real',
    owedLive: a.synthetic,
    argv,
    env: { LANG: 'en_US.UTF-8' },
    redaction: { version: 1, replaced: argvCounts },
    parserMatchCounts: redactedCounts,
    exit: run.exit,
    ...a.extraMeta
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
      `${a.id}: the redacted text still holds ${left.join(', ')}. Nothing was written.`
    )
  }

  writeCase(a.dir, redacted.chunks, meta)
  return {
    id: a.id,
    dir: a.dir,
    source: a.synthetic ? 'synthetic' : 'real',
    exit: run.exit,
    stdout: joinPipe(run.chunks, 'stdout'),
    raw: run.chunks.map((c) => c.text).join(''),
    chunks: redacted.chunks,
    appName: a.argv[0] === 'info' ? a.argv[1] : undefined,
    platform: a.argv[0] === 'info' ? a.argv[a.argv.length - 1] : undefined
  }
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

    return finishCase({
      id: def.id,
      dir: def.dir ?? def.id,
      argv: def.argv,
      run,
      session,
      profileRoot: profile.root,
      synthetic
    })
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

/**
 * 91-04 (D-04, D-28, T-91-13): the labelled synthetic cases. Each is built from the line shapes of the REAL
 * committed transcripts (already redacted, so nothing here touches the network, the real config or a secret):
 * the install progress block, the EOS size probe header and the `[cli] INFO:` / `[cli] ERROR:` prefixes.
 * No real `eos-overlay install -y`, `remove`, `enable` or `disable` is ever run; the wording of the lines that
 * only those commands print is approximate (upstream's, RESEARCH Pattern 5) and is owed a live capture.
 */
function writeSynthetic(
  dir: string,
  argv: string[],
  chunks: Chunk[],
  exitCode: number,
  note: string
): void {
  writeCase(dir, chunks, {
    legendaryVersion: legendaryVersion(),
    capturedOn: `macos-${process.arch}`,
    capturedDate: nowDate(),
    source: 'synthetic',
    owedLive: true,
    argv,
    env: { LANG: 'en_US.UTF-8' },
    redaction: { version: 1, replaced: {} },
    parserMatchCounts: chunkMatchCounts(chunks),
    exit: { code: exitCode, signal: null },
    note
  })
  console.log(`wrote ${dir} (synthetic)`)
}

const errLine = (text: string, delayMs = 0): Chunk => ({
  pipe: 'stderr',
  text: `${text}\n`,
  delayMs
})

function buildSynthetics(): void {
  const installPath = join(TRANSCRIPTS, 'install-capture-title', 'chunks.json')
  const probePath = join(TRANSCRIPTS, 'eos-install-size-probe', 'chunks.json')
  if (!existsSync(installPath) || !existsSync(probePath)) {
    console.error(
      'The real install and EOS probe transcripts are needed first; run --lifecycle.'
    )
    return
  }
  const install = readJson<Chunk[]>(installPath)
  const probe = readJson<Chunk[]>(probePath)
  const start = install.findIndex((c) =>
    c.text.includes('Download Manager running')
  )
  const end = install.findIndex((c) =>
    c.text.includes('Finished installation process')
  )
  const progress = install.slice(start, end + 1)
  const header = install.slice(0, end + 1).filter((c) => c.pipe === 'stderr')
  const scratch = '<SCRATCH>'
  const app = 'a65a0afe57db4cd1ae1d3f38e5c536a2'
  const fromInstall =
    'built from the real install-capture-title progress block (the fork prints the same DLManager lines for update and overlay downloads); owed a live capture'

  // update: the real run found no update pending, so a progress case is synthesized from the install format.
  const updateReal = join(TRANSCRIPTS, 'update-capture-title', 'chunks.json')
  const noUpdate =
    !existsSync(updateReal) ||
    !/ETA: \d\d:\d\d:\d\d/.test(
      readJson<Chunk[]>(updateReal)
        .map((c) => c.text)
        .join('')
    )
  if (noUpdate) {
    writeSynthetic(
      'update-progress-synthetic',
      ['update', app, '-y', '--skip-sdl'],
      header,
      0,
      `no update was pending for a freshly installed title, so this is ${fromInstall}`
    )
  }

  // EOS: the probe header is real; everything after the size line is the install block.
  writeSynthetic(
    'eos-install',
    ['eos-overlay', 'install', '--path', `${scratch}/eos_overlay`, '-y'],
    [...probe, ...progress],
    0,
    `the real size probe header, then ${fromInstall}; a real eos-overlay install -y never runs (D-28)`
  )
  writeSynthetic(
    'eos-remove',
    ['eos-overlay', 'remove', '-y'],
    [
      errLine('[cli] INFO: Removing EOS overlay...'),
      errLine('[cli] INFO: Done.', 40)
    ],
    0,
    'wording approximate (upstream cli.py eos-overlay remove); a real remove never runs (D-28)'
  )
  writeSynthetic(
    'eos-enable',
    ['eos-overlay', 'enable'],
    [
      errLine('[cli] INFO: Enabling overlay for the current environment...'),
      errLine('[cli] INFO: Done.', 40)
    ],
    0,
    'wording approximate (upstream cli.py eos-overlay enable); a real enable edits a prefix or the registry and never runs here (D-28)'
  )
  writeSynthetic(
    'eos-disable',
    ['eos-overlay', 'disable'],
    [
      errLine('[cli] INFO: Disabling overlay for the current environment...'),
      errLine('[cli] INFO: Done.', 40)
    ],
    0,
    'wording approximate (upstream cli.py eos-overlay disable); a real disable never runs here (D-28)'
  )
  const infoLines = (enabled: 'Yes' | 'No'): Chunk[] => [
    errLine('[cli] INFO: Overlay information:'),
    errLine('[cli] INFO: Installed version: <VERSION>'),
    errLine(`[cli] INFO: Installed path: ${scratch}/eos_overlay`),
    errLine(`[cli] INFO: Overlay enabled: ${enabled}`)
  ]
  writeSynthetic(
    'eos-info-enabled-yes',
    ['eos-overlay', 'info'],
    infoLines('Yes'),
    0,
    'the real eos-overlay-info line prefix with the upstream `Overlay enabled:` wording (RESEARCH Pattern 5); the live Yes line is owed to a run after a Legendary-managed overlay exists'
  )
  writeSynthetic(
    'eos-info-enabled-no',
    ['eos-overlay', 'info'],
    infoLines('No'),
    0,
    'as eos-info-enabled-yes with the No answer'
  )

  // D-04 failures the TS reacts to.
  const memoryHead = install.slice(0, start)
  writeSynthetic(
    'install-memory-error',
    [
      'install',
      app,
      '--platform',
      'Windows',
      '--base-path',
      `${scratch}/installs`,
      '--skip-dlcs',
      '-y',
      '--skip-sdl'
    ],
    [
      ...memoryHead,
      errLine(
        '[DLManager] INFO: Download Manager running with process-id: 4242'
      ),
      {
        pipe: 'stderr',
        text: 'Traceback (most recent call last):\n  File "legendary/downloader/mp/manager.py", line 0, in run\nMemoryError: Unable to allocate shared memory for the download cache\n',
        delayMs: 300
      }
    ],
    1,
    'a MemoryError: traceback for the retry-with--max-shared-memory rule (games.ts install); the head is the real install header, the traceback wording is invented'
  )
  writeSynthetic(
    'egl-sync-error',
    [
      'egl-sync',
      '--enable-sync',
      '--egl-wine-prefix',
      `${scratch}/prefix`,
      '-y'
    ],
    [
      errLine('[cli] INFO: Trying to re-use existing login session...'),
      errLine(
        `[cli] ERROR: Could not find the Epic Games Launcher manifest directory in "${scratch}/prefix"`,
        120
      )
    ],
    1,
    'stderr holding ERROR for toggleGamesSync (library.ts); wording invented, the line prefixes are real'
  )
}

interface CaptureTitle {
  appName: string
  platform: 'Mac' | 'Windows'
  downloadSizeBytes: number
}

const INSTALL_TIMEOUT_MS = 1_200_000
const STEP_TIMEOUT_MS = 600_000

/** The launch parameters legendary printed, by NAME only (D-03, Pitfall 2, A2); a value never leaves memory. */
function authParameterNames(raw: string): string[] {
  const names = new Set<string>()
  for (const match of raw.matchAll(/(-(?:AUTH_\w+|[Ee]pic\w*))(?==|\s|$)/g)) {
    if (match[1] !== undefined) names.add(match[1])
  }
  return [...names].sort()
}

/**
 * 91-04 (D-02, D-28, D-32c): the state-changing lifecycle of ONE small free title, in one fake-HOME profile
 * and one config copy, because each step needs the previous step's `installed.json`. The scratch base
 * `<profile>/installs` and every move target live inside the profile; `dispose()` removes the copy and the
 * install. The operator's real config, `installed.json` and install folders are only ever read (the copy),
 * and nothing here runs a real `eos-overlay install -y`, `remove`, `enable` or `disable`: the size probe is
 * killed at its first `Download size:` line, exactly as the TypeScript observer aborts it (T-91-13).
 */
async function runLifecycle(session: Session): Promise<number> {
  const titlePath = join(TRANSCRIPTS, 'CAPTURE_TITLE.json')
  if (!session.hasUser || !existsSync(titlePath)) {
    console.error(
      'No signed-in config or no CAPTURE_TITLE.json: the lifecycle cannot run for real (D-32a: owed).'
    )
    return 2
  }
  const title = readJson<CaptureTitle>(titlePath)
  const app = title.appName
  const platform = title.platform

  const profile = createFakeHomeProfile({
    prefix: 'gamelib-legendary-capture-'
  })
  let failed = 0
  try {
    const cfg = join(profile.root, 'legendary-config')
    cpSync(REAL_CONFIG, cfg, {
      recursive: true,
      filter: (src) => !/[\\/]tmp([\\/]|$)/.test(src.slice(REAL_CONFIG.length))
    })
    if (session.carriedUser !== undefined) {
      writeFileSync(join(cfg, 'user.json'), session.carriedUser)
    }
    const userBefore = readFileSync(join(cfg, 'user.json'), 'utf8')
    const installs = join(profile.root, 'installs')
    mkdirSync(installs, { recursive: true })

    // T-91-11: three times the download, free, before anything is fetched.
    const fs = statfsSync(profile.root)
    const free = fs.bavail * fs.bsize
    if (free < 3 * title.downloadSizeBytes) {
      console.error(
        'Less than three times the title download size is free; the lifecycle was not run (owed).'
      )
      return 2
    }

    const env = {
      ...profile.childEnv({ PATH: process.env.PATH ?? '' }),
      LEGENDARY_CONFIG_PATH: cfg,
      LANG: 'en_US.UTF-8'
    }

    const step = async (
      id: string,
      argv: string[],
      options: RunOptions & {
        dir?: string
        extraMeta?: (raw: string) => Record<string, unknown>
      } = {}
    ): Promise<CaseOutcome | undefined> => {
      try {
        const run = await runRecorded(argv, env, profile.root, {
          timeoutMs: STEP_TIMEOUT_MS,
          ...options
        })
        const raw = run.chunks.map((c) => c.text).join('')
        const outcome = finishCase({
          id,
          dir: options.dir ?? id,
          argv,
          run,
          session,
          profileRoot: profile.root,
          synthetic: false,
          extraMeta: options.extraMeta?.(raw)
        })
        console.log(
          `captured ${outcome.dir} (real, exit ${String(outcome.exit.code ?? outcome.exit.signal)})`
        )
        return outcome
      } catch (error) {
        failed += 1
        console.error(error instanceof Error ? error.message : 'capture failed')
        return undefined
      }
    }

    const installedPath = (): string | undefined => {
      try {
        const installed = readJson<Record<string, { install_path?: string }>>(
          join(cfg, 'installed.json')
        )
        return installed[app]?.install_path
      } catch {
        return undefined
      }
    }

    // 1. The tracer: the real install progress stream.
    const install = await step(
      'install-capture-title',
      [
        'install',
        app,
        '--platform',
        platform,
        '--base-path',
        installs,
        '--skip-dlcs',
        '-y',
        '--skip-sdl'
      ],
      {
        timeoutMs: INSTALL_TIMEOUT_MS,
        extraMeta: (raw) => ({
          title: {
            appName: app,
            platform,
            downloadSizeLine:
              raw.match(/Download size: ([\d.]+) MiB/)?.[1] ?? null
          }
        })
      }
    )
    if (install === undefined || install.exit.code !== 0) {
      console.error(
        'The install did not succeed; the rest of the lifecycle needs it and was not run.'
      )
      return 1
    }

    await step('info-json-installed', [
      'info',
      app,
      '--json',
      '--platform',
      platform
    ])
    // On this Mac a Windows title with no `--wine` hits CrossOver's missing default bottle (a real, useful
    // failure shape); with `--wine` the dry run reaches the launch parameters (Pitfall 2, A2).
    await step('launch-dry-run-no-bottle', ['launch', app, '--dry-run'], {
      extraMeta: (raw) => ({ authParameterNames: authParameterNames(raw) })
    })
    await step(
      'launch-dry-run-installed',
      ['launch', app, '--dry-run', '--wine', '/usr/bin/true'],
      { extraMeta: (raw) => ({ authParameterNames: authParameterNames(raw) }) }
    )
    await step('repair-capture-title', ['repair', app, '-y', '--skip-sdl'], {
      timeoutMs: INSTALL_TIMEOUT_MS
    })
    await step('update-capture-title', ['update', app, '-y', '--skip-sdl'], {
      timeoutMs: INSTALL_TIMEOUT_MS
    })

    // The TypeScript moves the files itself (`moveOnUnix`), then runs `move <app> <new-base> --skip-move`.
    const from = installedPath()
    const movedBase = join(profile.root, 'moved')
    let movedDir: string | undefined
    if (from !== undefined && existsSync(from)) {
      mkdirSync(movedBase, { recursive: true })
      movedDir = join(movedBase, basename(from))
      renameSync(from, movedDir)
      await step('move-skip-move', ['move', app, movedBase, '--skip-move'])
    } else {
      failed += 1
      console.error('The installed folder was not found; move was not run.')
    }
    await step('uninstall-keep-files', ['uninstall', app, '-y', '--keep-files'])
    if (movedDir !== undefined) {
      await step('import-capture-title', [
        'import',
        app,
        movedDir,
        '--with-dlcs',
        '--platform',
        platform
      ])
    }
    await step('sync-saves-accept-path', [
      'sync-saves',
      app,
      '--skip-upload',
      '--skip-download',
      '--accept-path'
    ])
    // Reordered from the plan (the abort case needs the title not installed): the real final uninstall first.
    await step('uninstall-capture-title', ['uninstall', app, '-y'])

    await step('install-unknown-app', [
      'install',
      'gamelibunknownapp',
      '--platform',
      platform,
      '--base-path',
      installs,
      '--skip-dlcs',
      '-y',
      '--skip-sdl'
    ])
    await step('import-missing-folder', [
      'import',
      app,
      join(profile.root, 'no-such-folder'),
      '--with-dlcs',
      '--platform',
      platform
    ])

    // An install killed after its first ETA chunk, into a fresh scratch base; the partial folder stays in the
    // profile until `dispose()`.
    const abortedBase = join(profile.root, 'installs-aborted')
    mkdirSync(abortedBase, { recursive: true })
    await step(
      'install-aborted',
      [
        'install',
        app,
        '--platform',
        platform,
        '--base-path',
        abortedBase,
        '--skip-dlcs',
        '-y',
        '--skip-sdl'
      ],
      {
        timeoutMs: INSTALL_TIMEOUT_MS,
        killWhen: (printed) => /ETA: \d\d:\d\d:\d\d/.test(printed)
      }
    )

    // D-28, T-91-13: the EOS size probe only, killed at its Download size line.
    await step(
      'eos-install-size-probe',
      ['eos-overlay', 'install', '--path', join(profile.root, 'eos_overlay')],
      {
        killWhen: (printed) => /Download size: ([\d.]+) MiB/.test(printed),
        stopAtKill: true
      }
    )

    buildSynthetics()

    // Whether the copy's token was refreshed (a flag only): the real config is never written either way.
    const userAfter = readFileSync(join(cfg, 'user.json'), 'utf8')
    console.log(
      `token refreshed in the copy: ${String(userAfter !== userBefore)}`
    )
    return failed === 0 ? 0 : 1
  } finally {
    const name = basename(profile.root)
    profile.dispose()
    console.log(`disposed scratch profile ${name}`)
  }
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
  if (argv.includes('--synthetic')) {
    buildSynthetics()
    return 0
  }
  if (argv.includes('--lifecycle')) {
    const { literals, hasUser } = readLiterals()
    mkdirSync(FIXTURES, { recursive: true })
    return runLifecycle({ literals, hasUser })
  }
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
      'Usage: pnpm capture:legendary -- --list | --case <id> | --read-only | --lifecycle | --synthetic'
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

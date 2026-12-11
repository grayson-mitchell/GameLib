/**
 * The harness for the Phase 91 legendary oracles (91-06, D-13, D-18).
 *
 * An oracle test drives the real TypeScript legendary code on an isolated fake HOME and records what
 * it did as a golden under `src-tauri/crates/gamelib-legendary/tests/fixtures/golden/<slice>/<case>.json`.
 * The Rust port is later held to those bytes. No expected value is typed by hand:
 * `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes the goldens from the TypeScript, and the default mode
 * compares against them (a hand edit therefore fails the compare run). Write mode exists only here, in
 * the TypeScript harness: nothing on the Rust side records a golden. `deltas.json` is the one file
 * `recordDelta` writes for a person: it notes a deliberate Rust difference (D-20).
 *
 * Fixture layout, per slice:
 *   golden/<slice>/<case>.json     what the TypeScript produced for the case
 *   golden/<slice>/MANIFEST.json   { count, floor }
 *   golden/<slice>/deltas.json     case id -> a documented Rust-side difference (optional)
 *   transcripts/<case>/            the 91-03 and 91-04 captures (`loadTranscript` reads them)
 *
 * Nothing here is a module mock: the `jest.mock` family is counted by the jestMock ratchet in
 * `meta/backendDiCeilings`, and this plan leaves that count unchanged. Seams are the injected deps of
 * `createTestManagerDeps` (see `scriptedRunner.ts`).
 *
 * Two-profile rule (D-18): every case runs on a fresh `createFakeHomeProfile()` and never reads the real
 * HOME. The harness spawns nothing.
 *
 * Placeholders `normalisePaths` writes: `<HOME>` (the profile), `<CONFIG>` (the derived legendary config
 * dir), `<TOOLS>`, `<REPO>` (the checkout) and `<BIN>` (the bundled `public/bin` root). A golden that
 * carries a profile path is a leak, so the matcher is applied to every string of a recorded value.
 */
import {
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  symlinkSync,
  writeFileSync
} from 'fs'
import { dirname, join } from 'path'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  createFakeHomeProfile,
  type FakeHomeProfile
} from 'backend/testUtils/fakeHomeProfile'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { isSnap } from 'backend/constants/environment'
import { env } from 'process'
import { derivePaths } from 'backend/process/appPaths'
import type { AppPaths } from 'backend/process/context'

/**
 * The Legendary on-disk locations, derived from the boot's paths (D-66.4-04). The Epic TypeScript that
 * shared this is deleted (91.2-14, D-42); the two surviving oracles and the harness's own scratch profile
 * still need where Rust's `installed.json` and `user.json` sit. Nothing is computed at import.
 */
export function deriveLegendaryPaths(
  paths: Pick<AppPaths, 'appFolder' | 'toolsPath'>
) {
  const legendaryConfigPath = isSnap
    ? join(env.XDG_CONFIG_HOME!, 'legendary')
    : join(paths.appFolder, 'legendaryConfig', 'legendary')
  return Object.freeze({
    legendaryConfigPath,
    legendaryUserInfo: join(legendaryConfigPath, 'user.json'),
    legendaryInstalled: join(legendaryConfigPath, 'installed.json'),
    thirdPartyInstalled: join(
      legendaryConfigPath,
      'third-party-installed.json'
    ),
    legendaryMetadata: join(legendaryConfigPath, 'metadata'),
    epicRedistPath: join(paths.toolsPath, 'redist', 'legendary')
  })
}

/** @public the mode of `LegendaryGoldenOptions`, named for a later oracle's own options */
export type LegendaryGoldenMode = 'write' | 'compare'

/** Where a golden lives and which mode it runs in; the default root is the crate's fixtures. */
export interface LegendaryGoldenOptions {
  mode?: LegendaryGoldenMode
  /** Overrides the fixtures root (the harness's own test points it at a scratch directory). */
  root?: string
}

/** The repo root, so `publicDir` points at the real `public/` tree. */
const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

const DEFAULT_FIXTURES_ROOT = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-legendary',
  'tests',
  'fixtures'
)

const fixturesRootOf = (options?: LegendaryGoldenOptions): string =>
  options?.root ?? DEFAULT_FIXTURES_ROOT

const goldenDir = (slice: string, options?: LegendaryGoldenOptions): string =>
  join(fixturesRootOf(options), 'golden', slice)

/** `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes the goldens, anything else compares. */
function legendaryGoldenMode(
  options?: LegendaryGoldenOptions
): LegendaryGoldenMode {
  if (options?.mode) return options.mode
  return process.env.GAMELIB_WRITE_LEGENDARY_GOLDEN === '1'
    ? 'write'
    : 'compare'
}

/**
 * Builds the profile-local `public/` tree the oracle profile's `publicDir` points at, and returns its root.
 *
 * Why it exists: `getLegendaryBin` -> `archSpecificBinary` throws when `<publicDir>/bin/<arch>/<platform>/...`
 * is absent, and `public/bin` is a gitignored download that `.github/workflows/test.yml` never makes, so on
 * CI every oracle that reaches the runner threw before the scripted runner was consulted (`Test` run
 * 47939292296: `unconsumed script steps: "*" <- repair-capture-title`). The oracles script the runner and
 * spawn nothing, so an empty placeholder file per platform is all the resolver needs. Every other
 * top-level entry of the real `public/` is a symlink to the real entry (read-only use); `fake.dispose()`
 * removes the links and never their targets (`rmSync` does not follow a symlink).
 */
function createOracleRunnerPlaceholders(home: string): string {
  const publicRoot = join(home, 'public')
  mkdirSync(publicRoot, { recursive: true })
  const realPublic = join(REPO_ROOT, 'public')
  if (existsSync(realPublic)) {
    for (const entry of readdirSync(realPublic)) {
      if (entry === 'bin') continue
      symlinkSync(join(realPublic, entry), join(publicRoot, entry))
    }
  }
  // The layout `archSpecificBinary` expects: a macOS onedir runner is `legendary/legendary`, Windows
  // appends `.exe`, anything else is a flat `legendary`. Many cases inject `process.platform`
  // (`injectPlatform`), and the resolver then looks under the injected platform's folder, so every
  // platform gets a placeholder, not only the host's.
  const runnerByPlatform: Record<'darwin' | 'linux' | 'win32', string[]> = {
    darwin: ['legendary', 'legendary'],
    linux: ['legendary'],
    win32: ['legendary.exe']
  }
  for (const [platform, segments] of Object.entries(runnerByPlatform)) {
    const runner = join(publicRoot, 'bin', process.arch, platform, ...segments)
    mkdirSync(dirname(runner), { recursive: true })
    writeFileSync(runner, '')
  }
  return publicRoot
}

/** What a case runs over. */
export interface LegendaryOracleProfile {
  /** The isolated fake HOME and its disposer (the eight home variables all point inside it). */
  readonly fake: FakeHomeProfile
  readonly home: string
  /** `<appData>/GameLib`: where the store files live. */
  readonly userData: string
  /** The legendary config dir the manager derives (`<appFolder>/legendaryConfig/legendary`). */
  readonly legendaryConfigPath: string
  readonly toolsPath: string
  /** A full AppPaths over the profile, for `createTestManagerDeps({ paths })`. */
  readonly paths: AppPaths
  /** `text` with every path of this profile replaced by its placeholder. */
  normalise(text: string): string
  /** `value` with `normalise` applied to every string in it (keys are left alone). */
  normaliseValue<T>(value: T): T
}

export interface LegendaryOracleProfileOptions {
  /** Files written under the legendary config dir, `{ "<relative path>": "<utf8 text>" }`. */
  seed?: Readonly<Record<string, string>>
  /** A directory tree copied into the legendary config dir before the case runs. */
  seedDir?: string
}

/**
 * Runs `fn` over a fresh fake HOME profile (one per case, never reused) and disposes it afterwards,
 * whatever `fn` did. The layout is the macOS one on every host, on purpose, so a recorded path is the
 * same wherever the golden is compared.
 *
 * @public consumed by the legendary flow oracles from 91-07 on (this plan's contract names it)
 */
export async function withLegendaryOracleProfile<T>(
  fn: (profile: LegendaryOracleProfile) => Promise<T> | T,
  options: LegendaryOracleProfileOptions = {}
): Promise<T> {
  const fake = createFakeHomeProfile({ prefix: 'gamelib-legendary-oracle-' })
  try {
    const home = fake.root
    const appData = join(home, 'Library', 'Application Support')
    const derived = derivePaths({
      appData,
      configRoot: join(home, '.config'),
      home,
      userHome: home,
      flatpakHome: home,
      appRoot: REPO_ROOT,
      assetDir: 'public',
      arch: process.arch,
      tempDir: join(home, 'tmp')
    })
    const publicDir = createOracleRunnerPlaceholders(home)
    const paths = createTestAppPaths(home, { ...derived, appData, publicDir })
    mkdirSync(derived.userData, { recursive: true })
    const { legendaryConfigPath } = deriveLegendaryPaths(paths)
    mkdirSync(legendaryConfigPath, { recursive: true })
    if (options.seedDir) {
      cpSync(options.seedDir, legendaryConfigPath, { recursive: true })
    }
    for (const [rel, text] of Object.entries(options.seed ?? {})) {
      const target = join(legendaryConfigPath, ...rel.split('/'))
      mkdirSync(dirname(target), { recursive: true })
      writeFileSync(target, text)
    }
    const normalise = pathNormaliser({
      home,
      legendaryConfigPath,
      toolsPath: derived.toolsPath
    })
    return await fn({
      fake,
      home,
      userData: derived.userData,
      legendaryConfigPath,
      toolsPath: derived.toolsPath,
      paths,
      normalise,
      normaliseValue: <V>(value: V): V => normaliseDeep(value, normalise)
    })
  } finally {
    fake.dispose()
  }
}

interface NormaliserRoots {
  home: string
  legendaryConfigPath: string
  toolsPath: string
}

/** A macOS temp dir is a symlink (`/var` is `/private/var`), so a path can appear in either spelling. */
function spellings(path: string): string[] {
  const out = new Set([path])
  try {
    out.add(realpathSync(path))
  } catch {
    // The path does not exist (yet): only the given spelling can appear.
  }
  return [...out]
}

function pathNormaliser(roots: NormaliserRoots): (text: string) => string {
  const pairs: Array<[string, string]> = []
  const add = (path: string, placeholder: string) => {
    for (const spelling of spellings(path)) pairs.push([spelling, placeholder])
  }
  add(roots.legendaryConfigPath, '<CONFIG>')
  add(roots.toolsPath, '<TOOLS>')
  add(join(REPO_ROOT, 'public', 'bin'), '<BIN>')
  add(join(roots.home, 'public', 'bin'), '<BIN>')
  add(REPO_ROOT, '<REPO>')
  add(roots.home, '<HOME>')
  // Longest first, so a nested path takes its own placeholder rather than its parent's.
  pairs.sort((a, b) => b[0].length - a[0].length)
  return (text) => {
    let out = text
    for (const [path, placeholder] of pairs) {
      out = out.split(path).join(placeholder)
    }
    return out
  }
}

function normaliseDeep<T>(value: T, normalise: (text: string) => string): T {
  if (typeof value === 'string') return normalise(value) as T
  if (Array.isArray(value)) {
    return value.map((entry: unknown) => normaliseDeep(entry, normalise)) as T
  }
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([k, v]) => [
        k,
        normaliseDeep(v, normalise)
      ])
    ) as T
  }
  return value
}

/**
 * The profile's placeholders applied to `text`, for a caller that has a profile at hand.
 *
 * @public consumed by the legendary flow oracles from 91-07 on (this plan's contract names it)
 */
export function normalisePaths(
  profile: LegendaryOracleProfile,
  text: string
): string {
  return profile.normalise(text)
}

const json = (value: unknown): string => `${JSON.stringify(value, null, 2)}\n`

/** A golden file name must be one plain segment; a case id is built from ASCII ids and `-`. */
function assertCaseId(caseId: string): void {
  if (!/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(caseId)) {
    throw new Error(
      `golden case id ${JSON.stringify(caseId)} is not a plain name`
    )
  }
}

/**
 * Write mode: writes `<slice>/<caseId>.json` from `value`. Compare mode: asserts the committed file
 * holds exactly the same text, so a hand edit of a golden (or a change in the TypeScript) fails.
 */
export function writeOrCompareGolden(
  slice: string,
  caseId: string,
  value: unknown,
  options?: LegendaryGoldenOptions
): void {
  assertCaseId(caseId)
  const file = join(goldenDir(slice, options), `${caseId}.json`)
  const text = json(value)
  if (legendaryGoldenMode(options) === 'write') {
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, text)
    return
  }
  if (!existsSync(file)) {
    throw new Error(
      `${slice}/${caseId}: golden is missing, record it with GAMELIB_WRITE_LEGENDARY_GOLDEN=1`
    )
  }
  expect(text).toBe(readFileSync(file, 'utf8'))
}

interface Manifest {
  count: number
  floor: number
  [extra: string]: unknown
}

function readManifest(
  slice: string,
  options?: LegendaryGoldenOptions
): Manifest | null {
  const file = join(goldenDir(slice, options), 'MANIFEST.json')
  if (!existsSync(file)) return null
  return JSON.parse(readFileSync(file, 'utf8')) as Manifest
}

/** The golden case ids on disk for `slice`, sorted (MANIFEST and deltas excluded). */
function committedCaseIds(
  slice: string,
  options?: LegendaryGoldenOptions
): string[] {
  const dir = goldenDir(slice, options)
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter(
      (name) =>
        name.endsWith('.json') &&
        name !== 'MANIFEST.json' &&
        name !== 'deltas.json'
    )
    .map((name) => name.slice(0, -'.json'.length))
    .sort()
}

/**
 * Write mode: records `{ count, floor, ...extra }` for the slice and removes goldens no case produces
 * any more. The floor is the one already committed (never lowered by a rewrite) or, for a new slice,
 * `defaultFloor`. Compare mode does nothing.
 */
export function syncManifest(
  slice: string,
  caseIds: readonly string[],
  defaultFloor: number,
  extra: Record<string, unknown> = {},
  options?: LegendaryGoldenOptions
): void {
  if (legendaryGoldenMode(options) !== 'write') return
  const existing = readManifest(slice, options)
  const manifest: Manifest = {
    count: caseIds.length,
    floor: Math.max(existing?.floor ?? 0, defaultFloor),
    ...extra
  }
  const dir = goldenDir(slice, options)
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'MANIFEST.json'), json(manifest))
  const keep = new Set(caseIds)
  for (const id of committedCaseIds(slice, options)) {
    if (!keep.has(id)) rmSync(join(dir, `${id}.json`))
  }
}

/**
 * The vacuous-pass guard (82 D-05): the case list is at or above the floor the test itself carries
 * (`minFloor`, so lowering the JSON alone cannot weaken it), the committed MANIFEST agrees with it
 * (`count` equals the cases, `floor` is not below `minFloor`), and the slice folder holds exactly one
 * golden per case. Compare mode only for the on-disk checks.
 */
export function assertManifest(
  slice: string,
  caseIds: readonly string[],
  minFloor: number,
  options?: LegendaryGoldenOptions
): Manifest | null {
  assertAtOrAboveFloor(`${slice} oracle cases`, caseIds.length, minFloor)
  if (legendaryGoldenMode(options) !== 'compare') return null
  const manifest = readManifest(slice, options)
  if (!manifest) throw new Error(`${slice}: MANIFEST.json is missing`)
  assertAtOrAboveFloor(
    `${slice} oracle manifest floor`,
    manifest.floor,
    minFloor
  )
  expect(manifest.count).toBe(caseIds.length)
  assertAtOrAboveFloor(`${slice} oracle cases`, caseIds.length, manifest.floor)
  expect(new Set(caseIds).size).toBe(caseIds.length)
  // A case-insensitive disk (Windows, default macOS) would fold two such goldens into one file.
  expect(new Set(caseIds.map((id) => id.toLowerCase())).size).toBe(
    caseIds.length
  )
  expect(committedCaseIds(slice, options)).toEqual([...caseIds].sort())
  return manifest
}

/** Test-only: an empty case list must fail the floor guard. Each oracle test calls it. */
export function expectEmptyCasesToFail(slice: string, minFloor: number): void {
  expect(() =>
    assertManifest(slice, [], minFloor, { mode: 'compare' })
  ).toThrow(/below the floor/)
}

/**
 * Notes a deliberate difference the Rust port will have from the TypeScript for one case (D-20) in
 * `<slice>/deltas.json`, keeping the file sorted. The only golden file written by hand-driven code; the
 * reason is mandatory.
 *
 * @public consumed by the legendary flow oracles from 91-07 on (this plan's contract names it)
 */
export function recordDelta(
  slice: string,
  caseId: string,
  reason: string,
  options?: LegendaryGoldenOptions
): void {
  assertCaseId(caseId)
  if (reason.trim().length === 0) {
    throw new Error(`recordDelta ${slice}/${caseId}: a delta needs a reason`)
  }
  const file = join(goldenDir(slice, options), 'deltas.json')
  const current: Record<string, string> = existsSync(file)
    ? (JSON.parse(readFileSync(file, 'utf8')) as Record<string, string>)
    : {}
  current[caseId] = reason
  const sorted = Object.fromEntries(
    Object.entries(current).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
  )
  mkdirSync(dirname(file), { recursive: true })
  writeFileSync(file, json(sorted))
}

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

/** A relative seed path is plain: no empty or dot segment, no backslash, not absolute. */
function assertSeedPath(rel: string): void {
  const plain =
    rel !== '' &&
    !rel.startsWith('/') &&
    !rel.includes('\\') &&
    rel.split('/').every((part) => part !== '' && part !== '.' && part !== '..')
  if (!plain) {
    throw new Error(
      `seed path ${JSON.stringify(rel)} is not a plain relative path`
    )
  }
}

/** Every file under `dir` as a sorted, `/`-separated path relative to it; a missing dir has none. */
function filesUnder(dir: string, prefix = ''): string[] {
  if (!existsSync(dir)) return []
  const out: string[] = []
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const rel = prefix === '' ? entry.name : `${prefix}/${entry.name}`
    if (entry.isDirectory()) out.push(...filesUnder(join(dir, entry.name), rel))
    else out.push(rel)
  }
  return out.sort()
}

const seedRootOf = (slice: string, options?: LegendaryGoldenOptions): string =>
  join(goldenDir(slice, options), 'seed')

/**
 * A seed is a legendary config tree a case runs over, committed as `golden/<slice>/seed/<seedId>/` so the
 * Rust replay copies the very same files. The test builds the files; this keeps them honest like a golden:
 * write mode writes the tree, compare mode asserts the committed tree holds exactly these files with exactly
 * these bytes (a hand edit therefore fails), and returns the directory to hand `withLegendaryOracleProfile`
 * as `seedDir`. A failure names the seed and the file, never the content.
 */
export function writeOrCheckSeed(
  slice: string,
  seedId: string,
  files: Readonly<Record<string, string>>,
  options?: LegendaryGoldenOptions
): string {
  assertCaseId(seedId)
  const rels = Object.keys(files).sort()
  if (rels.length === 0) {
    throw new Error(`seed ${slice}/${seedId} has no file (git cannot hold it)`)
  }
  rels.forEach(assertSeedPath)
  const dir = join(seedRootOf(slice, options), seedId)
  if (legendaryGoldenMode(options) === 'write') {
    rmSync(dir, { recursive: true, force: true })
    for (const rel of rels) {
      const target = join(dir, ...rel.split('/'))
      mkdirSync(dirname(target), { recursive: true })
      writeFileSync(target, files[rel] ?? '')
    }
    return dir
  }
  const onDisk = filesUnder(dir)
  if (JSON.stringify(onDisk) !== JSON.stringify(rels)) {
    throw new Error(
      `seed ${slice}/${seedId}: the committed files differ from the test's (${onDisk.length} on disk, ${rels.length} built); record with GAMELIB_WRITE_LEGENDARY_GOLDEN=1`
    )
  }
  for (const rel of rels) {
    const text = readFileSync(join(dir, ...rel.split('/')), 'utf8')
    if (text !== files[rel]) {
      throw new Error(
        `seed ${slice}/${seedId}: ${rel} differs from the test's; record with GAMELIB_WRITE_LEGENDARY_GOLDEN=1`
      )
    }
  }
  return dir
}

/**
 * Write mode removes seed folders no case uses any more; compare mode asserts the committed `seed/` folder
 * holds exactly the seeds the cases use (a stale seed is a fixture nothing reads).
 */
export function syncSeeds(
  slice: string,
  seedIds: readonly string[],
  options?: LegendaryGoldenOptions
): void {
  const root = seedRootOf(slice, options)
  const wanted = [...new Set(seedIds)].sort()
  if (legendaryGoldenMode(options) === 'write') {
    if (!existsSync(root)) return
    for (const entry of readdirSync(root, { withFileTypes: true })) {
      if (!wanted.includes(entry.name)) {
        rmSync(join(root, entry.name), { recursive: true, force: true })
      }
    }
    return
  }
  const onDisk = existsSync(root)
    ? readdirSync(root, { withFileTypes: true })
        .filter((entry) => entry.isDirectory())
        .map((entry) => entry.name)
        .sort()
    : []
  expect(onDisk).toEqual(wanted)
}

// ---------------------------------------------------------------------------------------------
// Transcripts
// ---------------------------------------------------------------------------------------------

/**
 * One recorded read of a pipe (the 91-03 `chunks.json` element).
 *
 * @public the element type of `Transcript.chunks`
 */
export interface TranscriptChunk {
  pipe: 'stdout' | 'stderr'
  delayMs: number
  text: string
}

export interface Transcript {
  caseId: string
  chunks: TranscriptChunk[]
  /** `meta.json` as committed. */
  meta: Record<string, unknown> & {
    exit: { code: number | null; signal: string | null }
    source?: string
  }
  /** Every chunk's text joined in arrival order, both pipes. */
  text: string
}

/**
 * Reads one committed transcript case (`transcripts/<caseId>/{chunks,meta}.json`) of 91-03 or 91-04.
 * A missing case throws naming it, so a typo cannot answer an empty run.
 *
 * @public consumed by the legendary flow oracles from 91-07 on (this plan's contract names it)
 */
export function loadTranscript(
  caseId: string,
  options?: LegendaryGoldenOptions
): Transcript {
  assertCaseId(caseId)
  const dir = join(fixturesRootOf(options), 'transcripts', caseId)
  if (!existsSync(join(dir, 'chunks.json'))) {
    throw new Error(
      `transcript case ${JSON.stringify(caseId)} is not committed`
    )
  }
  const chunks = JSON.parse(
    readFileSync(join(dir, 'chunks.json'), 'utf8')
  ) as TranscriptChunk[]
  const meta = JSON.parse(
    readFileSync(join(dir, 'meta.json'), 'utf8')
  ) as Transcript['meta']
  return { caseId, chunks, meta, text: chunks.map((c) => c.text).join('') }
}

/** Every transcript case id on disk, sorted. */
export function listTranscriptIds(options?: LegendaryGoldenOptions): string[] {
  const dir = join(fixturesRootOf(options), 'transcripts')
  if (!existsSync(dir)) return []
  return readdirSync(dir, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort()
}

export type FragmentMode = 'recorded' | 'line' | 'whole' | 'split-mid-line'

export interface FragmentPiece {
  pipe: 'stdout' | 'stderr'
  text: string
}

/**
 * Re-cuts a transcript's chunks the way a pipe could have delivered them. The text of each pipe, joined,
 * is the same in every mode (and in CRLF form, with each `\n` as `\r\n`):
 *   - `recorded`: the chunks as captured;
 *   - `line`: whole lines, one piece per line (a line a recorded chunk cut is rejoined per pipe), the last
 *     partial line of a pipe at the end;
 *   - `whole`: one piece per pipe, in the order the pipes first appeared;
 *   - `split-mid-line`: `line`, with each line of two or more characters cut in half before its terminator.
 */
export function fragment(
  chunks: ReadonlyArray<{ pipe: 'stdout' | 'stderr'; text: string }>,
  mode: FragmentMode,
  options: { crlf?: boolean } = {}
): FragmentPiece[] {
  const source = chunks.map((chunk) => ({
    pipe: chunk.pipe,
    text: options.crlf ? chunk.text.replace(/\r?\n/g, '\r\n') : chunk.text
  }))
  if (mode === 'recorded') return source.filter((piece) => piece.text !== '')
  if (mode === 'whole') {
    const out: FragmentPiece[] = []
    const order = [...new Set(source.map((piece) => piece.pipe))]
    for (const pipe of order) {
      const text = source
        .filter((piece) => piece.pipe === pipe)
        .map((piece) => piece.text)
        .join('')
      if (text !== '') out.push({ pipe, text })
    }
    return out
  }
  const lines: FragmentPiece[] = []
  const held: Record<'stdout' | 'stderr', string> = { stdout: '', stderr: '' }
  for (const piece of source) {
    held[piece.pipe] += piece.text
    let newline = held[piece.pipe].indexOf('\n')
    while (newline !== -1) {
      lines.push({
        pipe: piece.pipe,
        text: held[piece.pipe].slice(0, newline + 1)
      })
      held[piece.pipe] = held[piece.pipe].slice(newline + 1)
      newline = held[piece.pipe].indexOf('\n')
    }
  }
  for (const pipe of ['stdout', 'stderr'] as const) {
    if (held[pipe] !== '') lines.push({ pipe, text: held[pipe] })
  }
  if (mode === 'line') return lines
  const out: FragmentPiece[] = []
  for (const line of lines) {
    const content = line.text.replace(/\r?\n$/, '')
    if (content.length < 2) {
      out.push(line)
      continue
    }
    const cut = Math.floor(content.length / 2)
    out.push(
      { pipe: line.pipe, text: line.text.slice(0, cut) },
      { pipe: line.pipe, text: line.text.slice(cut) }
    )
  }
  return out
}

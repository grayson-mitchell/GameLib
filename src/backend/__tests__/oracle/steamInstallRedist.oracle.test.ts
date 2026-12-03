/**
 * The Steamworks Common Redistributables oracle (Phase 90.1, D-14, D-09, SC3): the golden/redist
 * family, recorded from the TypeScript before the Rust `redist.rs` port (90.1-18).
 *
 * Drives the real `downloadSharedRedistDepots` (`depot/sharedRedist.ts`) for one game over a fake HOME:
 *  - the lease (`steamsvc_session_acquire` with `allowLogon`, else `steamsvc_session_acquire_open`, and
 *    `steamcm_session_release`), the game and 228980 appinfo reads, each depot key under owner 228980
 *    and the content servers, through the real session shim over a scripted CM (`steamInstallCm.ts`);
 *  - per declared depot: the manifest summary (`depot_manifest_summary`) naming its installscript, the
 *    select_files job that fetches it, the installscript read, the classification and policy, the
 *    full install job, or on the index fast path the verify_only job, all through the real depot job
 *    registry over a scripted `depot_job_run`. A scripted job writes the depot's files under its
 *    install root as Rust would, so `files.created` holds them; a verify_only job reports the files
 *    that are missing or differ;
 *  - the shared cache index `gamelib-shared-redist-index.json`: the seeded index before (`seed.files`),
 *    the file after (`result.index`), and the temp-then-rename write itself (`result.indexWrites`, the
 *    pid in the temp name spelled `<PID>`).
 *
 * The installscript read (`steamfiles_read_installscript`) is answered from the file on disk, never
 * recorded (the 90-06 rule): a file whose bytes are a committed Rust-recorded fixture
 * (`bridge/__tests__/fixtures/sharedRedists`) answers the entries Rust recorded for it, any other bytes
 * answer "does not parse". The Rust replay reads the same files with `gamelib-steamfiles`.
 *
 * Ops: `downloadSharedRedistDepots` (`input = { gameAppId, optInDepotIds, allowLogon }`),
 * `downloadConcurrent` (two calls for the same cache, started together: FIFO per depot key),
 * `readInstallScript` and `classifySharedRedist` (the vectors the Rust twin of
 * `bridge/sharedRedists.ts` is held to). Every case is tagged `none` (D-09 is not a D-12 gate item).
 * `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records, the default compares.
 */
import { AsyncLocalStorage } from 'async_hooks'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'fs'
import { dirname, join } from 'path'
import { downloadSharedRedistDepots } from 'backend/storeManagers/steam/depot/sharedRedist'
import {
  classifySharedRedist,
  readInstallScript,
  type InstallScriptEntry
} from 'backend/storeManagers/steam/bridge/sharedRedists'
import type {
  RustDepotJob,
  RustSummarizeRequest
} from 'backend/storeManagers/steam/depotRust/types'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  retiredCases,
  seedFiles,
  steamInstallGoldenMode,
  syncManifest,
  withSteamInstallOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenSeed,
  type GoldenStep,
  type SteamInstallOracleProfile
} from 'backend/testUtils/steamInstallOracle/harness'
import {
  createUuidNamer,
  depot,
  depotWorld,
  eresultFailure,
  gid,
  scriptCm,
  STEAM_ID64,
  thrown,
  withPlanTimers,
  type CmSpec,
  type DepotWorld
} from './steamInstallCm'
import { outcome } from './steamInstallFlowWorld'

/**
 * The `node:fs/promises` module object `sharedRedist.ts` calls through (a namespace import's getters
 * cannot be spied on).
 */
const fsPromises =
  jest.requireActual<typeof import('node:fs/promises')>('node:fs/promises')

const FAMILY = 'redist'
const MODE = steamInstallGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
export const REDIST_FLOOR = 25

const GAME = '4000'
/** The shared cache's steamapps dir, `<HOME>`-relative (the bridge's `<steamSupportPath>/sharedRedist`). */
const CACHE = 'Library/Application Support/GameLib/steam/sharedRedist/steamapps'
const INSTALL_ROOT = `${CACHE}/common/Steamworks Shared`
const INDEX = `${CACHE}/gamelib-shared-redist-index.json`

// ---------------------------------------------------------------------------------------------
// The depots: the committed, Rust-recorded installscript fixtures
// ---------------------------------------------------------------------------------------------

const FIXTURES = join(
  __dirname,
  '..',
  '..',
  'storeManagers',
  'steam',
  'bridge',
  '__tests__',
  'fixtures',
  'sharedRedists'
)
const fixture = (name: string): string =>
  readFileSync(join(FIXTURES, name), 'utf8')

type RecordedEntry = {
  name: string
  hasRunKey?: string
  minimumHasRunValue: number
  processes: Array<{ process: string; command?: string }>
  requirementOs: { is64BitWindows?: string; osType?: string } | null
}
const RECORDED = JSON.parse(fixture('entries.json')) as Record<
  string,
  RecordedEntry[]
>

interface DepotFile {
  filename: string
  content: string
  /** EDepotFileFlag InstallScript (256). */
  script?: boolean
}

interface RedistDepot {
  gid: string
  files: DepotFile[]
}

const DX_SCRIPT = '_CommonRedist\\DirectX\\Jun2010\\installscript.vdf'
const VC_SCRIPT = '_CommonRedist\\vcredist\\2015\\installscript.vdf'
const NET_SCRIPT = '_CommonRedist\\DotNet\\4.5.2\\installscript.vdf'

/** The three 228980 depots the cases draw on, as their manifests list them. */
const DEPOTS: Record<string, RedistDepot> = {
  '228986': {
    gid: gid(228986),
    files: [
      {
        filename: VC_SCRIPT,
        content: fixture('228986-vcredist-2015.vdf'),
        script: true
      },
      {
        filename:
          '_CommonRedist\\vcredist\\2015\\Microsoft Visual C++ 2015 x86.cmd',
        content: 'vc_redist.x86.exe /q\r\n'
      },
      {
        filename:
          '_CommonRedist\\vcredist\\2015\\Microsoft Visual C++ 2015 x64.cmd',
        content: 'vc_redist.x64.exe /q\r\n'
      }
    ]
  },
  '228990': {
    gid: gid(228990),
    files: [
      {
        filename: DX_SCRIPT,
        content: fixture('228990-directx-jun2010.vdf'),
        script: true
      },
      {
        filename: '_CommonRedist\\DirectX\\Jun2010\\DXSETUP.exe',
        content: 'MZ'
      }
    ]
  },
  '229004': {
    gid: gid(229004),
    files: [
      {
        filename: NET_SCRIPT,
        content: fixture('229004-dotnet-4.5.2.vdf'),
        script: true
      },
      {
        filename:
          '_CommonRedist\\DotNet\\4.5.2\\Microsoft .NET Framework 4.5.2.cmd',
        content: 'ndp452.exe /q\r\n'
      }
    ]
  }
}

/** The fixture each installscript's bytes come from, for the steamfiles answer. */
const SCRIPT_FIXTURE: Record<string, string> = {
  '228986-vcredist-2015.vdf': fixture('228986-vcredist-2015.vdf'),
  '228990-directx-jun2010.vdf': fixture('228990-directx-jun2010.vdf'),
  '229004-dotnet-4.5.2.vdf': fixture('229004-dotnet-4.5.2.vdf')
}

/** `steamfiles_read_installscript` over a file on disk: the Rust-recorded entries for a fixture. */
function readInstallScriptAnswer(path: string): unknown {
  if (!existsSync(path)) return { exists: false, entries: null }
  const text = readFileSync(path, 'utf8')
  const name = Object.keys(SCRIPT_FIXTURE).find(
    (k) => SCRIPT_FIXTURE[k] === text
  )
  const recorded = name ? RECORDED[name] : undefined
  if (!recorded) return { exists: true, entries: null }
  return {
    exists: true,
    entries: recorded.map((e) => ({
      name: e.name,
      hasRunKey: e.hasRunKey ?? null,
      minimumHasRunValue: e.minimumHasRunValue,
      processes: e.processes.map((pr) => ({
        process: pr.process,
        command: pr.command ?? null
      })),
      requirementOs: e.requirementOs
        ? {
            is64BitWindows: e.requirementOs.is64BitWindows ?? null,
            osType: e.requirementOs.osType ?? null
          }
        : null
    }))
  }
}

const pathIn = (root: string, filename: string): string =>
  join(root, ...filename.split('\\'))

/** The `<HOME>`-relative path of a depot file once it is in the cache. */
const cached = (filename: string): string =>
  `${INSTALL_ROOT}/${filename.split('\\').join('/')}`

/** A depot's files as seeded cache content (`<HOME>`-relative path -> bytes). */
const cachedFiles = (depotId: string): Record<string, string> =>
  Object.fromEntries(
    DEPOTS[depotId]!.files.map((f) => [cached(f.filename), f.content])
  )

// ---------------------------------------------------------------------------------------------
// The CM: the game's appinfo declares the shared depots, 228980 names their manifests
// ---------------------------------------------------------------------------------------------

interface CmOpts {
  /** The 228980 depots the game declares (`depotfromapp`), in any key order. */
  declared?: string[]
  /** 228980's `config.installdir`. */
  installdir?: unknown
  /** 228980 depots with no public manifest. */
  noManifest?: string[]
  /** depotId -> the replies its first key reads take. */
  keyReplies?: CmSpec['keyReplies']
}

function cmSpec(o: CmOpts = {}): CmSpec {
  const declared = o.declared ?? ['228990', '228986']
  const gameDepots: Record<string, unknown> = {
    '4001': depot(gid(4001), 4096),
    // A shared depot of another app (1007 carries steamclient DLLs): never a redist (T-rkj-05).
    '230000': { depotfromapp: '1007' }
  }
  for (const id of declared) {
    gameDepots[id] =
      id === '228990'
        ? { depotfromapp: '228980', sharedinstall: '1' }
        : { depotfromapp: id === '228986' ? 228980 : '228980' }
  }
  const redistDepots: Record<string, unknown> = {}
  for (const [id, d] of Object.entries(DEPOTS)) {
    redistDepots[id] = (o.noManifest ?? []).includes(id)
      ? { manifests: {} }
      : id === '229004'
        ? { manifests: { public: d.gid } }
        : depot(d.gid, 100)
  }
  return {
    apps: {
      [GAME]: {
        appinfo: { common: { name: 'Oracle Game' }, depots: gameDepots }
      },
      '228980': {
        appinfo: {
          common: { name: 'Steamworks Common Redistributables' },
          config: {
            installdir:
              o.installdir === undefined ? 'Steamworks Shared' : o.installdir
          },
          depots: redistDepots
        }
      }
    },
    packages: { '0': { appids: [228980], depotids: [] } },
    ...(o.keyReplies ? { keyReplies: o.keyReplies } : {})
  }
}

// ---------------------------------------------------------------------------------------------
// The scripted depot jobs
// ---------------------------------------------------------------------------------------------

/** Which concurrent call a Rust call belongs to (1 or 2; 1 outside a concurrent step). */
const runOf = new AsyncLocalStorage<number>()

interface JobRecord {
  run: number
  channel: 'depot_manifest_summary' | 'depot_job_run'
  depotId: string
  mode?: string
  selectPaths?: string[]
}

interface JobOpts {
  /** A job's reply override (`undefined` = the normal run): a failed or cancelled download. */
  fail?(job: RustDepotJob, n: number): Record<string, unknown> | undefined
  /** depotId -> the installscript names its manifest summary lists (default: its script files). */
  scripts?: Record<string, string[]>
  /** depotId -> the summary fails (a Rust failure). */
  summaryFails?: string[]
  /** Runs when a job starts, before it writes (an abort). */
  onJob?(job: RustDepotJob, n: number): void
}

const depotOf = (job: { depots: Array<{ depotId: string }> }): string =>
  job.depots[0]!.depotId

function scriptJobs(p: SteamInstallOracleProfile, o: JobOpts): JobRecord[] {
  const jobs: JobRecord[] = []
  let n = 0
  p.scriptRust('depot_job_cancel', { cancelled: true })
  p.scriptRust('depot_manifest_summary', (args: unknown[]) => {
    const req = args[0] as RustSummarizeRequest
    const id = req.depots[0]!.depotId
    jobs.push({
      run: runOf.getStore() ?? 1,
      channel: 'depot_manifest_summary',
      depotId: id
    })
    if ((o.summaryFails ?? []).includes(id)) {
      return {
        error: {
          file: null,
          kind: 'manifest',
          message: `manifest ${id} unavailable`,
          code: null,
          eresult: 40,
          httpStatus: null,
          scope: null
        }
      }
    }
    const files = DEPOTS[id]?.files ?? []
    return {
      depots: req.depots.map((d) => ({
        depotId: d.depotId,
        fileCount: files.length,
        totalBytes: files.reduce((a, f) => a + Buffer.byteLength(f.content), 0),
        matches: [],
        installscripts:
          o.scripts?.[d.depotId] ??
          files.filter((f) => f.script).map((f) => f.filename)
      })),
      skippedDepots: []
    }
  })
  p.scriptRust('depot_job_run', (args: unknown[]) => {
    const job = args[0] as RustDepotJob
    n++
    const id = depotOf(job)
    jobs.push({
      run: runOf.getStore() ?? 1,
      channel: 'depot_job_run',
      depotId: id,
      mode: job.mode,
      ...(job.selectPaths ? { selectPaths: [...job.selectPaths] } : {})
    })
    o.onJob?.(job, n)
    const failed = o.fail?.(job, n)
    if (failed) return outcome(job.jobId, 'error', { acf: null, ...failed })
    const files = DEPOTS[id]?.files ?? []
    if (job.mode === 'verify_only') {
      // Rust's verify_only: every file checked against the manifest, nothing written.
      return outcome(job.jobId, 'completed', {
        acf: null,
        missing: files
          .filter((f) => {
            const path = pathIn(job.installRoot, f.filename)
            return !existsSync(path) || readFileSync(path, 'utf8') !== f.content
          })
          .map((f) => f.filename.replace(/\\/g, '/').toLowerCase())
      })
    }
    const wanted = job.selectPaths ? new Set(job.selectPaths) : null
    for (const f of files) {
      if (wanted && !wanted.has(f.filename)) continue
      const target = pathIn(job.installRoot, f.filename)
      mkdirSync(dirname(target), { recursive: true })
      writeFileSync(target, f.content)
    }
    return outcome(job.jobId, 'completed', { acf: null })
  })
  return jobs
}

// ---------------------------------------------------------------------------------------------
// The step
// ---------------------------------------------------------------------------------------------

interface RedistWorld {
  world: DepotWorld
  jobs: JobRecord[]
  rust: { requestRustInvoke: SteamInstallOracleProfile['requestRustInvoke'] }
  seed: Partial<GoldenSeed>
}

interface WorldOpts extends CmOpts, JobOpts {
  /** Cache files seeded before the run, `<HOME>`-relative. */
  files?: Record<string, string>
  /** The `steamsvc_session_acquire_open` reply (default: an open session). */
  openSession?: unknown
  /** The `steamsvc_session_acquire` replies (default: granted). */
  acquireReplies?: unknown[]
}

const OPEN_SESSION = {
  ok: true,
  leaseId: 7,
  steamId: STEAM_ID64,
  licenses: [{ package_id: 0 }]
}

function redistWorld(p: SteamInstallOracleProfile, o: WorldOpts): RedistWorld {
  const files = seedFiles(p, o.files ?? {})
  const spec = {
    ...cmSpec(o),
    ...(o.acquireReplies ? { acquireReplies: o.acquireReplies } : {})
  }
  scriptCm(p, spec)
  p.scriptRust('steamsvc_session_acquire_open', o.openSession ?? OPEN_SESSION)
  const jobs = scriptJobs(p, o)
  // The installscript read is a steamfiles read: answered from the file, never recorded.
  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    if (channel === 'steamfiles_read_installscript') {
      return Promise.resolve(
        readInstallScriptAnswer((args[0] as { path: string }).path)
      )
    }
    return p.requestRustInvoke(channel as never, args as never)
  }) as SteamInstallOracleProfile['requestRustInvoke']
  return {
    world: depotWorld(p),
    jobs,
    rust: { requestRustInvoke },
    seed: {
      config: { cacheSteamappsDir: `<HOME>/${CACHE}` },
      stores: { cm: spec },
      files
    }
  }
}

/** A path argument as text (the index writer passes strings). */
const asText = (v: unknown): string =>
  typeof v === 'string' ? v : Buffer.isBuffer(v) ? v.toString('utf8') : ''

/** The index write as the TS makes it: the temp file, then the rename over the index. */
function spyIndexWrites(p: SteamInstallOracleProfile): {
  writes: unknown[]
  restore(): void
} {
  const writes: unknown[] = []
  const spell = (path: unknown): string =>
    asText(path)
      .split(`.${process.pid}.`)
      .join('.<PID>.')
      .split(p.home)
      .join('<HOME>')
  const realWrite = fsPromises.writeFile
  const realRename = fsPromises.rename
  const w = jest
    .spyOn(fsPromises, 'writeFile')
    .mockImplementation((path, data, opts) => {
      if (asText(path).includes('gamelib-shared-redist-index.json')) {
        writes.push({ op: 'writeFile', path: spell(path) })
      }
      return realWrite(path, data, opts)
    })
  const r = jest.spyOn(fsPromises, 'rename').mockImplementation((from, to) => {
    if (asText(to).includes('gamelib-shared-redist-index.json')) {
      writes.push({ op: 'rename', from: spell(from), to: spell(to) })
    }
    return realRename(from, to)
  })
  return {
    writes,
    restore: () => {
      w.mockRestore()
      r.mockRestore()
    }
  }
}

const readIndex = (p: SteamInstallOracleProfile): unknown => {
  const path = join(p.home, ...INDEX.split('/'))
  return existsSync(path)
    ? (JSON.parse(readFileSync(path, 'utf8')) as unknown)
    : null
}

interface CallInput {
  optInDepotIds?: string[]
  allowLogon?: boolean
  /** Abort the call's signal before it starts. */
  aborted?: boolean
}

function callOpts(
  p: SteamInstallOracleProfile,
  w: RedistWorld,
  input: CallInput,
  components: string[],
  controller: AbortController
) {
  return {
    installRuntime: w.world.installRuntime,
    steamUser: w.world.steamUser,
    cacheSteamappsDir: join(p.home, ...CACHE.split('/')),
    optInDepotIds: input.optInDepotIds ?? [],
    signal: controller.signal,
    rust: w.rust,
    onComponent: (label: string) => components.push(label),
    ...(input.allowLogon !== undefined ? { allowLogon: input.allowLogon } : {})
  }
}

async function stepDownload(
  p: SteamInstallOracleProfile,
  w: RedistWorld,
  input: CallInput,
  rename: <T>(v: T) => T
): Promise<GoldenStep> {
  const components: string[] = []
  const controller = new AbortController()
  if (input.aborted) controller.abort()
  const spy = spyIndexWrites(p)
  let result: unknown
  try {
    result = await withPlanTimers(p, {}, () =>
      downloadSharedRedistDepots(
        GAME,
        callOpts(p, w, input, components, controller)
      )
    )
  } catch (err) {
    result = thrown(err)
  } finally {
    spy.restore()
  }
  return rename(
    recordStep(
      p,
      'downloadSharedRedistDepots',
      {
        gameAppId: GAME,
        optInDepotIds: input.optInDepotIds ?? [],
        allowLogon: input.allowLogon ?? false,
        aborted: input.aborted ?? false
      },
      {
        result,
        components,
        jobs: w.jobs.splice(0),
        index: readIndex(p),
        indexWrites: spy.writes
      }
    )
  )
}

/** Two calls for the same cache, started together; each runs inside its own run tag. */
async function stepConcurrent(
  p: SteamInstallOracleProfile,
  w: RedistWorld,
  input: CallInput,
  rename: <T>(v: T) => T
): Promise<GoldenStep> {
  const components: string[][] = [[], []]
  const spy = spyIndexWrites(p)
  let results: unknown[]
  try {
    results = await withPlanTimers(p, {}, () =>
      Promise.all(
        [1, 2].map((run) =>
          runOf.run(run, () =>
            downloadSharedRedistDepots(
              GAME,
              callOpts(p, w, input, components[run - 1]!, new AbortController())
            ).catch(thrown)
          )
        )
      )
    )
  } finally {
    spy.restore()
  }
  return rename(
    recordStep(
      p,
      'downloadConcurrent',
      {
        gameAppId: GAME,
        calls: 2,
        optInDepotIds: input.optInDepotIds ?? [],
        allowLogon: input.allowLogon ?? false
      },
      {
        results,
        components,
        jobs: w.jobs.splice(0),
        index: readIndex(p),
        indexWrites: spy.writes
      }
    )
  )
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

interface CaseRun {
  seed?: Partial<GoldenSeed>
  steps: GoldenStep[]
}

interface OracleCase {
  id: string
  tag: GateTag
  run(p: SteamInstallOracleProfile): Promise<CaseRun>
}

const downloadCase = (
  id: string,
  world: WorldOpts,
  input: CallInput = {}
): OracleCase => ({
  id,
  tag: 'none',
  run: async (p) => {
    const w = redistWorld(p, world)
    return {
      seed: w.seed,
      steps: [await stepDownload(p, w, input, createUuidNamer())]
    }
  }
})

const concurrentCase = (id: string, world: WorldOpts): OracleCase => ({
  id,
  tag: 'none',
  run: async (p) => {
    const w = redistWorld(p, world)
    return {
      seed: w.seed,
      steps: [
        await stepConcurrent(p, w, { allowLogon: true }, createUuidNamer())
      ]
    }
  }
})

/** The index file as the cache holds it after one run downloaded `ids`. */
const indexOf = (ids: Record<string, string>): Record<string, string> => ({
  [INDEX]: JSON.stringify(ids, null, 2)
})

/** A depot already in the cache, its index entry naming its current manifest. */
const cachedDepot = (id: string): Record<string, string> => ({
  ...cachedFiles(id),
  ...indexOf({ [id]: DEPOTS[id]!.gid })
})

/** Entries as `readInstallScript` returns them, from the Rust-recorded fixture entries. */
const entriesOf = (name: string): InstallScriptEntry[] =>
  RECORDED[name]!.map((e) => ({
    name: e.name,
    ...(e.hasRunKey !== undefined ? { hasRunKey: e.hasRunKey } : {}),
    minimumHasRunValue: e.minimumHasRunValue,
    processes: e.processes.map((pr) => ({
      process: pr.process,
      ...(pr.command !== undefined ? { command: pr.command } : {})
    })),
    requirementOs: e.requirementOs
  }))

const VC_KEY =
  'HKEY_LOCAL_MACHINE\\Software\\Valve\\Steam\\Apps\\CommonRedist\\vcredist\\2015'
const DX_KEY =
  'HKEY_LOCAL_MACHINE\\Software\\Valve\\Steam\\Apps\\CommonRedist\\DirectX\\Jun2010'
const vcEntry = (
  over: Partial<InstallScriptEntry> = {},
  process = '%INSTALLDIR%\\_CommonRedist\\vcredist\\2015\\vc_redist.x64.exe'
): InstallScriptEntry => ({
  name: 'x64',
  hasRunKey: VC_KEY,
  minimumHasRunValue: 1,
  processes: [{ process, command: '/q /norestart' }],
  requirementOs: null,
  ...over
})

/** Every class `classifySharedRedist` distinguishes, as `{ scriptPath, entries }`. */
const CLASSIFY_VECTORS: Array<[string, string, InstallScriptEntry[] | null]> = [
  ['directx', DX_SCRIPT, entriesOf('228990-directx-jun2010.vdf')],
  ['vcredist-cmd', VC_SCRIPT, entriesOf('228986-vcredist-2015.vdf')],
  [
    'vcredist-exe',
    '_CommonRedist\\vcredist\\2010\\installscript.vdf',
    entriesOf('228983-vcredist-2010.vdf')
  ],
  [
    'vcredist-2022',
    '_CommonRedist\\vcredist\\2022\\installscript.vdf',
    entriesOf('228989-vcredist-2022.vdf')
  ],
  ['dotnet-other', NET_SCRIPT, entriesOf('229004-dotnet-4.5.2.vdf')],
  [
    'dotnet-4.8-other',
    '_CommonRedist\\DotNet\\4.8\\installscript.vdf',
    entriesOf('229007-dotnet-4.8.vdf')
  ],
  [
    'physx-other',
    '_CommonRedist\\PhysX\\9.14.0702\\installscript.vdf',
    entriesOf('229033-physx-9.14.0702.vdf')
  ],
  [
    'forward-slash-path',
    '_CommonRedist/DirectX/Jun2010/installscript.vdf',
    entriesOf('228990-directx-jun2010.vdf')
  ],
  [
    'family-case-insensitive',
    '_CommonRedist\\VCRedist\\2015\\installscript.vdf',
    [vcEntry({ hasRunKey: VC_KEY.replace('vcredist', 'VCRedist') })]
  ],
  ['path-no-match', 'redist\\installscript.vdf', [vcEntry()]],
  [
    'path-too-deep',
    '_CommonRedist\\vcredist\\2015\\x\\installscript.vdf',
    [vcEntry()]
  ],
  ['entries-null', VC_SCRIPT, null],
  ['entries-empty', VC_SCRIPT, []],
  ['duplicate-names', VC_SCRIPT, [vcEntry({ name: 'X64' }), vcEntry()]],
  ['no-has-run-key', VC_SCRIPT, [vcEntry({ hasRunKey: undefined })]],
  ['has-run-key-other-family', VC_SCRIPT, [vcEntry({ hasRunKey: DX_KEY })]],
  ['no-processes', VC_SCRIPT, [vcEntry({ processes: [] })]],
  [
    'process-outside-family',
    VC_SCRIPT,
    [vcEntry({}, '%INSTALLDIR%\\_CommonRedist\\DirectX\\Jun2010\\DXSETUP.exe')]
  ],
  [
    'process-dot-dot',
    VC_SCRIPT,
    [
      vcEntry(
        {},
        '%INSTALLDIR%\\_CommonRedist\\vcredist\\2015\\..\\..\\evil.exe'
      )
    ]
  ],
  [
    'process-cmd-metachar',
    VC_SCRIPT,
    [vcEntry({}, '%INSTALLDIR%\\_CommonRedist\\vcredist\\2015\\a&b.cmd')]
  ],
  [
    'process-second-percent',
    VC_SCRIPT,
    [vcEntry({}, '%INSTALLDIR%\\_CommonRedist\\vcredist\\2015\\%TEMP%.exe')]
  ],
  [
    'vcredist-msi',
    VC_SCRIPT,
    [vcEntry({}, '%INSTALLDIR%\\_CommonRedist\\vcredist\\2015\\vc.msi')]
  ],
  [
    'directx-not-dxsetup',
    DX_SCRIPT,
    [
      {
        name: 'dxsetup',
        hasRunKey: DX_KEY,
        minimumHasRunValue: 1,
        processes: [
          {
            process: '%INSTALLDIR%\\_CommonRedist\\DirectX\\Jun2010\\other.exe'
          }
        ],
        requirementOs: null
      }
    ]
  ],
  ['bare-msiexec', VC_SCRIPT, [vcEntry({}, 'msiexec')]]
]

const CASES: readonly OracleCase[] = [
  // --- the lease
  // DirectX and VC++ 2015 declared: each installscript is fetched alone (select_files), read and
  // classified, the depot downloaded in full, and the index updated once per depot.
  downloadCase(
    'redist--ok-declared-directx-vcredist',
    {},
    { allowLogon: true }
  ),
  // Play (no allowLogon) reuses a session that is already open.
  downloadCase('redist--ok-open-session-reused', {}, { allowLogon: false }),
  downloadCase(
    'redist--offline-no-open-session',
    { openSession: { ok: false, refusal: 'not-signed-in' } },
    { allowLogon: false }
  ),
  downloadCase(
    'redist--offline-logon-refused',
    { acquireReplies: [{ ok: false, refusal: 'not-signed-in' }] },
    { allowLogon: true }
  ),
  // --- the declared set and the policy
  downloadCase('redist--none-declared', { declared: [] }, { allowLogon: true }),
  // .NET is kind `other`: its installscript is fetched and read, then the depot is skipped.
  downloadCase(
    'redist--policy-skip-other-not-opted-in',
    { declared: ['229004', '228990'] },
    { allowLogon: true }
  ),
  downloadCase(
    'redist--opt-in-other-downloaded',
    { declared: ['229004'] },
    { allowLogon: true, optInDepotIds: ['229004'] }
  ),
  downloadCase(
    'redist--skip-two-installscripts',
    { declared: ['228990'], scripts: { '228990': [DX_SCRIPT, VC_SCRIPT] } },
    { allowLogon: true }
  ),
  downloadCase(
    'redist--skip-unsafe-installscript-path',
    {
      declared: ['228990'],
      scripts: { '228990': ['..\\..\\..\\evil\\installscript.vdf'] }
    },
    { allowLogon: true }
  ),
  // The manifest's one installscript is not one (DXSETUP.exe's bytes): it does not parse.
  downloadCase(
    'redist--skip-installscript-does-not-parse',
    {
      declared: ['228990'],
      scripts: { '228990': ['_CommonRedist\\DirectX\\Jun2010\\DXSETUP.exe'] }
    },
    { allowLogon: true }
  ),
  // A 228980 installdir that escapes the cache root (or carries a cmd metacharacter) falls back.
  downloadCase(
    'redist--installdir-rejected-falls-back',
    { declared: ['228990'], installdir: 'Shared & Co' },
    { allowLogon: true }
  ),
  // --- the `failed` list: every declared depot lands in exactly one list
  downloadCase(
    'redist--failed-depot-key',
    { keyReplies: { '228986': [eresultFailure(15)] } },
    { allowLogon: true }
  ),
  downloadCase(
    'redist--failed-no-public-manifest',
    { noManifest: ['228990'] },
    { allowLogon: true }
  ),
  downloadCase(
    'redist--failed-manifest-summary',
    { summaryFails: ['228990'] },
    { allowLogon: true }
  ),
  downloadCase(
    'redist--failed-installscript-download',
    {
      fail: (job) =>
        depotOf(job) === '228990' && job.mode === 'select_files'
          ? { failures: [] }
          : undefined
    },
    { allowLogon: true }
  ),
  downloadCase(
    'redist--failed-full-download',
    {
      fail: (job) =>
        depotOf(job) === '228990' && job.mode === 'install'
          ? { failures: [] }
          : undefined
    },
    { allowLogon: true }
  ),
  downloadCase(
    'redist--aborted-throws',
    { declared: ['228990'] },
    { allowLogon: true, aborted: true }
  ),
  // --- the index (read-modify-write under the index lock, temp then rename)
  // Fast path: the index names the current manifest and verify finds every file.
  downloadCase(
    'redist--index-fast-path-verified',
    { declared: ['228990'], files: cachedDepot('228990') },
    { allowLogon: true }
  ),
  // The index says complete, verify finds DXSETUP.exe gone: the entry is dropped and re-added.
  downloadCase(
    'redist--index-verify-incomplete-redownloads',
    {
      declared: ['228990'],
      files: {
        [cached(DX_SCRIPT)]: DEPOTS['228990']!.files[0]!.content,
        ...indexOf({ '228990': DEPOTS['228990']!.gid })
      }
    },
    { allowLogon: true }
  ),
  // The cached installscript no longer parses: the entry is dropped and the script fetched again.
  downloadCase(
    'redist--index-cached-script-unparseable',
    {
      declared: ['228990'],
      files: {
        ...cachedDepot('228990'),
        [cached(DX_SCRIPT)]: '"installscript" { torn'
      }
    },
    { allowLogon: true }
  ),
  // A stale gid is not the fast path; the write keeps another depot's entry.
  downloadCase(
    'redist--index-rmw-keeps-other-entries',
    {
      declared: ['228990'],
      files: indexOf({ '228990': gid(1), '229999': gid(229999) })
    },
    { allowLogon: true }
  ),
  downloadCase(
    'redist--index-corrupt-json-replaced',
    { declared: ['228990'], files: { [INDEX]: '{"228990": ' } },
    { allowLogon: true }
  ),
  // --- FIFO per depot key: the second call waits, then re-reads the index (fast path)
  concurrentCase('redist--concurrent-same-cache-fifo', {
    declared: ['228990']
  }),
  // --- the installscript read and the classifier twin
  {
    id: 'redist--read-installscript',
    tag: 'none',
    run: async (p) => {
      const files = seedFiles(p, {
        [cached(DX_SCRIPT)]: DEPOTS['228990']!.files[0]!.content,
        [cached(VC_SCRIPT)]: '"installscript" { torn'
      })
      const rust = {
        requestRustInvoke: ((channel: string, args: unknown[]) =>
          channel === 'steamfiles_read_installscript'
            ? Promise.resolve(
                readInstallScriptAnswer((args[0] as { path: string }).path)
              )
            : p.requestRustInvoke(
                channel as never,
                args as never
              )) as SteamInstallOracleProfile['requestRustInvoke']
      }
      const steps: GoldenStep[] = []
      for (const rel of [
        cached(DX_SCRIPT),
        cached(VC_SCRIPT),
        cached(NET_SCRIPT)
      ]) {
        const path = join(p.home, ...rel.split('/'))
        steps.push(
          recordStep(
            p,
            'readInstallScript',
            { path },
            await readInstallScript(rust, path)
          )
        )
      }
      return { seed: { files }, steps }
    }
  },
  {
    id: 'redist--classify-vectors',
    tag: 'none',
    run: (p) =>
      Promise.resolve({
        steps: CLASSIFY_VECTORS.map(([vector, scriptPath, entries]) =>
          recordStep(
            p,
            'classifySharedRedist',
            { vector, scriptPath, entries },
            classifySharedRedist(scriptPath, entries)
          )
        )
      })
  }
]

const CASE_IDS = CASES.map((c) => c.id)

describe(`steam install oracle: ${FAMILY}`, () => {
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(CASES.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
    '%s',
    async (_id, c) => {
      await withSteamInstallOracleProfile(async (p) => {
        const { seed, steps } = await c.run(p)
        for (const step of steps.filter((st) => st.op.startsWith('download'))) {
          const r = step.result as {
            jobs?: JobRecord[]
            indexWrites?: Array<{ op: string; path?: string; from?: string }>
          }
          // T-90.1-20: every index write is a temp file renamed over the index, in that order.
          const writes = r.indexWrites ?? []
          for (let i = 0; i < writes.length; i += 2) {
            expect(writes[i]?.op).toBe('writeFile')
            expect(writes[i + 1]).toMatchObject({
              op: 'rename',
              from: writes[i]?.path
            })
          }
          if (step.op === 'downloadConcurrent') {
            // D-09 FIFO: the second call's first job starts after the first call's last job.
            const runs = (r.jobs ?? [])
              .map((j, i) => ({ ...j, i }))
              .filter((j) => j.channel === 'depot_job_run')
            const lastOfFirst = Math.max(
              ...runs.filter((j) => j.run === 1).map((j) => j.i)
            )
            const firstOfSecond = Math.min(
              ...runs.filter((j) => j.run === 2).map((j) => j.i)
            )
            expect(firstOfSecond).toBeGreaterThan(lastOfFirst)
          }
        }
        writeOrCompareGolden(
          FAMILY,
          c.id,
          goldenCase(p, {
            family: FAMILY,
            case: c.id,
            tag: c.tag,
            seed,
            steps
          }),
          MODE
        )
      })
    }
  )

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, REDIST_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, REDIST_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, REDIST_FLOOR)
  })
})

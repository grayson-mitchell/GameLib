/**
 * The Steam install job oracle (Phase 90.1, D-14): the golden/install_job and golden/bridge_job
 * families.
 *
 * golden/install_job records what `gamelib-depot` receives and how its answer maps back, for the
 * Rust `job.rs` (90.1-12):
 *  - `buildDepotJob` (`depotRust/jobBuilder.ts`) JSON for each `RustJobMode`, the collision order
 *    (`orderRefsForCollisions` over depot ids whose string and numeric orders differ, Headline 8),
 *    the host mapping (`toRustHosts`, `httpsSupport`, the widened `useTokenAuth` gate) and an update's
 *    finalize spec (`allowFullOwnership`, `betaKey`, `fromManifest` from `oldGidByDepot`, retired
 *    depots). These steps call no Rust.
 *  - `downloadSteamDepotsRust` (`depotRust/install.ts`) over a scripted CM and a scripted
 *    `depot_job_run` / `depot_finalize`: done (with one manifest request code asked for mid-job),
 *    a classified error, cancelled, the `skippedDepots` rule, the zero-depot finalize (done, and
 *    cancelled over an installed manifest), an abort raced against a committed update (done) and
 *    against a finished job (cancelled, D-UAT-09), and a refused lease.
 *
 * golden/bridge_job records the bridge-side job entry points 90.1-18 ports (`bridge_ops.rs`):
 * `downloadSteamDepotsRust` as the bridge update with a delta (the planning and committing contexts),
 * `verifyInstalledDepotsRust`, `downloadSelectedDepotFilesRust` and `resumeVerifyRust`.
 *
 * A job's own Rust work is scripted: `depot_job_run` answers from the case, and while it "runs" the
 * case may call back the way the shell's host does (a manifest request code through the job's
 * registered refresher, job events through the registry) or abort. Every key is synthetic
 * (T-90.1-11) and every `randomUUID` job id records as `<UUID-n>`. Every case runs in a fresh fake
 * HOME (D-20). `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records, the default compares.
 */
import { join } from 'path'
import { existsSync, readFileSync } from 'fs'
import * as planModule from 'backend/storeManagers/steam/depot/plan'
import { buildDepotJob } from 'backend/storeManagers/steam/depotRust/jobBuilder'
import { downloadSteamDepotsRust } from 'backend/storeManagers/steam/depotRust/install'
import { verifyInstalledDepotsRust } from 'backend/storeManagers/steam/depotRust/verify'
import {
  downloadSelectedDepotFilesRust,
  resumeVerifyRust
} from 'backend/storeManagers/steam/depotRust/secondary'
import type { ContentServerHostMeta } from 'backend/storeManagers/steam/depot/contentServers'
import type {
  RustDepotJob,
  RustFinalizeSpec,
  RustJobEvent,
  RustJobMode,
  RustOutcome
} from 'backend/storeManagers/steam/depotRust/types'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  normalisePaths,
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
  depotOptions,
  depotWorld,
  eresultFailure,
  gid,
  scriptCm,
  STEAM_ID64,
  STEAMAPPS,
  synthKey,
  thrown,
  withPlanTimers,
  type CmSpec,
  type DepotOptsInput,
  type DepotWorld
} from './steamInstallCm'

const MODE = steamInstallGoldenMode()

/**
 * The floors the test itself carries (82 D-05): lowering a `MANIFEST.json` alone cannot weaken
 * them. The recorded counts are the floors.
 */
export const INSTALL_JOB_FLOOR = 15
export const BRIDGE_JOB_FLOOR = 8

const APP_ID = '100'

// ---------------------------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------------------------

/** Windows depots on a public branch at build 9001 (and a `beta` branch at 9002), all owned. */
const appSpec = (depotIds: number[], extra: Partial<CmSpec> = {}): CmSpec => {
  const depots: Record<string, unknown> = {}
  for (const id of depotIds) {
    depots[String(id)] = depot(gid(id), id * 10, {
      config: { oslist: 'windows' }
    })
  }
  depots.branches = {
    public: { buildid: '9001' },
    beta: { buildid: '9002' }
  }
  return {
    apps: {
      [APP_ID]: {
        appinfo: { common: { name: 'Oracle Game' }, depots },
        depotOrder: depotIds.map(String)
      }
    },
    packages: { '1000': { appids: [100], depotids: depotIds } },
    ...extra
  }
}

/** An installed ACF for app 100 with its InstalledDepots, as Steam writes it. */
function acfInstalled(
  buildid: string,
  depots: Array<{ id: string; manifest: string; size: string; dlc?: string }>
): string {
  const lines = [
    '"AppState"',
    '{',
    `\t"appid"\t\t"${APP_ID}"`,
    '\t"name"\t\t"Oracle Game"',
    '\t"StateFlags"\t\t"4"',
    '\t"installdir"\t\t"Oracle Game"',
    `\t"buildid"\t\t"${buildid}"`,
    '\t"InstalledDepots"',
    '\t{'
  ]
  for (const d of depots) {
    lines.push(
      `\t\t"${d.id}"`,
      '\t\t{',
      `\t\t\t"manifest"\t\t"${d.manifest}"`,
      `\t\t\t"size"\t\t"${d.size}"`
    )
    if (d.dlc) lines.push(`\t\t\t"dlcappid"\t\t"${d.dlc}"`)
    lines.push('\t\t}')
  }
  lines.push('\t}', '\t"UserConfig"', '\t{', '\t\t"language"\t\t"english"')
  lines.push('\t}', '}', '')
  return lines.join('\n')
}

const ACF_PATH = `${STEAMAPPS}/appmanifest_${APP_ID}.acf`

/** The windows/english options most cases install with. */
const WIN: DepotOptsInput = { os: 'windows', language: 'english' }

/** A Rust outcome with every field at its quiet default. */
function outcome(
  jobId: string,
  status: RustOutcome['status'],
  extra: Partial<RustOutcome> = {}
): RustOutcome {
  return {
    jobId,
    status,
    failures: [],
    allFilesVerified: status === 'completed',
    allModesApplied: status === 'completed',
    attemptedDepots: [],
    skippedDepots: [],
    acf:
      status === 'completed' ? { stateFlags: '4', sizeOnDisk: '4096' } : null,
    missing: null,
    files: null,
    stats: {
      bytesFetched: status === 'completed' ? 4096 : 0,
      chunksFetched: status === 'completed' ? 4 : 0,
      containers: { vz: 0, vsza: 0, pk: 0 },
      machoExecApplied: 0,
      shebangExecApplied: 0,
      pathCollisions: 0,
      elapsedMs: 1200
    },
    ...extra
  }
}

/** One Rust failure record. */
const failure = (
  kind: string,
  message: string,
  extra: Record<string, unknown> = {}
): RustOutcome['failures'][number] =>
  ({
    file: null,
    kind,
    message,
    code: null,
    eresult: null,
    httpStatus: null,
    scope: null,
    msSinceProgress: null,
    ...extra
  }) as RustOutcome['failures'][number]

/** Seeds `steam_store/config.json` with the signed-in SteamID (so `lastOwner` is set). */
function seedSteamId(p: SteamInstallOracleProfile): unknown {
  const store = p.stores.steam.configStore as unknown as {
    set(key: string, value: unknown): void
  }
  store.set('userData', { steamId: STEAM_ID64 })
  // The store write is the seed, not a step's file change: restart the file baseline after it.
  seedFiles(p, {})
  const file = join(p.userData, 'steam_store', 'config.json')
  return existsSync(file)
    ? normalisePaths(JSON.parse(readFileSync(file, 'utf8')) as unknown, p.home)
    : null
}

// ---------------------------------------------------------------------------------------------
// buildDepotJob (pure)
// ---------------------------------------------------------------------------------------------

interface JobRefInput {
  depotId: string
  gid: string
  ownerAppId: string
  appinfoRank?: number
}

interface BuildJobInput {
  appId: string
  mode: RustJobMode
  /** `<HOME>`-relative install root. */
  installRoot: string
  refs: JobRefInput[]
  hosts: {
    hosts: string[]
    weightedLoads: Array<[string, number]>
    hostMeta: Array<[string, ContentServerHostMeta]>
  }
  finalize: RustFinalizeSpec | null
  selectPaths?: string[]
  oldGidByDepot?: Array<[string, string]>
  retiredDepots?: JobRefInput[]
}

const toRef = (r: JobRefInput) => ({
  ...r,
  key: Buffer.from(synthKey(r.depotId), 'hex')
})

function stepBuildJob(
  p: SteamInstallOracleProfile,
  input: BuildJobInput
): GoldenStep {
  const job = buildDepotJob({
    appId: input.appId,
    mode: input.mode,
    installRoot: join(p.home, ...input.installRoot.split('/')),
    refs: input.refs.map(toRef),
    hosts: {
      hosts: input.hosts.hosts,
      weightedLoads: new Map(input.hosts.weightedLoads),
      hostMeta: new Map(input.hosts.hostMeta)
    },
    finalize: input.finalize,
    ...(input.selectPaths ? { selectPaths: input.selectPaths } : {}),
    ...(input.oldGidByDepot
      ? { oldGidByDepot: new Map(input.oldGidByDepot) }
      : {}),
    ...(input.retiredDepots
      ? { retiredDepots: input.retiredDepots.map(toRef) }
      : {})
  })
  return recordStep(p, 'buildDepotJob', input, job)
}

const INSTALL_ROOT = `${STEAMAPPS}/common/Oracle Game`

const TWO_HOSTS: BuildJobInput['hosts'] = {
  hosts: ['cdn-a.oracle.invalid', 'cache-b.oracle.invalid'],
  weightedLoads: [
    ['cdn-a.oracle.invalid', 130],
    ['cache-b.oracle.invalid', 200]
  ],
  hostMeta: [
    [
      'cdn-a.oracle.invalid',
      { httpsSupport: 'mandatory', usetokenauth: false, type: 'CDN' }
    ],
    [
      'cache-b.oracle.invalid',
      { httpsSupport: 'optional', usetokenauth: false, type: 'SteamCache' }
    ]
  ]
}

const finalizeSpec = (
  p: SteamInstallOracleProfile,
  extra: Partial<RustFinalizeSpec> = {}
): RustFinalizeSpec => ({
  steamappsDir: join(p.home, ...STEAMAPPS.split('/')),
  installdir: 'Oracle Game',
  name: 'Oracle Game',
  buildid: '9001',
  lastOwner: STEAM_ID64,
  allowFullOwnership: true,
  ...extra
})

// ---------------------------------------------------------------------------------------------
// Job runs over a scripted depot_job_run
// ---------------------------------------------------------------------------------------------

/** What a scripted job may do while it "runs": the shell host's callbacks, and an abort. */
interface JobCtx {
  abort(): void
  /** The job's registered request-code refresher, as the shell's host calls it. */
  requestCode(depotId: string, manifestId: string): Promise<string | null>
  /** Sends one job event through the registry (seq counts up from 0 per job). */
  emit(body: Record<string, unknown>): void
}

interface JobScript {
  /** The `depot_job_run` reply, from the job and the run context. */
  run?(job: RustDepotJob, ctx: JobCtx): unknown
  /** The `depot_finalize` reply (default: an ACF written with the requested flags). */
  finalize?(req: { outcome: string | null }): unknown
  /** The `depot_manifest_summary` reply. */
  summary?: (req: unknown) => unknown
  /** Abort once the plan has been built (after its last abort check, before the job). */
  abortAfterPlan?: boolean
}

function scriptJob(
  p: SteamInstallOracleProfile,
  world: DepotWorld,
  controller: AbortController,
  script: JobScript
): void {
  p.scriptRust('depot_job_cancel', { cancelled: true })
  p.scriptRust('depot_job_run', async (args: unknown[]) => {
    const job = args[0] as RustDepotJob
    let seq = 0
    const ctx: JobCtx = {
      abort: () => controller.abort(),
      requestCode: (depotId, manifestId) => {
        const entry = world.installRuntime.depotJobs.lookupActiveDepotJob(
          job.jobId
        )
        if (!entry) throw new Error(`no active job ${job.jobId}`)
        return entry.refreshRequestCode(depotId, manifestId)
      },
      emit: (body) => {
        world.installRuntime.depotJobs.dispatchDepotJobEvent({
          jobId: job.jobId,
          seq: seq++,
          ...body
        } as RustJobEvent)
      }
    }
    return script.run
      ? await script.run(job, ctx)
      : outcome(job.jobId, 'completed')
  })
  p.scriptRust('depot_finalize', (args: unknown[]) => {
    const req = args[0] as { outcome: string | null }
    if (script.finalize) return script.finalize(req)
    return {
      acf: {
        path: join(p.home, ...ACF_PATH.split('/')),
        stateFlags: 4,
        sizeOnDisk: '0'
      }
    }
  })
  if (script.summary) {
    const summary = script.summary
    p.scriptRust('depot_manifest_summary', (args: unknown[]) =>
      summary(args[0])
    )
  }
}

type EntryPoint = (
  appId: string,
  opts: ReturnType<typeof depotOptions>,
  world: DepotWorld,
  extra?: Record<string, unknown>
) => Promise<unknown>

interface RunInput {
  appId: string
  opts: DepotOptsInput
  /** Entry-point arguments beyond the depot options (recorded as they are). */
  extra?: Record<string, unknown>
}

async function stepRun(
  p: SteamInstallOracleProfile,
  op: string,
  spec: CmSpec,
  input: RunInput,
  script: JobScript,
  entry: EntryPoint
): Promise<GoldenStep> {
  const controller = new AbortController()
  scriptCm(p, spec)
  const world = depotWorld(p)
  scriptJob(p, world, controller, script)
  const opts = depotOptions(p, world, input.opts, controller.signal)
  let restore: (() => void) | null = null
  if (script.abortAfterPlan) {
    const real = planModule.buildDepotRefs
    const spy = jest
      .spyOn(planModule, 'buildDepotRefs')
      .mockImplementation(async (...a) => {
        const refs = await real(...a)
        controller.abort()
        return refs
      })
    restore = () => spy.mockRestore()
  }
  try {
    const result = await withPlanTimers(p, {}, async () => {
      try {
        return await entry(input.appId, opts, world, input.extra)
      } catch (err) {
        return thrown(err)
      }
    })
    return recordStep(p, op, input, result)
  } finally {
    restore?.()
  }
}

const install: EntryPoint = (appId, opts) =>
  downloadSteamDepotsRust(appId, opts)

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

/** A job-run case: the SteamID seeded, then one run; the seed holds the CM spec and any files. */
async function runCase(
  p: SteamInstallOracleProfile,
  op: string,
  spec: CmSpec,
  input: RunInput,
  script: JobScript,
  entry: EntryPoint,
  files: Record<string, string> = {}
): Promise<CaseRun> {
  const config = seedSteamId(p)
  const seeded = seedFiles(p, files)
  const step = await stepRun(p, op, spec, input, script, entry)
  return {
    seed: { config, stores: { cm: spec }, files: seeded },
    steps: [step]
  }
}

const pure = (
  step: (p: SteamInstallOracleProfile) => GoldenStep
): ((p: SteamInstallOracleProfile) => Promise<CaseRun>) => {
  return (p) => Promise.resolve({ steps: [step(p)] })
}

const INSTALL_JOB_CASES: OracleCase[] = [
  // --- buildDepotJob

  {
    // Owner 100's ranked refs sort by appinfoRank (123, 7, 45: string order 123, 45, 7 and numeric
    // order 7, 45, 123 both differ), its unranked 9 follows; owner 500's group keeps its own order.
    id: 'install_job--job-ref-order-collisions',
    tag: 'refresh-during-install',
    run: pure((p) =>
      stepBuildJob(p, {
        appId: APP_ID,
        mode: 'install',
        installRoot: INSTALL_ROOT,
        refs: [
          { depotId: '7', gid: gid(7), ownerAppId: '100', appinfoRank: 1 },
          { depotId: '45', gid: gid(45), ownerAppId: '100', appinfoRank: 2 },
          { depotId: '600', gid: gid(600), ownerAppId: '500', appinfoRank: 1 },
          { depotId: '9', gid: gid(9), ownerAppId: '100' },
          { depotId: '123', gid: gid(123), ownerAppId: '100', appinfoRank: 0 },
          { depotId: '502', gid: gid(502), ownerAppId: '500', appinfoRank: 0 }
        ],
        hosts: TWO_HOSTS,
        finalize: finalizeSpec(p)
      })
    )
  },
  {
    // toRustHosts: httpsSupport carried as given, useTokenAuth from usetokenauth OR type CDN, a host
    // with no metadata or load maps to nulls and false.
    id: 'install_job--job-host-mapping',
    tag: 'refresh-during-install',
    run: pure((p) =>
      stepBuildJob(p, {
        appId: APP_ID,
        mode: 'install',
        installRoot: INSTALL_ROOT,
        refs: [{ depotId: '101', gid: gid(101), ownerAppId: '100' }],
        hosts: {
          hosts: [
            'cdn-a.oracle.invalid',
            'cache-b.oracle.invalid',
            'token-c.oracle.invalid',
            'bare-d.oracle.invalid'
          ],
          weightedLoads: [
            ['cdn-a.oracle.invalid', 130],
            ['token-c.oracle.invalid', 0]
          ],
          hostMeta: [
            [
              'cdn-a.oracle.invalid',
              { httpsSupport: 'mandatory', usetokenauth: false, type: 'CDN' }
            ],
            [
              'cache-b.oracle.invalid',
              {
                httpsSupport: 'optional',
                usetokenauth: false,
                type: 'SteamCache'
              }
            ],
            [
              'token-c.oracle.invalid',
              { usetokenauth: true, type: 'SteamCache' }
            ]
          ]
        },
        finalize: finalizeSpec(p)
      })
    )
  },
  {
    // An update's job: fromManifest for each installed depot (null for the added 103), the old-GID
    // retired depot 102, and a finalize on the beta branch.
    id: 'install_job--job-update-finalize-spec',
    tag: 'update-badge',
    run: pure((p) =>
      stepBuildJob(p, {
        appId: APP_ID,
        mode: 'install',
        installRoot: INSTALL_ROOT,
        refs: [
          { depotId: '101', gid: gid(1011), ownerAppId: '100', appinfoRank: 0 },
          { depotId: '103', gid: gid(103), ownerAppId: '100', appinfoRank: 1 }
        ],
        hosts: TWO_HOSTS,
        finalize: finalizeSpec(p, { buildid: '9002', betaKey: 'beta' }),
        oldGidByDepot: [
          ['101', gid(101)],
          ['102', gid(102)]
        ],
        retiredDepots: [{ depotId: '102', gid: gid(102), ownerAppId: '100' }]
      })
    )
  },
  {
    // The verify_only mode: the same refs and hosts, no selectPaths.
    id: 'install_job--job-mode-verify-only',
    tag: 'crash-boot-reconcile',
    run: pure((p) =>
      stepBuildJob(p, {
        appId: APP_ID,
        mode: 'verify_only',
        installRoot: INSTALL_ROOT,
        refs: [{ depotId: '101', gid: gid(101), ownerAppId: '100' }],
        hosts: TWO_HOSTS,
        finalize: finalizeSpec(p)
      })
    )
  },
  {
    // The select_files mode: selectPaths as given, no finalize.
    id: 'install_job--job-mode-select-files',
    tag: 'refresh-during-install',
    run: pure((p) =>
      stepBuildJob(p, {
        appId: APP_ID,
        mode: 'select_files',
        installRoot: INSTALL_ROOT,
        refs: [{ depotId: '101', gid: gid(101), ownerAppId: '100' }],
        hosts: TWO_HOSTS,
        finalize: null,
        selectPaths: ['bin\\steam_api64.dll', 'bin\\steam_api.dll']
      })
    )
  },

  // --- downloadSteamDepotsRust: outcomes

  {
    // One install job; mid-job the crate asks for depot 102's manifest request code through the
    // registered refresher, which reads it under the owner app and the plan's branch.
    id: 'install_job--outcome-done',
    tag: 'refresh-during-install',
    run: (p) =>
      runCase(
        p,
        'downloadSteamDepotsRust',
        appSpec([101, 102]),
        { appId: APP_ID, opts: WIN },
        {
          run: async (job, ctx) => {
            await ctx.requestCode('102', gid(102))
            return outcome(job.jobId, 'completed', {
              attemptedDepots: [
                { depotId: '101', gid: gid(101), size: 1010 },
                { depotId: '102', gid: gid(102), size: 1020 }
              ]
            })
          }
        },
        install
      )
  },
  {
    // A Rust error outcome maps through the shared classifier (disk_full: the diskFull copy).
    id: 'install_job--outcome-error-classified',
    tag: 'refresh-during-install',
    run: (p) =>
      runCase(
        p,
        'downloadSteamDepotsRust',
        appSpec([101]),
        { appId: APP_ID, opts: WIN },
        {
          run: (job) =>
            outcome(job.jobId, 'error', {
              failures: [
                failure('disk_full', 'ENOSPC: no space left on device', {
                  file: 'bin/game.exe'
                })
              ]
            })
        },
        install
      )
  },
  {
    // A cancelled job (the crate's own cancel) reports cancelled.
    id: 'install_job--outcome-cancelled',
    tag: 'refresh-during-install',
    run: (p) =>
      runCase(
        p,
        'downloadSteamDepotsRust',
        appSpec([101]),
        { appId: APP_ID, opts: WIN },
        { run: (job) => outcome(job.jobId, 'cancelled') },
        install
      )
  },
  {
    // Every depot refused at the manifest (EResult 40): manifest-level skips equal the depot count,
    // so no skipped list is reported and the error is the job's.
    id: 'install_job--skipped-depots-all-manifest-level',
    tag: 'refresh-during-install',
    run: (p) =>
      runCase(
        p,
        'downloadSteamDepotsRust',
        appSpec([101, 102]),
        { appId: APP_ID, opts: WIN },
        {
          run: (job) =>
            outcome(job.jobId, 'error', {
              skippedDepots: ['101', '102'],
              failures: [
                failure('manifest_unavailable', 'every depot was blocked', {
                  eresult: 40,
                  scope: 'run'
                })
              ]
            })
        },
        install
      )
  },
  {
    // A key-level skip (103, EResult 40 in the plan) and a manifest-level skip (102) join, key-level
    // first, on a completed job.
    id: 'install_job--skipped-depots-key-and-manifest',
    tag: 'refresh-during-install',
    run: (p) =>
      runCase(
        p,
        'downloadSteamDepotsRust',
        appSpec([101, 102, 103], {
          keyReplies: { '103': [eresultFailure(40)] }
        }),
        { appId: APP_ID, opts: WIN },
        {
          run: (job) =>
            outcome(job.jobId, 'completed', { skippedDepots: ['102'] })
        },
        install
      )
  },
  {
    // No owned depot: no job, an honest empty finalize (outcome null) and done.
    id: 'install_job--zero-depot-finalize-done',
    tag: 'refresh-during-install',
    run: (p) =>
      runCase(
        p,
        'downloadSteamDepotsRust',
        appSpec([101], {
          packages: { '1000': { appids: [100], depotids: [] } }
        }),
        { appId: APP_ID, opts: WIN },
        {},
        install
      )
  },
  {
    // No owned depot and an abort that lands after the plan's last check: the empty finalize is
    // sent as cancelled, Rust keeps the installed manifest (preserved), and the run reports cancelled.
    id: 'install_job--zero-depot-finalize-cancelled-preserved',
    tag: 'crash-boot-reconcile',
    run: (p) =>
      runCase(
        p,
        'downloadSteamDepotsRust',
        appSpec([101], {
          packages: { '1000': { appids: [100], depotids: [] } }
        }),
        { appId: APP_ID, opts: WIN },
        {
          abortAfterPlan: true,
          finalize: () => ({ preserved: true, stateFlags: 4 })
        },
        install,
        {
          [ACF_PATH]: acfInstalled('9000', [
            { id: '101', manifest: gid(1010), size: '1010' }
          ])
        }
      )
  },
  {
    // An update whose abort races the committed delta: the cancel is sent, and the run still
    // reports done so the follow-ups run.
    id: 'install_job--abort-raced-committed-update',
    tag: 'update-badge',
    run: (p) =>
      runCase(
        p,
        'downloadSteamDepotsRust',
        appSpec([101]),
        {
          appId: APP_ID,
          opts: { ...WIN, oldGidByDepot: [['101', gid(1010)]] }
        },
        {
          run: (job, ctx) => {
            ctx.abort()
            return outcome(job.jobId, 'completed', {
              delta: {
                mode: 'chunk',
                changedFiles: ['bin/game.exe'],
                removedFiles: [],
                reusedBytes: 2048,
                cdnBytes: 2048,
                peakBytes: 4096,
                committed: true
              }
            })
          }
        },
        install,
        {
          [ACF_PATH]: acfInstalled('9000', [
            { id: '101', manifest: gid(1010), size: '1010' }
          ])
        }
      )
  },
  {
    // An abort that races a job that finished anyway reports cancelled (D-UAT-09).
    id: 'install_job--abort-raced-finished-job',
    tag: 'refresh-during-install',
    run: (p) =>
      runCase(
        p,
        'downloadSteamDepotsRust',
        appSpec([101]),
        { appId: APP_ID, opts: WIN },
        {
          run: (job, ctx) => {
            ctx.abort()
            return outcome(job.jobId, 'completed')
          }
        },
        install
      )
  },
  {
    // A refused lease: no plan, no job, the signIn classification.
    id: 'install_job--lease-refused',
    tag: 'refresh-during-install',
    run: (p) =>
      runCase(
        p,
        'downloadSteamDepotsRust',
        appSpec([101], {
          acquireReplies: [{ ok: false, refusal: 'not-signed-in' }]
        }),
        { appId: APP_ID, opts: WIN },
        {},
        install
      )
  }
]

const BRIDGE_JOB_CASES: OracleCase[] = [
  {
    // The bridge update: a delta from the installed GIDs, 102 dropped by the new build and retired
    // under its old GID; the job reports the planning and committing stages and a committed delta.
    id: 'bridge_job--update-delta',
    tag: 'update-badge',
    run: (p) =>
      runCase(
        p,
        'downloadSteamDepotsRust',
        appSpec([101]),
        {
          appId: APP_ID,
          opts: {
            ...WIN,
            oldGidByDepot: [
              ['101', gid(1010)],
              ['102', gid(1020)]
            ]
          }
        },
        {
          run: (job, ctx) => {
            ctx.emit({ kind: 'stage', stage: 'delta_planning' })
            ctx.emit({
              kind: 'planned',
              totalBytes: 4096,
              totalFiles: 2,
              depots: [{ depotId: '101', gid: gid(101), size: 1010 }]
            })
            ctx.emit({ kind: 'stage', stage: 'delta_committing' })
            return outcome(job.jobId, 'completed', {
              delta: {
                mode: 'chunk',
                changedFiles: ['bin/game.exe'],
                removedFiles: ['bin/old.dll'],
                reusedBytes: 2048,
                cdnBytes: 2048,
                peakBytes: 4096,
                committed: true
              }
            })
          }
        },
        install,
        {
          [ACF_PATH]: acfInstalled('9000', [
            { id: '101', manifest: gid(1010), size: '1010' },
            { id: '102', manifest: gid(1020), size: '1020' }
          ])
        }
      )
  },
  {
    // Bridge Verify over a clean tree: an install-mode job pinned to the installed GIDs (the
    // installed DLC depot 701, not in the plan, gets its key under DLC app 700), finalized with the
    // installed buildid; the card reads 'repairing'.
    id: 'bridge_job--verify-clean',
    tag: 'update-badge',
    run: (p) =>
      runCase(
        p,
        'verifyInstalledDepotsRust',
        appSpec([101]),
        {
          appId: APP_ID,
          opts: WIN,
          extra: {
            installed: {
              buildid: '9000',
              depots: [
                { depotId: '101', manifest: gid(1010), size: '1010' },
                {
                  depotId: '701',
                  manifest: gid(7010),
                  size: '7010',
                  dlcAppId: '700'
                }
              ]
            }
          }
        },
        {
          run: (job, ctx) => {
            ctx.emit({
              kind: 'planned',
              totalBytes: 0,
              totalFiles: 2,
              depots: []
            })
            return outcome(job.jobId, 'completed', {
              stats: {
                ...outcome(job.jobId, 'completed').stats,
                bytesFetched: 0,
                chunksFetched: 0
              }
            })
          }
        },
        verifyEntry
      )
  },
  {
    // Bridge Verify over a damaged tree: the job re-fetches the chunks whose bytes failed and
    // completes.
    id: 'bridge_job--verify-damaged',
    tag: 'update-badge',
    run: (p) =>
      runCase(
        p,
        'verifyInstalledDepotsRust',
        appSpec([101]),
        {
          appId: APP_ID,
          opts: WIN,
          extra: {
            installed: {
              buildid: '9000',
              depots: [{ depotId: '101', manifest: gid(1010), size: '1010' }]
            }
          }
        },
        {
          run: (job, ctx) => {
            ctx.emit({
              kind: 'planned',
              totalBytes: 2048,
              totalFiles: 1,
              depots: [{ depotId: '101', gid: gid(1010), size: 1010 }]
            })
            return outcome(job.jobId, 'completed', {
              stats: {
                ...outcome(job.jobId, 'completed').stats,
                bytesFetched: 2048,
                chunksFetched: 2
              }
            })
          }
        },
        verifyEntry
      )
  },
  {
    // Bridge Verify when the installed manifest is no longer served: the job's
    // manifest_unavailable failure maps through the classifier.
    id: 'bridge_job--verify-missing-manifest',
    tag: 'update-badge',
    run: (p) =>
      runCase(
        p,
        'verifyInstalledDepotsRust',
        appSpec([101]),
        {
          appId: APP_ID,
          opts: WIN,
          extra: {
            installed: {
              buildid: '9000',
              depots: [{ depotId: '101', manifest: gid(1010), size: '1010' }]
            }
          }
        },
        {
          run: (job) =>
            outcome(job.jobId, 'error', {
              failures: [
                failure('manifest_unavailable', 'manifest not found', {
                  eresult: 9,
                  scope: 'run'
                })
              ]
            })
        },
        verifyEntry
      )
  },
  {
    // The original-DLL restore: one select_files job with the path list, the fetched files returned.
    id: 'bridge_job--select-files-ok',
    tag: 'update-badge',
    run: (p) =>
      runCase(
        p,
        'downloadSelectedDepotFilesRust',
        appSpec([101]),
        {
          appId: APP_ID,
          opts: WIN,
          extra: { selectPaths: ['bin\\steam_api64.dll'] }
        },
        {
          run: (job) =>
            outcome(job.jobId, 'completed', {
              acf: null,
              files: [
                {
                  filename: 'bin\\steam_api64.dll',
                  size: 2048,
                  sha1: 'da39a3ee5e6b4b0d3255bfef95601890afd80709'
                }
              ]
            })
        },
        selectEntry
      )
  },
  {
    // A path outside the depot root: the TS sends it as given and the crate refuses it
    // (path_traversal), which maps to an error result with no files.
    id: 'bridge_job--select-files-path-outside-refused',
    tag: 'update-badge',
    run: (p) =>
      runCase(
        p,
        'downloadSelectedDepotFilesRust',
        appSpec([101]),
        {
          appId: APP_ID,
          opts: WIN,
          extra: { selectPaths: ['..\\..\\outside.dll'] }
        },
        {
          run: (job) =>
            outcome(job.jobId, 'error', {
              failures: [
                failure(
                  'path_traversal',
                  'path traversal: ..\\..\\outside.dll',
                  {
                    file: '..\\..\\outside.dll'
                  }
                )
              ]
            })
        },
        selectEntry
      )
  },
  {
    // The startup resume: one verify_only job finalized with full-ownership allowed; Rust wrote the
    // honest ACF.
    id: 'bridge_job--resume-verify',
    tag: 'crash-boot-reconcile',
    run: (p) =>
      runCase(
        p,
        'resumeVerifyRust',
        appSpec([101]),
        { appId: APP_ID, opts: WIN, extra: { name: 'Oracle Game' } },
        {
          run: (job) =>
            outcome(job.jobId, 'completed', {
              missing: [],
              acf: { stateFlags: '4', sizeOnDisk: '1010' }
            })
        },
        resumeEntry
      )
  },
  {
    // The resume job fails before finalize (every manifest blocked, no ACF): it rejects so the
    // caller writes the honest-empty finalize.
    id: 'bridge_job--resume-verify-failed-before-finalize',
    tag: 'crash-boot-reconcile',
    run: (p) =>
      runCase(
        p,
        'resumeVerifyRust',
        appSpec([101]),
        { appId: APP_ID, opts: WIN, extra: { name: 'Oracle Game' } },
        {
          run: (job) =>
            outcome(job.jobId, 'error', {
              acf: null,
              skippedDepots: ['101'],
              failures: [
                failure('manifest_unavailable', 'every depot was blocked', {
                  eresult: 40,
                  scope: 'run'
                })
              ]
            })
        },
        resumeEntry
      )
  }
]

function verifyEntry(
  appId: string,
  opts: ReturnType<typeof depotOptions>,
  _world: DepotWorld,
  extra?: Record<string, unknown>
): Promise<unknown> {
  const installed = extra?.installed as {
    buildid: string | undefined
    depots: Array<{
      depotId: string
      manifest: string
      size: string
      dlcAppId?: string
    }>
  }
  return verifyInstalledDepotsRust(appId, { ...opts, installed })
}

function selectEntry(
  appId: string,
  opts: ReturnType<typeof depotOptions>,
  _world: DepotWorld,
  extra?: Record<string, unknown>
): Promise<unknown> {
  return downloadSelectedDepotFilesRust(appId, {
    ...opts,
    selectPaths: extra?.selectPaths as string[]
  })
}

function resumeEntry(
  appId: string,
  opts: ReturnType<typeof depotOptions>,
  _world: DepotWorld,
  extra?: Record<string, unknown>
): Promise<unknown> {
  return resumeVerifyRust(appId, {
    installRuntime: opts.installRuntime,
    steamUser: opts.steamUser,
    config: opts.config,
    targetSteamappsDir: opts.targetSteamappsDir,
    installdir: opts.installdir,
    name: extra?.name as string,
    os: opts.os
  })
}

// ---------------------------------------------------------------------------------------------
// Runners
// ---------------------------------------------------------------------------------------------

function describeFamily(
  family: string,
  cases: OracleCase[],
  floor: number
): void {
  const caseIds = cases.map((c) => c.id)
  describe(`steam install oracle: ${family}`, () => {
    const retired = retiredCases(family, [], MODE)

    it.each(cases.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
      '%s',
      async (_id, c) => {
        await withSteamInstallOracleProfile(async (p) => {
          const name = createUuidNamer()
          const { seed, steps } = await c.run(p)
          writeOrCompareGolden(
            family,
            c.id,
            name(
              goldenCase(p, {
                family,
                case: c.id,
                tag: c.tag,
                seed,
                steps
              })
            ),
            MODE
          )
        })
      }
    )

    it('keeps the manifest, the floor and the folder in step with the case list', () => {
      syncManifest(family, caseIds, floor, MODE)
      assertManifest(family, caseIds, floor, MODE)
    })

    it('fails the floor guard on an empty case list', () => {
      expectEmptyCasesToFail(family, floor)
    })
  })
}

describeFamily('install_job', INSTALL_JOB_CASES, INSTALL_JOB_FLOOR)
describeFamily('bridge_job', BRIDGE_JOB_CASES, BRIDGE_JOB_FLOOR)

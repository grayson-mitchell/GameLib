/**
 * The Steam resume and cancel-delete oracle (Phase 90.1, D-14, D-12 item 3): the golden/resume_cancel
 * family, recorded from the TypeScript before the Rust `resume.rs`, `cancel_delete.rs` and
 * `queue_head.rs` ports (90.1-16).
 *
 *  - op `resumeInterruptedSteamInstall` (`library/resume.ts`), input `{ appId }`: the pending flag
 *    cleared, the target located from the on-disk ACF, one `verify_only` job (never a re-download)
 *    that writes the ACF itself, or the honest-empty `depot_finalize` when the installdir is unsafe
 *    or the verify fails, then the install poll. A missing target skips straight to the poll.
 *  - op `deleteCancelledSteamInstall` (`cancelDelete.ts`), input `{ appId }`: the partial tree, the
 *    manifest and its `.tmp` removed (recorded under `files.removed`), the breadcrumb cleared and the
 *    progress zeroed; and every refusal (Pitfall 5, T-90.1-13), each with an empty `files.removed`:
 *    installed when the job started, a manifest that reports installed or does not parse (WR-07),
 *    the root changed since the safety check (WR-09), a target outside `collectAllowedRoots`, an
 *    unsafe or incomplete breadcrumb, and every `safety_check_removal` refusal reply.
 *  - op `steamQueueHeadAlreadyInstalled` (`queueHeadRevalidation.ts`), input `{ appId, params }`.
 *  - op `getSteamResumeBreadcrumbAppIds` (`library/resumeBreadcrumbs.ts`) over a seeded library.
 *
 * Every case drives the real code over the installing world of `steamInstallFlowWorld.ts` in a fresh
 * fake HOME (D-20); `safety_*` is scripted, never real (T-90.1-14), and the only files removed are
 * the profile's. `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records, the default compares.
 */
import { existsSync } from 'fs'
import { join } from 'path'
import type { SteamGameInfo } from 'common/types/steam'
import type { SafetyRequest } from 'common/types/safety'
import { resumeInterruptedSteamInstall } from 'backend/storeManagers/steam/library/resume'
import { getSteamResumeBreadcrumbAppIds } from 'backend/storeManagers/steam/library/resumeBreadcrumbs'
import { deleteCancelledSteamInstall } from 'backend/storeManagers/steam/cancelDelete'
import { steamQueueHeadAlreadyInstalled } from 'backend/storeManagers/steam/queueHeadRevalidation'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  retiredCases,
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
  STEAMAPPS,
  thrown,
  withPlanTimers
} from './steamInstallCm'
import {
  abs,
  ACF_PATH,
  acf,
  APP_ID,
  flowWorld,
  libraryEntry,
  outcome,
  STEAM_ROOT,
  type FlowOpts,
  type FlowWorld
} from './steamInstallFlowWorld'

const MODE = steamInstallGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const RESUME_CANCEL_FLOOR = 32

const FAMILY = 'resume_cancel'

/** The partial tree a cancelled run leaves, `<HOME>`-relative. */
const PARTIAL = `${STEAMAPPS}/common/Oracle Game`

// ---------------------------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------------------------

/** An appmanifest for app 100 naming `installdir`. */
const acfNaming = (installdir: string, stateFlags = '1026'): string =>
  acf(stateFlags).replace(
    '\t"installdir"\t\t"Oracle Game"',
    `\t"installdir"\t\t"${installdir}"`
  )

/** What a cancelled run leaves: the partial tree, the 1026 manifest and its `.tmp`. */
const residue = (manifest: string = acf('1026')): Record<string, string> => ({
  [`${PARTIAL}/bin/game`]: 'partial bytes\n',
  [`${PARTIAL}/data/pak0`]: 'partial bytes\n',
  [ACF_PATH]: manifest,
  [`${ACF_PATH}.tmp`]: 'tmp\n'
})

/** The breadcrumb a cancelled run left on the library entry (`markStarted` then `markIncomplete`). */
const breadcrumbEntry = (
  p: SteamInstallOracleProfile,
  install: Record<string, unknown> = {}
): SteamGameInfo =>
  libraryEntry({
    steamResumePending: true,
    steamResumeTargetSteamappsDir: abs(p, STEAMAPPS),
    steamResumeInstalldir: 'Oracle Game',
    steamResumeInstalledAtStart: false,
    ...install
  })

/**
 * A scripted `safety_check_removal`: one item per target with `verdict` and `reason`. `absent` is
 * the target's real state unless the case forces it.
 */
function safetyReply(
  verdict: 'yes' | 'no' | 'unknown',
  reason: string,
  extra: { otherKey?: string; absent?: boolean } = {}
) {
  return (args: unknown[]) => {
    const req = args[0] as SafetyRequest
    return {
      overall: verdict,
      items: req.targets.map((t) => ({
        id: t.id,
        verdict,
        reason,
        ...(extra.otherKey ? { otherKey: extra.otherKey } : {}),
        isLink: false,
        absent: extra.absent ?? !existsSync(t.path)
      }))
    }
  }
}

// ---------------------------------------------------------------------------------------------
// Steps
// ---------------------------------------------------------------------------------------------

/** Lets the fire-and-forget releases and pushes land in their step. */
const settleSends = (): Promise<void> => new Promise((r) => setImmediate(r))

async function stepResume(
  p: SteamInstallOracleProfile,
  w: FlowWorld
): Promise<GoldenStep> {
  const result = await withPlanTimers(p, {}, async () => {
    try {
      return (await resumeInterruptedSteamInstall(w.deps, APP_ID)) ?? null
    } catch (err) {
      return thrown(err)
    }
  })
  await settleSends()
  return recordStep(
    p,
    'resumeInterruptedSteamInstall',
    { appId: APP_ID },
    result
  )
}

async function stepCancelDelete(
  p: SteamInstallOracleProfile,
  w: FlowWorld,
  appId = APP_ID
): Promise<GoldenStep> {
  let result: unknown
  try {
    result = await deleteCancelledSteamInstall(w.deps as never, appId)
  } catch (err) {
    result = thrown(err)
  }
  await settleSends()
  return recordStep(p, 'deleteCancelledSteamInstall', { appId }, result)
}

async function stepQueueHead(
  p: SteamInstallOracleProfile,
  w: FlowWorld,
  path: string | null
): Promise<GoldenStep> {
  const params = path === null ? {} : { path }
  let result: unknown
  try {
    result = await steamQueueHeadAlreadyInstalled(
      w.deps as never,
      APP_ID,
      params
    )
  } catch (err) {
    result = thrown(err)
  }
  await settleSends()
  return recordStep(
    p,
    'steamQueueHeadAlreadyInstalled',
    { appId: APP_ID, params },
    result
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

type Opts = (p: SteamInstallOracleProfile) => FlowOpts

/** Scripts the channels every case here may reach beyond the install world's. */
function scriptExtras(
  p: SteamInstallOracleProfile,
  extras: {
    others?: unknown
    safety?: unknown
    finalize?: (req: Record<string, unknown>) => unknown
  }
): void {
  p.scriptRust('steampoll_acf_find_other_manifests', extras.others ?? [])
  p.scriptRust(
    'safety_check_removal',
    extras.safety ?? safetyReply('yes', 'ok')
  )
  p.scriptRust('depot_finalize', (args: unknown[]) => {
    const req = args[0] as Record<string, unknown>
    if (extras.finalize) return extras.finalize(req)
    const spec = req.finalize as { steamappsDir: string }
    return {
      acf: {
        path: join(spec.steamappsDir, `appmanifest_${APP_ID}.acf`),
        stateFlags: 1026,
        sizeOnDisk: '0'
      }
    }
  })
}

const resumeCase = (
  id: string,
  opts: Opts,
  finalize?: (req: Record<string, unknown>) => unknown
): OracleCase => ({
  id,
  tag: 'crash-boot-reconcile',
  run: async (p) => {
    const w = flowWorld(p, opts(p))
    scriptExtras(p, { finalize })
    return { seed: w.seed, steps: [await stepResume(p, w)] }
  }
})

const cancelCase = (
  id: string,
  opts: Opts,
  extras: { others?: unknown; safety?: unknown; appId?: string } = {}
): OracleCase => ({
  id,
  tag: 'crash-boot-reconcile',
  run: async (p) => {
    const w = flowWorld(p, opts(p))
    scriptExtras(p, extras)
    return { seed: w.seed, steps: [await stepCancelDelete(p, w, extras.appId)] }
  }
})

const queueHeadCase = (
  id: string,
  opts: Opts,
  path: (p: SteamInstallOracleProfile) => string | null
): OracleCase => ({
  id,
  tag: 'crash-boot-reconcile',
  run: async (p) => {
    const w = flowWorld(p, opts(p))
    scriptExtras(p, {})
    return { seed: w.seed, steps: [await stepQueueHead(p, w, path(p))] }
  }
})

/** A cancelled run's residue and its breadcrumb, with `install` over the breadcrumb fields. */
const cancelled =
  (
    install: Record<string, unknown> = {},
    manifest?: string,
    extraFiles: Record<string, string> = {}
  ): Opts =>
  (p) => ({
    entry: breadcrumbEntry(p, install),
    files: { ...residue(manifest), ...extraFiles }
  })

/**
 * `cancelled()` plus app 200, an installed game ("Other Game") whose folder sits inside the partial
 * tree: the known install a nested or inside refusal names.
 */
const cancelledBesideOther: Opts = (p) => ({
  ...cancelled()(p),
  others: [
    [
      '200',
      {
        ...libraryEntry(
          { install_path: abs(p, `${PARTIAL}/Other Game`) },
          true
        ),
        app_name: '200',
        title: 'Other Game'
      } as SteamGameInfo
    ]
  ]
})

/** One verified depot of the resumed install. */
const verifyDone = (job: { jobId: string }) =>
  outcome(job.jobId, 'completed', {
    missing: [],
    acf: { stateFlags: '4', sizeOnDisk: '2030' }
  })

const CASES: OracleCase[] = [
  // --- resume: verify-and-finalize, never a re-download

  resumeCase('resume_cancel--resume-verify-and-finalize', (p) => ({
    entry: breadcrumbEntry(p),
    files: residue(),
    job: verifyDone
  })),
  resumeCase('resume_cancel--resume-missing-target', (p) => ({
    entry: breadcrumbEntry(p),
    files: {}
  })),
  resumeCase('resume_cancel--resume-unsafe-installdir', (p) => ({
    entry: breadcrumbEntry(p),
    files: { [ACF_PATH]: acfNaming('../../escape') }
  })),
  resumeCase('resume_cancel--resume-verify-failed-honest-finalize', (p) => ({
    entry: breadcrumbEntry(p),
    files: residue(),
    job: (job) => outcome(job.jobId, 'error', { acf: null })
  })),
  resumeCase(
    'resume_cancel--resume-finalize-preserves-installed',
    (p) => ({
      entry: breadcrumbEntry(p),
      files: residue(),
      job: (job) => outcome(job.jobId, 'error', { acf: null })
    }),
    () => ({ preserved: true, stateFlags: 4 })
  ),

  // --- cancel-delete: the one deleting case

  cancelCase('resume_cancel--cancel-delete-partial', cancelled()),
  cancelCase(
    'resume_cancel--cancel-delete-shared-installdir-keeps-tree',
    cancelled(),
    { others: ['200'] }
  ),

  // --- cancel-delete refusals (Pitfall 5): nothing removed, the breadcrumb kept

  cancelCase(
    'resume_cancel--cancel-refuses-installed-at-start',
    cancelled({ steamResumeInstalledAtStart: true })
  ),
  cancelCase(
    'resume_cancel--cancel-refuses-manifest-installed',
    cancelled({}, acf('4'))
  ),
  cancelCase(
    'resume_cancel--cancel-refuses-manifest-unparseable',
    cancelled({}, '}{ not an appmanifest\n')
  ),
  cancelCase('resume_cancel--cancel-refuses-changed-since-check', cancelled(), {
    safety: safetyReply('yes', 'ok', { absent: true })
  }),
  cancelCase('resume_cancel--cancel-refuses-root-outside-allowed', (p) => ({
    entry: breadcrumbEntry(p, {
      steamResumeTargetSteamappsDir: abs(p, 'Elsewhere/steamapps')
    }),
    files: {
      ...residue(),
      'Elsewhere/steamapps/common/Oracle Game/bin/game': 'bytes\n'
    }
  })),
  cancelCase(
    'resume_cancel--cancel-refuses-unsafe-installdir',
    cancelled({ steamResumeInstalldir: '../Oracle Game' })
  ),
  cancelCase(
    'resume_cancel--cancel-refuses-breadcrumb-incomplete',
    cancelled({ steamResumeInstalldir: '   ' })
  ),
  cancelCase(
    'resume_cancel--cancel-refuses-not-pending',
    cancelled({ steamResumePending: false })
  ),
  cancelCase('resume_cancel--cancel-refuses-invalid-appid', cancelled(), {
    appId: '../100'
  }),
  cancelCase(
    'resume_cancel--cancel-delete-conflict-check-failed-keeps-tree',
    cancelled(),
    {
      others: () => {
        throw new Error('steampoll unavailable')
      }
    }
  ),

  // --- every safety_check_removal refusal reply

  cancelCase(
    'resume_cancel--cancel-safety-no-nested-known-install',
    cancelledBesideOther,
    {
      safety: safetyReply('no', 'nested-known-install', {
        otherKey: 'steam:200'
      })
    }
  ),
  cancelCase(
    'resume_cancel--cancel-safety-no-inside-known-install',
    cancelledBesideOther,
    {
      safety: safetyReply('no', 'inside-known-install', {
        otherKey: 'steam:200'
      })
    }
  ),
  cancelCase(
    'resume_cancel--cancel-safety-no-outside-trust-root',
    cancelled(),
    {
      safety: safetyReply('no', 'outside-trust-root')
    }
  ),
  cancelCase('resume_cancel--cancel-safety-no-is-protected-root', cancelled(), {
    safety: safetyReply('no', 'is-protected-root')
  }),
  cancelCase(
    'resume_cancel--cancel-safety-unknown-canonicalize-failed',
    cancelled(),
    { safety: safetyReply('unknown', 'canonicalize-failed') }
  ),
  cancelCase(
    'resume_cancel--cancel-safety-unknown-known-installs-unreadable',
    cancelled(),
    { safety: safetyReply('unknown', 'known-installs-unreadable') }
  ),
  cancelCase('resume_cancel--cancel-safety-rejected', cancelled(), {
    safety: () => {
      throw new Error('safety unavailable')
    }
  }),
  cancelCase('resume_cancel--cancel-safety-malformed-reply', cancelled(), {
    safety: { overall: 'yes' }
  }),

  // --- queue-head revalidation (layer 1 of the stale queue-head todo)

  queueHeadCase(
    'resume_cancel--queue-head-installed-clears-breadcrumb',
    (p) => ({ entry: breadcrumbEntry(p), files: { [ACF_PATH]: acf('4') } }),
    () => null
  ),
  queueHeadCase(
    'resume_cancel--queue-head-not-installed',
    (p) => ({ entry: breadcrumbEntry(p), files: { [ACF_PATH]: acf('1026') } }),
    () => null
  ),
  queueHeadCase(
    'resume_cancel--queue-head-update-required',
    (p) => ({ entry: breadcrumbEntry(p), files: { [ACF_PATH]: acf('6') } }),
    () => null
  ),
  queueHeadCase(
    'resume_cancel--queue-head-unreadable-manifest',
    (p) => ({
      entry: breadcrumbEntry(p),
      files: { [ACF_PATH]: '}{ not an appmanifest\n' }
    }),
    () => null
  ),
  queueHeadCase(
    'resume_cancel--queue-head-registered-path',
    () => ({ files: { [ACF_PATH]: acf('4') } }),
    (p) => abs(p, STEAM_ROOT)
  ),
  queueHeadCase(
    'resume_cancel--queue-head-unregistered-path',
    () => ({ files: { [ACF_PATH]: acf('4') } }),
    (p) => abs(p, 'Elsewhere')
  ),

  // --- the breadcrumb listing the boot surface unions with the ACF scan

  {
    id: 'resume_cancel--breadcrumb-app-ids',
    tag: 'crash-boot-reconcile',
    run: (p) => {
      const half = libraryEntry({
        steamResumePending: true,
        steamResumeInstalldir: 'Half'
      })
      const w = flowWorld(p, {
        entry: breadcrumbEntry(p),
        others: [
          ['200', { ...libraryEntry(), app_name: '200' } as SteamGameInfo],
          ['300', { ...half, app_name: '300' } as SteamGameInfo],
          [
            '400',
            {
              ...breadcrumbEntry(p, { steamResumePending: false }),
              app_name: '400'
            } as SteamGameInfo
          ]
        ]
      })
      const step = recordStep(
        p,
        'getSteamResumeBreadcrumbAppIds',
        {},
        getSteamResumeBreadcrumbAppIds(w.deps)
      )
      return Promise.resolve({ seed: w.seed, steps: [step] })
    }
  }
]

// ---------------------------------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------------------------------

afterEach(() => {
  jest.restoreAllMocks()
})

describe(`steam install oracle: ${FAMILY}`, () => {
  const caseIds = CASES.map((c) => c.id)
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(CASES.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
    '%s',
    async (_id, c) => {
      await withSteamInstallOracleProfile(async (p) => {
        const name = createUuidNamer()
        const { seed, steps } = await c.run(p)
        writeOrCompareGolden(
          FAMILY,
          c.id,
          name(
            goldenCase(p, {
              family: FAMILY,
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
    syncManifest(FAMILY, caseIds, RESUME_CANCEL_FLOOR, MODE)
    assertManifest(FAMILY, caseIds, RESUME_CANCEL_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, RESUME_CANCEL_FLOOR)
  })
})

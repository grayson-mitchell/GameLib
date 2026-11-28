/**
 * The update-cache oracle (89-06, D-17, D-25): how the TypeScript `detectSteamUpdates` decides an
 * installed Steam game's update state, recorded before any Rust owner code exists. The Rust owner
 * takes the cache over (89-19 carries its inputs through the `steamlib_update_observe` shim), and the
 * update badge is one of the 90.2 gate items, so each case localises a single branch of the decision
 * tree (D-14) and is tagged `update-badge`.
 *
 * The code under test is the real one:
 *   - `detectSteamUpdates`            the decision tree (updateDetection.ts), the PICS TTL reuse, a PICS
 *                                     timeout or failure, the estimate carry-over,
 *   - `invalidateSteamUpdateState`    the cache eviction the install and update flows call,
 *   - the cache's `setEstimate`       what `estimateBridgeUpdate` writes once it has an estimate,
 *   - the `updateDone` state event    the real `steamPollStateEvent` handler, which evicts the entry.
 *
 * What is scripted (and recorded, so the Rust replay can script the same):
 *   - the ACF update fields of each app: `steampoll_acf_read_update` answers a registered (native) read
 *     and `steampoll_acf_read_update_from_dir` a bridge-bottle read. A bridge app is one whose manifest
 *     is on disk in the bridge bottle (`findBridgeInstallBottle`), so the bottle is provisioned in the
 *     fake HOME; a `null` field set is an unreadable manifest,
 *   - the Steam-running read: `listSteamClientPids` (a child-process probe) is answered per step,
 *   - the anonymous PICS answer: the scripted client, an answer, a timeout, a failure or no client.
 *
 * A step records the observation at the boundary the shim carries (`observe`: per candidate the kind
 * TS classify gave and the ACF fields it read, the PICS outcome, whether Steam was not running, `force`
 * and `nowMs`), the cache entry and the PICS time before and after, what `detectSteamUpdates`
 * returned, the emits, the Rust requests and the one `update check` log line. A step may move the
 * pinned clock (`advanceMs`) so the PICS TTL is a recorded fact, not a guess.
 *
 * `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-20 candidate in
 * the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import { mkdirSync, writeFileSync } from 'fs'
import { join } from 'path'
import type { SteamGameInfo } from 'common/types/steam'
import type { SteamPollStateEvent } from 'common/types/ipc/sidecarInternal'
import {
  RUST_STEAMPOLL_ACF_READ_UPDATE,
  RUST_STEAMPOLL_ACF_READ_UPDATE_FROM_DIR
} from 'common/types/sidecarTransport'
import type { ManagerDeps } from 'backend/services/types'
import * as steamClientProcess from 'backend/storeManagers/steam/steamClientProcess'
import {
  DEFAULT_BRIDGE_BOTTLE_NAME,
  getBottleSteamappsDir
} from 'backend/storeManagers/steam/bottle'
import {
  STEAM_UPDATE_PICS_TTL_MS,
  detectSteamUpdates,
  invalidateSteamUpdateState,
  type SteamUpdateDeps,
  type SteamUpdateEstimate,
  type SteamUpdateState
} from 'backend/storeManagers/steam/updateDetection'
import { registerSteamPollEventFlows } from 'backend/sidecar/steamPollEventRegistration'
import { createTestSteamBottle } from 'backend/testUtils/testSteamBottle'
import {
  GATE_TAGS,
  PINNED_NOW_MS,
  assertManifest,
  expectEmptyCasesToFail,
  normalisePaths,
  plain,
  seedSteamLibraryState,
  steamLibGoldenMode,
  syncManifest,
  withSteamLibOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type SteamLibOracleProfile,
  type SteamLibSeed
} from 'backend/testUtils/steamLibOracle/harness'
import { spyLogs, type LogLine } from './oracleCommon'

const SLICE = 'updates'
const MODE = steamLibGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const UPDATES_FLOOR = 45

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

const APP = '1000'

/** The ACF update fields one app's manifest holds, as the Rust read answers them (no directory). */
interface AcfFields {
  buildid: string
  targetBuildId: string | null
  stateFlags: number
  bytesToDownload: number
  bytesDownloaded: number
  scheduledAutoUpdate: number
  betaKey: string | null
}

/** What the anonymous PICS client does for a step. */
type PicsScript =
  | {
      kind: 'answer'
      /** appId -> the PICS `depots.branches` object; an app not listed is answered without one. */
      builds: Record<string, Record<string, unknown>>
    }
  | { kind: 'timeout' }
  | { kind: 'failure' }
  | { kind: 'no-client' }

/** What the scripted channels and probes answer while a step runs. */
interface World {
  /** Registered (native library) manifests by appId; a `null` or absent app reads `null`. */
  native?: Record<string, AcfFields | null>
  /** Bridge-bottle manifests by appId (on disk, so classify picks the bridge); `null` is unreadable. */
  bridge?: Record<string, AcfFields | null>
  /** The Steam-running read: PIDs, `[]` (not running) by default, or `unknown` (the probe could not run). */
  steamPids?: number[] | 'unknown'
  /** The anonymous PICS client. Default: an answer that carries no app. */
  pics?: PicsScript
}

type Op =
  | { op: 'detect'; appIds?: string[]; force?: boolean; timeoutMs?: number }
  | { op: 'invalidate'; appId: string }
  | { op: 'setEstimate'; appId: string; estimate: SteamUpdateEstimate }
  | { op: 'updateDone'; appId: string; completed: boolean }

interface UpdateStep {
  /** Fields that replace the case's world from this step on (merged over it). */
  world?: World
  /** Moves the pinned clock on by this much before the op. */
  advanceMs?: number
  op: Op
}

interface UpdateCase {
  id: string
  tag: GateTag
  /** The library the Map starts with (installed and not). */
  library: SteamGameInfo[]
  world: World
  /** The ACF read channels are left unscripted, so they reject by name (a shell restart). */
  acfReadUnavailable?: boolean
  steps: UpdateStep[]
}

function owned(
  appId: string,
  overrides: Partial<SteamGameInfo> = {}
): SteamGameInfo {
  return {
    runner: 'steam',
    app_name: appId,
    title: `Test Game ${appId}`,
    art_cover: '',
    art_square: '',
    is_installed: false,
    install: {},
    canRunOffline: false,
    ...overrides
  }
}

/** An installed entry: the library `detectSteamUpdates` walks only looks at `is_installed`. */
const installed = (appId: string): SteamGameInfo =>
  owned(appId, {
    is_installed: true,
    install: {
      install_path: `/fake/steam/steamapps/common/Game${appId}`,
      install_size: '1 MiB',
      platform: 'Mac',
      version: '100'
    }
  })

/** A fully installed manifest at `buildid`, no update pending. */
const acf = (
  buildid: string,
  overrides: Partial<AcfFields> = {}
): AcfFields => ({
  buildid,
  targetBuildId: null,
  stateFlags: 4,
  bytesToDownload: 0,
  bytesDownloaded: 0,
  scheduledAutoUpdate: 0,
  betaKey: null,
  ...overrides
})

/** A PICS answer carrying `depots.branches` for each listed app. */
const answer = (
  builds: Record<string, Record<string, unknown>>
): PicsScript => ({
  kind: 'answer',
  builds
})

/** One branch of an app: `{ public: { buildid } }`. */
const pub = (buildid: string | number): Record<string, unknown> => ({
  public: { buildid }
})

const detect = (
  opts: { appIds?: string[]; force?: boolean; timeoutMs?: number } = {},
  more: Omit<UpdateStep, 'op'> = {}
): UpdateStep => ({ ...more, op: { op: 'detect', ...opts } })

function caseOf(
  id: string,
  library: SteamGameInfo[],
  world: World,
  steps: UpdateStep[],
  extra: Partial<Pick<UpdateCase, 'acfReadUnavailable'>> = {}
): UpdateCase {
  return {
    id: `updates--${id}`,
    tag: 'update-badge',
    library,
    world,
    ...extra,
    steps
  }
}

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

function updateCases(): UpdateCase[] {
  const B1 = '2001'
  const B2 = '2002'
  const B3 = '2003'
  const R1 = '3001'
  const R2 = '3002'
  const ESTIMATE: SteamUpdateEstimate = {
    targetBuild: '200',
    downloadBytes: 1_048_576,
    peakBytes: 2_097_152,
    oldManifestAvailable: true,
    computedAt: PINNED_NOW_MS
  }
  // A registered game, Steam not running, stale from PICS: the starting point of the multi-step cases.
  const registeredStale = {
    native: { [APP]: acf('100') },
    pics: answer({ [APP]: pub('200') })
  }
  const bridgeStale = {
    bridge: { [B1]: acf('100') },
    pics: answer({ [B1]: pub('200') })
  }
  return [
    // The tracer: a registered (Steam-library) game whose ACF build is older than the anonymous PICS
    // answer, with Steam definitely not running, so PICS is asked and the entry reads `stale`.
    caseOf('registered-stale-build', [installed(APP)], registeredStale, [
      detect()
    ]),

    // -- registered: PICS is consulted only when Steam is definitely not running -----------------
    caseOf(
      'registered-current',
      [installed(APP)],
      { native: { [APP]: acf('200') }, pics: answer({ [APP]: pub('200') }) },
      [detect()]
    ),
    caseOf(
      'steam-running-skips-pics',
      [installed(APP)],
      {
        native: { [APP]: acf('100') },
        steamPids: [4242],
        pics: answer({ [APP]: pub('200') })
      },
      [detect()]
    ),
    caseOf(
      'steam-probe-unknown-skips-pics',
      [installed(APP)],
      {
        native: { [APP]: acf('100') },
        steamPids: 'unknown',
        pics: answer({ [APP]: pub('200') })
      },
      [detect()]
    ),

    // -- registered: an update Steam already scheduled is read from the ACF alone ----------------
    caseOf(
      'acf-pending-update-required',
      [installed(APP)],
      {
        native: {
          [APP]: acf('100', {
            stateFlags: 6,
            targetBuildId: '300',
            bytesToDownload: 5000,
            bytesDownloaded: 1000,
            scheduledAutoUpdate: 1_700_000_000
          })
        },
        pics: answer({ [APP]: pub('200') })
      },
      [detect()]
    ),
    caseOf(
      'acf-pending-running-steam',
      [installed(APP)],
      {
        native: { [APP]: acf('100', { stateFlags: 6, targetBuildId: '300' }) },
        steamPids: [4242]
      },
      [detect()]
    ),
    caseOf(
      'acf-pending-target-differs',
      [installed(APP)],
      { native: { [APP]: acf('100', { targetBuildId: '300' }) } },
      [detect()]
    ),
    caseOf(
      'acf-pending-scheduled-bytes',
      [installed(APP)],
      {
        native: {
          [APP]: acf('100', {
            scheduledAutoUpdate: 1_700_000_000,
            bytesToDownload: 500,
            bytesDownloaded: 100
          })
        }
      },
      [detect()]
    ),
    caseOf(
      'acf-pending-target-zero',
      [installed(APP)],
      { native: { [APP]: acf('100', { stateFlags: 6, targetBuildId: '0' }) } },
      [detect()]
    ),
    // Steam leaves the last download's counters in an up-to-date ACF: not an update by itself.
    caseOf(
      'acf-bare-bytes-not-pending',
      [installed(APP)],
      {
        native: { [APP]: acf('200', { bytesToDownload: 500 }) },
        pics: answer({ [APP]: pub('200') })
      },
      [detect()]
    ),

    // -- bridge installs: PICS is always asked ----------------------------------------------------
    caseOf('bridge-stale', [installed(B1)], bridgeStale, [detect()]),
    caseOf(
      'bridge-current',
      [installed(B1)],
      { bridge: { [B1]: acf('200') }, pics: answer({ [B1]: pub('200') }) },
      [detect()]
    ),
    // A bridge game compares against its BetaKey branch, not public.
    caseOf(
      'bridge-beta-branch',
      [installed(B1)],
      {
        bridge: { [B1]: acf('100', { betaKey: 'beta' }) },
        pics: answer({
          [B1]: { public: { buildid: '9' }, beta: { buildid: '300' } }
        })
      },
      [detect()]
    ),
    caseOf(
      'bridge-branch-unresolved',
      [installed(B1)],
      {
        bridge: { [B1]: acf('100', { betaKey: 'private' }) },
        pics: answer({ [B1]: pub('9') })
      },
      [detect()]
    ),
    // resolveBuild: gated, unresolvable, numeric-valued and absent answers, in one batched read.
    caseOf(
      'pics-build-resolution',
      ['2101', '2102', '2103', '2104', '2105', '2106'].map(installed),
      {
        bridge: Object.fromEntries(
          ['2101', '2102', '2103', '2104', '2105', '2106'].map((id) => [
            id,
            acf('100')
          ])
        ),
        pics: answer({
          '2101': { public: { buildid: '300', pwdrequired: '1' } },
          '2102': { public: { buildid: '300', pwdrequired: '0' } },
          '2103': { public: { buildid: '0' } },
          '2104': { public: { buildid: 'abc' } },
          '2105': { public: { buildid: 400 } },
          '2107': pub('500')
        })
      },
      [detect()]
    ),
    // One anonymous read for every game that needs PICS, in library order.
    caseOf(
      'batched-one-pics-call',
      [installed(B1), installed(R1), installed(B2)],
      {
        bridge: { [B1]: acf('100'), [B2]: acf('100') },
        native: { [R1]: acf('100') },
        pics: answer({ [B1]: pub('200'), [R1]: pub('100'), [B2]: pub('100') })
      },
      [detect()]
    ),

    // -- who is a candidate -----------------------------------------------------------------------
    caseOf(
      'not-installed-skipped',
      [owned(APP), installed(R2)],
      {
        native: { [APP]: acf('100'), [R2]: acf('100') },
        pics: answer({ [APP]: pub('200'), [R2]: pub('200') })
      },
      [detect()]
    ),
    caseOf(
      'app-ids-filter',
      [installed(R1), installed(R2)],
      {
        native: { [R1]: acf('100'), [R2]: acf('100') },
        pics: answer({ [R1]: pub('200'), [R2]: pub('200') })
      },
      [detect({ appIds: [R2] })]
    ),
    caseOf('non-numeric-app-id-no-candidate', [installed('abc')], {}, [
      detect()
    ]),
    caseOf(
      'acf-read-unavailable-no-candidate',
      [installed(APP)],
      { native: { [APP]: acf('100') }, pics: answer({ [APP]: pub('200') }) },
      [detect()],
      { acfReadUnavailable: true }
    ),
    caseOf(
      'bridge-acf-unreadable-no-candidate',
      [installed(B1)],
      { bridge: { [B1]: null }, pics: answer({ [B1]: pub('200') }) },
      [detect()]
    ),

    // -- the PICS TTL: 600000 ms, `now - at < ttl` reuses, force bypasses -------------------------
    caseOf('ttl-reuse', [installed(B1)], bridgeStale, [
      detect(),
      detect(
        {},
        { advanceMs: 1000, world: { pics: answer({ [B1]: pub('999') }) } }
      )
    ]),
    caseOf('ttl-boundary', [installed(B1)], bridgeStale, [
      detect(),
      detect(
        {},
        {
          advanceMs: STEAM_UPDATE_PICS_TTL_MS - 1,
          world: { pics: answer({ [B1]: pub('999') }) }
        }
      ),
      detect({}, { advanceMs: 1 })
    ]),
    caseOf('ttl-reuse-registered', [installed(APP)], registeredStale, [
      detect(),
      detect(
        {},
        { advanceMs: 1000, world: { pics: answer({ [APP]: pub('999') }) } }
      )
    ]),
    caseOf('force-bypasses-ttl', [installed(B1)], bridgeStale, [
      detect(),
      detect(
        { force: true },
        { advanceMs: 1000, world: { pics: answer({ [B1]: pub('999') }) } }
      )
    ]),
    caseOf('ttl-miss-branch-changed', [installed(B1)], bridgeStale, [
      detect(),
      detect(
        {},
        {
          advanceMs: 1000,
          world: {
            bridge: { [B1]: acf('100', { betaKey: 'beta' }) },
            pics: answer({
              [B1]: { public: { buildid: '9' }, beta: { buildid: '999' } }
            })
          }
        }
      )
    ]),

    // -- a PICS timeout or failure never invents stale or current --------------------------------
    caseOf('pics-timeout-keeps-prior', [installed(B1)], bridgeStale, [
      detect(),
      detect(
        { force: true, timeoutMs: 20 },
        { advanceMs: 1000, world: { pics: { kind: 'timeout' } } }
      )
    ]),
    caseOf('pics-failure-keeps-prior', [installed(B1)], bridgeStale, [
      detect(),
      detect(
        { force: true },
        { advanceMs: 1000, world: { pics: { kind: 'failure' } } }
      )
    ]),
    caseOf(
      'pics-timeout-no-prior-unknown',
      [installed(B1)],
      { bridge: { [B1]: acf('100') }, pics: { kind: 'timeout' } },
      [detect({ timeoutMs: 20 })]
    ),
    caseOf(
      'pics-failure-no-prior-unknown',
      [installed(B1)],
      { bridge: { [B1]: acf('100') }, pics: { kind: 'failure' } },
      [detect()]
    ),
    caseOf(
      'pics-no-client-no-prior-unknown',
      [installed(B1)],
      { bridge: { [B1]: acf('100') }, pics: { kind: 'no-client' } },
      [detect()]
    ),
    // A registered game with nothing known falls back to its ACF: current, without a target.
    caseOf(
      'registered-pics-failure-no-prior-acf-current',
      [installed(APP)],
      { native: { [APP]: acf('100') }, pics: { kind: 'failure' } },
      [detect()]
    ),
    caseOf(
      'registered-pics-failure-keeps-prior',
      [installed(APP)],
      registeredStale,
      [
        detect(),
        detect(
          { force: true },
          { advanceMs: 1000, world: { pics: { kind: 'failure' } } }
        )
      ]
    ),
    caseOf(
      'registered-pics-timeout-keeps-prior',
      [installed(APP)],
      registeredStale,
      [
        detect(),
        detect(
          { force: true, timeoutMs: 20 },
          { advanceMs: 1000, world: { pics: { kind: 'timeout' } } }
        )
      ]
    ),
    // The one failure case that writes `current`: the ACF itself shows the known target was reached.
    caseOf(
      'registered-pics-failure-acf-reached-target',
      [installed(APP)],
      registeredStale,
      [
        detect(),
        detect(
          { force: true },
          {
            advanceMs: 1000,
            world: { native: { [APP]: acf('200') }, pics: { kind: 'failure' } }
          }
        )
      ]
    ),
    caseOf(
      'registered-pics-failure-acf-moved-other',
      [installed(APP)],
      registeredStale,
      [
        detect(),
        detect(
          { force: true },
          {
            advanceMs: 1000,
            world: { native: { [APP]: acf('150') }, pics: { kind: 'failure' } }
          }
        )
      ]
    ),

    // -- the update estimate ----------------------------------------------------------------------
    caseOf('set-estimate', [installed(B1)], bridgeStale, [
      detect(),
      { op: { op: 'setEstimate', appId: B1, estimate: ESTIMATE } }
    ]),
    caseOf('set-estimate-absent-noop', [installed(B1)], bridgeStale, [
      { op: { op: 'setEstimate', appId: B1, estimate: ESTIMATE } }
    ]),
    caseOf('estimate-carried', [installed(B1)], bridgeStale, [
      detect(),
      { op: { op: 'setEstimate', appId: B1, estimate: ESTIMATE } },
      detect({ force: true }, { advanceMs: 1000 })
    ]),
    caseOf('estimate-dropped-on-new-target', [installed(B1)], bridgeStale, [
      detect(),
      { op: { op: 'setEstimate', appId: B1, estimate: ESTIMATE } },
      detect(
        { force: true },
        { advanceMs: 1000, world: { pics: answer({ [B1]: pub('300') }) } }
      )
    ]),

    // -- eviction ---------------------------------------------------------------------------------
    caseOf('invalidate', [installed(B1)], bridgeStale, [
      detect(),
      { op: { op: 'invalidate', appId: B1 } },
      detect({}, { advanceMs: 1000 })
    ]),
    caseOf('invalidate-absent-noop', [installed(B1)], bridgeStale, [
      { op: { op: 'invalidate', appId: B1 } }
    ]),
    caseOf('update-done-invalidates', [installed(B1)], bridgeStale, [
      detect(),
      { op: { op: 'updateDone', appId: B1, completed: true } },
      detect({}, { advanceMs: 1000 })
    ]),
    caseOf(
      'update-done-not-completed-invalidates',
      [installed(B1)],
      bridgeStale,
      [detect(), { op: { op: 'updateDone', appId: B1, completed: false } }]
    ),
    caseOf(
      'update-done-keeps-other-apps',
      [installed(B1), installed(B3)],
      {
        bridge: { [B1]: acf('100'), [B3]: acf('100') },
        pics: answer({ [B1]: pub('200'), [B3]: pub('200') })
      },
      [detect(), { op: { op: 'updateDone', appId: B1, completed: true } }]
    )
  ]
}

const CASES: UpdateCase[] = updateCases()

// ---------------------------------------------------------------------------------------------
// Running a case
// ---------------------------------------------------------------------------------------------

/** The bridge bottle the case provisions (the legacy shared bottle: `findBridgeInstallBottle` step 2). */
const BRIDGE_BOTTLE = DEFAULT_BRIDGE_BOTTLE_NAME

const REAL_TURNS = 5

/** Lets fire-and-forget work (a handler's push) run to its first await. */
async function settle(): Promise<void> {
  for (let i = 0; i < REAL_TURNS; i++) {
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
}

/** The deps `detectSteamUpdates` runs over: the profile's, with the home inside the profile. */
function depsFor(p: SteamLibOracleProfile): ManagerDeps {
  const paths = { ...p.deps.paths, userHome: p.home }
  return {
    ...p.deps,
    paths,
    steamBottle: createTestSteamBottle({
      stores: p.deps.stores,
      config: p.deps.config,
      paths: { userHome: p.home }
    })
  } as ManagerDeps
}

/** Provisions the legacy bridge bottle and one manifest file per bridge app any step names. */
function provisionBridge(
  p: SteamLibOracleProfile,
  deps: ManagerDeps,
  worlds: World[]
): void {
  const apps = new Set(worlds.flatMap((w) => Object.keys(w.bridge ?? {})))
  if (apps.size === 0) return
  const bottle = join(
    p.home,
    'Library/Application Support/CrossOver/Bottles',
    BRIDGE_BOTTLE
  )
  mkdirSync(bottle, { recursive: true })
  writeFileSync(join(bottle, 'cxbottle.conf'), '[Bottle]\n')
  const steamapps = getBottleSteamappsDir(deps.paths, BRIDGE_BOTTLE)
  mkdirSync(steamapps, { recursive: true })
  for (const appId of apps) {
    writeFileSync(
      join(steamapps, `appmanifest_${appId}.acf`),
      '"AppState"\n{\n}\n'
    )
  }
}

interface PicsCall {
  label: string
  ids: number[]
  rest: unknown[]
}

type Handle = (ev: SteamPollStateEvent) => Promise<unknown>

/** Installs the real `steamPollStateEvent` handler on a capturing registry. */
function captureHandle(deps: ManagerDeps): Handle {
  let captured:
    | ((event: unknown, ...args: unknown[]) => Promise<unknown>)
    | undefined
  registerSteamPollEventFlows({
    ipc: {
      handle: ((channel: string, fn: typeof captured) => {
        if (channel !== 'steamPollStateEvent') {
          throw new Error(`unexpected channel registered: ${channel}`)
        }
        captured = fn
      }) as never
    },
    manager: () => deps
  })
  if (!captured) throw new Error('steamPollStateEvent was never registered')
  const handle = captured
  return (ev) => handle(null, ev)
}

const EMPTY_PICS: PicsScript = { kind: 'answer', builds: {} }

/** A fixed, plain copy of a cache entry (`undefined` fields drop out), or `null` when absent. */
const entryOf = (s: SteamUpdateState | undefined): unknown => plain(s) ?? null

async function runUpdateCase(c: UpdateCase): Promise<unknown> {
  return withSteamLibOracleProfile(async (p: SteamLibOracleProfile) => {
    const deps = depsFor(p)
    deps.config.setSetting('defaultSteamPath', join(p.home, 'Steam'), {
      configStore: deps.stores.kvs.configStore
    })
    mkdirSync(join(p.home, 'Steam', 'steamapps'), { recursive: true })

    const worlds = [
      c.world,
      ...c.steps.map((s) => ({ ...c.world, ...s.world }))
    ]
    provisionBridge(p, deps, worlds)

    let world: World = c.world
    const picsCalls: PicsCall[] = []
    let clientGets = 0
    let pidReads = 0

    // The anonymous PICS client the update check asks (one batched read per call).
    ;(deps as unknown as { anonymousClient: unknown }).anonymousClient = {
      get: (label: string) => {
        clientGets += 1
        const script = world.pics ?? EMPTY_PICS
        if (script.kind === 'no-client') return Promise.resolve(null)
        return Promise.resolve({
          getProductInfo: (ids: number[], ...rest: unknown[]) => {
            picsCalls.push({ label, ids: [...ids], rest })
            if (script.kind === 'timeout') return new Promise(() => undefined)
            if (script.kind === 'failure') {
              return Promise.reject(new Error('scripted PICS failure'))
            }
            return Promise.resolve({
              apps: Object.fromEntries(
                Object.entries(script.builds).map(([id, branches]) => [
                  id,
                  { appinfo: { depots: { branches } } }
                ])
              )
            })
          }
        })
      }
    }
    // Nothing in this oracle spawns a process: the Steam-running probe is answered per step.
    ;(deps as unknown as { runner: unknown }).runner = {
      run: () => Promise.reject(new Error('the oracle spawns no process'))
    }
    const pidsSpy = jest
      .spyOn(steamClientProcess, 'listSteamClientPids')
      .mockImplementation(() => {
        pidReads += 1
        const pids = world.steamPids ?? []
        return Promise.resolve(pids === 'unknown' ? undefined : pids)
      })

    const sink: LogLine[] = []
    let stepIndex = 0
    const restoreLogs = spyLogs(sink, () => stepIndex, ['info'])

    if (!c.acfReadUnavailable) {
      p.scriptRust(RUST_STEAMPOLL_ACF_READ_UPDATE, (args: unknown[]) => {
        const { appId } = args[0] as { appId: string }
        const fields = world.native?.[appId]
        return fields
          ? { steamappsDir: join(p.home, 'Steam', 'steamapps'), ...fields }
          : null
      })
      p.scriptRust(
        RUST_STEAMPOLL_ACF_READ_UPDATE_FROM_DIR,
        (args: unknown[]) => {
          const { appId, steamappsDir } = args[0] as {
            appId: string
            steamappsDir: string
          }
          const fields = world.bridge?.[appId]
          return fields ? { steamappsDir, ...fields } : null
        }
      )
    }

    const seed: SteamLibSeed = {
      library: c.library,
      syncedAt: PINNED_NOW_MS - 60_000
    }
    seedSteamLibraryState(deps, seed)
    const cache = deps.steamInstallRuntime.updateStates
    const tracked = c.library.map((g) => g.app_name)
    const handle = c.steps.some((s) => s.op.op === 'updateDone')
      ? captureHandle(deps)
      : undefined
    p.takeRecorded()

    const cacheOf = () =>
      Object.fromEntries(tracked.map((id) => [id, entryOf(cache.get(id))]))
    const picsAtOf = () =>
      Object.fromEntries(
        tracked.map((id) => [id, cache.picsFetchedAt(id) ?? null])
      )

    try {
      const steps: unknown[] = []
      let advanced = 0
      for (const [i, step] of c.steps.entries()) {
        stepIndex = i
        world = { ...world, ...step.world }
        advanced += step.advanceMs ?? 0
        jest.setSystemTime(PINNED_NOW_MS + advanced)
        const nowMs = Date.now()
        const cacheBefore = cacheOf()
        const picsAtBefore = picsAtOf()
        picsCalls.length = 0
        clientGets = 0
        pidReads = 0

        let results: SteamUpdateState[] | null = null
        const { op } = step
        switch (op.op) {
          case 'detect':
            results = await detectSteamUpdates(
              deps as unknown as SteamUpdateDeps,
              {
                ...(op.appIds ? { appIds: op.appIds } : {}),
                ...(op.force !== undefined ? { force: op.force } : {}),
                ...(op.timeoutMs !== undefined
                  ? { timeoutMs: op.timeoutMs }
                  : {})
              }
            )
            break
          case 'invalidate':
            invalidateSteamUpdateState(deps, op.appId)
            break
          case 'setEstimate':
            cache.setEstimate(op.appId, op.estimate)
            break
          case 'updateDone': {
            if (!handle) throw new Error('the handler was not registered')
            await handle({
              kind: 'updateDone',
              appId: op.appId,
              completed: op.completed,
              seq: i + 1
            })
            break
          }
        }
        await settle()
        const { emits, rust } = p.takeRecorded()

        const candidates = rust
          .filter(
            (r) =>
              (r.channel === RUST_STEAMPOLL_ACF_READ_UPDATE ||
                r.channel === RUST_STEAMPOLL_ACF_READ_UPDATE_FROM_DIR) &&
              r.reply !== null &&
              !(r.reply as { unscripted?: boolean }).unscripted
          )
          .map((r) => ({
            appId: (r.args[0] as { appId: string }).appId,
            kind:
              r.channel === RUST_STEAMPOLL_ACF_READ_UPDATE_FROM_DIR
                ? 'bridge'
                : 'registered',
            candidate: r.reply
          }))
        const script = world.pics ?? EMPTY_PICS
        const askedIds = picsCalls.flatMap((call) => call.ids.map(String))
        const observe =
          op.op === 'detect'
            ? {
                force: op.force === true,
                nowMs,
                steamPidReads: pidReads,
                steamNotRunning:
                  pidReads > 0 &&
                  Array.isArray(world.steamPids ?? []) &&
                  (world.steamPids ?? []).length === 0,
                candidates,
                pics:
                  clientGets === 0
                    ? { outcome: 'not-asked' }
                    : {
                        outcome:
                          script.kind === 'answer'
                            ? 'answer'
                            : script.kind === 'timeout'
                              ? 'timeout'
                              : 'failure',
                        clientGets,
                        requested: askedIds,
                        calls: picsCalls.map((call) => ({
                          label: call.label,
                          ids: call.ids,
                          args: plain(call.rest)
                        })),
                        ...(script.kind === 'answer'
                          ? {
                              builds: Object.fromEntries(
                                Object.entries(script.builds).filter(([id]) =>
                                  askedIds.includes(id)
                                )
                              )
                            }
                          : {})
                      }
              }
            : null

        steps.push({
          input: { op, world, advanceMs: step.advanceMs ?? 0, nowMs },
          observe,
          results: plain(results),
          cacheBefore,
          cacheAfter: cacheOf(),
          picsAtBefore,
          picsAtAfter: picsAtOf(),
          emits,
          rust,
          log: sink
            .filter(
              (l) => l.step === i && l.text.startsWith('Steam: update check')
            )
            .map((l) => l.text)
        })
      }
      return normalisePaths({ tag: c.tag, seed, steps }, p.home)
    } finally {
      restoreLogs()
      pidsSpy.mockRestore()
    }
  })
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

interface RecordedStep {
  input: { op: Op; world: World; advanceMs: number; nowMs: number }
  observe: {
    force: boolean
    nowMs: number
    steamPidReads: number
    steamNotRunning: boolean
    candidates: { appId: string; kind: string; candidate: unknown }[]
    pics: { outcome: string; requested?: string[] }
  } | null
  results: SteamUpdateState[] | null
  cacheBefore: Record<string, SteamUpdateState | null>
  cacheAfter: Record<string, SteamUpdateState | null>
  picsAtBefore: Record<string, number | null>
  picsAtAfter: Record<string, number | null>
  emits: { channel: string; args: unknown[] }[]
  rust: { channel: string; args: unknown[]; reply: unknown }[]
  log: string[]
}

async function recordedOf(id: string): Promise<RecordedStep[]> {
  const c = CASES.find((x) => x.id === `updates--${id}`)
  expect(c).toBeDefined()
  return ((await runUpdateCase(c as UpdateCase)) as { steps: RecordedStep[] })
    .steps
}

describe('steam update-cache oracle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    writeOrCompareGolden(SLICE, c.id, await runUpdateCase(c), MODE)
  })

  it('has a case list at or above the floor, one golden per case, and a manifest that agrees', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, UPDATES_FLOOR, MODE)
    assertManifest(SLICE, ids, UPDATES_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(SLICE, UPDATES_FLOOR)
  })

  it('tags every case with a D-12 gate item, and every update case update-badge', () => {
    for (const c of CASES) {
      expect(GATE_TAGS).toContain(c.tag)
      expect([c.id, c.tag]).toEqual([c.id, 'update-badge'])
    }
  })

  it('finds a stale build for a registered game: PICS asked once, the entry reads stale', async () => {
    const [step] = await recordedOf('registered-stale-build')
    const s = step as RecordedStep
    expect(s.observe?.steamNotRunning).toBe(true)
    expect(s.observe?.candidates).toHaveLength(1)
    expect(s.observe?.candidates[0]?.kind).toBe('registered')
    expect(s.observe?.pics.outcome).toBe('answer')
    expect(s.observe?.pics.requested).toEqual([APP])
    expect(s.cacheBefore[APP]).toBeNull()
    expect(s.cacheAfter[APP]).toMatchObject({
      appId: APP,
      kind: 'registered',
      state: 'stale',
      installedBuild: '100',
      targetBuild: '200',
      branch: 'public',
      checkedAt: PINNED_NOW_MS
    })
    expect(s.picsAtAfter[APP]).toBe(PINNED_NOW_MS)
    expect(s.log).toEqual([
      'Steam: update check apps=1 stale=1 unknown=0 pics=ok'
    ])
  })

  it('reads an update Steam already scheduled from the ACF alone: stale, no PICS, the pending counters kept', async () => {
    for (const id of [
      'acf-pending-update-required',
      'acf-pending-running-steam',
      'acf-pending-target-differs',
      'acf-pending-scheduled-bytes',
      'acf-pending-target-zero'
    ]) {
      const [s] = (await recordedOf(id)) as [RecordedStep]
      expect([id, s.observe?.pics.outcome]).toEqual([id, 'not-asked'])
      expect([id, s.cacheAfter[APP]?.state]).toEqual([id, 'stale'])
      expect(s.cacheAfter[APP]?.pending).toBeDefined()
    }
    const [required] = (await recordedOf('acf-pending-update-required')) as [
      RecordedStep
    ]
    expect(required.cacheAfter[APP]?.targetBuild).toBe('300')
    const [zero] = (await recordedOf('acf-pending-target-zero')) as [
      RecordedStep
    ]
    expect(zero.cacheAfter[APP]?.targetBuild).toBeUndefined()
    const [bare] = (await recordedOf('acf-bare-bytes-not-pending')) as [
      RecordedStep
    ]
    expect(bare.observe?.pics.outcome).toBe('answer')
    expect(bare.cacheAfter[APP]?.state).toBe('current')
    expect(bare.cacheAfter[APP]?.pending).toBeUndefined()
  })

  it('asks PICS for a registered game only when Steam is definitely not running', async () => {
    const [current] = (await recordedOf('registered-current')) as [RecordedStep]
    expect(current.cacheAfter[APP]?.state).toBe('current')
    for (const id of [
      'steam-running-skips-pics',
      'steam-probe-unknown-skips-pics'
    ]) {
      const [s] = (await recordedOf(id)) as [RecordedStep]
      expect([id, s.observe?.pics.outcome]).toEqual([id, 'not-asked'])
      expect([id, s.observe?.steamNotRunning]).toEqual([id, false])
      expect([id, s.observe?.steamPidReads]).toEqual([id, 1])
      expect([id, s.cacheAfter[APP]?.state]).toEqual([id, 'current'])
      expect(s.cacheAfter[APP]?.targetBuild).toBeUndefined()
    }
  })

  it('treats a bridge install by its branch: stale, current, beta, unresolved; no Steam probe', async () => {
    const [stale] = (await recordedOf('bridge-stale')) as [RecordedStep]
    expect(stale.cacheAfter['2001']).toMatchObject({
      kind: 'bridge',
      state: 'stale',
      targetBuild: '200'
    })
    expect(stale.observe?.steamPidReads).toBe(0)
    const [cur] = (await recordedOf('bridge-current')) as [RecordedStep]
    expect(cur.cacheAfter['2001']?.state).toBe('current')
    const [beta] = (await recordedOf('bridge-beta-branch')) as [RecordedStep]
    expect(beta.cacheAfter['2001']).toMatchObject({
      state: 'stale',
      branch: 'beta',
      targetBuild: '300'
    })
    const [un] = (await recordedOf('bridge-branch-unresolved')) as [
      RecordedStep
    ]
    expect(un.cacheAfter['2001']).toMatchObject({
      state: 'unknown',
      reason: 'branch-unresolved'
    })
  })

  it('resolves PICS builds: a gated, zero, non-numeric or absent build is unknown, a number is read as text', async () => {
    const [s] = (await recordedOf('pics-build-resolution')) as [RecordedStep]
    const state = (id: string) => s.cacheAfter[id]?.state
    expect(state('2101')).toBe('unknown')
    expect(state('2102')).toBe('stale')
    expect(state('2103')).toBe('unknown')
    expect(state('2104')).toBe('unknown')
    expect(state('2105')).toBe('stale')
    expect(s.cacheAfter['2105']?.targetBuild).toBe('400')
    expect(state('2106')).toBe('unknown')
    expect(s.observe?.pics.requested).toHaveLength(6)
  })

  it('batches every game that needs PICS into one read, in library order', async () => {
    const [s] = (await recordedOf('batched-one-pics-call')) as [RecordedStep]
    expect(s.observe?.pics.requested).toEqual(['2001', '3001', '2002'])
    expect(s.observe?.steamPidReads).toBe(1)
  })

  it('considers only installed, numeric, readable games, and honours an appIds filter', async () => {
    const [skip] = (await recordedOf('not-installed-skipped')) as [RecordedStep]
    expect(skip.observe?.candidates.map((c) => c.appId)).toEqual(['3002'])
    const [filter] = (await recordedOf('app-ids-filter')) as [RecordedStep]
    expect(filter.observe?.candidates.map((c) => c.appId)).toEqual(['3002'])
    for (const id of [
      'non-numeric-app-id-no-candidate',
      'acf-read-unavailable-no-candidate',
      'bridge-acf-unreadable-no-candidate'
    ]) {
      const [s] = (await recordedOf(id)) as [RecordedStep]
      expect([id, s.results]).toEqual([id, []])
      expect([id, s.observe?.pics.outcome]).toEqual([id, 'not-asked'])
    }
    const [none] = (await recordedOf('non-numeric-app-id-no-candidate')) as [
      RecordedStep
    ]
    expect(none.rust).toEqual([])
  })

  it('reuses the PICS answer inside the TTL, refetches at the TTL, and force bypasses it', async () => {
    const [first, reuse] = (await recordedOf('ttl-reuse')) as [
      RecordedStep,
      RecordedStep
    ]
    expect(reuse.observe?.pics.outcome).toBe('not-asked')
    expect(reuse.cacheAfter['2001']?.targetBuild).toBe('200')
    expect(reuse.cacheAfter['2001']?.checkedAt).toBe(PINNED_NOW_MS + 1000)
    expect(reuse.picsAtAfter['2001']).toBe(first.picsAtAfter['2001'])
    const [, inside, at] = (await recordedOf('ttl-boundary')) as [
      RecordedStep,
      RecordedStep,
      RecordedStep
    ]
    expect(inside.input.advanceMs).toBe(STEAM_UPDATE_PICS_TTL_MS - 1)
    expect(inside.observe?.pics.outcome).toBe('not-asked')
    expect(at.observe?.pics.outcome).toBe('answer')
    const [, registered] = (await recordedOf('ttl-reuse-registered')) as [
      RecordedStep,
      RecordedStep
    ]
    expect(registered.observe?.pics.outcome).toBe('not-asked')
    expect(registered.observe?.steamPidReads).toBe(1)
    const [, forced] = (await recordedOf('force-bypasses-ttl')) as [
      RecordedStep,
      RecordedStep
    ]
    expect(forced.observe?.force).toBe(true)
    expect(forced.observe?.pics.outcome).toBe('answer')
    expect(forced.cacheAfter['2001']?.targetBuild).toBe('999')
    const [, moved] = (await recordedOf('ttl-miss-branch-changed')) as [
      RecordedStep,
      RecordedStep
    ]
    expect(moved.observe?.pics.outcome).toBe('answer')
    expect(moved.cacheAfter['2001']?.branch).toBe('beta')
  })

  it('keeps the prior state on a PICS timeout or failure, and never invents stale or current', async () => {
    for (const [id, reason] of [
      ['pics-timeout-keeps-prior', 'pics-timeout'],
      ['pics-failure-keeps-prior', 'pics-failed']
    ] as const) {
      const [, s] = (await recordedOf(id)) as [RecordedStep, RecordedStep]
      expect([id, s.cacheAfter['2001']]).toEqual([
        id,
        expect.objectContaining({
          state: 'stale',
          targetBuild: '200',
          reason,
          checkedAt: PINNED_NOW_MS + 1000
        })
      ])
    }
    for (const [id, reason] of [
      ['pics-timeout-no-prior-unknown', 'pics-timeout'],
      ['pics-failure-no-prior-unknown', 'pics-failed'],
      ['pics-no-client-no-prior-unknown', 'pics-failed']
    ] as const) {
      const [s] = (await recordedOf(id)) as [RecordedStep]
      expect([id, s.cacheAfter['2001']]).toEqual([
        id,
        expect.objectContaining({ state: 'unknown', reason })
      ])
    }
  })

  it('handles a registered game when PICS failed: fall back to the ACF, keep the prior, accept a reached target', async () => {
    const [none] = (await recordedOf(
      'registered-pics-failure-no-prior-acf-current'
    )) as [RecordedStep]
    expect(none.cacheAfter[APP]?.state).toBe('current')
    expect(none.cacheAfter[APP]?.reason).toBeUndefined()
    for (const id of [
      'registered-pics-failure-keeps-prior',
      'registered-pics-timeout-keeps-prior'
    ]) {
      const [, s] = (await recordedOf(id)) as [RecordedStep, RecordedStep]
      expect([id, s.cacheAfter[APP]?.state]).toEqual([id, 'stale'])
      expect(s.cacheAfter[APP]?.reason).toMatch(/^pics-/)
    }
    const [, reached] = (await recordedOf(
      'registered-pics-failure-acf-reached-target'
    )) as [RecordedStep, RecordedStep]
    expect(reached.cacheAfter[APP]).toMatchObject({
      state: 'current',
      installedBuild: '200',
      targetBuild: '200'
    })
    expect(reached.cacheAfter[APP]?.reason).toBeUndefined()
    const [, moved] = (await recordedOf(
      'registered-pics-failure-acf-moved-other'
    )) as [RecordedStep, RecordedStep]
    expect(moved.cacheAfter[APP]).toMatchObject({
      state: 'stale',
      installedBuild: '150',
      targetBuild: '200',
      reason: 'pics-failed'
    })
  })

  it('sets an estimate on an existing entry only, and carries it while the target build is unchanged', async () => {
    const [, set] = (await recordedOf('set-estimate')) as [
      RecordedStep,
      RecordedStep
    ]
    expect(set.cacheAfter['2001']?.estimate?.targetBuild).toBe('200')
    const [absent] = (await recordedOf('set-estimate-absent-noop')) as [
      RecordedStep
    ]
    expect(absent.cacheAfter['2001']).toBeNull()
    const [, , carried] = (await recordedOf('estimate-carried')) as [
      RecordedStep,
      RecordedStep,
      RecordedStep
    ]
    expect(carried.cacheBefore['2001']?.estimate).toBeDefined()
    expect(carried.cacheAfter['2001']?.estimate?.targetBuild).toBe('200')
    const [, , dropped] = (await recordedOf(
      'estimate-dropped-on-new-target'
    )) as [RecordedStep, RecordedStep, RecordedStep]
    expect(dropped.cacheAfter['2001']?.targetBuild).toBe('300')
    expect(dropped.cacheAfter['2001']?.estimate).toBeUndefined()
  })

  it('evicts an entry and its PICS time, so the next check asks PICS again', async () => {
    const [, gone, again] = (await recordedOf('invalidate')) as [
      RecordedStep,
      RecordedStep,
      RecordedStep
    ]
    expect(gone.cacheAfter['2001']).toBeNull()
    expect(gone.picsAtAfter['2001']).toBeNull()
    expect(again.observe?.pics.outcome).toBe('answer')
    const [noop] = (await recordedOf('invalidate-absent-noop')) as [
      RecordedStep
    ]
    expect(noop.cacheAfter['2001']).toBeNull()
  })

  it('evicts on the updateDone event; only a completed update pushes the library entry', async () => {
    const [, done, after] = (await recordedOf('update-done-invalidates')) as [
      RecordedStep,
      RecordedStep,
      RecordedStep
    ]
    expect(done.cacheAfter['2001']).toBeNull()
    expect(done.emits.map((e) => e.channel)).toEqual(['pushGameToLibrary'])
    expect(after.observe?.pics.outcome).toBe('answer')
    const [, notDone] = (await recordedOf(
      'update-done-not-completed-invalidates'
    )) as [RecordedStep, RecordedStep]
    expect(notDone.cacheAfter['2001']).toBeNull()
    expect(notDone.emits).toEqual([])
    const [, other] = (await recordedOf('update-done-keeps-other-apps')) as [
      RecordedStep,
      RecordedStep
    ]
    expect(other.cacheAfter['2001']).toBeNull()
    expect(other.cacheAfter['2003']?.state).toBe('stale')
  })
})

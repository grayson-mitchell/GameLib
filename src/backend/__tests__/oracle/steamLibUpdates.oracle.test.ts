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
export const UPDATES_FLOOR = 1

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
  return [
    // The tracer: a registered (Steam-library) game whose ACF build is older than the anonymous PICS
    // answer, with Steam definitely not running, so PICS is asked and the entry reads `stale`.
    caseOf(
      'registered-stale-build',
      [installed(APP)],
      {
        native: { [APP]: acf('100') },
        pics: answer({ [APP]: pub('200') })
      },
      [detect()]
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
})

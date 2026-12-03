/**
 * The Steam update-detection oracle (Phase 90.1, D-14): the golden/update_detect family.
 *
 * Drives the real TypeScript update detection (`updateDetection.ts`: `detectSteamUpdates`,
 * `invalidateSteamUpdateState`, `recordSteamUpdateEstimate`) over a fake HOME seeded with native and
 * bridge appmanifests, and records its I/O: the ACF reads, the owner's `steamlib_update_*` calls with
 * their replies, the one batched anonymous PICS read and the Steam-process probe answer. The decision
 * is already Rust (`gamelib-steamlib` `updates.rs`, 89); the owner here is scripted with its semantics
 * (`steamInstallUpdateWorld.ts`).
 *
 * It also records the bridge pre-launch update prompt (`updateLaunchPrompt.ts`
 * `gateBridgeLaunchOnUpdate`), split along user ruling 2: the queue facts only the TS caller holds
 * (a native install in flight, an update already queued, the queue running) are the step's `input`;
 * the decision (`abort-notice` with its message key, `launch`, or `ask` with its title, message and
 * target build) is `result.decision`; the dialog answer and the queue add the TS caller performs are
 * `result.dialog` and `result.queueAdd`; the ack store document is seeded under
 * `seed.stores.steam_update_prompt_ack` and recorded after as `result.ack`. The Rust replay compares
 * the decision and the ack writes only.
 *
 * Every case is tagged `update-badge` (D-12 item 2). `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records,
 * the default compares.
 */
import { existsSync, readFileSync } from 'fs'
import { join } from 'path'
import i18next from 'i18next'
import SteamGame from 'backend/storeManagers/steam/games'
import type { ManagerDeps } from 'backend/services/types'
import {
  detectSteamUpdates,
  getLastKnownSteamUpdateState,
  invalidateSteamUpdateState,
  recordSteamUpdateEstimate,
  STEAM_UPDATE_PRELAUNCH_TIMEOUT_MS,
  STEAM_UPDATE_REFRESH_TIMEOUT_MS,
  type SteamUpdateDeps
} from 'backend/storeManagers/steam/updateDetection'
import { gateBridgeLaunchOnUpdate } from 'backend/storeManagers/steam/updateLaunchPrompt'
import type {
  SteamUpdateEstimate,
  SteamUpdateState
} from 'backend/storeManagers/steam/mirror/updateTypes'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  PINNED_NOW_MS,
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
  bridgeInstall,
  bridgeSteamapps,
  hang,
  nativeAcf,
  picsBranches,
  updateWorld,
  withBounds,
  type OwnerPrior,
  type UpdateWorld,
  type UpdateWorldOpts
} from './steamInstallUpdateWorld'

const FAMILY = 'update_detect'
const MODE = steamInstallGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
export const UPDATE_DETECT_FLOOR = 37

type CaseResult = { seed?: Partial<GoldenSeed>; steps: GoldenStep[] }

interface OracleCase {
  id: string
  tag: GateTag
  run(p: SteamInstallOracleProfile): Promise<CaseResult>
}

const REG = '730'
const BRIDGE = '440'

/** Every bound a detection pass can wait on, fired from the fake clock when hit. */
const DETECT_BOUNDS = [
  STEAM_UPDATE_REFRESH_TIMEOUT_MS,
  STEAM_UPDATE_PRELAUNCH_TIMEOUT_MS
]

// ---------------------------------------------------------------------------------------------
// Detection steps
// ---------------------------------------------------------------------------------------------

/** The input of a detection step: the pass options, plus the probe answer the host gives. */
interface DetectInput {
  appIds?: string[]
  force?: boolean
  timeoutMs?: number
}

const mirrorOf = (w: UpdateWorld): Record<string, SteamUpdateState | null> => {
  const deps = w.deps as unknown as SteamUpdateDeps
  return Object.fromEntries(
    [...w.libraryState.library.keys()].map((id) => [
      id,
      getLastKnownSteamUpdateState(deps, id) ?? null
    ])
  )
}

/** One `detectSteamUpdates` pass, with what the mirror holds for each app afterwards. */
async function stepDetect(
  p: SteamInstallOracleProfile,
  w: UpdateWorld,
  input: DetectInput = {}
): Promise<GoldenStep> {
  const deps = w.deps as unknown as SteamUpdateDeps
  const states = await withBounds(p, DETECT_BOUNDS, () =>
    detectSteamUpdates(deps, input)
  )
  return recordStep(
    p,
    'detectSteamUpdates',
    { ...input, steamPids: w.probes.steamPids },
    { states, mirror: mirrorOf(w) }
  )
}

type Pass =
  | (DetectInput & {
      kind?: 'detect'
      advanceMs?: number
      steamPids?: number[] | null
    })
  | { kind: 'invalidate'; appId: string }
  | { kind: 'estimate'; appId: string; estimate: SteamUpdateEstimate }

/** A detection case: one world, then one step per entry of `passes`. */
function detectCase(
  id: string,
  opts: UpdateWorldOpts & {
    passes: Pass[]
    /** Rust channels scripted after the world (an owner op that rejects). */
    rust?: Record<string, unknown>
  }
): OracleCase {
  return {
    id,
    tag: 'update-badge',
    run: async (p) => {
      const w = updateWorld(p, opts)
      for (const [channel, reply] of Object.entries(opts.rust ?? {})) {
        p.scriptRust(channel, reply)
      }
      const deps = w.deps as unknown as SteamUpdateDeps
      const steps: GoldenStep[] = []
      for (const pass of opts.passes) {
        if (pass.kind === 'invalidate') {
          await invalidateSteamUpdateState(deps, pass.appId)
          steps.push(
            recordStep(
              p,
              'invalidateSteamUpdateState',
              { appId: pass.appId },
              { mirror: mirrorOf(w) }
            )
          )
          continue
        }
        if (pass.kind === 'estimate') {
          await recordSteamUpdateEstimate(deps, pass.appId, pass.estimate)
          steps.push(
            recordStep(
              p,
              'recordSteamUpdateEstimate',
              { appId: pass.appId, estimate: pass.estimate },
              { mirror: mirrorOf(w) }
            )
          )
          continue
        }
        const { advanceMs, steamPids, kind: _kind, ...input } = pass
        if (advanceMs) p.advance(advanceMs)
        if (steamPids !== undefined) w.probes.steamPids = steamPids
        steps.push(await stepDetect(p, w, input))
      }
      return { seed: w.seed, steps }
    }
  }
}

/** A stale owner state for `appId` at `target`, checked `agoMs` before the pinned now. */
function stalePrior(
  appId: string,
  kind: SteamUpdateState['kind'],
  installed: string,
  target: string,
  agoMs: number,
  extra: Partial<SteamUpdateState> = {}
): OwnerPrior {
  return {
    state: {
      appId,
      kind,
      state: 'stale',
      installedBuild: installed,
      targetBuild: target,
      branch: 'public',
      checkedAt: PINNED_NOW_MS - agoMs,
      ...extra
    },
    picsAt: PINNED_NOW_MS - agoMs
  }
}

const ESTIMATE: SteamUpdateEstimate = {
  targetBuild: '200',
  downloadBytes: 734003200,
  peakBytes: 268435456,
  oldManifestAvailable: true,
  computedAt: PINNED_NOW_MS
}

// ---------------------------------------------------------------------------------------------
// Prompt steps (ruling 2)
// ---------------------------------------------------------------------------------------------

interface PromptFacts {
  /** A native install entry for the app (`aborted` marks one that was stopped), or none. */
  inFlight?: { aborted: boolean } | null
  /** An update element for the app waits in the download queue. */
  queuedUpdate?: boolean
  /** The queue's state: `running` blocks Play while an update waits. */
  queueState?: 'running' | 'paused' | 'idle'
  /** The dialog's answer (the button index), when the prompt asks. */
  answer?: number
}

interface CopyCall {
  key: unknown
  default: unknown
  params: unknown
}

type TFn = (...args: unknown[]) => unknown

/** The ack store's document on disk (the engine's version envelope left out), or `{}`. */
function ackDocument(p: SteamInstallOracleProfile): Record<string, unknown> {
  const file = join(p.userData, 'store_cache', 'steam_update_prompt_ack.json')
  if (!existsSync(file)) return {}
  const doc = JSON.parse(readFileSync(file, 'utf8')) as Record<string, unknown>
  delete doc.__internal__
  return doc
}

/**
 * A prompt case for the bridge app: the world (a bridge install at build 100 and the PICS answer),
 * the queue facts and the dialog answer, then one `gateBridgeLaunchOnUpdate` step.
 */
function promptCase(
  id: string,
  opts: Partial<UpdateWorldOpts> &
    PromptFacts & {
      /** A target build already acknowledged ("Don't ask again for this build"). */
      ack?: string
    }
): OracleCase {
  return {
    id,
    tag: 'update-badge',
    run: async (p) => {
      const ackStore = p.stores.steam.steamUpdatePromptAckStore as unknown as {
        set(key: string, value: string): void
      }
      if (opts.ack !== undefined) ackStore.set(BRIDGE, opts.ack)
      const ackBefore = ackDocument(p)
      const w = updateWorld(p, {
        library: opts.library ?? [BRIDGE],
        files: opts.files ?? bridgeInstall({ appId: BRIDGE, buildid: '100' }),
        anonPics:
          opts.anonPics ??
          picsBranches({ [BRIDGE]: { public: { buildid: '200' } } }),
        ...(opts.priors ? { priors: opts.priors } : {})
      })

      const inFlight = opts.inFlight ?? null
      const queuedUpdate = opts.queuedUpdate ?? false
      const queueState = opts.queueState ?? 'idle'
      const session = (
        w.deps.steamSession as {
          gameSession: { nativeInstallsInFlight: Map<string, unknown> }
        }
      ).gameSession
      if (inFlight) session.nativeInstallsInFlight.set(BRIDGE, inFlight)
      const notices: Array<{ title: string; body: string }> = []
      const dialogs: Array<Record<string, unknown>> = []
      let queueAdd: unknown = null
      Object.assign(w.deps, {
        notifications: {
          show: (n: { title: string; body: string }) => {
            notices.push({ title: n.title, body: n.body })
          }
        },
        dialogs: {
          showMessageBox: (o: Record<string, unknown>) => {
            dialogs.push(o)
            return Promise.resolve({ response: opts.answer ?? 0 })
          }
        },
        getDownloadQueue: () => ({
          getQueueInformation: () => ({
            elements: queuedUpdate
              ? [{ type: 'update', params: { appName: BRIDGE } }]
              : [],
            state: queueState
          }),
          addToQueue: (element: unknown) => {
            queueAdd = element
            return Promise.resolve()
          }
        })
      })

      const tSpy = jest.spyOn(i18next as unknown as { t: TFn }, 't')
      let returned: 'launch' | 'abort'
      let copies: CopyCall[]
      try {
        const game = new SteamGame(BRIDGE, w.deps as unknown as ManagerDeps)
        returned = await withBounds(p, DETECT_BOUNDS, () =>
          gateBridgeLaunchOnUpdate(game)
        )
        copies = tSpy.mock.calls.map((args) => ({
          key: args[0] ?? null,
          default: args[1] ?? null,
          params: args[2] ?? null
        }))
      } finally {
        tSpy.mockRestore()
      }

      let decision: Record<string, unknown>
      if (notices.length > 0) {
        decision = {
          kind: 'abort-notice',
          messageKey: copies[0]?.key ?? null,
          title: notices[0]!.title,
          body: notices[0]!.body
        }
      } else if (dialogs.length > 0) {
        const box = dialogs[0]!
        decision = {
          kind: 'ask',
          messageKey: copies[0]?.key ?? null,
          title: box.title,
          message: box.message,
          targetBuild: w.owner.states.get(BRIDGE)?.targetBuild ?? null,
          buttons: box.buttons,
          defaultId: box.defaultId,
          cancelId: box.cancelId
        }
      } else {
        decision = { kind: 'launch' }
      }
      expect(notices.length + dialogs.length).toBeLessThanOrEqual(1)

      const step = recordStep(
        p,
        'gateBridgeLaunchOnUpdate',
        {
          appId: BRIDGE,
          inFlight,
          queuedUpdate,
          queueRunning: queueState === 'running',
          queueState
        },
        {
          decision,
          dialog: dialogs.length > 0 ? { answer: opts.answer ?? 0 } : null,
          queueAdd,
          ack: ackDocument(p),
          returned,
          copies
        }
      )
      return {
        seed: {
          ...w.seed,
          stores: { ...w.seed.stores, steam_update_prompt_ack: ackBefore }
        },
        steps: [step]
      }
    }
  }
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

const bridgeAt = (buildid: string, extra: Record<string, unknown> = {}) =>
  bridgeInstall({ appId: BRIDGE, buildid, ...extra })

const CASES: readonly OracleCase[] = [
  // ── detection passes ───────────────────────────────────────────────────────────────────────
  // The tracer: one registered install with Steam closed, so PICS is asked and answers a newer build.
  detectCase('update_detect--registered-stale', {
    library: [REG],
    files: nativeAcf({ appId: REG, buildid: '100' }),
    steamPids: [],
    anonPics: picsBranches({ [REG]: { public: { buildid: '200' } } }),
    passes: [{}]
  }),
  detectCase('update_detect--bridge-and-registered-one-pass', {
    // Steam is running: the registered install is current from its ACF and only the bridge is asked.
    library: [BRIDGE, REG],
    files: {
      ...bridgeAt('100'),
      ...nativeAcf({ appId: REG, buildid: '500' })
    },
    anonPics: picsBranches({ [BRIDGE]: { public: { buildid: '200' } } }),
    passes: [{}]
  }),
  detectCase('update_detect--bridge-current', {
    library: [BRIDGE],
    files: bridgeAt('200'),
    anonPics: picsBranches({ [BRIDGE]: { public: { buildid: '200' } } }),
    passes: [{}]
  }),
  detectCase('update_detect--pics-not-asked-within-ttl', {
    library: [BRIDGE],
    files: bridgeAt('100'),
    anonPics: picsBranches({ [BRIDGE]: { public: { buildid: '200' } } }),
    passes: [{}, { advanceMs: 300_000 }, { advanceMs: 299_999 }]
  }),
  detectCase('update_detect--pics-asked-again-at-ttl', {
    library: [BRIDGE],
    files: bridgeAt('100'),
    anonPics: picsBranches({ [BRIDGE]: { public: { buildid: '200' } } }),
    passes: [{}, { advanceMs: 600_000 }]
  }),
  detectCase('update_detect--force-bypasses-ttl', {
    library: [BRIDGE],
    files: bridgeAt('100'),
    anonPics: picsBranches({ [BRIDGE]: { public: { buildid: '200' } } }),
    passes: [{}, { advanceMs: 60_000, force: true }]
  }),
  detectCase('update_detect--pics-timeout', {
    // The anonymous read hangs: the 20 s refresh bound fires, and the pass observes a timeout.
    library: [BRIDGE],
    files: bridgeAt('100'),
    anonPics: () => hang(),
    passes: [{}]
  }),
  detectCase('update_detect--pics-timeout-prelaunch-bound', {
    library: [BRIDGE],
    files: bridgeAt('100'),
    anonPics: () => hang(),
    passes: [
      {
        appIds: [BRIDGE],
        force: true,
        timeoutMs: STEAM_UPDATE_PRELAUNCH_TIMEOUT_MS
      }
    ]
  }),
  detectCase('update_detect--pics-failed', {
    library: [BRIDGE],
    files: bridgeAt('100'),
    anonPics: { ok: false, kind: 'network' },
    passes: [{}]
  }),
  detectCase('update_detect--pics-timeout-keeps-prior', {
    // A bridge app the owner already knew as stale keeps that state through a failed read.
    library: [BRIDGE],
    files: bridgeAt('100'),
    priors: { [BRIDGE]: stalePrior(BRIDGE, 'bridge', '100', '200', 700_000) },
    anonPics: () => hang(),
    passes: [{}]
  }),
  detectCase('update_detect--pics-answer-without-entry', {
    library: [BRIDGE],
    files: bridgeAt('100'),
    anonPics: picsBranches({}),
    passes: [{}]
  }),
  detectCase('update_detect--batch-needed-ids-only', {
    // 440 and 442 were answered a minute ago: only 441 is named in the one batched read.
    library: ['440', '441', '442'],
    files: {
      ...bridgeInstall({ appId: '440', buildid: '100' }),
      ...bridgeInstall({ appId: '441', buildid: '100' }),
      ...bridgeInstall({ appId: '442', buildid: '100' })
    },
    priors: {
      '440': stalePrior('440', 'bridge', '100', '200', 60_000),
      '442': stalePrior('442', 'bridge', '100', '300', 60_000)
    },
    anonPics: picsBranches({ '441': { public: { buildid: '250' } } }),
    passes: [{}]
  }),
  detectCase('update_detect--steam-running-then-not', {
    library: [REG],
    files: nativeAcf({ appId: REG, buildid: '100' }),
    anonPics: picsBranches({ [REG]: { public: { buildid: '200' } } }),
    passes: [{ steamPids: [4242] }, { steamPids: [] }]
  }),
  detectCase('update_detect--steam-probe-fails', {
    // An unusable probe answer is "unknown", never "not running": PICS is not asked.
    library: [REG],
    files: nativeAcf({ appId: REG, buildid: '100' }),
    steamPids: null,
    anonPics: picsBranches({ [REG]: { public: { buildid: '200' } } }),
    passes: [{}]
  }),
  detectCase('update_detect--registered-acf-update-pending', {
    // StateFlags bit 2 and a TargetBuildID: stale from the ACF alone, PICS not asked.
    library: [REG],
    files: nativeAcf({
      appId: REG,
      buildid: '100',
      stateFlags: 6,
      targetBuildId: '300',
      bytesToDownload: 5000,
      bytesDownloaded: 1000,
      scheduledAutoUpdate: 1795950000
    }),
    steamPids: [],
    anonPics: picsBranches({ [REG]: { public: { buildid: '200' } } }),
    passes: [{}]
  }),
  detectCase('update_detect--registered-failure-keeps-prior', {
    library: [REG],
    files: nativeAcf({ appId: REG, buildid: '100' }),
    steamPids: [],
    priors: { [REG]: stalePrior(REG, 'registered', '100', '200', 700_000) },
    anonPics: { ok: false, kind: 'network' },
    passes: [{}]
  }),
  detectCase('update_detect--registered-reached-known-target', {
    // The ACF now holds the build PICS last named: current, even though this read failed.
    library: [REG],
    files: nativeAcf({ appId: REG, buildid: '200' }),
    steamPids: [],
    priors: { [REG]: stalePrior(REG, 'registered', '100', '200', 700_000) },
    anonPics: () => hang(),
    passes: [{}]
  }),
  detectCase('update_detect--bridge-beta-branch', {
    library: [BRIDGE],
    files: bridgeAt('100', { betaKey: 'beta' }),
    anonPics: picsBranches({
      [BRIDGE]: { public: { buildid: '200' }, beta: { buildid: '250' } }
    }),
    passes: [{}]
  }),
  detectCase('update_detect--bridge-branch-password-gated', {
    library: [BRIDGE],
    files: bridgeAt('100', { betaKey: 'beta' }),
    anonPics: picsBranches({
      [BRIDGE]: {
        public: { buildid: '200' },
        beta: { buildid: '250', pwdrequired: '1' }
      }
    }),
    passes: [{}]
  }),
  detectCase('update_detect--app-ids-filter-and-uninstalled', {
    // 441 is not installed and 999 has no appmanifest anywhere: neither is observed.
    library: [BRIDGE, ['441', { is_installed: false, app_name: '441' }], '999'],
    files: {
      ...bridgeAt('100'),
      ...bridgeInstall({ appId: '441', buildid: '100' })
    },
    anonPics: picsBranches({ [BRIDGE]: { public: { buildid: '200' } } }),
    passes: [{ appIds: [BRIDGE, '441', '999'] }]
  }),
  detectCase('update_detect--invalidate', {
    library: [BRIDGE],
    files: bridgeAt('100'),
    anonPics: picsBranches({ [BRIDGE]: { public: { buildid: '200' } } }),
    passes: [{}, { kind: 'invalidate', appId: BRIDGE }, {}]
  }),
  detectCase('update_detect--invalidate-owner-rejects', {
    library: [BRIDGE],
    files: bridgeAt('100'),
    priors: { [BRIDGE]: stalePrior(BRIDGE, 'bridge', '100', '200', 60_000) },
    rust: {
      steamlib_update_invalidate: () => {
        throw new Error('owner down')
      }
    },
    passes: [{ kind: 'invalidate', appId: BRIDGE }]
  }),
  detectCase('update_detect--record-estimate-survives-a-pass', {
    // The badge's size estimate is kept by the next pass while the target build is the same.
    library: [BRIDGE],
    files: bridgeAt('100'),
    anonPics: picsBranches({ [BRIDGE]: { public: { buildid: '200' } } }),
    passes: [
      {},
      { kind: 'estimate', appId: BRIDGE, estimate: ESTIMATE },
      { advanceMs: 60_000 },
      { advanceMs: 600_000 }
    ]
  }),
  detectCase('update_detect--record-estimate-without-state', {
    library: [BRIDGE],
    files: bridgeAt('100'),
    passes: [{ kind: 'estimate', appId: BRIDGE, estimate: ESTIMATE }]
  }),

  // ── the pre-launch update prompt (ruling 2) ─────────────────────────────────────────────────
  promptCase('update_detect--prompt-acf-bit4-cleared', {
    // An interrupted update commit: the tree is unsafe, Play is refused before any network.
    files: bridgeAt('100', { stateFlags: 1026 })
  }),
  promptCase('update_detect--prompt-native-install-in-flight', {
    inFlight: { aborted: false }
  }),
  promptCase('update_detect--prompt-aborted-in-flight-ignored', {
    inFlight: { aborted: true },
    answer: 0
  }),
  promptCase('update_detect--prompt-update-queued-queue-running', {
    queuedUpdate: true,
    queueState: 'running'
  }),
  promptCase('update_detect--prompt-update-queued-queue-paused', {
    queuedUpdate: true,
    queueState: 'paused',
    answer: 0
  }),
  promptCase('update_detect--prompt-partial-ledger', {
    files: {
      ...bridgeAt('100'),
      [`${bridgeSteamapps(BRIDGE)}/gamelib-delta/${BRIDGE}.temps.json`]:
        '{"version":1,"files":[]}\n'
    },
    answer: 0
  }),
  promptCase('update_detect--prompt-ack-for-target-build', {
    ack: '200'
  }),
  promptCase('update_detect--prompt-ack-for-older-build', {
    ack: '150',
    answer: 0
  }),
  promptCase('update_detect--prompt-answer-play-anyway', { answer: 0 }),
  promptCase('update_detect--prompt-answer-update-now', { answer: 1 }),
  promptCase('update_detect--prompt-answer-dont-ask-again', { answer: 2 }),
  promptCase('update_detect--prompt-current-launches', {
    anonPics: picsBranches({ [BRIDGE]: { public: { buildid: '100' } } })
  }),
  promptCase('update_detect--prompt-pics-timeout-launches', {
    // Play never hangs on the network: the 3 s bound fires and the unknown state launches.
    anonPics: () => hang()
  })
]

const CASE_IDS = CASES.map((c) => c.id)

/** What the prompt cases decided and answered, filled as they run. */
const seenDecisions = new Set<unknown>()
const seenAnswers = new Set<unknown>()

describe(`steam install oracle: ${FAMILY}`, () => {
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(CASES.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
    '%s',
    async (_id, c) => {
      await withSteamInstallOracleProfile(async (p) => {
        const { seed, steps } = await c.run(p)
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
        if (c.id === 'update_detect--registered-stale') {
          const channels = steps[0]!.rust.map((r) => r.channel)
          const needs = channels.indexOf('steamlib_update_needs_pics')
          const pics = channels.indexOf('steamcm_anon_product_info')
          const observe = channels.indexOf('steamlib_update_observe')
          expect(needs).toBeGreaterThanOrEqual(0)
          expect(pics).toBeGreaterThan(needs)
          expect(observe).toBeGreaterThan(pics)
        }
        for (const step of steps) {
          if (step.op !== 'gateBridgeLaunchOnUpdate') continue
          const input = step.input as Record<string, unknown>
          const result = step.result as Record<string, unknown>
          expect(result.decision).toBeDefined()
          seenDecisions.add((result.decision as { kind: unknown }).kind)
          if (result.dialog) {
            seenAnswers.add((result.dialog as { answer: unknown }).answer)
          }
          for (const fact of ['inFlight', 'queuedUpdate', 'queueRunning']) {
            expect(input).toHaveProperty(fact)
          }
        }
      })
    }
  )

  it('records every prompt decision kind and every dialog answer', () => {
    expect([...seenDecisions].sort()).toEqual(['abort-notice', 'ask', 'launch'])
    expect([...seenAnswers].sort()).toEqual([0, 1, 2])
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, UPDATE_DETECT_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, UPDATE_DETECT_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, UPDATE_DETECT_FLOOR)
  })
})

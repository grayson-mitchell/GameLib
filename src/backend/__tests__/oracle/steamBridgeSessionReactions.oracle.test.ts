/**
 * The bridge session reactions oracle (Phase 97.2-07, D-05, D-09, D-13): the `session_reactions` golden family the Rust
 * `session::reactions` state machine is held to (record before port, 95 D-03). It drives the real `createReactions` of
 * `bridgeSessionReactions.ts` through its public seam, `expectBridgeSessionReactions`, `bindBridgeSessionGeneration` and
 * `registerBridgeSessionEvents`, with the effect modules mocked as `bridgeSessionReactions.test.ts` mocks them
 * (`relogDrmTrace`, `notify`, `publishOverlayExitNotice`, `maybeNotifyDrmModeFailed`, `pushDirectLaunchNotice`,
 * `reportDirectLaunchEarlyExit`, `watchOverlayAttach`): each mock records the call, its arguments and the virtual time.
 *
 * The clock is jest's modern fake clock over a pinned instant, advanced by hand between the case's frames (and past the 3 s
 * grace after the last one), so each recording is deterministic and takes no wall time. A frame's `atMs` is the virtual time
 * it is delivered at, so the session clock and the virtual clock agree.
 *
 * A case records one step `{ op: 'reactions', input, result }`:
 * - `input`: `{ appId, arms, generation, push, events, endAtMs }`. `arms` is the launch's `BridgeSessionArms`, `generation` the
 *   session's (the op's answer, bound once), `push` what the engine's exit-notice push answers (`true`, `false`, or `refuse`
 *   for a thrown error), `events` the frames in delivery order (`at` is the virtual time, `frame` the event and its members;
 *   an event may name its own `generation` or `appId` to be a stranger's) and `endAtMs` the time the recording ends.
 * - `result`: `{ effects, logs }`. `effects` are the calls the reactions made, in order, each `{ at, kind, ... }`:
 *   `attach-watch` (`appId`, `launchStartedAt`, `timeoutMs`; the watch's own 10 s default is spelled out), `relog`,
 *   `exit-push` (`runner`, `appName`), `notify` (`title`, `body`), `direct-early-exit` (`appId`, `route`, `elapsedMs`),
 *   `direct-notice` (`appId`, `notice`), `drm-notice` (`appId`, `step`, `cause`). `logs` are the lines the reactions logged,
 *   `{ at, level, line, after }`, where `after` is how many effects had been made when it was logged, so the order of a line
 *   against an effect is held too.
 *
 * Deltas (`session_reactions/deltas.json`, mirrored by `DELTAS` in the Rust replay):
 * - `thrown-text` (RESEARCH delta 3, T-28-04): the TypeScript logged a refused exit push's thrown text after `could not be
 *   pushed:`. The Rust logs the line without it. The replay compares the recorded line up to that colon.
 *
 * A structural difference, not a behaviour delta: the TypeScript adopts a session's generation from the first event that
 * names one newer than the replaced launch's, and the Rust knows it at launch (the reactions are keyed by app and
 * generation). Every case here binds the generation, as production does, so the difference is not recorded.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import i18next from 'i18next'
import Backend from 'i18next-fs-backend/cjs'
import { existsSync, readFileSync } from 'fs'
import { join } from 'path'
import { i18nextLanguageOptions, localeFileSegments } from 'common/languages'
import { relogDrmTrace } from 'backend/storeManagers/steam/gameDrmLaunch'
import { createSteamGameSessionState } from 'backend/storeManagers/steam/gameSessionState'
import type { SteamGameHandle } from 'backend/storeManagers/steam/router/steamGameHandle'
import {
  bindBridgeSessionGeneration,
  expectBridgeSessionReactions,
  registerBridgeSessionEvents,
  type BridgeSessionArms
} from 'backend/storeManagers/steam/bridge/bridgeSessionReactions'
import * as logger from 'backend/logger'
import { notify } from 'backend/dialog/dialog'
import { publishOverlayExitNotice } from 'backend/enginewine/state'
import { maybeNotifyDrmModeFailed } from 'backend/storeManagers/steam/bridge/bridgeLaunchNotices'
import {
  pushDirectLaunchNotice,
  reportDirectLaunchEarlyExit
} from 'backend/storeManagers/steam/bridge/bridgeDirectLaunchOutcome'
import { watchOverlayAttach } from 'backend/storeManagers/steam/bridge/overlay/overlayAttachWatch'
import {
  GOLDEN_ROOT,
  PINNED_NOW_MS,
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordDelta,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep
} from 'backend/testUtils/steamBridgeOracle/harness'

jest.mock('backend/storeManagers/steam/gameDrmLaunch', () => ({
  ...jest.requireActual('backend/storeManagers/steam/gameDrmLaunch'),
  relogDrmTrace: jest.fn()
}))
jest.mock('backend/dialog/dialog', () => ({
  ...jest.requireActual('backend/dialog/dialog'),
  notify: jest.fn()
}))
jest.mock('backend/enginewine/state', () => ({
  ...jest.requireActual('backend/enginewine/state'),
  publishOverlayExitNotice: jest.fn()
}))
jest.mock('backend/storeManagers/steam/bridge/bridgeLaunchNotices', () => ({
  ...jest.requireActual(
    'backend/storeManagers/steam/bridge/bridgeLaunchNotices'
  ),
  maybeNotifyDrmModeFailed: jest.fn()
}))
jest.mock(
  'backend/storeManagers/steam/bridge/bridgeDirectLaunchOutcome',
  () => ({
    ...jest.requireActual(
      'backend/storeManagers/steam/bridge/bridgeDirectLaunchOutcome'
    ),
    pushDirectLaunchNotice: jest.fn(),
    reportDirectLaunchEarlyExit: jest.fn()
  })
)
jest.mock(
  'backend/storeManagers/steam/bridge/overlay/overlayAttachWatch',
  () => ({
    ...jest.requireActual(
      'backend/storeManagers/steam/bridge/overlay/overlayAttachWatch'
    ),
    watchOverlayAttach: jest.fn()
  })
)

// The backend jest project shadows i18next with a key-echoing mock; the copy of record is the real one over the shipped
// catalogue, as the sidecar runs it.
jest.unmock('i18next')

const LOCALES_DIR = join(__dirname, '..', '..', '..', '..', 'public', 'locales')

/** The sidecar's i18next init (locale en), as `meta/genI18nGolden.ts` and `sidecar/bootstrap.ts` do it. */
async function initSidecarI18next(): Promise<void> {
  // eslint-disable-next-line import-x/no-named-as-default-member
  await i18next.use(Backend).init({
    initImmediate: false,
    backend: {
      allowMultiLoading: false,
      loadPath: (lng: string, namespace: string) =>
        join(LOCALES_DIR, ...localeFileSegments(lng, namespace))
    },
    debug: false,
    returnEmptyString: false,
    returnNull: false,
    fallbackLng: 'en',
    ...i18nextLanguageOptions('en'),
    ns: ['translation', 'gamelib'],
    defaultNS: 'translation'
  })
}

beforeAll(async () => {
  await initSidecarI18next()
})

const FAMILY = 'session_reactions'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const SESSION_REACTIONS_FLOOR = 46

const ID = (name: string): string => `${FAMILY}--${name}`

type DeltaKind = 'thrown-text'

const DELTA_REASONS: Record<DeltaKind, string> = {
  'thrown-text':
    "RESEARCH delta 3 (T-28-04). The recorded TypeScript logged a refused exit push's thrown error after `overlay exit notice could not be pushed:` (`String(error)`), which can carry a path or a host's message. The Rust logs `SteamGame: appId <id> overlay exit notice could not be pushed` and stops there. The replay compares the recorded warning up to that colon; the push, the pushed line and the notification are the recorded ones."
}

/** The watch's own default, `OVERLAY_ATTACH_TIMEOUT_MS` (not exported): a launch with no DRM arm passes no timeout. */
const DEFAULT_ATTACH_TIMEOUT_MS = 10_000

const APP_ID = '206060'

/** The wall time the launch registered at, in the recorded `attach-watch` call. */
const LAUNCH_STARTED_AT = 1_795_953_600_000

type Event = {
  /** The virtual time the frame is delivered at. */
  at: number
  /** A frame of another session (default: the case's generation). */
  generation?: number
  /** A frame of another app (default: the case's app). */
  appId?: string
  frame: Record<string, unknown>
}

interface ReactionsInput {
  appId: string
  arms: BridgeSessionArms
  generation: number
  push: true | false | 'refuse'
  events: Event[]
  endAtMs: number
}

interface ReactionsCase {
  id: string
  tag: GateTag
  delta?: DeltaKind
  input: ReactionsInput
}

const spawned = (at: number, monitored: boolean): Event => ({
  at,
  frame: { event: 'spawned', monitored }
})
const firstMatch = (at: number): Event => ({
  at,
  frame: { event: 'first-match' }
})
const settled = (at: number, wrapperCode?: number): Event => ({
  at,
  frame: {
    event: 'launcher-settled',
    ...(wrapperCode === undefined ? {} : { wrapperCode })
  }
})
const stopped = (at: number, endedOnItsOwn = true): Event => ({
  at,
  frame: { event: 'stopped', reason: 'game-gone', endedOnItsOwn }
})
const failed = (
  at: number,
  failure: 'wine-launch-failed' | 'wine-spawn-failed' = 'wine-launch-failed'
): Event => ({
  at,
  frame: { event: 'launch-failed', failure }
})

const overlayArms: BridgeSessionArms = {
  overlay: true,
  launchStartedAt: LAUNCH_STARTED_AT
}
const drmArms: BridgeSessionArms = { drm: { traceFile: '/t/trace' } }

const GRACE_MS = 3000
const OVERLAY = 'overlay-exit-notice'

const reaction = (
  name: string,
  arms: BridgeSessionArms,
  events: Event[],
  extra: {
    tag?: GateTag
    push?: true | false | 'refuse'
    endAtMs?: number
    delta?: DeltaKind
    appId?: string
  } = {}
): ReactionsCase => ({
  id: ID(name),
  tag: extra.tag ?? (arms.overlay ? OVERLAY : 'none'),
  delta: extra.delta,
  input: {
    appId: extra.appId ?? APP_ID,
    arms,
    generation: 3,
    push: extra.push ?? true,
    events,
    endAtMs:
      extra.endAtMs ??
      events.reduce((latest, e) => Math.max(latest, e.at), 0) + 2 * GRACE_MS
  }
})

const drmOverlayArms: BridgeSessionArms = {
  overlay: true,
  drm: { traceFile: '/t/trace' },
  launchStartedAt: LAUNCH_STARTED_AT
}
const withoutSteamArms: BridgeSessionArms = { withoutSteam: true }

const CASES: ReactionsCase[] = [
  // ----- the tracer: an overlay launch that dies early, the wrapper settling after the stop ---------------------
  reaction('overlay-early-exit-abnormal', overlayArms, [
    spawned(0, true),
    firstMatch(1000),
    stopped(6000),
    settled(6200, 1)
  ]),

  // ----- the overlay arm: the 30 s window ------------------------------------------------------------------------
  reaction('overlay-a-normal-exit-after-31s-is-not-abnormal', overlayArms, [
    spawned(0, true),
    firstMatch(1000),
    stopped(32_000),
    settled(32_100, 1)
  ]),
  reaction('overlay-an-exit-at-exactly-30s-is-abnormal', overlayArms, [
    spawned(0, true),
    firstMatch(1000),
    stopped(31_000),
    settled(31_100, 2)
  ]),
  reaction('overlay-an-exit-at-30001ms-is-not-abnormal', overlayArms, [
    spawned(0, true),
    firstMatch(1000),
    stopped(31_001),
    settled(31_100, 2)
  ]),
  reaction(
    'overlay-an-exit-at-exactly-30s-with-wrapper-0-is-normal',
    overlayArms,
    [spawned(0, true), firstMatch(1000), stopped(31_000), settled(31_100, 0)]
  ),
  reaction('overlay-no-first-match-is-never-abnormal', overlayArms, [
    spawned(0, true),
    stopped(5000),
    settled(5100, 1)
  ]),
  reaction(
    'overlay-no-first-match-and-no-settle-the-grace-decides-it-normal',
    overlayArms,
    [spawned(0, true), stopped(5000)]
  ),

  // ----- the overlay arm: the stop and the wrapper's settle, in either order -------------------------------------
  reaction('overlay-wrapper-0-settles-before-the-stop', overlayArms, [
    spawned(0, true),
    firstMatch(1000),
    settled(3000, 0),
    stopped(5000)
  ]),
  reaction(
    'overlay-wrapper-1-settles-before-the-stop-and-the-stop-decides',
    overlayArms,
    [spawned(0, true), firstMatch(1000), settled(3000, 1), stopped(5000)]
  ),
  reaction(
    'overlay-wrapper-0-settles-after-the-stop-inside-the-grace',
    overlayArms,
    [spawned(0, true), firstMatch(1000), stopped(5000), settled(5500, 0)]
  ),
  reaction('overlay-a-settle-at-2999ms-after-the-stop-decides', overlayArms, [
    spawned(0, true),
    firstMatch(1000),
    stopped(5000),
    settled(7999, 1)
  ]),
  reaction(
    'overlay-a-settle-at-2999ms-with-wrapper-0-is-normal-and-the-grace-never-fires',
    overlayArms,
    [spawned(0, true), firstMatch(1000), stopped(5000), settled(7999, 0)]
  ),
  reaction(
    'overlay-a-settle-at-3001ms-is-too-late-the-grace-decided',
    overlayArms,
    [spawned(0, true), firstMatch(1000), stopped(5000), settled(8001, 0)]
  ),
  reaction('overlay-no-settle-the-grace-decides-at-stop-plus-3s', overlayArms, [
    spawned(0, true),
    firstMatch(1000),
    stopped(5000)
  ]),
  reaction('overlay-a-settle-with-no-code-reads-as-abnormal', overlayArms, [
    spawned(0, true),
    firstMatch(1000),
    stopped(5000),
    settled(5200)
  ]),
  reaction('overlay-a-second-stop-arms-no-second-grace', overlayArms, [
    spawned(0, true),
    firstMatch(1000),
    stopped(5000),
    stopped(5500)
  ]),
  reaction('overlay-after-the-decision-everything-does-nothing', overlayArms, [
    spawned(0, true),
    firstMatch(1000),
    stopped(5000),
    settled(5200, 1),
    settled(5300, 1),
    stopped(5400),
    failed(5500)
  ]),

  // ----- the overlay arm: the attach watch -----------------------------------------------------------------------
  reaction(
    'overlay-the-attach-watch-starts-once-at-the-first-match',
    overlayArms,
    [spawned(0, true), firstMatch(1000), firstMatch(1100)]
  ),
  reaction(
    'overlay-an-unmonitored-spawn-starts-the-watch-at-the-spawn',
    overlayArms,
    [spawned(0, false), firstMatch(500), settled(4000, 0)]
  ),
  reaction('overlay-a-monitored-spawn-waits-for-the-first-match', overlayArms, [
    spawned(0, true),
    settled(4000, 0)
  ]),

  // ----- the overlay arm with the DRM arm ------------------------------------------------------------------------
  reaction(
    'overlay-drm-the-attach-watch-takes-the-drm-timeout',
    drmOverlayArms,
    [spawned(0, true), firstMatch(1000), stopped(5000), settled(5100, 1)]
  ),
  reaction(
    'overlay-drm-an-unmonitored-spawn-watches-30s-and-relogs-at-the-settle',
    drmOverlayArms,
    [spawned(0, false), settled(4000, 0)]
  ),

  // ----- a launch failure on the overlay arm ---------------------------------------------------------------------
  reaction(
    'overlay-a-launch-failure-after-the-stop-settles-the-wrapper-and-decides',
    overlayArms,
    [spawned(0, true), firstMatch(1000), stopped(5000), failed(6000)]
  ),
  reaction(
    'overlay-a-launch-failure-before-the-stop-lets-the-stop-decide',
    overlayArms,
    [spawned(0, true), firstMatch(1000), failed(2000), stopped(4000)]
  ),

  // ----- the in-app push -----------------------------------------------------------------------------------------
  reaction(
    'overlay-the-push-answers-false',
    overlayArms,
    [spawned(0, true), firstMatch(1000), stopped(5000), settled(5100, 1)],
    { push: false }
  ),
  reaction(
    'overlay-a-refused-push-still-notifies',
    overlayArms,
    [spawned(0, true), firstMatch(1000), stopped(5000), settled(5100, 1)],
    { push: 'refuse', delta: 'thrown-text' }
  ),

  // ----- the DRM trace relog -------------------------------------------------------------------------------------
  reaction('drm-relog-once-from-the-stop', drmArms, [
    spawned(0, true),
    stopped(5000),
    stopped(6000)
  ]),
  reaction('drm-relog-from-the-settle-when-no-monitor-runs', drmArms, [
    spawned(0, false),
    settled(3000, 0),
    stopped(5000)
  ]),
  reaction('drm-no-relog-from-the-settle-while-a-monitor-runs', drmArms, [
    spawned(0, true),
    settled(3000, 0),
    stopped(5000)
  ]),
  reaction('drm-a-settle-with-no-spawn-does-not-relog', drmArms, [
    settled(3000, 0)
  ]),
  reaction('drm-the-stop-then-the-settle-relog-once', drmArms, [
    spawned(0, false),
    stopped(2000),
    settled(3000, 0)
  ]),

  // ----- a DRM launch failure ------------------------------------------------------------------------------------
  reaction(
    'drm-a-launch-failure-relogs-and-notifies-the-bottle-stage-once',
    drmArms,
    [
      spawned(0, true),
      failed(2000),
      failed(2500, 'wine-spawn-failed'),
      stopped(3000)
    ]
  ),
  reaction('drm-a-spawn-failure-names-its-word', drmArms, [
    failed(1000, 'wine-spawn-failed')
  ]),

  // ----- the without-Steam arm -----------------------------------------------------------------------------------
  reaction(
    'without-steam-an-exit-at-14999ms-after-the-first-match-is-early',
    withoutSteamArms,
    [spawned(0, true), firstMatch(1000), stopped(15_999)]
  ),
  reaction('without-steam-an-exit-at-15000ms-is-not-early', withoutSteamArms, [
    spawned(0, true),
    firstMatch(1000),
    stopped(16_000)
  ]),
  reaction(
    'without-steam-a-stop-not-on-its-own-reports-nothing',
    withoutSteamArms,
    [spawned(0, true), firstMatch(1000), stopped(3000, false)]
  ),
  reaction(
    'without-steam-no-first-match-measures-from-the-spawn',
    withoutSteamArms,
    [spawned(200, true), stopped(5000)]
  ),
  reaction(
    'without-steam-the-first-match-not-the-spawn-starts-the-window',
    withoutSteamArms,
    [spawned(0, true), firstMatch(14_000), stopped(20_000)]
  ),
  reaction(
    'without-steam-no-spawn-and-no-match-reports-nothing',
    withoutSteamArms,
    [stopped(5000)]
  ),
  reaction('without-steam-an-early-exit-is-reported-once', withoutSteamArms, [
    spawned(0, true),
    firstMatch(1000),
    stopped(3000),
    stopped(4000)
  ]),
  reaction(
    'without-steam-a-stop-not-on-its-own-does-not-decide',
    withoutSteamArms,
    [spawned(0, true), firstMatch(1000), stopped(3000, false), stopped(4000)]
  ),
  reaction(
    'without-steam-a-late-first-stop-decides-for-good',
    withoutSteamArms,
    [spawned(0, true), firstMatch(1000), stopped(30_000), stopped(31_000)]
  ),
  reaction(
    'without-steam-a-launch-failure-pushes-direct-launch-failed-once',
    withoutSteamArms,
    [failed(2000), failed(2500, 'wine-spawn-failed')]
  ),
  reaction(
    'without-steam-with-drm-a-launch-failure-pushes-the-direct-notice-only',
    { withoutSteam: true, drm: { traceFile: '/t/trace' } },
    [spawned(0, true), failed(2000)]
  ),

  // ----- no arm --------------------------------------------------------------------------------------------------
  reaction('no-arms-no-reaction', {}, [
    spawned(0, false),
    firstMatch(500),
    settled(1000, 1),
    stopped(2000),
    failed(3000)
  ]),

  // ----- a superseded or foreign session -------------------------------------------------------------------------
  reaction('a-strangers-events-reach-no-reaction', overlayArms, [
    { ...firstMatch(1000), generation: 2 },
    { ...stopped(2000), generation: 4 },
    { ...firstMatch(2500), appId: '730' },
    { ...settled(2600, 1), generation: 1 },
    firstMatch(3000)
  ])
]

const CASE_IDS = CASES.map((c) => c.id)

const DELTAS: Record<string, string> = Object.fromEntries(
  CASES.filter((c) => c.delta !== undefined).map((c) => [
    c.id,
    DELTA_REASONS[c.delta as DeltaKind]
  ])
)

interface Recorded {
  effects: Record<string, unknown>[]
  logs: Record<string, unknown>[]
}

type Listener = (event: unknown, ...args: unknown[]) => void

/** Runs one case on a fake clock and answers what the reactions did. */
async function runReactions(input: ReactionsInput): Promise<Recorded> {
  jest.useFakeTimers({
    now: PINNED_NOW_MS,
    doNotFake: [
      'hrtime',
      'nextTick',
      'performance',
      'queueMicrotask',
      'requestAnimationFrame',
      'cancelAnimationFrame',
      'requestIdleCallback',
      'cancelIdleCallback',
      'setImmediate',
      'clearImmediate'
    ]
  })
  const effects: Record<string, unknown>[] = []
  const logs: Record<string, unknown>[] = []
  const now = (): number => Date.now() - PINNED_NOW_MS
  const effect = (kind: string, rest: Record<string, unknown>): void => {
    effects.push({ at: now(), kind, ...rest })
  }
  const logTo =
    (level: 'info' | 'warn') =>
    (message: unknown): void => {
      logs.push({
        at: now(),
        level,
        line: String(message),
        after: effects.length
      })
    }
  const info = jest.spyOn(logger, 'logInfo').mockImplementation(logTo('info'))
  const warn = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(logTo('warn'))

  jest.mocked(relogDrmTrace).mockReset()
  jest.mocked(relogDrmTrace).mockImplementation((appId, traceFile) => {
    effect('relog', { appId, traceFile })
    return { status: 'missing', detail: 'recorded' }
  })
  jest.mocked(notify).mockReset()
  jest.mocked(notify).mockImplementation((_deps, options) => {
    effect('notify', { title: options.title, body: options.body })
  })
  jest.mocked(publishOverlayExitNotice).mockReset()
  jest.mocked(publishOverlayExitNotice).mockImplementation((_deps, request) => {
    effect('exit-push', { runner: request.runner, appName: request.appName })
    return input.push === 'refuse'
      ? Promise.reject(new Error('push refused'))
      : Promise.resolve(input.push)
  })
  jest.mocked(maybeNotifyDrmModeFailed).mockReset()
  jest
    .mocked(maybeNotifyDrmModeFailed)
    .mockImplementation((game, step, cause) => {
      effect('drm-notice', { appId: game.appId, step, cause })
    })
  jest.mocked(pushDirectLaunchNotice).mockReset()
  jest.mocked(pushDirectLaunchNotice).mockImplementation((game, notice) => {
    effect('direct-notice', { appId: game.appId, notice })
    return Promise.resolve()
  })
  jest.mocked(reportDirectLaunchEarlyExit).mockReset()
  jest
    .mocked(reportDirectLaunchEarlyExit)
    .mockImplementation((game, route, elapsedMs) => {
      effect('direct-early-exit', {
        appId: game.appId,
        route,
        elapsedMs
      })
      return Promise.resolve()
    })
  jest.mocked(watchOverlayAttach).mockReset()
  jest.mocked(watchOverlayAttach).mockImplementation((opts) => {
    effect('attach-watch', {
      appId: opts.appId,
      launchStartedAt: opts.launchStartedAt,
      timeoutMs: opts.timeoutMs ?? DEFAULT_ATTACH_TIMEOUT_MS
    })
    return Promise.resolve({ attached: false })
  })

  try {
    const session = createSteamGameSessionState()
    const steamGame = {
      appId: input.appId,
      deps: {
        steamSession: { gameSession: session },
        paths: { userHome: '/h' },
        aborts: {},
        sendFrontendMessage: jest.fn()
      }
    } as unknown as SteamGameHandle
    let listener: Listener | undefined
    registerBridgeSessionEvents(
      {
        on: (_name: string, fn: Listener) => {
          listener = fn
        }
      },
      () => session
    )
    expectBridgeSessionReactions(steamGame, input.arms)
    bindBridgeSessionGeneration(steamGame, input.generation)

    let cursor = 0
    for (const event of input.events) {
      await jest.advanceTimersByTimeAsync(event.at - cursor)
      cursor = event.at
      if (!listener) throw new Error('no listener registered')
      listener(
        {},
        {
          appId: event.appId ?? input.appId,
          generation: event.generation ?? input.generation,
          atMs: event.at,
          ...event.frame
        }
      )
      await jest.advanceTimersByTimeAsync(0)
    }
    await jest.advanceTimersByTimeAsync(input.endAtMs - cursor)
  } finally {
    info.mockRestore()
    warn.mockRestore()
  }
  return { effects, logs }
}

describe('steam bridge oracle: session_reactions', () => {
  afterEach(() => {
    jest.useRealTimers()
  })

  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const result = await runReactions(def.input)
      const step: GoldenStep = recordStep(p, 'reactions', def.input, result)
      expect(JSON.stringify(step)).not.toContain('/Users/')
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag,
          steps: [step]
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, SESSION_REACTIONS_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, SESSION_REACTIONS_FLOOR, MODE)
  })

  it('records the deltas the Rust replay is held to, and nothing else', () => {
    if (MODE === 'write') {
      for (const [id, reason] of Object.entries(DELTAS)) {
        recordDelta(FAMILY, id, reason)
      }
    }
    const file = join(GOLDEN_ROOT, FAMILY, 'deltas.json')
    if (Object.keys(DELTAS).length === 0) {
      expect(existsSync(file)).toBe(false)
      return
    }
    const sorted = Object.fromEntries(
      Object.entries(DELTAS).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    )
    expect(JSON.parse(readFileSync(file, 'utf8'))).toEqual(sorted)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, SESSION_REACTIONS_FLOOR)
  })
})

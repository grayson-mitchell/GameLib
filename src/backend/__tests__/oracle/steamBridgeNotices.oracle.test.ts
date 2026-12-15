/**
 * The bridge head's notices oracle (Phase 97-02): the `notices` golden family the Rust head (97-08, 97-10) is held to
 * for every notice's exact English copy (record before port, 95 D-03). It drives the real notice functions over the
 * 97-01 head rig: `maybeNotifyBridgeLimited` (the once-per-game "limited" toast and its every-launch log line),
 * `maybeNotifyDrmModeFailed` (one body per DRM step, `Details: <cause>` unescaped), `notifyCrossoverRequired` (drm and
 * bottled, per preflight kind), `showEngineDialog`, `drmSwitchRefusalText`, `sendLaunchDone` and the direct-launch
 * notices (`pushDirectLaunchNotice`, `reportDirectLaunchEarlyExit`).
 *
 * What a step records (T-97-03: nothing real runs; every rustInvoke is scripted and the harness rejects an unscripted
 * channel by name):
 * - `input`: what the step handed the function.
 * - `result.answer`: what it answered (the copy, for the pure functions).
 * - `emits` (the frames sent: `showDialog` with its ack id counted `ack-N`, `gameStatusUpdate`, `steamRequestNotice`),
 *   `bus`, `notifies` (the toasts), `rust` (the notice sequence read), `result.windowRaises`, `result.acks` (the display
 *   acks the dialog tracked and the outcome the case settled them with: `confirmed`, `unconfirmed` or `pending`), the
 *   stored `.bridge` sub-record after the step, and every `backend/logger` line in `result.logs`, in call order. The
 *   Rust port matches the copy and the log lines byte for byte, including the unescaped interpolations.
 *
 * The display-ack timer is the real table's, 15 s: no case waits for it. The recorder swaps the table's `track` for one
 * that holds the settle callback, and the case settles it with the outcome it names, so a confirmed and an unconfirmed
 * outcome are both recorded without a clock.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import i18next from 'i18next'
import Backend from 'i18next-fs-backend/cjs'
import { join } from 'path'
import { i18nextLanguageOptions, localeFileSegments } from 'common/languages'
import {
  maybeNotifyBridgeLimited,
  maybeNotifyDrmModeFailed,
  notifyCrossoverRequired,
  sendLaunchDone
} from 'backend/storeManagers/steam/bridge/bridgeLaunchNotices'
import {
  drmSwitchRefusalText,
  showEngineDialog
} from 'backend/storeManagers/steam/gameEngineDialogs'
import {
  formatDirectLaunchStartedLine,
  isDirectLaunchEarlyExit,
  pushDirectLaunchNotice,
  reportDirectLaunchEarlyExit
} from 'backend/storeManagers/steam/bridge/bridgeDirectLaunchOutcome'
import {
  DRM_STEPS,
  type DrmStep
} from 'backend/storeManagers/steam/bridge/drm/steamclientLayerMode'
import type { SteamBridgeVerdict } from 'backend/storeManagers/steam/stores'
import type { CrossoverPreflight } from 'backend/enginewine/decision'
import { logError, logInfo, logWarning } from 'backend/logger'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles as seedProfileFiles,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  HEAD_APP,
  createHeadRig,
  seedBridgeVerdictStore
} from 'backend/testUtils/steamBridgeOracle/headRig'

// The backend jest project shadows i18next with a key-echoing mock; the copy of record is the real one over the shipped
// en catalog (`public/locales`), as the sidecar initialises it.
jest.unmock('i18next')

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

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

const FAMILY = 'notices'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const NOTICES_FLOOR = 38

const ID = (name: string): string => `notices--${name}`

/** What the case settles the dialog's display ack with. */
type AckOutcome = 'confirmed' | 'unconfirmed' | 'pending'

/** The persisted verdict the limited notice reads: only the members it looks at. */
type LimitedVerdict = {
  scan?: { stubbedInterfaces: string[] }
  limitedNoticeShown?: boolean
}

type NoticeStep =
  | {
      op: 'limited'
      /** The verdict handed in, or `stored`: the app's own stored `.bridge` record (a later launch). */
      verdict: LimitedVerdict | 'stored' | undefined
      identityFallback: boolean
    }
  | { op: 'drmFailed'; step: DrmStep; cause: string; ack?: AckOutcome }
  | {
      op: 'crossoverRequired'
      kind: 'drm' | 'bottled'
      pre: CrossoverPreflight['kind']
      ack?: AckOutcome
    }
  | { op: 'launchDone' }
  | {
      op: 'engineDialog'
      title: string
      body: string
      tag: string
      ack?: AckOutcome
    }
  | { op: 'refusalText'; reason: string; title: string }
  | { op: 'directNotice'; kind: 'direct-launch-failed' }
  | { op: 'earlyExit'; kind: 'bridge' | 'mac-native'; elapsedMs: number }
  | { op: 'earlyExitCheck'; startedAt: number; stoppedAt: number }
  | { op: 'startedLine'; kind: 'bridge' | 'mac-native'; path: string }

interface NoticeCase {
  id: string
  tag: GateTag
  /** The app's stored `bridge` record before the case (the seed.stores member `steam_metadata`). */
  bridge?: Record<string, unknown>
  /** The library title the direct-launch notice reads. Default none (the title is empty). */
  libraryTitle?: string
  /** Rust channel replies by name: a value, or a function of the request args (it may throw). */
  rust?: Record<string, unknown>
  steps: NoticeStep[]
}

const rejects = (message: string) => (): never => {
  throw new Error(message)
}

const STUBBED = { scan: { stubbedInterfaces: ['SteamFriends', 'SteamUtils'] } }

/** A cause with markup, quotes and an ampersand: the body keeps it unescaped, the log line tokenises it. */
const MARKUP_CAUSE = `CrossOver 24.0 & "25.0" <unsupported>, saw 'x'`

/** Each DRM step's case: the dialog is shown once, then the same step again claims nothing. */
const drmStepCases = (): NoticeCase[] =>
  DRM_STEPS.map((step, index) => ({
    id: ID(`drm-step-${step}`),
    tag: 'none' as const,
    steps: [
      {
        op: 'drmFailed' as const,
        step,
        cause: index === 1 ? MARKUP_CAUSE : `${step} failed (scripted)`,
        ack: 'confirmed' as const
      },
      {
        op: 'drmFailed' as const,
        step,
        cause: `${step} failed again (scripted)`,
        ack: 'confirmed' as const
      }
    ]
  }))

const CASES: NoticeCase[] = [
  // ---- the limited-features notice ----
  {
    id: ID('limited-clean-verdict-notifies-nothing'),
    tag: 'none',
    steps: [
      {
        op: 'limited',
        verdict: { scan: { stubbedInterfaces: [] } },
        identityFallback: false
      },
      { op: 'limited', verdict: undefined, identityFallback: false }
    ]
  },
  {
    id: ID('limited-first-launch-stubbed-interfaces-notifies'),
    tag: 'none',
    steps: [{ op: 'limited', verdict: STUBBED, identityFallback: false }]
  },
  {
    // The idempotency edge: shown once per game, logged every time. Both calls read the app's stored verdict, so the
    // second one sees the `limitedNoticeShown` the first one wrote.
    id: ID('limited-notice-shown-once-per-game-logged-every-time'),
    tag: 'none',
    bridge: STUBBED,
    steps: [
      { op: 'limited', verdict: 'stored', identityFallback: false },
      { op: 'limited', verdict: 'stored', identityFallback: false }
    ]
  },
  {
    id: ID('limited-identity-fallback-notifies-with-the-fallback-sentence'),
    tag: 'none',
    steps: [
      {
        op: 'limited',
        verdict: { scan: { stubbedInterfaces: [] } },
        identityFallback: true
      }
    ]
  },
  {
    id: ID('limited-identity-fallback-reason-wins-over-stubbed-interfaces'),
    tag: 'none',
    steps: [{ op: 'limited', verdict: STUBBED, identityFallback: true }]
  },
  {
    id: ID('limited-already-shown-verdict-only-logs'),
    tag: 'none',
    steps: [
      {
        op: 'limited',
        verdict: { ...STUBBED, limitedNoticeShown: true },
        identityFallback: false
      }
    ]
  },
  {
    id: ID('limited-clean-verdict-clears-a-stale-identity-fallback'),
    tag: 'none',
    bridge: { identityFallback: true },
    steps: [
      {
        op: 'limited',
        verdict: { scan: { stubbedInterfaces: [] } },
        identityFallback: false
      }
    ]
  },
  // ---- a DRM-mode step failed: one body per step ----
  ...drmStepCases(),
  {
    id: ID('drm-step-display-unconfirmed'),
    tag: 'none',
    steps: [
      {
        op: 'drmFailed',
        step: 'steam-not-running',
        cause: 'Mac Steam was not found',
        ack: 'unconfirmed'
      }
    ]
  },
  {
    id: ID('drm-step-ack-still-pending'),
    tag: 'none',
    steps: [
      {
        op: 'drmFailed',
        step: 'bottle-stage',
        cause: 'no room left',
        ack: 'pending'
      }
    ]
  },
  {
    // A second step of the same app is a new claim: its own dialog.
    id: ID('drm-two-different-steps-each-claim-their-own-dialog'),
    tag: 'none',
    steps: [
      {
        op: 'drmFailed',
        step: 'component-missing',
        cause: 'offline',
        ack: 'confirmed'
      },
      {
        op: 'drmFailed',
        step: 'valve-fetch',
        cause: 'offline',
        ack: 'unconfirmed'
      }
    ]
  },
  {
    // The log line's cause is one whitespace-free token cut at 160; the body carries the cause as handed in (the caller normalises).
    id: ID('drm-cause-is-normalised-and-tokenised'),
    tag: 'none',
    steps: [
      {
        op: 'drmFailed',
        step: 'runner-patch',
        cause: `line one\nline two\t[bridge-drm] forged ${'x'.repeat(200)}`,
        ack: 'confirmed'
      }
    ]
  },
  {
    id: ID('drm-empty-cause-reads-as-unknown'),
    tag: 'none',
    steps: [
      { op: 'drmFailed', step: 'valve-verify', cause: '', ack: 'confirmed' }
    ]
  },
  // ---- CrossOver required: drm and bottled, each preflight kind ----
  ...(['drm', 'bottled'] as const).flatMap((kind) =>
    (['expired', 'broken', 'missing'] as const).map(
      (pre, index): NoticeCase => ({
        id: ID(`crossover-required-${kind}-${pre}`),
        tag: 'none',
        steps: [
          {
            op: 'crossoverRequired',
            kind,
            pre,
            ack: (['confirmed', 'unconfirmed', 'pending'] as const)[index]
          }
        ]
      })
    )
  ),
  // ---- launch done, the engine dialog and its refusal copy ----
  {
    id: ID('launch-done-sends-the-done-status-each-time'),
    tag: 'none',
    steps: [{ op: 'launchDone' }, { op: 'launchDone' }]
  },
  {
    id: ID('engine-dialog-download-failed'),
    tag: 'none',
    steps: [
      {
        op: 'engineDialog',
        title: 'Launch Fixture',
        body: "GameLib couldn't download its built-in engine (offline). Check your connection and try again.",
        tag: 'engine-download-failed',
        ack: 'confirmed'
      }
    ]
  },
  {
    id: ID('engine-dialog-unconfirmed-keeps-markup-in-the-body'),
    tag: 'none',
    steps: [
      {
        op: 'engineDialog',
        title: 'Launch <Fixture> & Co',
        body: `Quote "x" and 'y' & <b>z</b>`,
        tag: 'override-unavailable',
        ack: 'unconfirmed'
      }
    ]
  },
  {
    id: ID('drm-switch-refusal-texts'),
    tag: 'none',
    steps: [
      { op: 'refusalText', reason: 'dxvk-failed', title: 'Fixture <Game>' },
      { op: 'refusalText', reason: 'shared-bottle', title: 'Fixture & Co' },
      { op: 'refusalText', reason: 'bottle-busy', title: 'Fixture' },
      { op: 'refusalText', reason: 'marker-newer', title: "Fixture's" },
      { op: 'refusalText', reason: 'something-else', title: 'Fixture' }
    ]
  },
  // ---- the launch-without-Steam notices ----
  {
    id: ID('direct-launch-notice-failed'),
    tag: 'none',
    libraryTitle: 'Notice Fixture',
    rust: { steampoll_next_notice_seq: 41 },
    steps: [{ op: 'directNotice', kind: 'direct-launch-failed' }]
  },
  {
    id: ID('direct-launch-notice-without-a-library-title'),
    tag: 'none',
    rust: { steampoll_next_notice_seq: 42 },
    steps: [{ op: 'directNotice', kind: 'direct-launch-failed' }]
  },
  {
    // The Rust counter is unreachable: the notice still reaches the user, on the local midpoint seq.
    id: ID('direct-launch-notice-seq-unavailable-uses-the-local-fallback'),
    tag: 'none',
    libraryTitle: 'Notice Fixture',
    rust: {
      steampoll_next_notice_seq: rejects('steampoll:not-ready scripted')
    },
    steps: [
      { op: 'directNotice', kind: 'direct-launch-failed' },
      { op: 'directNotice', kind: 'direct-launch-failed' }
    ]
  },
  {
    id: ID('direct-launch-notice-seq-not-a-number-uses-the-local-fallback'),
    tag: 'none',
    rust: { steampoll_next_notice_seq: 'soon' },
    steps: [{ op: 'directNotice', kind: 'direct-launch-failed' }]
  },
  {
    id: ID('direct-launch-early-exit-pushes-the-needs-steam-notice'),
    tag: 'none',
    libraryTitle: 'Notice Fixture',
    rust: { steampoll_next_notice_seq: 43 },
    steps: [
      { op: 'earlyExit', kind: 'bridge', elapsedMs: 4200 },
      { op: 'earlyExit', kind: 'mac-native', elapsedMs: 900 }
    ]
  },
  {
    id: ID('direct-launch-early-exit-window-boundaries'),
    tag: 'none',
    steps: [
      { op: 'earlyExitCheck', startedAt: 1000, stoppedAt: 1000 },
      { op: 'earlyExitCheck', startedAt: 1000, stoppedAt: 15999 },
      { op: 'earlyExitCheck', startedAt: 1000, stoppedAt: 16000 },
      { op: 'earlyExitCheck', startedAt: 1000, stoppedAt: 999 },
      { op: 'earlyExitCheck', startedAt: Number.NaN, stoppedAt: 2000 },
      { op: 'earlyExitCheck', startedAt: 1000, stoppedAt: Infinity }
    ]
  },
  {
    id: ID('direct-launch-started-line'),
    tag: 'none',
    steps: [
      {
        op: 'startedLine',
        kind: 'bridge',
        path: 'C:\\Program Files (x86)\\Steam\\steamapps\\common\\Fixture\\Fixture.exe'
      },
      {
        op: 'startedLine',
        kind: 'mac-native',
        path: '/Applications/Fixture.app'
      }
    ]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** The `{ level, message }` list of the logger mock's calls since the last take, in call order across the three levels. */
function captureLogs(): { take(): Array<{ level: string; message: string }> } {
  const levels = [
    ['info', logInfo as unknown as jest.Mock],
    ['warn', logWarning as unknown as jest.Mock],
    ['error', logError as unknown as jest.Mock]
  ] as const
  const seen = new Map<string, number>(
    levels.map(([level, mock]) => [level, mock.mock.calls.length])
  )
  return {
    take() {
      const entries: Array<{ level: string; message: string; order: number }> =
        []
      for (const [level, mock] of levels) {
        const from = seen.get(level) ?? 0
        mock.mock.calls.slice(from).forEach((call, i) => {
          entries.push({
            level,
            message: String(call[0]),
            order: mock.mock.invocationCallOrder[from + i] ?? 0
          })
        })
        seen.set(level, mock.mock.calls.length)
      }
      return entries
        .sort((a, b) => a.order - b.order)
        .map(({ level, message }) => ({ level, message }))
    }
  }
}

/** Lets a fire-and-forget tail (a dialog's dynamic import, the notice push) settle. */
async function settleTails(): Promise<void> {
  for (let round = 0; round < 8; round += 1) {
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: NoticeCase
): Promise<{
  stores: Record<string, unknown>
  steps: GoldenStep[]
}> {
  const appId = HEAD_APP
  const stores: Record<string, unknown> = def.bridge
    ? seedBridgeVerdictStore(p, appId, def.bridge)
    : {}
  seedProfileFiles(p, {})
  for (const [channel, reply] of Object.entries(def.rust ?? {})) {
    p.scriptRust(channel, reply)
  }
  const logs = captureLogs()
  const rig = createHeadRig(p, { appId }, jest.fn() as unknown as jest.Mock)
  // The status frames reach the profile's bus as well as the renderer push.
  const deps = rig.deps
  Object.assign(deps.appRuntime, { events: p.events })
  if (def.libraryTitle !== undefined) {
    deps.steamSession.libraryState.library.applyReply(1, appId, {
      app_name: appId,
      title: def.libraryTitle
    } as never)
  }

  // The display-ack table: `track` holds the settle callback, the step settles it with the outcome it names.
  const tracked: Array<{
    ackId: string
    settle: (result: unknown) => void
  }> = []
  const acks = deps.dialogs.displayAcks as unknown as {
    track: (ackId: string, settle: (result: unknown) => void) => void
  }
  acks.track = (ackId, settle) => {
    tracked.push({ ackId, settle })
  }
  const settleAcks = (outcome: AckOutcome | undefined) => {
    const taken = tracked.splice(0)
    for (const { settle } of taken) {
      if (outcome === 'confirmed') settle({ confirmed: true, elapsedMs: 120 })
      if (outcome === 'unconfirmed') {
        settle({ confirmed: false, timeoutMs: 15000 })
      }
    }
    return taken.map(({ ackId }) => ({ ackId, outcome: outcome ?? 'pending' }))
  }

  const steps: GoldenStep[] = []
  const bridgeRecord = (): unknown =>
    JSON.parse(
      JSON.stringify(
        p.stores.steam.steamMetadataStore.get(appId)?.bridge ?? null
      )
    )
  const closeStep = (
    op: string,
    input: Record<string, unknown>,
    answer: unknown,
    ack?: AckOutcome
  ): void => {
    const acksSettled = settleAcks(ack)
    const step = recordStep(p, op, input, {})
    step.result = {
      answer,
      acks: acksSettled,
      windowRaises: rig.takeWindowRaises(),
      bridgeRecord: bridgeRecord(),
      logs: logs.take()
    }
    steps.push(step)
  }

  for (const step of def.steps) {
    switch (step.op) {
      case 'limited': {
        const verdict =
          step.verdict === 'stored'
            ? (JSON.parse(
                JSON.stringify(
                  p.stores.steam.steamMetadataStore.get(appId)?.bridge ?? {}
                )
              ) as LimitedVerdict)
            : step.verdict
        maybeNotifyBridgeLimited(
          rig.handle,
          verdict as SteamBridgeVerdict | undefined,
          step.identityFallback
        )
        closeStep(
          'limited',
          {
            appId,
            verdict: verdict ?? null,
            identityFallback: step.identityFallback
          },
          null
        )
        break
      }
      case 'drmFailed':
        maybeNotifyDrmModeFailed(rig.handle, step.step, step.cause)
        closeStep(
          'drmFailed',
          { appId, step: step.step, cause: step.cause },
          null,
          step.ack
        )
        break
      case 'crossoverRequired':
        notifyCrossoverRequired(rig.handle, step.kind, {
          kind: step.pre
        } as CrossoverPreflight)
        closeStep(
          'crossoverRequired',
          { appId, kind: step.kind, preflight: step.pre },
          null,
          step.ack
        )
        break
      case 'launchDone':
        sendLaunchDone(rig.handle)
        closeStep('launchDone', { appId }, null)
        break
      case 'engineDialog':
        showEngineDialog(rig.handle, step.title, step.body, step.tag)
        closeStep(
          'engineDialog',
          { appId, title: step.title, body: step.body, tag: step.tag },
          null,
          step.ack
        )
        break
      case 'refusalText':
        closeStep(
          'refusalText',
          { reason: step.reason, title: step.title },
          drmSwitchRefusalText(step.reason, step.title)
        )
        break
      case 'directNotice':
        await pushDirectLaunchNotice(rig.handle, step.kind)
        await settleTails()
        closeStep('directNotice', { appId, kind: step.kind }, null)
        break
      case 'earlyExit':
        await reportDirectLaunchEarlyExit(rig.handle, step.kind, step.elapsedMs)
        await settleTails()
        closeStep(
          'earlyExit',
          { appId, kind: step.kind, elapsedMs: step.elapsedMs },
          null
        )
        break
      case 'earlyExitCheck':
        closeStep(
          'earlyExitCheck',
          {
            startedAt: String(step.startedAt),
            stoppedAt: String(step.stoppedAt)
          },
          isDirectLaunchEarlyExit(step.startedAt, step.stoppedAt)
        )
        break
      default:
        closeStep(
          'startedLine',
          { appId, kind: step.kind, path: step.path },
          formatDirectLaunchStartedLine(appId, step.kind, step.path)
        )
    }
  }
  return { stores, steps }
}

describe('steam bridge oracle: notices', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { stores, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      // A notice that reaches a channel the case did not script would be swallowed by its own catch and logged.
      expect(recorded).not.toContain('unscripted')
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag,
          seed: { config: { appId: HEAD_APP }, stores },
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, NOTICES_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, NOTICES_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, NOTICES_FLOOR)
  })
})

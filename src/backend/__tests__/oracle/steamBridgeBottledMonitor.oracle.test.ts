/**
 * The bottled-Steam process monitor oracle (Phase 96.3-05): the `bottled_monitor` golden family the 96.3 Rust monitor is
 * held to (record before port, 95.3 Pitfall 1). It drives the real `createBottleProcessMonitors` over the bottled rig's
 * scripted `ps` and fake clock, with the real log-file reads of the waiting-for-Steam check over seeded Steam client logs
 * inside the fake HOME, and records the real classifier as pure vectors and the real `stopBridgeSession` over a live
 * monitor.
 *
 * Nothing real runs (T-96.3-13): no `ps`, no `pgrep`, no wine. An unscripted spawn rejects by name and fails the case.
 * Every sleep runs on the profile's fake clock. The seeded log lines are synthetic (T-96.3-12).
 *
 * A step is one of `start` (the monitor starts for the app, its install path and the bottle's folder), `tick` (the clock
 * moves one 1,500 ms cadence `times` times, one scripted `ps` poll consumed per repetition), `advance` (the clock moves
 * `ms`, `times` times), `logs` (the Steam client log files are rewritten between checks), `stop` (the real
 * `stopBridgeSession`, the Rust session stop answering `{ stopped: false }`), `phase` (the monitor's phase probe for an
 * app) and `classify` (the pure `classifyBottledSteamBlock` over recorded tails). Each step records its input, its
 * answer, the monitor's phase, the runs-for-me map, the poll count, the ordered timeline (status frames with their
 * payloads, `ps` and `pgrep` spawns, window raises, each with the virtual time) and every `backend/logger` line. A step
 * of three or more repetitions is compacted: its `ps` spawns are summarised as run-length gaps between polls instead of
 * listed one by one.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  PINNED_NOW_MS,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  BOTTLED_APP,
  BOTTLED_EXE,
  BOTTLED_INSTALLDIR,
  BOTTLED_TICK_MS,
  BOTTLED_UNRELATED,
  bottledGameLine,
  bottledInstallPath,
  bottledLogFile,
  bottledLogLine,
  createBottledRig,
  type BottledListingEntry,
  type BottledLogFiles,
  type BottledRig,
  type BottledRigOptions
} from 'backend/testUtils/steamBridgeOracle/bottledRig'
import { classifyBottledSteamBlock } from 'backend/storeManagers/steam/bottleLaunchSignals'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  getRunnerLogWriter: jest.fn().mockReturnValue({}),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'bottled_monitor'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const BOTTLED_MONITOR_FLOOR = 40

type Op = 'start' | 'tick' | 'advance' | 'logs' | 'stop' | 'phase' | 'classify'

interface ClassifyInput {
  bootstrapTail: string
  consoleTail: string
  loginTail: string
  appId?: string
  /** Offset from the pinned clock; the classifier's `launchStartedAt` is `PINNED_NOW_MS + this` (default 0). */
  launchStartedAtMs?: number
}

interface StepDef {
  op: Op
  /** `start`, `stop`, `phase`: the app (default the bottled app). */
  appId?: string
  /** `start`: the install path, `<HOME>` standing for the profile root. */
  installPath?: string
  /** `start`: the bottle's name (default the case's). */
  bottleName?: string
  /** `start`: the poll cadence (default the monitor's own). */
  pollIntervalMs?: number
  /** `tick`, `advance`: one scripted `ps` poll per entry, queued before the first repetition. */
  ps?: BottledListingEntry[]
  /** `tick`, `advance`: the same poll answer queued before each repetition. */
  psEach?: BottledListingEntry
  /** `advance`: the clock move per repetition. `tick`: always one cadence. */
  ms?: number
  /** The repetitions of the clock move (default 1). */
  times?: number
  /** `logs`: the log files' new content. */
  logs?: BottledLogFiles
  /** `classify`: the recorded tails. */
  classify?: ClassifyInput
}

interface MonitorCase {
  id: string
  tag: GateTag
  options?: BottledRigOptions
  steps: StepDef[]
}

const ID = (name: string): string => `bottled_monitor--${name}`

const start = (
  extra: Pick<
    StepDef,
    'appId' | 'installPath' | 'bottleName' | 'pollIntervalMs'
  > = {}
): StepDef => ({ op: 'start', ...extra })
const tick = (
  psEach?: BottledListingEntry,
  times = 1,
  ps: BottledListingEntry[] = []
): StepDef => ({
  op: 'tick',
  ps,
  ...(psEach ? { psEach } : {}),
  times
})
const advance = (
  ms: number,
  psEach?: BottledListingEntry,
  times = 1
): StepDef => ({
  op: 'advance',
  ms,
  ...(psEach ? { psEach } : {}),
  times
})
const logs = (files: BottledLogFiles): StepDef => ({ op: 'logs', logs: files })
const stop = (): StepDef => ({ op: 'stop' })
const phase = (appId?: string): StepDef => ({
  op: 'phase',
  ...(appId !== undefined ? { appId } : {})
})
const classify = (input: ClassifyInput): StepDef => ({
  op: 'classify',
  classify: input
})

const ps = (...lines: string[]): BottledListingEntry => ({ ps: lines })

const NONE = ps(BOTTLED_UNRELATED)
const GAME_UP = ps(BOTTLED_UNRELATED, bottledGameLine(4242))

// ---- the synthetic Steam client log lines (T-96.3-12): no account name, no real path ----
const UPDATE_LINE = (offsetMs: number): string =>
  bottledLogLine(offsetMs, 'Installing update...')
const OTHER_SESSION_LINE = (offsetMs: number, appId = BOTTLED_APP): string =>
  bottledLogLine(
    offsetMs,
    `GameAction [AppID ${appId}, ActionID 1] : LaunchApp waiting for user response to KickingOtherSession "${BOTTLED_INSTALLDIR}"`
  )
const LOGON_FAILURE_LINE = (offsetMs: number, reason: string): string =>
  bottledLogLine(offsetMs, `LogonFailure ${reason}`)
const CREDENTIALS_LOGIN = bottledLogFile(
  'SetLoginState: Connecting',
  'SetLoginState: WaitingForCredentials'
)

const SELF_UPDATE_LOGS: BottledLogFiles = {
  bootstrap: bottledLogFile(UPDATE_LINE(-1000))
}

/** A game folder beside the case's, to prove a sibling that shares the prefix text never matches. */
const SIBLING_DIR = `${BOTTLED_INSTALLDIR} Remaster`

const CASES: MonitorCase[] = [
  // ---- the tracer: one start, the first match, the game's exit ----
  {
    id: ID('start-match-exit'),
    tag: 'none',
    steps: [
      start(),
      // No game process yet: still `starting`.
      tick(NONE),
      // The game's process appears: `playing` and the window raise (pid and exe name).
      tick(GAME_UP),
      tick(GAME_UP),
      // Gone after 3 s of play: `done`, no runs-for-me record (under 60 s), nothing polls any more.
      tick(NONE),
      tick()
    ]
  },
  // ---- the cadence ----
  {
    // 401 polls 1,500 ms apart take 10 minutes and 1.5 s; the poll after that waits 10 s, and so does every later one.
    id: ID('no-match-backoff-after-ten-minutes'),
    tag: 'none',
    steps: [
      start(),
      tick(NONE, 401),
      // The cadence has backed off: 1,500 ms later nothing polls, 10 s after the last poll one does.
      advance(1500),
      advance(8500, NONE),
      advance(10000, NONE, 2)
    ]
  },
  // ---- the listing failing ----
  {
    // Twenty consecutive failures (each `ps` failure is followed by the `pgrep` fallback, which fails too): the monitor
    // gives up with one `done` and stops.
    id: ID('listing-fails-twenty-times'),
    tag: 'none',
    steps: [start(), tick({ psFails: 'ps exploded' }, 20), tick()]
  },
  {
    // A good poll resets the streak: nineteen failures, a good poll, nineteen more and the monitor is still alive.
    id: ID('failure-streak-resets-after-a-good-poll'),
    tag: 'none',
    steps: [
      start(),
      tick({ psFails: 'ps exploded' }, 19),
      tick(NONE),
      tick({ psFails: 'ps exploded' }, 19),
      tick(GAME_UP)
    ]
  },
  {
    // `ps` cannot spawn (a sandbox) but `pgrep -lf .` answers the same lines: the monitor sees the game.
    id: ID('pgrep-fallback-answers-when-ps-fails'),
    tag: 'none',
    steps: [
      start(),
      tick({
        psFails: 'spawn EPERM',
        pgrep: [BOTTLED_UNRELATED, bottledGameLine(4242)]
      }),
      tick(NONE)
    ]
  },
  // ---- what matches and what never does ----
  {
    // Steam's own binaries never match, even named under the game's folder; and the Steam client itself is outside it.
    id: ID('steam-client-binary-never-matches'),
    tag: 'none',
    steps: [
      start(),
      tick(
        ps(
          '  310 C:\\Program Files (x86)\\Steam\\steam.exe',
          bottledGameLine(311, { exe: 'steamwebhelper.exe' }),
          bottledGameLine(312, { exe: 'SteamSetup.exe' }),
          bottledGameLine(313, { exe: 'GameOverlayUI.exe' }),
          bottledGameLine(314, { exe: 'STEAM.EXE' })
        ),
        2
      ),
      phase()
    ]
  },
  {
    // A folder that shares the game folder's text (`<name> Remaster`) and the same game folder in another bottle (host
    // path form) do not match: the prefix ends in a path separator, and the host form is the case's own install path.
    id: ID('sibling-bottle-never-matches'),
    tag: 'none',
    steps: [
      start(),
      tick(
        ps(
          bottledGameLine(401, { installdir: SIBLING_DIR }),
          `  402 <HOME>/Library/Application Support/CrossOver/Bottles/OtherBottle/drive_c/Program Files (x86)/Steam/steamapps/common/${BOTTLED_INSTALLDIR}/${BOTTLED_EXE}`
        ),
        2
      ),
      phase()
    ]
  },
  {
    // CrossOver's wrapper prints a `C:\` path; the match is case-insensitive.
    id: ID('windows-path-form-matches-case-insensitively'),
    tag: 'none',
    steps: [
      start(),
      tick(
        ps(
          `  4243 c:\\PROGRAM FILES (x86)\\steam\\SteamApps\\Common\\${BOTTLED_INSTALLDIR.toUpperCase()}\\game.EXE`
        )
      ),
      tick(NONE)
    ]
  },
  {
    // A plain Wine engine keeps the host path GameLib launched it with (59-UAT G8): the install root's host form matches.
    id: ID('host-path-form-matches'),
    tag: 'none',
    steps: [
      start(),
      tick(ps(`  4244 ${bottledInstallPath('GameLibSteam')}/${BOTTLED_EXE}`)),
      tick(NONE)
    ]
  },
  {
    // The install path is not inside the bottle's `drive_c`: a warning, no monitor, no frame.
    id: ID('install-path-outside-bottle-starts-nothing'),
    tag: 'none',
    steps: [
      start({ installPath: '<HOME>/Games/Elsewhere/Some Game' }),
      phase(),
      tick()
    ]
  },
  // ---- supersede and the probe ----
  {
    // A second start for the same app cancels the first silently (no `done`, no stopped callback): only the second's
    // poll runs, and the first game's process no longer matches.
    id: ID('supersede-cancels-the-first'),
    tag: 'none',
    steps: [
      start(),
      tick(NONE),
      start({ installPath: bottledInstallPath('GameLibSteam', 'Other Game') }),
      // One poll only (the first monitor's timer is gone) and the first game's exe is not the second's.
      tick(GAME_UP),
      tick(
        ps(
          `  4300 C:\\Program Files (x86)\\Steam\\steamapps\\common\\Other Game\\${BOTTLED_EXE}`
        )
      ),
      phase()
    ]
  },
  {
    // The phase probe: absent, `starting`, `running`, absent again once the game is gone; an unknown app is absent.
    id: ID('phase-probe'),
    tag: 'none',
    steps: [
      phase(),
      start(),
      phase(),
      tick(NONE),
      tick(GAME_UP),
      phase(),
      tick(NONE),
      phase(),
      phase('999999')
    ]
  },
  // ---- the session record ----
  {
    // Gone exactly 60 s after the first match: the session is recorded as `auto` (runs for me).
    id: ID('long-session-records-runs-for-me'),
    tag: 'none',
    steps: [start(), tick(GAME_UP), tick(GAME_UP, 39), tick(NONE)]
  },
  {
    // Gone 58.5 s after the first match: under the threshold, nothing recorded.
    id: ID('short-session-records-nothing'),
    tag: 'none',
    steps: [start(), tick(GAME_UP), tick(GAME_UP, 38), tick(NONE)]
  },
  // ---- the waiting-for-Steam state ----
  {
    // Thirteen polls (19.5 s): under the 20 s grace, no `steamBottleLaunchWaiting` frame even with an update in the log.
    id: ID('waiting-none-before-grace'),
    tag: 'none',
    options: { logs: SELF_UPDATE_LOGS },
    steps: [start(), tick(NONE, 13)]
  },
  {
    // The fourteenth poll (21 s) is the first check: one frame, `self-update`, and the `[bottle-waiting]` log line.
    id: ID('waiting-self-update'),
    tag: 'none',
    options: { logs: SELF_UPDATE_LOGS },
    steps: [start(), tick(NONE, 13), tick(NONE)]
  },
  {
    id: ID('waiting-other-session'),
    tag: 'none',
    options: { logs: { console: bottledLogFile(OTHER_SESSION_LINE(-1000)) } },
    steps: [start(), tick(NONE, 13), tick(NONE)]
  },
  {
    // The login state file's last `SetLoginState` is `WaitingForCredentials`.
    id: ID('waiting-login-credentials'),
    tag: 'none',
    options: { logs: { login: CREDENTIALS_LOGIN } },
    steps: [start(), tick(NONE, 13), tick(NONE)]
  },
  {
    // `LogonFailure No Connection` is not `login`: the first check still sends a frame, with a null cause.
    id: ID('waiting-logon-failure-no-connection-is-not-login'),
    tag: 'none',
    options: {
      logs: {
        console: bottledLogFile(LOGON_FAILURE_LINE(-1000, 'No Connection'))
      }
    },
    steps: [start(), tick(NONE, 13), tick(NONE)]
  },
  {
    // The grace is inclusive: polls 10 s apart, the second is at exactly 20 s and checks; the first (10 s) does not.
    id: ID('waiting-grace-boundary-is-inclusive'),
    tag: 'none',
    options: { logs: SELF_UPDATE_LOGS },
    steps: [
      start({ pollIntervalMs: 10000 }),
      advance(10000, NONE),
      advance(10000, NONE)
    ]
  },
  {
    // Re-checks are 15 s apart (ten polls): the log changes right after the first check and nothing is sent until the
    // tenth poll after it, not the ninth.
    id: ID('waiting-recheck-cadence'),
    tag: 'none',
    options: { logs: SELF_UPDATE_LOGS },
    steps: [
      start(),
      tick(NONE, 14),
      logs({
        bootstrap: bottledLogFile(),
        console: bottledLogFile(OTHER_SESSION_LINE(20000))
      }),
      tick(NONE, 9),
      tick(NONE)
    ]
  },
  {
    // One frame per change of cause, not per check: self-update, then other-session, then none, then the same again.
    id: ID('waiting-cause-change-sends-again'),
    tag: 'none',
    options: { logs: SELF_UPDATE_LOGS },
    steps: [
      start(),
      tick(NONE, 14),
      logs({ console: bottledLogFile(OTHER_SESSION_LINE(20000)) }),
      tick(NONE, 10),
      logs({ bootstrap: bottledLogFile(), console: bottledLogFile() }),
      tick(NONE, 10),
      // No change of cause: three more checks, no frame.
      tick(NONE, 30)
    ]
  },
  {
    // The waiting check never runs once a game process has matched: the log changes after the match and nothing is sent.
    id: ID('waiting-ends-at-first-match'),
    tag: 'none',
    options: { logs: SELF_UPDATE_LOGS },
    steps: [
      start(),
      tick(NONE, 14),
      tick(GAME_UP),
      logs({ console: bottledLogFile(OTHER_SESSION_LINE(25000)) }),
      tick(GAME_UP, 12)
    ]
  },
  // ---- the TS Stop (what OD-B changes in Rust) ----
  {
    // `stopBridgeSession`: the Rust session stop answers `{ stopped: false }`, the live monitor is ended with one `done`
    // and nothing is killed. The probe answers true; no poll runs after it.
    id: ID('stop-ends-the-monitor'),
    tag: 'bottled-stop',
    steps: [start(), tick(NONE), stop(), tick()]
  },
  {
    id: ID('stop-after-match-ends-the-monitor'),
    tag: 'bottled-stop',
    steps: [start(), tick(GAME_UP), stop(), tick()]
  },
  {
    // With no live monitor the TS Stop has nothing to end and answers false.
    id: ID('stop-with-no-live-monitor-answers-false'),
    tag: 'bottled-stop',
    steps: [stop()]
  },
  // ---- the classifier, one rule at a time (pure vectors) ----
  {
    id: ID('classify-other-session'),
    tag: 'none',
    steps: [
      classify({
        bootstrapTail: '',
        consoleTail: bottledLogFile(OTHER_SESSION_LINE(-1000)),
        loginTail: ''
      })
    ]
  },
  {
    // The `KickingOtherSession` line names another app: not this launch's block.
    id: ID('classify-other-session-for-another-app-is-ignored'),
    tag: 'none',
    steps: [
      classify({
        bootstrapTail: '',
        consoleTail: bottledLogFile(OTHER_SESSION_LINE(-1000, '999999')),
        loginTail: ''
      })
    ]
  },
  {
    id: ID('classify-self-update-installing'),
    tag: 'none',
    steps: [
      classify({
        bootstrapTail: bottledLogFile(UPDATE_LINE(-1000)),
        consoleTail: '',
        loginTail: ''
      })
    ]
  },
  {
    id: ID('classify-self-update-downloading'),
    tag: 'none',
    steps: [
      classify({
        bootstrapTail: bottledLogFile(
          bottledLogLine(-1000, 'Downloading update (3 of 9 KB)...')
        ),
        consoleTail: '',
        loginTail: ''
      })
    ]
  },
  {
    // The two lines Steam writes on every start are not an update.
    id: ID('classify-verifying-installation-is-not-an-update'),
    tag: 'none',
    steps: [
      classify({
        bootstrapTail: bottledLogFile(
          bottledLogLine(-1000, 'Verifying installation...'),
          bottledLogLine(-900, 'Verification complete')
        ),
        consoleTail: '',
        loginTail: ''
      })
    ]
  },
  {
    id: ID('classify-login-waiting-for-credentials'),
    tag: 'none',
    steps: [
      classify({
        bootstrapTail: '',
        consoleTail: '',
        loginTail: CREDENTIALS_LOGIN
      })
    ]
  },
  {
    // Only the LAST `SetLoginState` counts: a sign-in that went on to `LoggedIn` is not blocked.
    id: ID('classify-login-state-not-last-is-not-login'),
    tag: 'none',
    steps: [
      classify({
        bootstrapTail: '',
        consoleTail: '',
        loginTail: bottledLogFile(
          'SetLoginState: WaitingForCredentials',
          'SetLoginState: LoggedIn'
        )
      })
    ]
  },
  {
    id: ID('classify-login-logon-failure'),
    tag: 'none',
    steps: [
      classify({
        bootstrapTail: '',
        consoleTail: bottledLogFile(
          LOGON_FAILURE_LINE(-1000, 'Invalid Password')
        ),
        loginTail: ''
      })
    ]
  },
  {
    id: ID('classify-logon-failure-no-connection-is-not-login'),
    tag: 'none',
    steps: [
      classify({
        bootstrapTail: '',
        consoleTail: bottledLogFile(LOGON_FAILURE_LINE(-1000, 'No Connection')),
        loginTail: ''
      })
    ]
  },
  {
    // Other-session wins over self-update.
    id: ID('classify-precedence-other-session-over-self-update'),
    tag: 'none',
    steps: [
      classify({
        bootstrapTail: bottledLogFile(UPDATE_LINE(-1000)),
        consoleTail: bottledLogFile(OTHER_SESSION_LINE(-1000)),
        loginTail: CREDENTIALS_LOGIN
      })
    ]
  },
  {
    // Self-update wins over login.
    id: ID('classify-precedence-self-update-over-login'),
    tag: 'none',
    steps: [
      classify({
        bootstrapTail: bottledLogFile(UPDATE_LINE(-1000)),
        consoleTail: bottledLogFile(LOGON_FAILURE_LINE(-1000, 'Expired')),
        loginTail: CREDENTIALS_LOGIN
      })
    ]
  },
  {
    // The cutoff is `launchStartedAt - 5000`, inclusive: a line 5,000 ms before counts, 5,001 ms before does not.
    id: ID('classify-cutoff-slack-is-five-seconds'),
    tag: 'none',
    steps: [
      classify({
        bootstrapTail: bottledLogFile(UPDATE_LINE(-5000)),
        consoleTail: '',
        loginTail: ''
      }),
      classify({
        bootstrapTail: bottledLogFile(UPDATE_LINE(-5001)),
        consoleTail: '',
        loginTail: ''
      })
    ]
  },
  {
    // A line without a `[YYYY-MM-DD HH:MM:SS]` prefix never counts, whatever it says.
    id: ID('classify-line-without-timestamp-is-ignored'),
    tag: 'none',
    steps: [
      classify({
        bootstrapTail: bottledLogFile('Installing update...'),
        consoleTail: bottledLogFile(
          `GameAction [AppID ${BOTTLED_APP}, ActionID 1] : LaunchApp waiting for user response to KickingOtherSession "x"`
        ),
        loginTail: ''
      })
    ]
  },
  {
    id: ID('classify-nothing-seen'),
    tag: 'none',
    steps: [classify({ bootstrapTail: '', consoleTail: '', loginTail: '' })]
  }
]

const ALL_CASES = CASES
const CASE_IDS = ALL_CASES.map((c) => c.id)

/** Fails a case that spawned something it did not script or left a scripted answer unconsumed. */
function assertNoUnscripted(
  rig: BottledRig,
  def: MonitorCase,
  op: string
): void {
  const violations = rig.takeViolations()
  if (violations.length > 0) {
    throw new Error(
      `${def.id}: ${op} made unscripted spawn(s): ${violations.join('; ')}`
    )
  }
  const pending = rig.pending()
  if (pending !== '') {
    throw new Error(
      `${def.id}: scripted answer(s) were never consumed after ${op}: ${pending}`
    )
  }
}

interface PollEvent {
  atMs: number
  kind: string
  detail: { command?: string }
}

/** Run-length gaps between consecutive polls: `[{ gapMs, count }]`. */
function pollGaps(
  polls: number[],
  from: number
): Array<{ gapMs: number; count: number }> {
  const runs: Array<{ gapMs: number; count: number }> = []
  let previous = from
  for (const at of polls) {
    const gapMs = at - previous
    previous = at
    const last = runs[runs.length - 1]
    if (last && last.gapMs === gapMs) last.count++
    else runs.push({ gapMs, count: 1 })
  }
  return runs
}

const isPoll = (e: PollEvent): boolean =>
  e.kind === 'ps' && e.detail.command === 'ps'

const isPgrep = (e: PollEvent): boolean =>
  e.kind === 'ps' && e.detail.command === 'pgrep'

async function runCase(
  p: SteamBridgeOracleProfile,
  def: MonitorCase
): Promise<{
  seed: Partial<ReturnType<typeof seedOf>>
  steps: GoldenStep[]
}> {
  const rig = createBottledRig(p, def.options)
  // The session record is macOS only (`recordPlaySession` reads `process.platform`), whichever host runs the case.
  const platformBefore = Object.getOwnPropertyDescriptor(process, 'platform')
  Object.defineProperty(process, 'platform', {
    value: 'darwin',
    configurable: true
  })
  try {
    const steps: GoldenStep[] = []
    let pollsTotal = 0
    let lastPollAt = 0
    for (const stepDef of def.steps) {
      let input: Record<string, unknown> = {}
      let extra: Record<string, unknown> = {}
      const appId = stepDef.appId ?? BOTTLED_APP
      let compactNote = false
      if (stepDef.op === 'start') {
        input = {
          appId,
          installPath:
            stepDef.installPath ?? bottledInstallPath(rig.bottleName),
          bottleName: stepDef.bottleName ?? rig.bottleName,
          ...(stepDef.pollIntervalMs !== undefined
            ? { pollIntervalMs: stepDef.pollIntervalMs }
            : {})
        }
        extra = { started: rig.startMonitor(stepDef) }
        lastPollAt = p.atMs()
        await rig.settleMonitors()
      } else if (stepDef.op === 'tick' || stepDef.op === 'advance') {
        const ms = stepDef.op === 'tick' ? BOTTLED_TICK_MS : (stepDef.ms ?? 0)
        const times = stepDef.times ?? 1
        input = {
          ms,
          times,
          ...(stepDef.ps && stepDef.ps.length > 0 ? { ps: stepDef.ps } : {}),
          ...(stepDef.psEach ? { psEach: stepDef.psEach } : {})
        }
        rig.pushPs(...(stepDef.ps ?? []))
        for (let i = 0; i < times; i++) {
          if (stepDef.psEach) rig.pushPs(stepDef.psEach)
          await rig.advanceMonitors(ms)
        }
        compactNote = times > 2
      } else if (stepDef.op === 'logs') {
        input = { logs: stepDef.logs ?? {} }
        rig.writeLogs(stepDef.logs ?? {})
      } else if (stepDef.op === 'stop') {
        input = { appId }
        extra = { stopped: await rig.stopSession(appId) }
        await rig.settleMonitors()
      } else if (stepDef.op === 'phase') {
        input = { appId }
        extra = { probe: rig.monitors.getBottleProcessMonitorPhase(appId) }
      } else {
        const c = stepDef.classify
        if (!c) throw new Error(`${def.id}: classify step without input`)
        const launchStartedAt = PINNED_NOW_MS + (c.launchStartedAtMs ?? 0)
        const args = {
          bootstrapTail: c.bootstrapTail,
          consoleTail: c.consoleTail,
          loginTail: c.loginTail,
          appId: c.appId ?? BOTTLED_APP,
          launchStartedAt
        }
        input = { ...args, launchStartedAtOffsetMs: c.launchStartedAtMs ?? 0 }
        extra = { cause: classifyBottledSteamBlock(args) }
      }
      assertNoUnscripted(rig, def, stepDef.op)
      const events = rig.takeEvents() as unknown as PollEvent[]
      const polls = events.filter(isPoll)
      const pgreps = events.filter(isPgrep)
      pollsTotal += polls.length
      const pollRecord = {
        thisStep: polls.length,
        total: pollsTotal,
        ...(compactNote
          ? {
              gaps: pollGaps(
                polls.map((e) => e.atMs),
                lastPollAt
              ),
              pgrepFallbacks: pgreps.length
            }
          : {})
      }
      if (polls.length > 0) lastPollAt = polls[polls.length - 1]?.atMs ?? 0
      steps.push(
        recordStep(p, stepDef.op, input, {
          ...extra,
          monitor: rig.monitors.getBottleProcessMonitorPhase(appId),
          runsForMe: rig.runsForMe(),
          polls: pollRecord,
          events: compactNote ? events.filter((e) => e.kind !== 'ps') : events,
          logs: rig.takeLogs()
        })
      )
    }
    return {
      seed: def.steps.every((s) => s.op === 'classify') ? {} : seedOf(rig),
      steps
    }
  } finally {
    if (platformBefore)
      Object.defineProperty(process, 'platform', platformBefore)
    rig.dispose()
  }
}

/** The golden's seed of a rig. */
function seedOf(rig: BottledRig): BottledRig['seed'] {
  return rig.seed
}

describe('steam bridge oracle: bottled_monitor', () => {
  it.each(ALL_CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      // The goldens carry the profile root as `<HOME>` and nothing of the machine that recorded them (T-96.3-12).
      expect(recorded).not.toContain(p.home)
      expect(recorded).not.toContain('/Users/')
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag,
          seed,
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, BOTTLED_MONITOR_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, BOTTLED_MONITOR_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, BOTTLED_MONITOR_FLOOR)
  })

  it('names bottled-stop on the TS Stop cases', () => {
    const stops = CASES.filter((c) => c.tag === 'bottled-stop')
    expect(stops.length).toBeGreaterThanOrEqual(1)
  })
})

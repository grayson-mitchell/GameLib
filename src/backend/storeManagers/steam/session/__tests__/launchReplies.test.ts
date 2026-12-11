/**
 * The steamlaunch reply parsers (Phase 90.2, 90.2-23, T-90.2-52): each accepts every shape `gamelib-steamlaunch`
 * serializes for its op, returned unchanged, and rejects anything else with an error that names the op and no value.
 * None answers a default.
 */
import * as replies from '../launchReplies'

const FLIGHT = '0123456789abcdef0123456789abcdef'

/** The error a parser throws, or a failure when it parsed. */
function rejectionOf(parse: () => unknown): Error {
  try {
    parse()
  } catch (error) {
    return error as Error
  }
  throw new Error('the reply parsed')
}

describe('parsePlayAnswer', () => {
  const accepted: unknown[] = [
    true,
    false,
    {
      route: {
        kind: 'bridge',
        bottle: 'GameLibBridge-1',
        retryAfterFailure: false
      },
      flightId: FLIGHT
    },
    {
      route: {
        kind: 'bridge-without-steam',
        input: {
          appId: '400',
          host: 'darwin',
          kind: 'bridge',
          installPath: '/bottle/drive_c/Steam/steamapps/common',
          buildid: ''
        },
        once: true
      },
      flightId: FLIGHT
    }
  ]

  it.each(accepted.map((reply) => [JSON.stringify(reply), reply]))(
    'accepts %s unchanged',
    (_name, reply) => {
      expect(replies.parsePlayAnswer(reply)).toEqual(reply)
    }
  )

  const rejected: unknown[] = [
    null,
    undefined,
    'true',
    0,
    {},
    // A route Play never hands on (native, a live monitor, setup) is not a hand-off.
    { route: { kind: 'native' }, flightId: FLIGHT },
    // 96.3-04: bottled Steam and CrossOver required are run by Play in Rust, so the hand-off wire cannot name them.
    { route: { kind: 'bottled-steam' }, flightId: FLIGHT },
    {
      route: {
        kind: 'crossover-required',
        preflight: { kind: 'missing', detail: 'x' }
      },
      flightId: FLIGHT
    },
    {
      route: {
        kind: 'crossover-required',
        preflight: {
          kind: 'expired',
          binDir: '/cx/bin',
          build: null,
          daysAgo: 3
        }
      },
      flightId: FLIGHT
    },
    {
      route: { kind: 'bottle-monitor-live', phase: 'running' },
      flightId: FLIGHT
    },
    { route: { kind: 'bottle-setup-required' }, flightId: FLIGHT },
    // A flight id that is not 32 lowercase hex digits.
    {
      route: { kind: 'bridge', bottle: 'B', retryAfterFailure: false },
      flightId: 7
    },
    {
      route: { kind: 'bridge', bottle: 'B', retryAfterFailure: false },
      flightId: FLIGHT.toUpperCase()
    },
    { route: { kind: 'bridge', bottle: 'B', retryAfterFailure: false } },
    // A member of the wrong type, and an unknown member.
    {
      route: { kind: 'bridge', bottle: 'B', retryAfterFailure: 'no' },
      flightId: FLIGHT
    },
    {
      route: {
        kind: 'bridge',
        bottle: 'B',
        retryAfterFailure: false,
        extra: 1
      },
      flightId: FLIGHT
    },
    {
      route: { kind: 'bridge', bottle: 'B', retryAfterFailure: false },
      flightId: FLIGHT,
      extra: 1
    },
    // A without-Steam input that is not the bridge arm's.
    {
      route: {
        kind: 'bridge-without-steam',
        input: {
          appId: '400',
          host: 'darwin',
          kind: 'mac-native',
          installPath: '/x',
          buildid: ''
        },
        once: false
      },
      flightId: FLIGHT
    }
  ]

  it.each(
    rejected.map((reply) => [JSON.stringify(reply) ?? 'undefined', reply])
  )('rejects %s with an error naming the op and no value', (_name, reply) => {
    const error = rejectionOf(() => replies.parsePlayAnswer(reply))
    expect(error.message).toBe(
      'steamlaunch_play: the reply does not have the documented shape'
    )
  })

  it('names the op it parses for', () => {
    expect(
      rejectionOf(() =>
        replies.parsePlayAnswer(null, 'steamlaunch_launch_without_steam_once')
      ).message
    ).toMatch(/^steamlaunch_launch_without_steam_once: /)
  })
})

/**
 * One parser's table: every accepted reply parses to itself, every rejected one throws `<op>: ...` and nothing else.
 * Shared by the parsers below so each one's whole accepted and rejected set is visible in one place.
 */
function parserTable(
  label: string,
  parse: (reply: unknown) => unknown,
  op: string,
  accepted: readonly unknown[],
  rejected: readonly unknown[]
): void {
  describe(label, () => {
    it.each(accepted.map((reply) => [JSON.stringify(reply), reply]))(
      'accepts %s unchanged',
      (_name, reply) => {
        expect(parse(reply)).toEqual(reply)
      }
    )
    it.each(
      [null, undefined, 'x', 1, {}, [], ...rejected].map((reply) => [
        JSON.stringify(reply) ?? 'undefined',
        reply
      ])
    )('rejects %s', (_name, reply) => {
      expect(rejectionOf(() => parse(reply)).message).toBe(
        `${op}: the reply does not have the documented shape`
      )
    })
  })
}

const RESULT_DONE = { status: 'done' }
const RESULT_FULL = {
  status: 'error',
  error: 'The Steam download failed.',
  deferredToSetup: false,
  installdirFallbackUsed: false,
  errorAction: 'retry',
  handedOffToSteam: false
}
const VERDICT = {
  route: 'bridge',
  reason: 'pending-scan',
  knownBadReason: null,
  missingSymbols: [],
  noticeRequired: false,
  stubbedInterfaces: [],
  identityFallback: false,
  userRoute: null,
  installedIn: null
}
const NOTICE = {
  appName: '400',
  reason: 'known-bad',
  knownBadReason: 'drm-wrapped',
  missingSymbols: ['SteamAPI_Init'],
  route: 'bottle',
  userRoute: null
}

parserTable(
  'parseStopAnswer',
  replies.parseStopAnswer,
  'steamlaunch_stop',
  [
    { stopped: 'install-aborted' },
    { stopped: 'delegated-cancelled' },
    { stopped: 'direct-killed' },
    { stopped: null },
    { outcome: { kind: 'no-folder' }, doneSent: false },
    { outcome: { kind: 'no-process', folder: '/g' }, doneSent: true },
    {
      outcome: { kind: 'stopped', folder: '/g', termed: [12], killed: [] },
      doneSent: true
    },
    { outcome: { kind: 'failed', error: 'ps failed' }, doneSent: false }
  ],
  [
    { stopped: 'killed' },
    { stopped: false },
    { outcome: { kind: 'no-folder' } },
    {
      outcome: { kind: 'stopped', folder: '/g', termed: [-1], killed: [] },
      doneSent: true
    },
    { outcome: { kind: 'gone' }, doneSent: true },
    { stopped: null, doneSent: true }
  ]
)

parserTable(
  'parseInstallAnswer',
  replies.parseInstallAnswer,
  'steamlaunch_install',
  [
    { result: RESULT_DONE, nativeOrphan: false },
    { result: RESULT_FULL, nativeOrphan: true },
    { route: 'bridge', forceWindowsViaBottle: false, nativeOrphan: false },
    { route: 'bridge', forceWindowsViaBottle: true, nativeOrphan: true }
  ],
  [
    { result: RESULT_DONE },
    { result: { status: 'ok' }, nativeOrphan: false },
    { result: { ...RESULT_DONE, extra: 1 }, nativeOrphan: false },
    { result: { status: 'error', errorAction: 'later' }, nativeOrphan: false },
    { route: 'native', forceWindowsViaBottle: false, nativeOrphan: false },
    // 96.3-13: the install wire has no bottle route, no notice and no bottle target (they are Rust's terminals now).
    { route: 'bottle', forceWindowsViaBottle: false, nativeOrphan: false },
    {
      route: 'bridge',
      forceWindowsViaBottle: false,
      notice: null,
      nativeOrphan: false
    },
    {
      route: 'bridge',
      forceWindowsViaBottle: false,
      nativeOrphan: false,
      notice: { ...NOTICE, forceWindowsViaBottle: true }
    },
    {
      route: 'bridge',
      forceWindowsViaBottle: false,
      nativeOrphan: false,
      targetSteamappsDir: '/bottle/steamapps'
    },
    { route: 'bridge', forceWindowsViaBottle: false }
  ]
)

parserTable(
  'parseUninstallAnswer',
  replies.parseUninstallAnswer,
  'steamlaunch_uninstall',
  [
    { result: { stdout: '', stderr: '' } },
    { result: { stdout: '', stderr: 'running', refused: true } },
    {
      result: {
        stdout: 'ok',
        stderr: '',
        fullCommand: 'steam://uninstall/400',
        error: 'x',
        abort: false,
        handedOffToSteam: true,
        failed: false
      }
    },
    { route: 'bridge', bottle: 'GameLibBridge-400' }
  ],
  [
    { result: { stdout: '' } },
    { result: { stdout: '', stderr: '', clearPendingAdoption: true } },
    { route: 'bridge' },
    { route: 'native' },
    // 96.3-11: a bottled uninstall and the unprovisioned setup request run in Rust and answer `{ result }`.
    { route: 'bottle' },
    { route: 'bottle-unprovisioned' }
  ]
)

parserTable(
  'parseUpdateAnswer',
  replies.parseUpdateAnswer,
  'steamlaunch_update',
  [
    { result: RESULT_DONE },
    { result: { status: 'abort' } },
    { route: 'bridge', unattended: true, optInDlc: null },
    { route: 'bridge', unattended: false, optInDlc: ['401', '402'] }
  ],
  [
    { route: 'bridge', unattended: true },
    { route: 'bridge', unattended: false, optInDlc: [401] },
    { route: 'bridge', unattended: false, optInDlc: ['4a'] },
    { route: 'bottle', unattended: false, optInDlc: null }
  ]
)

parserTable(
  'parseDirectLaunchVerdictAnswer',
  replies.parseDirectLaunchVerdictAnswer,
  'steamlaunch_direct_launch_verdict',
  [
    {
      kind: 'answered',
      verdict: {
        applies: true,
        kind: 'mac-native',
        warning: 'steam-api',
        launch: { binaryPath: '/g/G.app/Contents/MacOS/G', args: ['-x'] }
      }
    },
    {
      kind: 'answered',
      verdict: {
        applies: true,
        kind: 'mac-native',
        warning: 'none',
        launch: { args: [], workingDir: '/g' }
      }
    },
    { kind: 'answered', verdict: { applies: false, reason: 'steam-drm' } },
    {
      kind: 'answered',
      verdict: { applies: false, reason: 'mac-arch-unsupported' }
    },
    {
      kind: 'bridge',
      input: {
        appId: '400',
        host: 'darwin',
        kind: 'bridge',
        installPath: '/b/steamapps/common',
        buildid: '123'
      }
    }
  ],
  [
    { kind: 'answered', verdict: { applies: false, reason: 'error' } },
    { kind: 'answered', verdict: { applies: true, kind: 'mac-native' } },
    { kind: 'bridge', input: { appId: '400' } },
    { applies: false, reason: 'steam-drm' }
  ]
)

parserTable(
  'parseEnrichAnswer',
  replies.parseEnrichAnswer,
  'steamlaunch_enrich',
  ['joined', 'refused', 'settled', 'no-entry'],
  ['done', true]
)

describe('parseRouteAnswer', () => {
  const ROUTE_CASES: ReadonlyArray<{
    op: replies.SteamLaunchRouteOp
    accepted: unknown[]
    rejected: unknown[]
  }> = [
    {
      op: 'launch',
      accepted: [
        { kind: 'native' },
        { kind: 'bottle-monitor-live', phase: 'starting' },
        { kind: 'bottle-setup-required' },
        { kind: 'bridge', bottle: 'B', retryAfterFailure: true },
        { kind: 'bottled-steam' },
        {
          kind: 'crossover-required',
          preflight: {
            kind: 'healthy',
            binDir: '/cx',
            build: '24',
            trialDaysRemaining: null
          }
        }
      ],
      rejected: [
        { kind: 'bottle-monitor-live', phase: 'stopped' },
        { kind: 'bridge-without-steam', input: {}, once: true },
        true
      ]
    },
    {
      op: 'install',
      accepted: [
        {
          route: { kind: 'native', os: 'macos' },
          forceWindowsViaBottle: false,
          verdict: null,
          nativeOrphan: false
        },
        {
          route: { kind: 'notice', notice: NOTICE },
          forceWindowsViaBottle: false,
          verdict: VERDICT,
          nativeOrphan: true
        },
        {
          route: { kind: 'bottle', targetSteamappsDir: '/b/steamapps' },
          forceWindowsViaBottle: true,
          verdict: {
            ...VERDICT,
            route: 'bottle',
            reason: 'user-forced-bottle'
          },
          nativeOrphan: false
        },
        {
          route: { kind: 'session-refused', reason: 'no-session' },
          forceWindowsViaBottle: false,
          verdict: null,
          nativeOrphan: false
        },
        {
          route: { kind: 'handoff', experimentalInstallApp: true },
          forceWindowsViaBottle: false,
          verdict: null,
          nativeOrphan: false
        },
        ...['crossover-required', 'bridge', 'setup-required'].map((kind) => ({
          route: { kind },
          forceWindowsViaBottle: false,
          verdict: VERDICT,
          nativeOrphan: false
        }))
      ],
      rejected: [
        {
          route: { kind: 'native', os: 'darwin' },
          forceWindowsViaBottle: false,
          verdict: null,
          nativeOrphan: false
        },
        {
          route: { kind: 'bridge' },
          forceWindowsViaBottle: false,
          verdict: { ...VERDICT, installedIn: 'native' },
          nativeOrphan: false
        },
        { route: { kind: 'bridge' }, forceWindowsViaBottle: false }
      ]
    },
    {
      op: 'uninstall',
      accepted: [
        { kind: 'bridge', bottle: 'B' },
        { kind: 'bottle-setup-required' },
        { kind: 'bottle' },
        { kind: 'native', gamelibDelete: true },
        { kind: 'refused', stderr: 'no root' }
      ],
      rejected: [{ kind: 'native' }, { kind: 'refused' }]
    },
    ...(['update', 'repair', 'move'] as const).map((op) => ({
      op,
      accepted: [{ kind: 'bridge', bottle: 'B' }, { kind: 'native' }],
      rejected: [{ kind: 'bottle' }, { kind: 'bridge' }]
    })),
    {
      op: 'bridge-route',
      accepted: [
        VERDICT,
        {
          ...VERDICT,
          route: 'bottle',
          reason: 'known-bad',
          knownBadReason: 'drm-wrapped',
          userRoute: 'bottle',
          installedIn: 'bottle'
        },
        { ...VERDICT, route: 'not-eligible', reason: null }
      ],
      rejected: [
        { ...VERDICT, reason: 'because' },
        { ...VERDICT, missingSymbols: 'SteamAPI_Init' },
        {
          ...VERDICT,
          route: 'bottle',
          reason: 'known-bad',
          knownBadReason: 'does-not-run'
        }
      ]
    },
    { op: 'bottle-eligible', accepted: [true, false], rejected: ['true'] },
    { op: 'is-native', accepted: [true, false], rejected: [{ answer: true }] }
  ]

  it('covers every route read', () => {
    expect(ROUTE_CASES.map((c) => c.op).sort()).toEqual(
      [
        'bottle-eligible',
        'bridge-route',
        'install',
        'is-native',
        'launch',
        'move',
        'repair',
        'uninstall',
        'update'
      ].sort()
    )
  })

  for (const { op, accepted, rejected } of ROUTE_CASES) {
    it.each(accepted.map((reply) => [op, JSON.stringify(reply), reply]))(
      '%s accepts %s unchanged',
      (_op, _name, reply) => {
        expect(replies.parseRouteAnswer(reply, op)).toEqual(reply)
      }
    )
    it.each(
      [null, undefined, {}, ...rejected].map((reply) => [
        op,
        JSON.stringify(reply) ?? 'undefined',
        reply
      ])
    )('%s rejects %s, naming the read', (_op, _name, reply) => {
      expect(
        rejectionOf(() => replies.parseRouteAnswer(reply, op)).message
      ).toBe(
        `steamlaunch_route ${op}: the reply does not have the documented shape`
      )
    })
  }
})

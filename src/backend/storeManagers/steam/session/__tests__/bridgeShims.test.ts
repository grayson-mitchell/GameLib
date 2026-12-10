/**
 * The steambridge shims and narrowers (Phase 95, 95-01): each shim sends exactly one call on its `RUST_STEAMBRIDGE_*`
 * channel with the args its parameters build and returns what Rust answered, unchanged; each narrower fails closed. The
 * schedule test proves the one-call shape; this proves the call itself, and the narrower table.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import * as logger from 'backend/logger'
import * as replies from '../bridgeReplies'
import * as shims from '../bridgeShims'
import { parseInstallReply } from '../installReplies'

function rustReturning(reply: unknown) {
  const calls: Array<{ channel: string; args: unknown[] }> = []
  const rust = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      calls.push({ channel, args })
      return Promise.resolve(reply)
    }
  } as unknown as RustInvokeDeps
  return { rust, calls }
}

/** A well-formed launch payload (96.2-12): the launch shim passes it on untouched. */
const LAUNCH_ARGS = {
  appId: '206060',
  offline: false,
  title: 'Portal 2',
  exePath: '/b/drive_c/portal2.exe',
  installRoot: null,
  helper: null,
  settings: {},
  redistSettings: {},
  commandParts: ['wine', 'portal2.exe'],
  startFolder: '/b/drive_c',
  facts: {
    protectedNames: [],
    drmRunnerBinDir: null,
    registeredWineserverBin: null,
    hintWineBins: []
  },
  arms: { withoutSteam: false, drm: false, overlay: false },
  wineLog: null,
  overlayShimLines: []
}

/** Each shim: how it is called, and the one `[channel, args]` it must send. */
const CASES: ReadonlyArray<{
  name: keyof typeof shims
  call: (rust: RustInvokeDeps) => Promise<unknown>
  channel: string
  args: unknown[]
}> = [
  {
    name: 'steambridgeResolveLaunchExe',
    call: (rust) =>
      shims.steambridgeResolveLaunchExe(rust, {
        appId: '200510',
        offline: true
      }),
    channel: 'steambridge_resolve_launch_exe',
    args: [{ appId: '200510', offline: true }]
  },
  {
    name: 'steambridgePlaceShim',
    call: (rust) =>
      shims.steambridgePlaceShim(rust, {
        appId: '200510',
        gameExePath: '/b/Game.exe',
        bottleName: 'GameLibSteamBridge-200510',
        persistedInterfaceVersions: { SteamUser: 'SteamUser023' },
        gameInstallRoot: '/b/g'
      }),
    channel: 'steambridge_place_shim',
    args: [
      {
        appId: '200510',
        gameExePath: '/b/Game.exe',
        bottleName: 'GameLibSteamBridge-200510',
        persistedInterfaceVersions: { SteamUser: 'SteamUser023' },
        gameInstallRoot: '/b/g'
      }
    ]
  },
  {
    name: 'steambridgeRedistInstall',
    call: (rust) =>
      shims.steambridgeRedistInstall(rust, {
        appId: '200510',
        bottleSettings: { wineCrossoverBottle: 'GameLibSteamBridge-200510' },
        allowLogon: false
      }),
    channel: 'steambridge_redist_install',
    args: [
      {
        appId: '200510',
        bottleSettings: { wineCrossoverBottle: 'GameLibSteamBridge-200510' },
        allowLogon: false
      }
    ]
  },
  {
    name: 'steambridgeInstall',
    call: (rust) =>
      shims.steambridgeInstall(rust, {
        appId: '200510',
        installArgs: { appId: '200510', installPath: '/lib/steamapps' },
        bottleSettings: { wineCrossoverBottle: 'GameLibSteamBridge-200510' },
        removal: { knownInstalls: [] }
      }),
    channel: 'steambridge_install',
    args: [
      {
        appId: '200510',
        installArgs: { appId: '200510', installPath: '/lib/steamapps' },
        bottleSettings: { wineCrossoverBottle: 'GameLibSteamBridge-200510' },
        removal: { knownInstalls: [] }
      }
    ]
  },
  {
    name: 'steambridgeInstallFinish',
    call: (rust) => shims.steambridgeInstallFinish(rust, { appId: '200510' }),
    channel: 'steambridge_install_finish',
    args: [{ appId: '200510' }]
  },
  {
    name: 'steambridgeUninstall',
    call: (rust) =>
      shims.steambridgeUninstall(rust, {
        appId: '200510',
        removal: { knownInstalls: [], selfKey: 'steam:200510' },
        observe: {
          roots: { steamRoot: '/steam' },
          bridgeAuthoritative: false
        }
      }),
    channel: 'steambridge_uninstall',
    args: [
      {
        appId: '200510',
        removal: { knownInstalls: [], selfKey: 'steam:200510' },
        observe: {
          roots: { steamRoot: '/steam' },
          bridgeAuthoritative: false
        }
      }
    ]
  },
  {
    name: 'steambridgeUpdate',
    call: (rust) =>
      shims.steambridgeUpdate(rust, {
        appId: '200510',
        running: false,
        unattended: true,
        optInDlc: null,
        bottleSettings: { wineCrossoverBottle: 'GameLibSteamBridge-200510' }
      }),
    channel: 'steambridge_update',
    args: [
      {
        appId: '200510',
        running: false,
        unattended: true,
        optInDlc: null,
        bottleSettings: { wineCrossoverBottle: 'GameLibSteamBridge-200510' }
      }
    ]
  },
  {
    name: 'steambridgeVerify',
    call: (rust) =>
      shims.steambridgeVerify(rust, {
        appId: '200510',
        running: false,
        busy: false,
        redistSkipped: 'no engine'
      }),
    channel: 'steambridge_verify',
    args: [
      {
        appId: '200510',
        running: false,
        busy: false,
        redistSkipped: 'no engine'
      }
    ]
  },
  {
    name: 'steambridgeHelperEnsure',
    call: (rust) =>
      shims.steambridgeHelperEnsure(rust, { appId: '200510', offline: false }),
    channel: 'steambridge_helper_ensure',
    args: [{ appId: '200510', offline: false }]
  },
  {
    name: 'steambridgeHelperStop',
    call: (rust) => shims.steambridgeHelperStop(rust, { appId: '200510' }),
    channel: 'steambridge_helper_stop',
    args: [{ appId: '200510' }]
  },
  {
    name: 'steambridgeHelperHosting',
    call: (rust) => shims.steambridgeHelperHosting(rust),
    channel: 'steambridge_helper_hosting',
    args: []
  },
  {
    name: 'steambridgeOtherSession',
    call: (rust) => shims.steambridgeOtherSession(rust, { appId: '200510' }),
    channel: 'steambridge_other_session',
    args: [{ appId: '200510' }]
  },
  {
    name: 'steambridgePlayHere',
    call: (rust) => shims.steambridgePlayHere(rust, { appId: '206060' }),
    channel: 'steambridge_play_here',
    args: [{ appId: '206060' }]
  },
  // 96.1-08: the bottle stop family and the exit settle.
  {
    name: 'steambridgeBottleStop',
    call: (rust) =>
      shims.steambridgeBottleStop(rust, {
        appId: '206060',
        mode: 'stop',
        facts: {
          protectedNames: [],
          drmRunnerBinDir: null,
          registeredWineserverBin: null,
          hintWineBins: []
        }
      }),
    channel: 'steambridge_bottle_stop',
    args: [
      {
        appId: '206060',
        mode: 'stop',
        facts: {
          protectedNames: [],
          drmRunnerBinDir: null,
          registeredWineserverBin: null,
          hintWineBins: []
        }
      }
    ]
  },
  {
    name: 'steambridgeBottleSettle',
    call: (rust) =>
      shims.steambridgeBottleSettle(rust, {
        action: 'schedule',
        appId: '206060',
        bottleName: 'GameLibSteamBridge-206060'
      }),
    channel: 'steambridge_bottle_settle',
    args: [
      {
        action: 'schedule',
        appId: '206060',
        bottleName: 'GameLibSteamBridge-206060'
      }
    ]
  },
  // 96.1-09: the creation family.
  {
    name: 'steambridgeBottleProvision',
    call: (rust) =>
      shims.steambridgeBottleProvision(rust, {
        bottleName: 'GameLibSteamBridge-206060',
        fallbackSettings: {},
        hintWineBins: [],
        cancelId: 'c-1'
      }),
    channel: 'steambridge_bottle_provision',
    args: [
      {
        bottleName: 'GameLibSteamBridge-206060',
        fallbackSettings: {},
        hintWineBins: [],
        cancelId: 'c-1'
      }
    ]
  },
  {
    name: 'steambridgeBottleProvisionCancel',
    call: (rust) =>
      shims.steambridgeBottleProvisionCancel(rust, { cancelId: 'c-1' }),
    channel: 'steambridge_bottle_provision_cancel',
    args: [{ cancelId: 'c-1' }]
  },
  {
    name: 'steambridgeBottleDiscard',
    call: (rust) =>
      shims.steambridgeBottleDiscard(rust, {
        bottleName: 'GameLibSteamBridge-206060'
      }),
    channel: 'steambridge_bottle_discard',
    args: [{ bottleName: 'GameLibSteamBridge-206060' }]
  },
  {
    name: 'steambridgeLaunch',
    call: (rust) => shims.steambridgeLaunch(rust, LAUNCH_ARGS),
    channel: 'steambridge_launch',
    args: [LAUNCH_ARGS]
  },
  {
    name: 'steambridgeSessionStop',
    call: (rust) => shims.steambridgeSessionStop(rust, { appId: '206060' }),
    channel: 'steambridge_session_stop',
    args: [{ appId: '206060' }]
  },
  {
    name: 'steambridgeSessionPhase',
    call: (rust) => shims.steambridgeSessionPhase(rust, { appId: '206060' }),
    channel: 'steambridge_session_phase',
    args: [{ appId: '206060' }]
  }
]

describe('steambridge shims (95-01)', () => {
  it('the case table covers every exported shim', () => {
    expect(CASES.map((c) => c.name).sort()).toEqual(Object.keys(shims).sort())
  })

  for (const c of CASES) {
    it(`${c.name} sends its args on ${c.channel} and returns the reply unchanged`, async () => {
      const reply = { marker: c.name }
      const { rust, calls } = rustReturning(reply)
      await expect(c.call(rust)).resolves.toBe(reply)
      expect(calls).toEqual([{ channel: c.channel, args: c.args }])
    })
  }

  it('a rejection from Rust propagates unchanged', async () => {
    const err = new Error('steambridge:not-ready')
    const rust = {
      requestRustInvoke: () => Promise.reject(err)
    } as unknown as RustInvokeDeps
    for (const c of CASES) {
      await expect(c.call(rust)).rejects.toBe(err)
    }
  })
})

describe('parseResolveLaunchExeReply (95-01)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  it('the narrower table covers every exported narrower', () => {
    expect(Object.keys(replies).sort()).toEqual([
      'parseBottleDiscardReply',
      'parseBottleKilledReply',
      'parseBottleProvisionReply',
      'parseBottleSettleReply',
      'parseBottleStopReply',
      'parseBridgeInstallReply',
      'parseBridgeUninstallReply',
      'parseBridgeUpdateReply',
      'parseBridgeVerifyReply',
      'parseHelperEnsureReply',
      'parseHelperHostingReply',
      'parseHelperStopReply',
      'parseInstallFinishReply',
      'parseLaunchReply',
      'parseOtherSessionReply',
      'parsePlaceShimReply',
      'parsePlayHereReply',
      'parseRedistInstallReply',
      'parseResolveLaunchExeReply',
      'parseSessionPhaseReply',
      'parseSessionStopReply'
    ])
  })

  it('reads the executable path out of { exe }, dropping unknown members, with no warning', () => {
    expect(
      replies.parseResolveLaunchExeReply({ exe: '/b/steamapps/common/G/g.exe' })
    ).toBe('/b/steamapps/common/G/g.exe')
    expect(
      replies.parseResolveLaunchExeReply({ exe: '/g.exe', extra: 1 })
    ).toBe('/g.exe')
    expect(warn).not.toHaveBeenCalled()
  })

  it.each([
    ['{ exe: null }', { exe: null }],
    ['an empty exe', { exe: '' }],
    ['a non-string exe', { exe: 7 }],
    ['no exe member', {}],
    ['an array', ['/g.exe']],
    ['a bare string', '/g.exe'],
    ['null', null],
    ['undefined', undefined],
    ['a rejection', new Error('steambridge:not-ready')]
  ])('fails closed to undefined with one warning on %s', (_label, raw) => {
    expect(replies.parseResolveLaunchExeReply(raw)).toBeUndefined()
    expect(warn).toHaveBeenCalledTimes(1)
  })
})

describe('parsePlaceShimReply (95-10)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  const verdict = {
    status: 'clean',
    arch: 'x86',
    missingSymbols: [],
    interfaceVersions: { SteamUser: 'SteamUser023' },
    stubbedInterfaces: [],
    shimExportSetVersion: '53858936e3f3',
    scannedAt: '2026-11-29T12:00:00.000Z'
  }
  const malformed = {
    status: 'error',
    error: 'steambridge_place_shim answered a malformed reply'
  }

  it.each([
    [
      'placed with a stamp',
      {
        status: 'placed',
        shimPath: '/b/steam_api.dll',
        verdict,
        exeArch: 'x86',
        drmWrapper: 'none',
        drm: null
      }
    ],
    [
      'placed with CEG markers',
      {
        status: 'placed',
        shimPath: '/b/steam_api.dll',
        verdict,
        exeArch: null,
        drm: { kind: 'ceg', markers: ['SteamAPI_RestartAppIfNecessary'] }
      }
    ],
    [
      'already-placed',
      { status: 'already-placed', shimPath: '/b/steam_api.dll' }
    ],
    [
      'already-placed over several runtime-loaded dlls',
      {
        status: 'already-placed',
        shimPath: '/b/a/steam_api.dll',
        shimPaths: ['/b/a/steam_api.dll', '/b/b/steam_api64.dll']
      }
    ],
    [
      'placed-miss',
      {
        status: 'placed-miss',
        shimPaths: ['/b/steam_api64.dll'],
        verdict: { ...verdict, status: 'miss', arch: 'x64' },
        exeArch: 'x64',
        drmWrapper: 'steamstub'
      }
    ],
    ['no-steam-api', { status: 'no-steam-api', verdict, exeArch: 'x86' }],
    [
      'withheld',
      { status: 'withheld', verdict, restored: ['/b/steam_api.dll'] }
    ],
    ['shim-not-built', { status: 'shim-not-built', arch: 'x64', drm: null }],
    ['error', { status: 'error', error: 'Invalid appId: "x"' }]
  ])(
    'passes a well-formed %s reply through, with no warning',
    (_label, raw) => {
      expect(replies.parsePlaceShimReply(raw)).toEqual(raw)
      expect(warn).not.toHaveBeenCalled()
    }
  )

  it.each([
    ['a rejection', new Error('steambridge:not-ready')],
    ['null', null],
    ['undefined', undefined],
    ['a bare string', 'placed'],
    ['an array', [{ status: 'placed' }]],
    ['no status', { shimPath: '/b/steam_api.dll' }],
    ['an unknown status', { status: 'rejected', error: 'x' }],
    ['placed with no shimPath', { status: 'placed' }],
    ['placed with an empty shimPath', { status: 'placed', shimPath: '' }],
    [
      'placed with a non-list shimPaths',
      { status: 'placed', shimPath: '/b/s.dll', shimPaths: '/b/s.dll' }
    ],
    [
      'placed with a malformed verdict',
      { status: 'placed', shimPath: '/b/s.dll', verdict: { status: 'clean' } }
    ],
    [
      'placed with an unknown arch in its verdict',
      {
        status: 'placed',
        shimPath: '/b/s.dll',
        verdict: { ...verdict, arch: 'arm64' }
      }
    ],
    ['placed-miss with no verdict', { status: 'placed-miss', shimPaths: [] }],
    ['withheld with no restored list', { status: 'withheld', verdict }],
    ['no-steam-api with no verdict', { status: 'no-steam-api' }],
    [
      'shim-not-built with an unknown arch',
      { status: 'shim-not-built', arch: 'arm64' }
    ],
    ['error with no message', { status: 'error' }],
    [
      'an unknown exeArch',
      { status: 'already-placed', shimPath: '/b/s.dll', exeArch: 'arm64' }
    ],
    [
      'an unknown drmWrapper',
      { status: 'already-placed', shimPath: '/b/s.dll', drmWrapper: 'cef' }
    ],
    [
      'a drm that is not null or a CEG object',
      { status: 'already-placed', shimPath: '/b/s.dll', drm: { kind: 'x' } }
    ]
  ])(
    'fails closed to an error status with one warning on %s',
    (_label, raw) => {
      expect(replies.parsePlaceShimReply(raw)).toEqual(malformed)
      expect(warn).toHaveBeenCalledTimes(1)
    }
  )
})

describe('parseRedistInstallReply (95.1-09, Q7)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  const unsettled = { status: 'unsettled', installed: [], failed: [] }

  it.each(['settled', 'unsettled', 'offline', 'skipped', 'cancelled'])(
    'passes a %s reply with its installed and failed lists through unchanged, with no warning',
    (status) => {
      const raw = { status, installed: ['vcredist2015'], failed: ['229570'] }
      expect(replies.parseRedistInstallReply(raw)).toEqual(raw)
      expect(warn).not.toHaveBeenCalled()
    }
  )

  it('passes empty lists through, and drops members it does not know', () => {
    expect(
      replies.parseRedistInstallReply({
        status: 'settled',
        installed: [],
        failed: [],
        extra: 1
      })
    ).toEqual({ status: 'settled', installed: [], failed: [] })
    expect(warn).not.toHaveBeenCalled()
  })

  it.each([
    ['an unknown status word', { status: 'done', installed: [], failed: [] }],
    [
      'aborted, which is not one of the five',
      { status: 'aborted', installed: [], failed: [] }
    ],
    ['no status', { installed: [], failed: [] }],
    ['no installed list', { status: 'settled', failed: [] }],
    ['no failed list', { status: 'settled', installed: [] }],
    [
      'a non-array installed',
      { status: 'settled', installed: 'vcredist', failed: [] }
    ],
    [
      'a non-array failed',
      { status: 'settled', installed: [], failed: { a: 1 } }
    ],
    [
      'a non-string installed element',
      { status: 'settled', installed: ['a', 7], failed: [] }
    ],
    [
      'a non-string failed element',
      { status: 'settled', installed: [], failed: [null] }
    ],
    ['null', null],
    ['undefined', undefined],
    ['a bare string', 'settled'],
    ['an array', [{ status: 'settled', installed: [], failed: [] }]],
    ['a rejection', new Error('steambridge:not-ready')]
  ])('fails closed to unsettled with one warning on %s', (_label, raw) => {
    expect(replies.parseRedistInstallReply(raw)).toEqual(unsettled)
    expect(warn).toHaveBeenCalledTimes(1)
  })

  it('returns a fresh object on each failure, so a caller cannot mutate the next one', () => {
    const a = replies.parseRedistInstallReply(null)
    a.installed.push('x')
    expect(replies.parseRedistInstallReply(null)).toEqual(unsettled)
  })
})

describe('parseBridgeInstallReply (95.2-11)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  const stub = { drmWrapper: 'steamstub', cegMarkers: ['steamstub.v3'] }
  // The generic install error is `parseInstallReply`'s own fallback, whatever copy the test i18n resolves.
  const generic = parseInstallReply({}).result
  const failedClosed = { result: generic, drmPrefetch: null }

  it.each([
    ['a done reply with no prefetch', { status: 'done' }, null],
    ['a done reply with a SteamStub prefetch', { status: 'done' }, stub],
    [
      'an error result',
      { status: 'error', error: 'out of space', errorAction: 'none' },
      null
    ],
    ['an abort result', { status: 'abort' }, null]
  ])('passes %s with no warning', (_label, result, drmPrefetch) => {
    expect(replies.parseBridgeInstallReply({ result, drmPrefetch })).toEqual({
      result,
      drmPrefetch
    })
    expect(warn).not.toHaveBeenCalled()
  })

  it('drops unknown members of the reply and copies the markers', () => {
    const raw = {
      result: { status: 'done' },
      drmPrefetch: { ...stub, extra: 1 },
      extra: 2
    }
    const out = replies.parseBridgeInstallReply(raw)
    expect(out).toEqual({ result: { status: 'done' }, drmPrefetch: stub })
    expect(out.drmPrefetch?.cegMarkers).not.toBe(raw.drmPrefetch.cegMarkers)
  })

  it.each([
    ['a missing drmPrefetch', { result: { status: 'done' } }],
    [
      'a drmWrapper other than steamstub',
      {
        result: { status: 'done' },
        drmPrefetch: { drmWrapper: 'none', cegMarkers: [] }
      }
    ],
    [
      'a non-string marker',
      {
        result: { status: 'done' },
        drmPrefetch: { drmWrapper: 'steamstub', cegMarkers: ['a', 7] }
      }
    ],
    [
      'a missing cegMarkers',
      { result: { status: 'done' }, drmPrefetch: { drmWrapper: 'steamstub' } }
    ],
    [
      'an undefined drmPrefetch',
      { result: { status: 'done' }, drmPrefetch: undefined }
    ],
    [
      'an unknown result status',
      { result: { status: 'running' }, drmPrefetch: null }
    ],
    ['a missing result', { drmPrefetch: null }],
    [
      'a prefetch beside an unreadable result',
      { result: { status: 'running' }, drmPrefetch: stub }
    ],
    [
      'a prefetch beside an error result',
      { result: { status: 'error', error: 'x' }, drmPrefetch: stub }
    ],
    [
      'a prefetch beside an abort result',
      { result: { status: 'abort' }, drmPrefetch: stub }
    ],
    ['an array', [{ result: { status: 'done' }, drmPrefetch: null }]],
    ['a bare string', 'done'],
    ['null', null],
    ['undefined', undefined],
    ['a rejection', new Error('steambridge:not-ready')]
  ])('fails closed with one warning on %s', (_label, raw) => {
    expect(replies.parseBridgeInstallReply(raw)).toEqual(failedClosed)
    expect(warn).toHaveBeenCalledTimes(1)
  })
})

describe('parseInstallFinishReply (95.2-11)', () => {
  it('answers true only for { sent: true }', () => {
    expect(replies.parseInstallFinishReply({ sent: true })).toBe(true)
  })

  it.each([
    ['{ sent: false }', { sent: false }],
    ['a truthy non-boolean', { sent: 1 }],
    ['no sent member', {}],
    ['a bare true', true],
    ['null', null],
    ['undefined', undefined],
    ['an array', [{ sent: true }]],
    ['a rejection', new Error('steambridge:not-ready')]
  ])('answers false on %s', (_label, raw) => {
    expect(replies.parseInstallFinishReply(raw)).toBe(false)
  })
})

describe('parseBridgeUninstallReply (95.3-14)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  const failedClosed = {
    outcome: 'error',
    error: 'Bottle removal answered unexpectedly'
  }

  it.each([
    ['a removed bottle', { outcome: 'removed' }, { outcome: 'removed' }],
    ['an absent bottle', { outcome: 'absent' }, { outcome: 'absent' }],
    [
      'a refusal with its reason',
      { outcome: 'refused', reason: 'is-protected-root' },
      { outcome: 'refused', reason: 'is-protected-root' }
    ],
    [
      'a refusal naming the other game',
      { outcome: 'refused', reason: 'nested-known-install', otherKey: 'gog:1' },
      { outcome: 'refused', reason: 'nested-known-install', otherKey: 'gog:1' }
    ],
    [
      'a bottle-only refusal word',
      { outcome: 'refused', reason: 'in-use' },
      { outcome: 'refused', reason: 'in-use' }
    ],
    [
      'an error with its text',
      { outcome: 'error', error: 'Bottle removal for app 7 did not complete' },
      { outcome: 'error', error: 'Bottle removal for app 7 did not complete' }
    ]
  ])('passes %s with no warning', (_label, raw, expected) => {
    expect(replies.parseBridgeUninstallReply(raw)).toEqual(expected)
    expect(warn).not.toHaveBeenCalled()
  })

  it('drops members it does not know', () => {
    expect(
      replies.parseBridgeUninstallReply({ outcome: 'removed', extra: 1 })
    ).toEqual({ outcome: 'removed' })
  })

  it.each([
    ['an unknown outcome word', { outcome: 'gone' }],
    ['no outcome', {}],
    ['a non-string outcome', { outcome: 7 }],
    ['a refusal with no reason', { outcome: 'refused' }],
    [
      'a refusal with a reason outside the words',
      { outcome: 'refused', reason: 'nope' }
    ],
    ['a refusal with a non-string reason', { outcome: 'refused', reason: 7 }],
    [
      'a refusal with a non-string otherKey',
      { outcome: 'refused', reason: 'is-protected-root', otherKey: 7 }
    ],
    ['an error with no text', { outcome: 'error' }],
    ['an error with a non-string text', { outcome: 'error', error: 7 }],
    ['an array', [{ outcome: 'removed' }]],
    ['a bare string', 'removed'],
    ['null', null],
    ['undefined', undefined],
    ['a rejection', new Error('steambridge:not-ready')]
  ])(
    'fails closed to the generic removal error with one warning on %s',
    (_label, raw) => {
      expect(replies.parseBridgeUninstallReply(raw)).toEqual(failedClosed)
      expect(warn).toHaveBeenCalledTimes(1)
    }
  )
})

describe('parseBridgeUpdateReply (95.3-14)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  const stub = { drmWrapper: 'steamstub', cegMarkers: ['steamstub.v3'] }
  const generic = parseInstallReply({}).result
  const failedClosed = { result: generic, drmPrefetch: null }

  it.each([
    ['a done reply with no prefetch', { status: 'done' }, null],
    ['a done reply with a SteamStub prefetch', { status: 'done' }, stub],
    ['an error result', { status: 'error', error: 'Quit it first' }, null],
    ['an abort result', { status: 'abort' }, null]
  ])('passes %s with no warning', (_label, result, drmPrefetch) => {
    expect(replies.parseBridgeUpdateReply({ result, drmPrefetch })).toEqual({
      result,
      drmPrefetch
    })
    expect(warn).not.toHaveBeenCalled()
  })

  it.each([
    ['a missing drmPrefetch', { result: { status: 'done' } }],
    [
      'a drmWrapper other than steamstub',
      {
        result: { status: 'done' },
        drmPrefetch: { drmWrapper: 'none', cegMarkers: [] }
      }
    ],
    [
      'an unknown result status',
      { result: { status: 'ok' }, drmPrefetch: null }
    ],
    [
      'a prefetch beside an error result',
      { result: { status: 'error', error: 'x' }, drmPrefetch: stub }
    ],
    ['a bare string', 'done'],
    ['null', null],
    ['a rejection', new Error('steambridge_update:not-macos')]
  ])(
    'fails closed to the generic install error, never a done update, with one warning on %s',
    (_label, raw) => {
      expect(replies.parseBridgeUpdateReply(raw)).toEqual(failedClosed)
      expect(warn).toHaveBeenCalledTimes(1)
    }
  )
})

describe('parseBridgeVerifyReply (95.3-14)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  const stub = { drmWrapper: 'steamstub', cegMarkers: ['.bind'] }
  const badReply = {
    outcome: 'error',
    error: 'steambridge_verify:bad-reply',
    drmPrefetch: null
  }

  it.each([
    [
      'a clean verified tree',
      { outcome: 'verified', repaired: false, report: 'ok', drmPrefetch: null }
    ],
    [
      'a repaired tree with a prefetch',
      { outcome: 'verified', repaired: true, report: 'r', drmPrefetch: stub }
    ],
    ['a cancelled verify', { outcome: 'cancelled', drmPrefetch: null }],
    [
      'an error with a prefetch',
      { outcome: 'error', error: 'Could not verify it', drmPrefetch: stub }
    ]
  ])('passes %s unchanged with no warning', (_label, reply) => {
    expect(replies.parseBridgeVerifyReply(reply)).toEqual(reply)
    expect(warn).not.toHaveBeenCalled()
  })

  it('drops unknown members and copies the markers', () => {
    const raw = {
      outcome: 'cancelled',
      drmPrefetch: { ...stub, extra: 1 },
      extra: 2
    }
    const out = replies.parseBridgeVerifyReply(raw)
    expect(out).toEqual({ outcome: 'cancelled', drmPrefetch: stub })
    expect(out.drmPrefetch?.cegMarkers).not.toBe(raw.drmPrefetch.cegMarkers)
  })

  it.each([
    ['no drmPrefetch', { outcome: 'cancelled' }],
    [
      'a drmPrefetch that is not a SteamStub decision',
      { outcome: 'cancelled', drmPrefetch: { drmWrapper: 'none' } }
    ],
    ['an unknown outcome word', { outcome: 'done', drmPrefetch: null }],
    ['no outcome', { drmPrefetch: null }],
    [
      'a verified reply with no repaired flag',
      { outcome: 'verified', report: 'r', drmPrefetch: null }
    ],
    [
      'a verified reply with a non-boolean repaired',
      { outcome: 'verified', repaired: 'yes', report: 'r', drmPrefetch: null }
    ],
    [
      'a verified reply with no report',
      { outcome: 'verified', repaired: true, drmPrefetch: null }
    ],
    ['an error reply with no text', { outcome: 'error', drmPrefetch: null }],
    ['an array', [{ outcome: 'cancelled', drmPrefetch: null }]],
    ['a bare string', 'verified'],
    ['null', null],
    ['undefined', undefined]
  ])(
    'fails closed to the bad-reply error with one warning on %s',
    (_label, raw) => {
      expect(replies.parseBridgeVerifyReply(raw)).toEqual(badReply)
      expect(warn).toHaveBeenCalledTimes(1)
    }
  )

  it('reads a rejection as an error carrying its category word, with no prefetch and no warning', () => {
    expect(
      replies.parseBridgeVerifyReply(new Error('steambridge_verify:not-macos'))
    ).toEqual({
      outcome: 'error',
      error: 'steambridge_verify:not-macos',
      drmPrefetch: null
    })
    expect(warn).not.toHaveBeenCalled()
  })

  it('reads a rejection that is not a category word as unknown, never echoing it', () => {
    expect(
      replies.parseBridgeVerifyReply(new Error('failed at /Users/someone/x'))
    ).toEqual({ outcome: 'error', error: 'unknown', drmPrefetch: null })
  })
})

describe('parseHelperEnsureReply (96-17, T-96-34)', () => {
  const SECRET = 'a1b2c3d4'.repeat(8)
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  it('passes a ready reply through, dropping unknown members', () => {
    expect(
      replies.parseHelperEnsureReply({
        status: 'ready',
        ready: true,
        port: 50001,
        secret: SECRET,
        extra: 1
      })
    ).toEqual({ status: 'ready', ready: true, port: 50001, secret: SECRET })
  })

  it.each([
    'not-inited',
    'steam-client-updated',
    'unreachable',
    'steam-not-running',
    'steam-not-signed-in',
    'other-session-playing'
  ])(
    'passes a not-ready %s reply, with an optional port and no secret',
    (status) => {
      expect(
        replies.parseHelperEnsureReply({ status, ready: false, port: 40000 })
      ).toEqual({ status, ready: false, port: 40000 })
      expect(replies.parseHelperEnsureReply({ status, ready: false })).toEqual({
        status,
        ready: false
      })
    }
  )

  it('passes fallback-identity with its port and secret', () => {
    expect(
      replies.parseHelperEnsureReply({
        status: 'fallback-identity',
        ready: true,
        port: 1024,
        secret: SECRET
      })
    ).toEqual({
      status: 'fallback-identity',
      ready: true,
      port: 1024,
      secret: SECRET
    })
  })

  const unreachable = { status: 'unreachable', ready: false }

  it.each([
    [
      'a port below 1024',
      { status: 'ready', ready: true, port: 80, secret: SECRET }
    ],
    [
      'a port above 65535',
      { status: 'ready', ready: true, port: 65536, secret: SECRET }
    ],
    [
      'a fractional port',
      { status: 'ready', ready: true, port: 5000.5, secret: SECRET }
    ],
    [
      'a 63-char secret',
      { status: 'ready', ready: true, port: 50001, secret: SECRET.slice(1) }
    ],
    [
      'an uppercase secret',
      {
        status: 'ready',
        ready: true,
        port: 50001,
        secret: SECRET.toUpperCase()
      }
    ],
    [
      'a non-hex secret',
      { status: 'ready', ready: true, port: 50001, secret: 'g'.repeat(64) }
    ],
    [
      'a ready reply with no secret',
      { status: 'ready', ready: true, port: 50001 }
    ],
    [
      'a ready reply with no port',
      { status: 'ready', ready: true, secret: SECRET }
    ],
    [
      'ready: true on a not-ready status',
      { status: 'unreachable', ready: true, port: 50001, secret: SECRET }
    ],
    [
      'ready: false on a ready status',
      { status: 'ready', ready: false, port: 50001, secret: SECRET }
    ],
    ['an unknown status', { status: 'bogus', ready: false }],
    [
      'a non-boolean ready',
      { status: 'ready', ready: 1, port: 50001, secret: SECRET }
    ],
    ['null', null],
    ['undefined', undefined],
    ['an array', []],
    ['a bare string', 'ready']
  ])('answers unreachable on %s', (_label, raw) => {
    expect(replies.parseHelperEnsureReply(raw)).toEqual(unreachable)
  })

  // WR-01: a rejection is not a verdict on the game's bridge, so it must not read as one.
  it.each([
    'steambridge_helper_ensure:not-macos',
    'steambridge:not-ready',
    'helper:spawn-failed'
  ])('answers rejected, with one warning naming %s', (word) => {
    expect(replies.parseHelperEnsureReply(new Error(word))).toEqual({
      status: 'rejected',
      ready: false,
      error: word
    })
    expect(warn).toHaveBeenCalledTimes(1)
    expect(String(warn.mock.calls[0]?.[0])).toContain(word)
  })

  it.each(['steambridge:shutting-down', 'steambridge:stopped'])(
    'answers rejected and says nothing for %s',
    (word) => {
      expect(replies.parseHelperEnsureReply(new Error(word))).toEqual({
        status: 'rejected',
        ready: false,
        error: word
      })
      expect(warn).not.toHaveBeenCalled()
    }
  )

  it('answers rejected with the word unknown for a rejection that is not a category word, never echoing it', () => {
    expect(
      replies.parseHelperEnsureReply(
        new Error('failed at /Users/x/secret path')
      )
    ).toEqual({ status: 'rejected', ready: false, error: 'unknown' })
  })

  it('never puts the secret in a log line, whether the reply passes or not', () => {
    const info = jest
      .spyOn(logger, 'logInfo')
      .mockImplementation(() => undefined)
    replies.parseHelperEnsureReply({
      status: 'ready',
      ready: true,
      port: 50001,
      secret: SECRET
    })
    replies.parseHelperEnsureReply({
      status: 'ready',
      ready: true,
      port: 80,
      secret: SECRET
    })
    replies.parseHelperEnsureReply({
      status: 'ready',
      ready: true,
      port: 50001,
      secret: SECRET.slice(1)
    })
    const logged = JSON.stringify([...warn.mock.calls, ...info.mock.calls])
    expect(logged).not.toContain(SECRET.slice(1))
    info.mockRestore()
  })
})

describe('parseHelperStopReply (96-17)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  it('logs one word for a rejection and nothing for a readable reply', () => {
    replies.parseHelperStopReply({ stopped: false })
    expect(warn).not.toHaveBeenCalled()
    replies.parseHelperStopReply(new Error('steambridge:not-ready'))
    expect(warn).toHaveBeenCalledTimes(1)
    expect(JSON.stringify(warn.mock.calls)).toContain('steambridge:not-ready')
    replies.parseHelperStopReply(new Error('/Users/someone/secret path'))
    expect(JSON.stringify(warn.mock.calls[1])).not.toContain('/Users')
  })

  it('reads { stopped }', () => {
    expect(replies.parseHelperStopReply({ stopped: true })).toEqual({
      stopped: true
    })
    expect(replies.parseHelperStopReply({ stopped: false })).toEqual({
      stopped: false
    })
  })

  it.each([
    ['a non-boolean stopped', { stopped: 1 }],
    ['no stopped member', {}],
    ['null', null],
    ['an array', [{ stopped: true }]],
    ['a rejection', new Error('steambridge:not-ready')]
  ])('answers { stopped: false } on %s', (_label, raw) => {
    expect(replies.parseHelperStopReply(raw)).toEqual({ stopped: false })
  })
})

describe('parseHelperHostingReply (96-17, T-96-41)', () => {
  it('answers false only for exactly { hosting: false }', () => {
    expect(replies.parseHelperHostingReply({ hosting: false })).toBe(false)
  })

  it.each([
    ['{ hosting: true }', { hosting: true }],
    ['a falsy non-boolean', { hosting: 0 }],
    ['no hosting member', {}],
    ['null', null],
    ['undefined', undefined],
    ['an array', []],
    ['a bare false', false],
    ['a rejection', new Error('steambridge:not-ready')]
  ])('reads %s as hosting', (_label, raw) => {
    expect(replies.parseHelperHostingReply(raw)).toBe(true)
  })
})

describe('parseOtherSessionReply (96-17)', () => {
  it('reads the three verdict shapes', () => {
    expect(
      replies.parseOtherSessionReply({ kind: 'playing', otherAppId: 570 })
    ).toEqual({ kind: 'playing', otherAppId: 570 })
    expect(
      replies.parseOtherSessionReply({ kind: 'playing', otherAppId: null })
    ).toEqual({ kind: 'playing', otherAppId: null })
    expect(replies.parseOtherSessionReply({ kind: 'clear' })).toEqual({
      kind: 'clear'
    })
    expect(
      replies.parseOtherSessionReply({ kind: 'unknown', reason: 'signed-out' })
    ).toEqual({ kind: 'unknown', reason: 'signed-out' })
  })

  it.each([
    ['playing with a string appId', { kind: 'playing', otherAppId: '570' }],
    ['playing with no otherAppId', { kind: 'playing' }],
    ['unknown with no reason', { kind: 'unknown' }],
    ['an unknown kind', { kind: 'busy' }],
    ['null', null],
    ['an array', []],
    ['a rejection', new Error('steambridge:not-ready')]
  ])('answers unknown bad-reply on %s', (_label, raw) => {
    expect(replies.parseOtherSessionReply(raw)).toEqual({
      kind: 'unknown',
      reason: 'bad-reply'
    })
  })
})

describe('parsePlayHereReply (96-17)', () => {
  it('answers true only for { ok: true }', () => {
    expect(replies.parsePlayHereReply({ ok: true, outcome: 'cleared' })).toBe(
      true
    )
    expect(replies.parsePlayHereReply({ ok: true })).toBe(true)
  })

  it.each([
    ['{ ok: false, reason }', { ok: false, reason: 'bad-app-id' }],
    ['a truthy non-boolean', { ok: 1 }],
    ['no ok member', {}],
    ['null', null],
    ['an array', [{ ok: true }]],
    ['a rejection', new Error('steambridge:not-ready')]
  ])('answers false on %s', (_label, raw) => {
    expect(replies.parsePlayHereReply(raw)).toBe(false)
  })
})

describe('the bottle stop and settle narrowers (96.1-08)', () => {
  it('parseBottleStopReply reads the three outcomes and keeps Rust refusal text', () => {
    expect(replies.parseBottleStopReply({ status: 'stopped' })).toEqual({
      status: 'stopped'
    })
    expect(replies.parseBottleStopReply({ status: 'absent' })).toEqual({
      status: 'absent'
    })
    expect(
      replies.parseBottleStopReply({
        status: 'refused',
        error: 'Invalid appId'
      })
    ).toEqual({ status: 'refused', error: 'Invalid appId' })
  })

  it.each([
    ['null', null],
    ['an array', [{ status: 'stopped' }]],
    ['an unknown status', { status: 'killed' }],
    ['a refusal with no text', { status: 'refused' }],
    ['a rejection', new Error('steambridge:not-ready')]
  ])(
    'parseBottleStopReply fails closed to the fixed refusal on %s',
    (_l, raw) => {
      expect(replies.parseBottleStopReply(raw)).toEqual({
        status: 'refused',
        error: 'Bottle stop answered unexpectedly'
      })
    }
  )

  it('parseBottleKilledReply is true only for exactly { killed: true }', () => {
    expect(replies.parseBottleKilledReply({ killed: true })).toBe(true)
    for (const raw of [
      { killed: false },
      { killed: 1 },
      {},
      null,
      [{ killed: true }],
      new Error('steambridge:not-ready')
    ]) {
      expect(replies.parseBottleKilledReply(raw)).toBe(false)
    }
  })

  it('parseBottleSettleReply reads the key it is asked for, true only for a true boolean', () => {
    expect(
      replies.parseBottleSettleReply({ scheduled: true }, 'scheduled')
    ).toBe(true)
    expect(
      replies.parseBottleSettleReply({ cancelled: true }, 'cancelled')
    ).toBe(true)
    expect(
      replies.parseBottleSettleReply({ cancelled: true }, 'scheduled')
    ).toBe(false)
    for (const raw of [
      { scheduled: false },
      { scheduled: 1 },
      null,
      [{ scheduled: true }],
      new Error('steambridge:not-ready')
    ]) {
      expect(replies.parseBottleSettleReply(raw, 'scheduled')).toBe(false)
    }
  })
})

describe('parseSessionPhaseReply (96.2-12)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  it('reads the two phases a live session has, with no warning', () => {
    expect(replies.parseSessionPhaseReply({ phase: 'starting' })).toBe(
      'starting'
    )
    expect(replies.parseSessionPhaseReply({ phase: 'running' })).toBe('running')
    expect(warn).not.toHaveBeenCalled()
  })

  it('answers null for an app with no session, with no warning', () => {
    expect(replies.parseSessionPhaseReply({ phase: null })).toBeNull()
    expect(warn).not.toHaveBeenCalled()
  })

  it.each([
    ['no phase member', {}],
    ['an unknown phase word', { phase: 'stopped' }],
    ['a non-string phase', { phase: 1 }],
    ['a string', 'running'],
    ['undefined', undefined],
    ['null', null],
    ['an array', [{ phase: 'running' }]]
  ])('answers null and warns once on %s', (_label, raw) => {
    expect(replies.parseSessionPhaseReply(raw)).toBeNull()
    expect(warn).toHaveBeenCalledTimes(1)
  })

  it('reads a rejection as null with one warn word, never a path or a reply body', () => {
    expect(
      replies.parseSessionPhaseReply(
        new Error('steambridge_session_phase:bad-args')
      )
    ).toBeNull()
    expect(warn).toHaveBeenCalledTimes(1)
    expect(JSON.stringify(warn.mock.calls[0])).toContain(
      'steambridge_session_phase:bad-args'
    )
    replies.parseSessionPhaseReply(new Error('/Users/someone/secret path'))
    expect(JSON.stringify(warn.mock.calls[1])).not.toContain('/Users')
    expect(JSON.stringify(warn.mock.calls[1])).toContain('unknown')
  })
})

describe('parseLaunchReply (96.2-12)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  it('reads a started launch with its generation and helper word, with no warning', () => {
    expect(
      replies.parseLaunchReply({
        started: true,
        generation: 3,
        helper: 'ready'
      })
    ).toEqual({ started: true, generation: 3, helper: 'ready' })
    expect(
      replies.parseLaunchReply({
        started: true,
        generation: 0,
        helper: 'fallback-identity'
      })
    ).toEqual({ started: true, generation: 0, helper: 'fallback-identity' })
    expect(warn).not.toHaveBeenCalled()
  })

  it('reads a started launch with no helper as helper null, and drops members it does not know', () => {
    expect(
      replies.parseLaunchReply({
        started: true,
        generation: 7,
        extra: '/Users/someone/secret'
      })
    ).toEqual({ started: true, generation: 7, helper: null })
    expect(warn).not.toHaveBeenCalled()
  })

  it('reads a refused launch as { started: false }, with or without its generation, silently', () => {
    expect(replies.parseLaunchReply({ started: false })).toEqual({
      started: false
    })
    expect(replies.parseLaunchReply({ started: false, generation: 4 })).toEqual(
      { started: false }
    )
    expect(warn).not.toHaveBeenCalled()
  })

  it.each([
    ['started with no generation', { started: true }],
    ['a fractional generation', { started: true, generation: 1.5 }],
    ['a negative generation', { started: true, generation: -1 }],
    ['a string generation', { started: true, generation: '3' }],
    ['an unknown helper word', { started: true, generation: 1, helper: 'x' }],
    ['a non-string helper', { started: true, generation: 1, helper: 5 }],
    ['a non-boolean started', { started: 'true', generation: 1 }],
    ['no started member', { generation: 1 }],
    ['null', null],
    ['an array', [{ started: true, generation: 1 }]],
    ['a string', 'started'],
    ['undefined', undefined]
  ])('answers { started: false } and warns once on %s', (_label, raw) => {
    expect(replies.parseLaunchReply(raw)).toEqual({ started: false })
    expect(warn).toHaveBeenCalledTimes(1)
  })

  it('reads a rejection as { started: false } with one warn word, never a path', () => {
    expect(
      replies.parseLaunchReply(new Error('steambridge_launch:bad-args'))
    ).toEqual({ started: false })
    expect(JSON.stringify(warn.mock.calls[0])).toContain(
      'steambridge_launch:bad-args'
    )
    replies.parseLaunchReply(new Error('/Users/someone/secret path'))
    expect(warn).toHaveBeenCalledTimes(2)
    expect(JSON.stringify(warn.mock.calls[1])).not.toContain('/Users')
    expect(JSON.stringify(warn.mock.calls[1])).toContain('unknown')
  })
})

describe('parseSessionStopReply (96.2-12)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  it('answers true only for { stopped: true }, and false for { stopped: false }, silently', () => {
    expect(replies.parseSessionStopReply({ stopped: true })).toBe(true)
    expect(replies.parseSessionStopReply({ stopped: false })).toBe(false)
    expect(warn).not.toHaveBeenCalled()
  })

  it.each([
    ['a non-boolean stopped', { stopped: 1 }],
    ['a string stopped', { stopped: 'true' }],
    ['no stopped member', {}],
    ['null', null],
    ['an array', [{ stopped: true }]],
    ['undefined', undefined]
  ])('answers false and warns once on %s', (_label, raw) => {
    expect(replies.parseSessionStopReply(raw)).toBe(false)
    expect(warn).toHaveBeenCalledTimes(1)
  })

  it('reads a rejection as false with one warn word, never a path', () => {
    expect(
      replies.parseSessionStopReply(
        new Error('steambridge_session_stop:bad-args')
      )
    ).toBe(false)
    expect(JSON.stringify(warn.mock.calls[0])).toContain(
      'steambridge_session_stop:bad-args'
    )
    replies.parseSessionStopReply(new Error('/Users/someone/secret path'))
    expect(JSON.stringify(warn.mock.calls[1])).not.toContain('/Users')
  })
})

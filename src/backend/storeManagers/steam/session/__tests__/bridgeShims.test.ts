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

/** Each shim: how it is called, and the one `[channel, args]` it must send. */
const CASES: ReadonlyArray<{
  name: keyof typeof shims
  call: (rust: RustInvokeDeps) => Promise<unknown>
  channel: string
  args: unknown[]
}> = [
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
    name: 'steambridgeRemoveAllCopies',
    call: (rust) =>
      shims.steambridgeRemoveAllCopies(rust, {
        appName: '200510',
        removal: { knownInstalls: [], selfKey: 'steam:200510' },
        observe: {
          roots: { steamRoot: '/steam', bridgeSteamappsRoot: null },
          bridgeAuthoritative: false
        }
      }),
    channel: 'steambridge_remove_all_copies',
    args: [
      {
        appName: '200510',
        removal: { knownInstalls: [], selfKey: 'steam:200510' },
        observe: {
          roots: { steamRoot: '/steam', bridgeSteamappsRoot: null },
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
    name: 'steambridgeHelperHosting',
    call: (rust) => shims.steambridgeHelperHosting(rust),
    channel: 'steambridge_helper_hosting',
    args: []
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
        mode: 'stop'
      }),
    channel: 'steambridge_bottle_stop',
    args: [
      {
        appId: '206060',
        mode: 'stop'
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
    name: 'steambridgeBridgeBottleSettings',
    call: (rust) => shims.steambridgeBridgeBottleSettings(rust, '219990'),
    channel: 'steambridge_bridge_bottle_settings',
    args: [{ appId: '219990' }]
  },
  {
    name: 'steambridgeDialogDisplayed',
    call: (rust) => shims.steambridgeDialogDisplayed(rust, 'head:ack-1'),
    channel: 'steambridge_dialog_displayed',
    args: [{ ackId: 'head:ack-1' }]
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
  },
  // 97.1-12 (D-15): the DRM warm-up, its own op.
  {
    name: 'steambridgeDrmPrefetch',
    call: (rust) =>
      shims.steambridgeDrmPrefetch(rust, {
        appId: '206060',
        drmWrapper: 'steamstub',
        cegMarkers: ['.bind']
      }),
    channel: 'steambridge_drm_prefetch',
    args: [{ appId: '206060', drmWrapper: 'steamstub', cegMarkers: ['.bind'] }]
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

describe('the bridge reply narrowers (95-01)', () => {
  it('the narrower table covers every exported narrower', () => {
    // 97.3-09: parseLaunchReply, parseOtherSessionReply, parsePlaceShimReply and parseResolveLaunchExeReply are deleted with the
    // TS bridge head that was their only caller.
    expect(Object.keys(replies).sort()).toEqual([
      'parseBottleDiscardReply',
      'parseBottleKilledReply',
      'parseBottleProvisionReply',
      'parseBottleSettleReply',
      'parseBridgeBottleSettingsReply',
      'parseBridgeInstallReply',
      'parseBridgeUninstallReply',
      'parseBridgeUpdateReply',
      'parseBridgeVerifyReply',
      'parseDrmPrefetchReply',
      'parseHelperHostingReply',
      'parseInstallFinishReply',
      'parsePlayHereReply',
      'parseRemoveAllCopiesReply',
      'parseSessionPhaseReply',
      'parseSessionStopReply'
    ])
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

describe('parseRemoveAllCopiesReply (96.3-12)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  const failedClosed = { removed: 0, refused: 0, error: 'sweep failed' }

  it.each([
    ['a clean sweep', { removed: 3, refused: 0 }, { removed: 3, refused: 0 }],
    ['a partial sweep', { removed: 2, refused: 1 }, { removed: 2, refused: 1 }],
    [
      'nothing installed',
      { removed: 0, refused: 0 },
      { removed: 0, refused: 0 }
    ],
    [
      'a refused app name',
      { removed: 0, refused: 0, error: 'invalid appId' },
      { removed: 0, refused: 0, error: 'invalid appId' }
    ],
    [
      'a failed observation with the counts so far',
      { removed: 2, refused: 0, error: 'sweep failed' },
      { removed: 2, refused: 0, error: 'sweep failed' }
    ]
  ])('passes %s with no warning', (_label, raw, expected) => {
    expect(replies.parseRemoveAllCopiesReply(raw)).toEqual(expected)
    expect(warn).not.toHaveBeenCalled()
  })

  it('drops members it does not know', () => {
    expect(
      replies.parseRemoveAllCopiesReply({ removed: 1, refused: 0, extra: 1 })
    ).toEqual({ removed: 1, refused: 0 })
  })

  it.each([
    ['no counts', {}],
    ['a missing refused count', { removed: 1 }],
    ['a missing removed count', { refused: 1 }],
    ['a string count', { removed: '1', refused: 0 }],
    ['a negative count', { removed: -1, refused: 0 }],
    ['a fractional count', { removed: 1.5, refused: 0 }],
    ['an unsafe count', { removed: 2 ** 60, refused: 0 }],
    ['a NaN count', { removed: Number.NaN, refused: 0 }],
    [
      'an error word outside the two',
      { removed: 1, refused: 0, error: 'nope' }
    ],
    ['a non-string error', { removed: 1, refused: 0, error: 7 }],
    ['a null error', { removed: 1, refused: 0, error: null }],
    ['an array', [{ removed: 1, refused: 0 }]],
    ['a bare string', 'swept'],
    ['null', null],
    ['undefined', undefined],
    ['a rejection', new Error('steambridge_uninstall:busy')]
  ])(
    'fails closed to a zero tally with sweep failed and one warning on %s',
    (_label, raw) => {
      expect(replies.parseRemoveAllCopiesReply(raw)).toEqual(failedClosed)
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

describe('the bottle kill and settle narrowers (96.1-08)', () => {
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

describe('parseBridgeBottleSettingsReply (97.3-12)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  const settings = {
    wineVersion: { bin: '/r/wine', name: 'Runner', type: 'crossover' },
    wineCrossoverBottle: 'GameLibSteamBridge-219990'
  }

  it('reads a live and a stock answer, with no warning', () => {
    expect(
      replies.parseBridgeBottleSettingsReply({ live: true, settings })
    ).toEqual({ live: true, settings })
    expect(
      replies.parseBridgeBottleSettingsReply({ live: false, settings })
    ).toEqual({ live: false, settings })
    expect(warn).not.toHaveBeenCalled()
  })

  it.each([
    ['no live member', { settings }],
    ['a string live', { live: 'yes', settings }],
    ['no settings', { live: true }],
    [
      'settings with no wine',
      { live: true, settings: { wineCrossoverBottle: 'b' } }
    ],
    [
      'settings with no bottle',
      { live: true, settings: { wineVersion: { bin: '/w' } } }
    ],
    ['an extra member', { live: true, settings, extra: 1 }],
    ['a string', 'x'],
    ['null', null],
    ['an array', [{ live: true, settings }]]
  ])('answers null and warns once on %s', (_label, raw) => {
    expect(replies.parseBridgeBottleSettingsReply(raw)).toBeNull()
    expect(warn).toHaveBeenCalledTimes(1)
  })

  it('answers null for a rejection and warns with its category word only', () => {
    expect(
      replies.parseBridgeBottleSettingsReply(new Error('steambridge:not-ready'))
    ).toBeNull()
    expect(warn).toHaveBeenCalledTimes(1)
    expect(String(warn.mock.calls[0][0])).toContain('steambridge:not-ready')
    replies.parseBridgeBottleSettingsReply(new Error('/Users/p/secret path'))
    expect(String(warn.mock.calls[1][0])).not.toContain('secret')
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
  ])('answers unknown and warns once on %s', (_label, raw) => {
    expect(replies.parseSessionPhaseReply(raw)).toBe('unknown')
    expect(warn).toHaveBeenCalledTimes(1)
  })

  it('reads a rejection as unknown with one warn word, never a path or a reply body', () => {
    expect(
      replies.parseSessionPhaseReply(
        new Error('steambridge_session_phase:bad-args')
      )
    ).toBe('unknown')
    expect(warn).toHaveBeenCalledTimes(1)
    expect(JSON.stringify(warn.mock.calls[0])).toContain(
      'steambridge_session_phase:bad-args'
    )
    replies.parseSessionPhaseReply(new Error('/Users/someone/secret path'))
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

describe('parseDrmPrefetchReply (97.1-12, D-15)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  it('reads ok and not-applicable with no warning', () => {
    expect(replies.parseDrmPrefetchReply({ status: 'ok' })).toEqual({
      status: 'ok'
    })
    expect(replies.parseDrmPrefetchReply({ status: 'not-applicable' })).toEqual(
      { status: 'not-applicable' }
    )
    expect(warn).not.toHaveBeenCalled()
  })

  it('reads an error with its step and cause, with no warning', () => {
    expect(
      replies.parseDrmPrefetchReply({
        status: 'error',
        step: 'component',
        cause: 'download failed'
      })
    ).toEqual({ status: 'error', step: 'component', cause: 'download failed' })
    expect(warn).not.toHaveBeenCalled()
  })

  it('reads a quit (an error with no step) as a null step', () => {
    expect(
      replies.parseDrmPrefetchReply({ status: 'error', cause: 'aborted' })
    ).toEqual({ status: 'error', step: null, cause: 'aborted' })
  })

  it('drops a step that is not a word, and bounds the cause', () => {
    const read = replies.parseDrmPrefetchReply({
      status: 'error',
      step: '/Users/someone/secret path',
      cause: 'x'.repeat(500)
    })
    expect(read).toEqual({
      status: 'error',
      step: null,
      cause: 'x'.repeat(200)
    })
  })

  it.each([
    ['an unknown status', { status: 'busy' }],
    ['no status member', {}],
    ['a string', 'ok'],
    ['null', null],
    ['undefined', undefined],
    ['an array', [{ status: 'ok' }]]
  ])('fails closed to an error with one warning on %s', (_label, raw) => {
    expect(replies.parseDrmPrefetchReply(raw)).toEqual({
      status: 'error',
      step: null,
      cause: 'bad-reply'
    })
    expect(warn).toHaveBeenCalledTimes(1)
  })

  it('reads a rejection as an error with one warn word, never a path', () => {
    expect(
      replies.parseDrmPrefetchReply(
        new Error('steambridge_drm_prefetch:bad-args')
      )
    ).toEqual({
      status: 'error',
      step: null,
      cause: 'steambridge_drm_prefetch:bad-args'
    })
    expect(JSON.stringify(warn.mock.calls[0])).toContain(
      'steambridge_drm_prefetch:bad-args'
    )
    replies.parseDrmPrefetchReply(new Error('/Users/someone/secret path'))
    expect(JSON.stringify(warn.mock.calls[1])).not.toContain('/Users')
  })
})

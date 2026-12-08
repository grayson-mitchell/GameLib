/**
 * The steambridge shims and narrowers (Phase 95, 95-01): each shim sends exactly one call on its `RUST_STEAMBRIDGE_*`
 * channel with the args its parameters build and returns what Rust answered, unchanged; each narrower fails closed. The
 * schedule test proves the one-call shape; this proves the call itself, and the narrower table.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import * as logger from 'backend/logger'
import * as replies from '../bridgeReplies'
import * as shims from '../bridgeShims'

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
      'parsePlaceShimReply',
      'parseRedistInstallReply',
      'parseResolveLaunchExeReply'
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

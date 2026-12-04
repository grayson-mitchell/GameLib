/* eslint-disable @typescript-eslint/require-await */
/**
 * Quick 261025-rkj: installSteamBridgeSharedRedists -- the bottle runner. wine, the CM download
 * and the known-fixes reader are all mocked; the ledger is real fs under a per-test mkdtemp
 * directory in os.tmpdir(), and steamSupportPath points at a second per-test mkdtemp directory
 * (these two are the only paths this file ever removes).
 */
import { at } from '../../__tests__/fixtures/indexed'
import {
  mkdtempSync,
  readdirSync,
  readFileSync,
  existsSync,
  rmSync,
  writeFileSync,
  mkdirSync
} from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

import type { GameSettings } from 'common/types'
import {
  REDIST_FAILURE_BACKOFF_AFTER,
  REDIST_FAILURE_BACKOFF_MS,
  REDIST_PROCESS_TIMEOUT_MS,
  REDIST_TIMEOUT_BACKOFF_AFTER
} from '../sharedRedistInstall'
import { createTestBridgeRuntime } from 'backend/testUtils/testBridgeRuntime'
import { createFakeBottleGateRust } from 'backend/testUtils/fakeBottleGateRust'
import { yieldUntil } from 'backend/testUtils/yieldUntil'

// One fresh single-flight map and tmp sequence per test (66.4-08).
let installSteamBridgeSharedRedists: ReturnType<
  typeof createTestBridgeRuntime
>['sharedRedist']['installSteamBridgeSharedRedists']
// Rust's ledger gate and backup (D-17), answered from the real ledger file; a test that needs it
// to answer otherwise replaces it (DEPS reads the current one on every call).
let gateRust: ReturnType<typeof createFakeBottleGateRust>
beforeEach(() => {
  gateRust = createFakeBottleGateRust()
  installSteamBridgeSharedRedists =
    createTestBridgeRuntime().sharedRedist.installSteamBridgeSharedRedists
})
import { classifySharedRedist } from '../sharedRedists'
import type { InstallScriptEntry } from '../sharedRedists'
import type { parseSharedRedistReply } from '../../session/installReplies'
import { createSharedRedistLocks } from '../sharedRedistLocks'
import {
  RUST_STEAMINSTALL_CANCEL,
  RUST_STEAMINSTALL_SHARED_REDIST
} from 'common/types/sidecarTransport'
import { readKnownFixProfile } from 'backend/launchrust/knownFixTwins'
import { sendGameStatusUpdate } from 'backend/utils'
import { logWarning } from 'backend/logger'
import { endPerGameBridgeBottleSession } from '../../bridgeBottleLifecycle'
import { bridgeBottleNameFor } from '../../bridgeBottle'
import { getBottleDir } from 'backend/enginewine/twin'
import { BOTTLE_FILE_VERSION } from 'backend/stores/bottleVersionGate'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  LogPrefix: { Steam: 'Steam' }
}))
jest.mock('backend/utils', () => ({ sendGameStatusUpdate: jest.fn() }))
jest.mock('backend/launchrust/knownFixTwins', () => ({
  readKnownFixProfile: jest.fn()
}))
jest.mock('backend/enginewine/twin', () => ({
  ...jest.requireActual<typeof import('backend/enginewine/twin')>(
    'backend/enginewine/twin'
  ),
  getBottleDir: jest.fn()
}))
jest.mock('../../bridgeBottleLifecycle', () => ({
  endPerGameBridgeBottleSession: jest.fn()
}))
jest.mock('../../bridgeBottle', () => ({
  bridgeBottleNameFor: jest.fn()
}))
// IN-05: a per-test mkdtemp dir, assigned in beforeEach before anything reads it.
let mockSupportDir = ''

const mockedRun = jest.fn()
/**
 * 90.1-23: the shared redist download is `steaminstall_shared_redist`. `mockedDownload` scripts what that channel
 * answers (it is handed the call's args); `steaminstall_cancel` is recorded in `cancels`; every other channel is
 * Rust's ledger gate (`gateRust`).
 */
const mockedDownload = jest.fn()
const cancels: unknown[] = []
const DEPS = {
  commandRunner: { runWineCommand: mockedRun },
  spawnAsync: jest.fn(),
  requestRustInvoke: (...a: Parameters<typeof gateRust.requestRustInvoke>) => {
    const [channel, args] = a as unknown as [string, unknown[]]
    if (channel === RUST_STEAMINSTALL_SHARED_REDIST) {
      return mockedDownload(args[0]) as ReturnType<
        typeof gateRust.requestRustInvoke
      >
    }
    if (channel === RUST_STEAMINSTALL_CANCEL) {
      cancels.push(args[0])
      return Promise.resolve(true) as ReturnType<
        typeof gateRust.requestRustInvoke
      >
    }
    return gateRust.requestRustInvoke(...a)
  },
  steamInstallRuntime: {
    get sharedRedistLocks() {
      return mockLocks
    }
  },
  paths: {
    get steamSupportPath() {
      return mockSupportDir
    }
  }
} as unknown as Parameters<
  ReturnType<
    typeof createTestBridgeRuntime
  >['sharedRedist']['installSteamBridgeSharedRedists']
>[0]
/** One fresh lock table per test, as one boot's install runtime holds one. */
let mockLocks = createSharedRedistLocks()
type SharedRedistDownloadResult = ReturnType<typeof parseSharedRedistReply>
type SharedRedistDepot = SharedRedistDownloadResult['depots'][number]
const mockedFixes = readKnownFixProfile as jest.Mock
const mockedStatus = sendGameStatusUpdate as jest.Mock
const mockedWarn = logWarning as jest.Mock
const mockedBottleDir = getBottleDir as jest.Mock
const mockedBridgeName = bridgeBottleNameFor as jest.Mock
const mockedEnd = endPerGameBridgeBottleSession as jest.Mock

const APP = '12345'
const SETTINGS = {
  wineCrossoverBottle: 'GameLibSteamBridge-12345'
} as GameSettings
const ROOT = '/cache/steamapps/common/Steamworks Shared'
const DIR_WIN = 'Z:\\cache\\steamapps\\common\\Steamworks Shared'

const fx = (name: string) =>
  readFileSync(join(__dirname, 'fixtures/sharedRedists', name), 'utf8')

function depot(
  id: string,
  file: string,
  scriptPath: string,
  gid = `gid-${id}`
): SharedRedistDepot {
  const entries = (
    JSON.parse(fx('entries.json')) as Record<string, InstallScriptEntry[]>
  )[file]!
  const { kind, label } = classifySharedRedist(scriptPath, entries)
  return {
    depotId: id,
    gid,
    kind,
    label: label ?? `depot ${id}`,
    installDirHost: ROOT,
    entries
  }
}
const dx = () =>
  depot(
    '228990',
    '228990-directx-jun2010.vdf',
    '_CommonRedist\\DirectX\\Jun2010\\installscript.vdf'
  )
const vc2010 = () =>
  depot(
    '228983',
    '228983-vcredist-2010.vdf',
    '_CommonRedist\\vcredist\\2010\\installscript.vdf'
  )
const net452 = () =>
  depot(
    '229004',
    '229004-dotnet-4.5.2.vdf',
    '_CommonRedist\\DotNet\\4.5.2\\installscript.vdf'
  )

const ok = (
  depots: SharedRedistDepot[],
  extra: Partial<SharedRedistDownloadResult> = {}
): SharedRedistDownloadResult => ({
  status: 'ok',
  depots,
  failed: [],
  skipped: [],
  ...extra
})

let bottleDir: string
const ledgerPath = () => join(bottleDir, 'gamelib-shared-redists.json')
const settledOf = () =>
  existsSync(ledgerPath()) ? ledger().settled : undefined
const ledger = () => JSON.parse(readFileSync(ledgerPath(), 'utf8'))
/** The `<name>.v<from>.<stamp>.bak.json` files Rust's `store_backup_file` left beside the ledger, oldest first. */
const backupsOf = () =>
  readdirSync(bottleDir)
    .filter((f) => f.endsWith('.bak.json'))
    .sort()
    .map((f) => join(bottleDir, f))

/** Default wine: reg query absent, everything else exits 0. */
function defaultWine(
  overrides: (parts: string[]) => unknown = () => undefined
) {
  mockedRun.mockImplementation(
    async ({ commandParts }: { commandParts: string[] }) => {
      const o = overrides(commandParts)
      if (o !== undefined) return o
      if (commandParts[0] === 'reg' && commandParts[1] === 'query')
        return { code: 1, stdout: '', stderr: '' }
      return { code: 0, stdout: '', stderr: '' }
    }
  )
}
const DRIVERS = 'HKEY_CURRENT_USER\\Software\\Wine\\Drivers'
/** Wine Graphics-value argv (query/add/delete against the Drivers key). */
const graphicsCalls = () =>
  mockedRun.mock.calls
    .map(([a]) => a.commandParts as string[])
    .filter((p) => p[2] === DRIVERS)
const isGfx = (p: string[]) => p[2] === DRIVERS
const installerCalls = () =>
  mockedRun.mock.calls
    .map(([a]) => a.commandParts as string[])
    .filter((p) => p[0] !== 'reg')

beforeEach(() => {
  jest.clearAllMocks()
  mockLocks = createSharedRedistLocks()
  cancels.length = 0
  bottleDir = mkdtempSync(join(tmpdir(), 'rkj-redist-bottle-'))
  mockSupportDir = mkdtempSync(join(tmpdir(), 'rkj-redist-support-'))
  mockedBottleDir.mockReturnValue(bottleDir)
  mockedFixes.mockReturnValue(null)
  mockedEnd.mockResolvedValue(true)
  mockedBridgeName.mockImplementation((id: string) =>
    /^\d+$/.test(id) ? `GameLibSteamBridge-${id}` : null
  )
  defaultWine()
})

afterEach(() => {
  jest.useRealTimers()
  jest.restoreAllMocks()
  // Only ever remove the mkdtemp dir created above.
  if (bottleDir.startsWith(tmpdir()))
    rmSync(bottleDir, { recursive: true, force: true })
  if (mockSupportDir.startsWith(tmpdir()))
    rmSync(mockSupportDir, { recursive: true, force: true })
})

/** The 30 s per-test timeout is only the outer bound for the four installer-timeout-shaped tests.
 * Every wait inside them is bounded by elapsed real time through yieldUntil, because Test run
 * 44850161668 at 90ca09d02 showed a turn-counted wait running out before the real fs I/O landed
 * (G-82-2-r2), after Test run 44784193642 and 44791256524 had already shown a loaded shared CI
 * runner stretching past jest's 5 s default. Neither a retry nor a skip is the fix. */
const LOADED_RUNNER_TEST_TIMEOUT_MS = 30_000

/** Real-clock capture, taken at file load before any test installs fake timers. Here doNotFake spares
 * only setImmediate and nextTick, so the slowed-path test needs a real timer to hold the download
 * back. */
const realSetTimeout = setTimeout

/** How long the slowed-path regression test holds the download back, in real time. 500 idle
 * setImmediate turns measured 6.7-9.8 ms on the dev Mac, so 250 ms is about 25 times what the old
 * turn-counted wait allowed. */
const SLOW_PRE_INSTALLER_MS = 250

describe('installSteamBridgeSharedRedists', () => {
  it('installs DirectX: status, argv, reg add mark, ledger and settled', async () => {
    mockedDownload.mockResolvedValue(ok([dx()]))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)

    expect(mockedStatus).toHaveBeenCalledWith(expect.anything(), {
      appName: APP,
      runner: 'steam',
      status: 'redist',
      context: 'DirectX Jun2010'
    })
    expect(installerCalls()).toEqual([
      [`${DIR_WIN}\\_CommonRedist\\DirectX\\Jun2010\\DXSETUP.exe`, '/silent']
    ])
    const installerCall = mockedRun.mock.calls.find(
      ([a]) => a.commandParts[0] !== 'reg'
    )![0]
    expect(installerCall).toMatchObject({
      wait: false,
      protonVerb: 'run',
      skipPrefixCheckIKnowWhatImDoing: true,
      gameSettings: SETTINGS
    })
    const key =
      'HKEY_LOCAL_MACHINE\\Software\\Valve\\Steam\\Apps\\CommonRedist\\DirectX\\Jun2010'
    expect(mockedRun.mock.calls.map(([a]) => a.commandParts)).toEqual([
      ['reg', 'query', key, '/v', 'dxsetup', '/reg:32'],
      ['reg', 'query', DRIVERS, '/v', 'Graphics'],
      [
        'reg',
        'add',
        DRIVERS,
        '/v',
        'Graphics',
        '/t',
        'REG_SZ',
        '/d',
        'null',
        '/f'
      ],
      installerCalls()[0],
      [
        'reg',
        'add',
        key,
        '/v',
        'dxsetup',
        '/t',
        'REG_DWORD',
        '/d',
        '1',
        '/reg:32',
        '/f'
      ],
      ['reg', 'delete', DRIVERS, '/v', 'Graphics', '/f'],
      ['reg', 'query', DRIVERS, '/v', 'Graphics']
    ])
    expect(mockedEnd).toHaveBeenCalledTimes(2)
    expect(mockedEnd).toHaveBeenCalledWith(
      expect.anything(),
      APP,
      SETTINGS.wineCrossoverBottle,
      20_000,
      undefined
    )
    const l = ledger()
    expect(Object.keys(l.done)).toEqual([`${key.toLowerCase()}|dxsetup`])
    expect(l.settled).toMatchObject({
      optIn: [],
      depotIds: ['228990'],
      skipped: []
    })
    expect(mockedDownload).toHaveBeenCalledWith({
      gameAppId: APP,
      optInDepotIds: [],
      cacheSteamappsDir: join(mockSupportDir, 'sharedRedist', 'steamapps')
    })
  })

  it('H2: fallback-engine settings pass the engine wineserver to both session-end calls', async () => {
    mockedDownload.mockResolvedValue(ok([dx()]))
    const fallback = {
      ...SETTINGS,
      wineVersion: {
        type: 'wine',
        bin: '/pins/bin/wine',
        name: 'built-in',
        wineserver: '/pins/bin/wineserver'
      }
    } as unknown as GameSettings
    await installSteamBridgeSharedRedists(DEPS, APP, fallback)
    expect(mockedEnd).toHaveBeenCalledTimes(2)
    for (const call of mockedEnd.mock.calls) {
      expect(call[4]).toEqual({ wineserverBin: '/pins/bin/wineserver' })
    }
  })

  it('H2: CrossOver settings pass no engine hint to either session-end call', async () => {
    mockedDownload.mockResolvedValue(ok([dx()]))
    const cx = {
      ...SETTINGS,
      wineVersion: {
        type: 'crossover',
        bin: '/cx/bin/wine',
        name: 'CrossOver',
        wineserver: '/cx/bin/wineserver'
      }
    } as unknown as GameSettings
    await installSteamBridgeSharedRedists(DEPS, APP, cx)
    expect(mockedEnd).toHaveBeenCalledTimes(2)
    for (const call of mockedEnd.mock.calls) expect(call[4]).toBeUndefined()
  })

  describe('H1: Wine Mono repair before DirectX', () => {
    const engineSettings = (root: string) =>
      ({
        ...SETTINGS,
        wineVersion: {
          type: 'wine',
          bin: join(root, 'bin', 'wine'),
          name: 'built-in',
          wineserver: join(root, 'bin', 'wineserver')
        }
      }) as unknown as GameSettings
    const bundleMono = (root: string) => {
      const dir = join(
        root,
        'share',
        'wine',
        'mono',
        'wine-mono-11.3.0',
        'support'
      )
      mkdirSync(dir, { recursive: true })
      writeFileSync(join(dir, 'winemono-support.msi'), 'x')
      return join(dir, 'winemono-support.msi')
    }
    const msiCalls = () => installerCalls().filter((p) => p[0] === 'msiexec')
    const order = () =>
      mockedRun.mock.calls
        .map(([a]) => a.commandParts as string[])
        .map((p) =>
          p[0] === 'msiexec'
            ? 'msi'
            : at(p, 0).endsWith('DXSETUP.exe')
              ? 'dx'
              : p[0]
        )

    it('H1: registers the bundled Mono msi before DXSETUP when the bottle has none', async () => {
      const root = mkdtempSync(join(tmpdir(), 'h1-engine-'))
      try {
        const msi = bundleMono(root)
        writeFileSync(
          join(bottleDir, 'system.reg'),
          'WINE REGISTRY Version 2\n'
        )
        mockedDownload.mockResolvedValue(ok([dx()]))
        await installSteamBridgeSharedRedists(DEPS, APP, engineSettings(root))
        expect(msiCalls()).toEqual([
          ['msiexec', '/i', `Z:${msi.replace(/\//g, '\\')}`]
        ])
        const o = order()
        expect(o.indexOf('msi')).toBeGreaterThan(-1)
        expect(o.indexOf('msi')).toBeLessThan(o.indexOf('dx'))
      } finally {
        rmSync(root, { recursive: true, force: true })
      }
    })

    it('H1: skips the repair when Mono is already registered', async () => {
      const root = mkdtempSync(join(tmpdir(), 'h1-engine-'))
      try {
        bundleMono(root)
        writeFileSync(
          join(bottleDir, 'system.reg'),
          '"InstallRoot"="C:\\\\windows\\\\mono\\\\wine-mono-11.3.0"\n'
        )
        mockedDownload.mockResolvedValue(ok([dx()]))
        await installSteamBridgeSharedRedists(DEPS, APP, engineSettings(root))
        expect(msiCalls()).toEqual([])
        expect(order()).toContain('dx')
      } finally {
        rmSync(root, { recursive: true, force: true })
      }
    })

    it('H1: no bundled msi logs a warning and still runs DXSETUP', async () => {
      const root = mkdtempSync(join(tmpdir(), 'h1-engine-'))
      try {
        mockedDownload.mockResolvedValue(ok([dx()]))
        await installSteamBridgeSharedRedists(DEPS, APP, engineSettings(root))
        expect(msiCalls()).toEqual([])
        expect(order()).toContain('dx')
        expect(
          mockedWarn.mock.calls.some((c) =>
            String(c[0]).includes('no bundled Wine Mono')
          )
        ).toBe(true)
      } finally {
        rmSync(root, { recursive: true, force: true })
      }
    })

    it('H1: a failing msi does not stop DXSETUP', async () => {
      const root = mkdtempSync(join(tmpdir(), 'h1-engine-'))
      try {
        bundleMono(root)
        defaultWine((p) =>
          p[0] === 'msiexec' ? { code: 1, stdout: '', stderr: '' } : undefined
        )
        mockedDownload.mockResolvedValue(ok([dx()]))
        await installSteamBridgeSharedRedists(DEPS, APP, engineSettings(root))
        expect(order()).toContain('dx')
      } finally {
        rmSync(root, { recursive: true, force: true })
      }
    })

    it('H1: CrossOver bottle unchanged (no Mono check, no msiexec)', async () => {
      const root = mkdtempSync(join(tmpdir(), 'h1-engine-'))
      try {
        bundleMono(root)
        mockedDownload.mockResolvedValue(ok([dx()]))
        const cx = {
          ...SETTINGS,
          wineVersion: {
            type: 'crossover',
            bin: join(root, 'bin', 'wine'),
            name: 'CrossOver',
            wineserver: join(root, 'bin', 'wineserver')
          }
        } as unknown as GameSettings
        await installSteamBridgeSharedRedists(DEPS, APP, cx)
        expect(msiCalls()).toEqual([])
        expect(order()).toContain('dx')
      } finally {
        rmSync(root, { recursive: true, force: true })
      }
    })

    it('H1: a non-DirectX entry never triggers the repair', async () => {
      const root = mkdtempSync(join(tmpdir(), 'h1-engine-'))
      try {
        bundleMono(root)
        mockedDownload.mockResolvedValue(ok([vc2010()]))
        await installSteamBridgeSharedRedists(DEPS, APP, engineSettings(root))
        expect(msiCalls()).toEqual([])
      } finally {
        rmSync(root, { recursive: true, force: true })
      }
    })
  })

  it('skips the installer when the registry already holds the mark', async () => {
    mockedDownload.mockResolvedValue(ok([dx()]))
    defaultWine((p) =>
      p[1] === 'query'
        ? { code: 0, stdout: '    dxsetup    REG_DWORD    0x1\r\n', stderr: '' }
        : undefined
    )
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(installerCalls()).toEqual([])
    expect(mockedStatus).not.toHaveBeenCalled()
    expect(Object.keys(ledger().done)).toHaveLength(1)
    expect(ledger().settled).toBeDefined()
  })

  it('writes the ledger atomically, leaving no temp file behind (IN-04)', async () => {
    mockedDownload.mockResolvedValue(ok([dx(), vc2010()]))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(ledger().settled).toBeDefined()
    expect(readdirSync(bottleDir)).toEqual(['gamelib-shared-redists.json'])
  })

  it('settled ledger with equal opt-in makes no download and no wine call', async () => {
    mockedDownload.mockResolvedValue(ok([dx()]))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    jest.clearAllMocks()
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(mockedDownload).not.toHaveBeenCalled()
    expect(mockedRun).not.toHaveBeenCalled()
  })

  it('re-evaluates a skipped depot once the profile opts into it', async () => {
    mockedDownload.mockResolvedValue(ok([dx()], { skipped: ['229004'] }))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(ledger().settled.skipped).toEqual(['229004'])

    jest.clearAllMocks()
    defaultWine()
    mockedFixes.mockReturnValue({ steamSharedRedists: ['229004'] })
    mockedDownload.mockResolvedValue(ok([dx(), net452()]))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(mockedDownload).toHaveBeenCalledWith(
      expect.objectContaining({ gameAppId: APP, optInDepotIds: ['229004'] })
    )
    // DirectX is already in the ledger; only the real .NET entry runs (noop is XP-only).
    expect(installerCalls()).toEqual([
      [
        'cmd',
        '/c',
        `${DIR_WIN}\\_CommonRedist\\DotNet\\4.5.2\\Microsoft .NET Framework 4.5.2.cmd`
      ]
    ])
    expect(ledger().settled.optIn).toEqual(['229004'])
  })

  it('does not settle when the client is offline, and retries next call', async () => {
    mockedDownload.mockResolvedValue({
      status: 'offline',
      depots: [],
      failed: [],
      skipped: []
    })
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(mockedRun).not.toHaveBeenCalled()
    expect(existsSync(ledgerPath())).toBe(false)
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(mockedDownload).toHaveBeenCalledTimes(2)
  })

  it('does not settle when a declared depot failed (key fetch), and retries', async () => {
    mockedDownload.mockResolvedValue(ok([], { failed: ['228990'] }))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(settledOf()).toBeUndefined()
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(mockedDownload).toHaveBeenCalledTimes(2)
  })

  it('records the depots that installed but does not settle when another failed', async () => {
    mockedDownload.mockResolvedValue(ok([dx()], { failed: ['228983'] }))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(Object.keys(ledger().done)).toHaveLength(1)
    expect(ledger().settled).toBeUndefined()
  })

  it('settles with a policy skip recorded', async () => {
    mockedDownload.mockResolvedValue(ok([dx()], { skipped: ['229004'] }))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(ledger().settled).toMatchObject({ skipped: ['229004'], optIn: [] })
  })

  it("settles for status 'none' so later launches cost nothing", async () => {
    mockedDownload.mockResolvedValue({
      status: 'none',
      depots: [],
      failed: [],
      skipped: []
    })
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(ledger().settled).toBeDefined()
    jest.clearAllMocks()
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(mockedDownload).not.toHaveBeenCalled()
  })

  it('resolves void with a warning when the download rejects', async () => {
    mockedDownload.mockRejectedValue(new Error('CM down'))
    await expect(
      installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    ).resolves.toBeUndefined()
    expect(mockedWarn).toHaveBeenCalled()
    expect(existsSync(ledgerPath())).toBe(false)
  })

  it('treats an unreadable ledger as empty with a warning and still runs', async () => {
    writeFileSync(ledgerPath(), '{nope')
    mockedDownload.mockResolvedValue(ok([dx()]))
    await expect(
      installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    ).resolves.toBeUndefined()
    expect(mockedWarn).toHaveBeenCalled()
    expect(installerCalls()).toHaveLength(1)
    const backups = backupsOf()
    expect(backups).toHaveLength(1)
    expect(at(backups, 0)).toMatch(/gamelib-shared-redists\.v0\..*\.bak\.json$/)
    expect(readFileSync(at(backups, 0), 'utf8')).toBe('{nope')
  })

  it('resolves void when runWineCommand throws, without settling', async () => {
    mockedDownload.mockResolvedValue(ok([dx()]))
    mockedRun.mockRejectedValue(new Error('wine exploded'))
    await expect(
      installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    ).resolves.toBeUndefined()
    expect(mockedWarn).toHaveBeenCalled()
    expect(settledOf()).toBeUndefined()
  })

  it('runs x86 and x64 vcredist 2010, counts 3010 as done', async () => {
    mockedDownload.mockResolvedValue(ok([vc2010()]))
    defaultWine((p) =>
      at(p, 0).endsWith('vcredist_x86.exe')
        ? { code: 3010, stdout: '', stderr: '' }
        : undefined
    )
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(installerCalls().map((p) => at(p, 0).split('\\').pop())).toEqual([
      'vcredist_x86.exe',
      'vcredist_x64.exe'
    ])
    expect(ledger().settled).toBeDefined()
  })

  it('does not mark a non-success exit, does not settle, and still runs the next entry', async () => {
    mockedDownload.mockResolvedValue(ok([vc2010()]))
    defaultWine((p) =>
      at(p, 0).endsWith('vcredist_x86.exe')
        ? { code: 1, stdout: '', stderr: '' }
        : undefined
    )
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(installerCalls()).toHaveLength(2)
    expect(Object.keys(ledger().done)).toEqual([
      'hkey_local_machine\\software\\valve\\steam\\apps\\commonredist\\vcredist\\2010|x64'
    ])
    expect(ledger().settled).toBeUndefined()
    expect(mockedWarn).toHaveBeenCalled()
    // No reg add for the failed x86 entry.
    expect(
      mockedRun.mock.calls.filter(
        ([a]) => a.commandParts[1] === 'add' && !isGfx(a.commandParts)
      )
    ).toHaveLength(1)
  })

  it('skips entries whose Requirement_OS does not apply', async () => {
    mockedDownload.mockResolvedValue(ok([net452()]))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(installerCalls()).toHaveLength(1)
    expect(at(at(installerCalls(), 0), 2)).toContain(
      'Microsoft .NET Framework 4.5.2.cmd'
    )
  })

  describe('bounded retry (WR-04)', () => {
    const DX_KEY =
      'hkey_local_machine\\software\\valve\\steam\\apps\\commonredist\\directx\\jun2010|dxsetup'
    const failDx = () =>
      defaultWine((p) =>
        at(p, 0).endsWith('DXSETUP.exe')
          ? { code: 1, stdout: '', stderr: '' }
          : undefined
      )
    const dxInstallerCalls = () =>
      installerCalls().filter((p) => at(p, 0).endsWith('DXSETUP.exe'))

    let now: jest.SpyInstance<number, []> | undefined
    afterEach(() => {
      now?.mockRestore()
      now = undefined
    })

    it('counts consecutive failures per GID, backs off after the threshold, and retries once the window passes', async () => {
      const t0 = Date.parse('2026-10-25T00:00:00.000Z')
      now = jest.spyOn(Date, 'now').mockReturnValue(t0)
      mockedDownload.mockResolvedValue(ok([dx()]))
      failDx()
      for (let i = 1; i <= REDIST_FAILURE_BACKOFF_AFTER; i++) {
        await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        expect(ledger().failures[DX_KEY]).toMatchObject({
          gid: 'gid-228990',
          count: i
        })
      }
      expect(dxInstallerCalls()).toHaveLength(REDIST_FAILURE_BACKOFF_AFTER)

      // Backed off: no reg query, no installer, a log line, still not settled or done.
      mockedRun.mockClear()
      mockedWarn.mockClear()
      now.mockReturnValue(t0 + REDIST_FAILURE_BACKOFF_MS - 1)
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      expect(mockedRun).not.toHaveBeenCalled()
      expect(mockedWarn).toHaveBeenCalledWith(
        expect.stringContaining('times in a row'),
        'Steam'
      )
      expect(ledger().done).toEqual({})
      expect(ledger().settled).toBeUndefined()

      // Window over: one more attempt, which succeeds and clears the markers.
      now.mockReturnValue(t0 + REDIST_FAILURE_BACKOFF_MS + 1)
      defaultWine()
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      expect(dxInstallerCalls()).toHaveLength(1)
      expect(ledger().failures).toEqual({})
      expect(ledger().done[DX_KEY]).toBe('gid-228990')
      expect(ledger().settled).toBeDefined()
    })

    it('backs off sooner when the last failure was a timeout (reads timedOut)', async () => {
      const at = new Date(Date.now()).toISOString()
      writeFileSync(
        ledgerPath(),
        JSON.stringify({
          version: 1,
          done: {},
          timedOut: { [DX_KEY]: at },
          failures: {
            [DX_KEY]: {
              gid: 'gid-228990',
              count: REDIST_TIMEOUT_BACKOFF_AFTER,
              at
            }
          }
        })
      )
      mockedDownload.mockResolvedValue(ok([dx()]))
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      expect(dxInstallerCalls()).toHaveLength(0)
      expect(ledger().settled).toBeUndefined()
    })

    it('does not back off below the threshold, or for a count from another GID', async () => {
      const at = new Date(Date.now()).toISOString()
      for (const failures of [
        { gid: 'gid-228990', count: REDIST_FAILURE_BACKOFF_AFTER - 1, at },
        { gid: 'gid-old', count: 99, at }
      ]) {
        writeFileSync(
          ledgerPath(),
          JSON.stringify({
            version: 1,
            done: {},
            timedOut: {},
            failures: { [DX_KEY]: failures }
          })
        )
        mockedRun.mockClear()
        mockedDownload.mockResolvedValue(ok([dx()]))
        await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        expect(dxInstallerCalls()).toHaveLength(1)
      }
    })

    it('counts a throw as a failure', async () => {
      mockedDownload.mockResolvedValue(ok([dx()]))
      mockedRun.mockRejectedValue(new Error('wine exploded'))
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      expect(ledger().failures[DX_KEY].count).toBe(1)
      expect(ledger().done).toEqual({})
    })

    it('records a containment rejection per GID, runs none of its processes, and settles without marking it done', async () => {
      const unsafe: SharedRedistDepot = {
        depotId: '229999',
        gid: 'gid-229999',
        kind: 'other',
        label: 'Evil 1.0',
        installDirHost: ROOT,
        entries: [
          {
            name: 'evil',
            hasRunKey:
              'HKEY_LOCAL_MACHINE\\Software\\Valve\\Steam\\Apps\\CommonRedist\\Evil\\1.0',
            minimumHasRunValue: 1,
            requirementOs: null,
            processes: [
              {
                process: '%INSTALLDIR%\\_CommonRedist\\Evil\\1.0\\ok.exe'
              },
              {
                process:
                  '%INSTALLDIR%\\_CommonRedist\\Evil\\1.0\\a & evil.exe & b.cmd'
              }
            ]
          }
        ]
      }
      mockedDownload.mockResolvedValue(ok([unsafe]))
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      expect(installerCalls()).toEqual([])
      const key =
        'hkey_local_machine\\software\\valve\\steam\\apps\\commonredist\\evil\\1.0|evil'
      expect(ledger().rejected).toEqual({ [key]: 'gid-229999' })
      expect(ledger().done).toEqual({})
      expect(ledger().settled).toMatchObject({ rejected: [key] })

      // Same GID on a re-evaluation (opt-in changed): skipped without a warning.
      mockedFixes.mockReturnValue({ steamSharedRedists: ['229999'] })
      mockedWarn.mockClear()
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      expect(installerCalls()).toEqual([])
      expect(mockedWarn).not.toHaveBeenCalledWith(
        expect.stringContaining('unsafe'),
        'Steam'
      )
    })
  })

  it('runs same-named entries without a HasRunKey in two depots (IN-02)', async () => {
    const noKey = (id: string, family: string): SharedRedistDepot => ({
      depotId: id,
      gid: `gid-${id}`,
      kind: 'other',
      label: `${family} 1.0`,
      installDirHost: ROOT,
      entries: [
        {
          name: 'install',
          minimumHasRunValue: 1,
          requirementOs: null,
          processes: [
            {
              process: `%INSTALLDIR%\\_CommonRedist\\${family}\\1.0\\setup.exe`
            }
          ]
        }
      ]
    })
    mockedDownload.mockResolvedValue(
      ok([noKey('229100', 'A'), noKey('229101', 'B')])
    )
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(installerCalls()).toHaveLength(2)
    expect(Object.keys(ledger().done).sort()).toEqual([
      '|229100|install',
      '|229101|install'
    ])
  })

  describe('HasRunKey mark failure (IN-01)', () => {
    const DX_KEY =
      'hkey_local_machine\\software\\valve\\steam\\apps\\commonredist\\directx\\jun2010|dxsetup'
    const regAdds = () =>
      mockedRun.mock.calls.filter(
        ([a]) => a.commandParts[1] === 'add' && !isGfx(a.commandParts)
      )

    it.each([
      ['a non-zero exit', () => ({ code: 1, stdout: '', stderr: '' })],
      [
        'a throw',
        () => {
          throw new Error('reg exploded')
        }
      ]
    ])(
      'keeps the entry done but does not settle on %s, then retries only the mark',
      async (_what, failAdd) => {
        mockedDownload.mockResolvedValue(ok([dx()]))
        defaultWine((p) => (p[1] === 'add' ? failAdd() : undefined))
        await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        expect(ledger().done[DX_KEY]).toBe('gid-228990')
        expect(ledger().markPending).toEqual({ [DX_KEY]: 'gid-228990' })
        expect(ledger().settled).toBeUndefined()

        // Next launch: no installer, the mark is retried and now succeeds, then it settles.
        mockedRun.mockClear()
        defaultWine()
        await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        expect(installerCalls()).toEqual([])
        expect(regAdds()).toHaveLength(1)
        expect(ledger().markPending).toEqual({})
        expect(ledger().settled).toBeDefined()
      }
    )
  })

  describe('cancellation (WR-06)', () => {
    it('an abort during the download sends steaminstall_cancel for the app (90.1-23)', async () => {
      const ctl = new AbortController()
      let finish: (v: unknown) => void = () => undefined
      mockedDownload.mockImplementation(
        () =>
          new Promise((res) => {
            finish = res
          })
      )
      const p = installSteamBridgeSharedRedists(DEPS, APP, SETTINGS, ctl.signal)
      await yieldUntil(() => mockedDownload.mock.calls.length > 0)
      ctl.abort()
      expect(cancels).toEqual([{ appId: APP }])
      finish({ status: 'offline', depots: [], failed: [], skipped: [] })
      await p
      expect(mockedRun).not.toHaveBeenCalled()
    })

    it('an already-aborted signal downloads nothing and settles nothing', async () => {
      const ctl = new AbortController()
      ctl.abort()
      mockedDownload.mockResolvedValue(ok([dx()]))
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS, ctl.signal)
      expect(mockedDownload).not.toHaveBeenCalled()
      expect(mockedRun).not.toHaveBeenCalled()
      expect(settledOf()).toBeUndefined()
    })

    it('holds the shared-redist index lock around the download (D-09)', async () => {
      let release: () => void = () => undefined
      const held = mockLocks.withSharedRedistLock(
        `index:${join(mockSupportDir, 'sharedRedist', 'steamapps')}`,
        () =>
          new Promise<void>((res) => {
            release = res
          })
      )
      mockedDownload.mockResolvedValue(ok([]))
      const p = installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      await new Promise((r) => setImmediate(r))
      expect(mockedDownload).not.toHaveBeenCalled()
      release()
      await held
      await p
      expect(mockedDownload).toHaveBeenCalledTimes(1)
    })

    it('a malformed download reply is offline: nothing runs or settles', async () => {
      mockedDownload.mockResolvedValue({ status: 'ok', depots: [{ id: 1 }] })
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      expect(mockedRun).not.toHaveBeenCalled()
      expect(existsSync(ledgerPath())).toBe(false)
    })

    it('stops before the next entry once aborted, and does not settle', async () => {
      const ctl = new AbortController()
      mockedDownload.mockResolvedValue(ok([vc2010(), dx()]))
      defaultWine((p) => {
        if (at(p, 0).endsWith('vcredist_x86.exe')) ctl.abort()
        return undefined
      })
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS, ctl.signal)
      expect(installerCalls().map((p) => at(p, 0).split('\\').pop())).toEqual([
        'vcredist_x86.exe'
      ])
      expect(Object.keys(ledger().done)).toHaveLength(1)
      expect(ledger().settled).toBeUndefined()
    })
  })

  describe('installer timeout', () => {
    it(
      'records timedOut, stops all further entries and statuses, and does not settle',
      async () => {
        jest.useFakeTimers({ doNotFake: ['setImmediate', 'nextTick'] })
        mockedDownload.mockResolvedValue(ok([vc2010(), dx()]))
        mockedRun.mockImplementation(
          ({ commandParts }: { commandParts: string[] }) => {
            if (commandParts[0] === 'reg')
              return Promise.resolve({ code: 1, stdout: '', stderr: '' })
            return new Promise(() => undefined) // installer never settles
          }
        )

        const p = installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        await yieldUntil(() => installerCalls().length > 0)
        expect(installerCalls()).toHaveLength(1)
        await jest.advanceTimersByTimeAsync(REDIST_PROCESS_TIMEOUT_MS)
        await p

        // x86 timed out: no x64 entry, no DirectX, one redist status only.
        expect(installerCalls()).toHaveLength(1)
        expect(mockedStatus).toHaveBeenCalledTimes(1)
        const l = ledger()
        expect(l.done).toEqual({})
        expect(Object.keys(l.timedOut)).toHaveLength(1)
        expect(
          new Date(Object.values(l.timedOut)[0] as string).getTime()
        ).not.toBeNaN()
        expect(l.settled).toBeUndefined()
        expect(mockedWarn).toHaveBeenCalledWith(
          expect.stringContaining('timed out'),
          'Steam'
        )
        expect(jest.getTimerCount()).toBe(0)
      },
      LOADED_RUNNER_TEST_TIMEOUT_MS
    )

    it(
      'waits for the first installer call by real time when the pre-installer phase is slow',
      async () => {
        jest.useFakeTimers({ doNotFake: ['setImmediate', 'nextTick'] })
        mockedDownload.mockImplementation(
          () =>
            new Promise((resolve) =>
              realSetTimeout(
                () => resolve(ok([vc2010()])),
                SLOW_PRE_INSTALLER_MS
              )
            )
        )
        mockedRun.mockImplementation(
          ({ commandParts }: { commandParts: string[] }) => {
            if (commandParts[0] === 'reg')
              return Promise.resolve({ code: 1, stdout: '', stderr: '' })
            return new Promise(() => undefined) // installer never settles
          }
        )

        const p = installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        await yieldUntil(() => installerCalls().length > 0)
        expect(installerCalls()).toHaveLength(1)
        await jest.advanceTimersByTimeAsync(REDIST_PROCESS_TIMEOUT_MS)
        await p

        expect(Object.keys(ledger().timedOut)).toHaveLength(1)
        expect(ledger().settled).toBeUndefined()
        expect(jest.getTimerCount()).toBe(0)
      },
      LOADED_RUNNER_TEST_TIMEOUT_MS
    )

    it('clears the timedOut marker on a later successful run', async () => {
      const key =
        'hkey_local_machine\\software\\valve\\steam\\apps\\commonredist\\directx\\jun2010|dxsetup'
      writeFileSync(
        ledgerPath(),
        JSON.stringify({
          version: 1,
          done: {},
          timedOut: { [key]: '2026-10-25T00:00:00.000Z' }
        })
      )
      mockedDownload.mockResolvedValue(ok([dx()]))
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      const l = ledger()
      expect(l.timedOut).toEqual({})
      expect(l.done[key]).toBe('gid-228990')
    })
  })

  describe('null display window (261027-nd3)', () => {
    /** Wine fake that tracks the Graphics value; query reports it as wine reg does. */
    function gfxWine(
      initial: string | null,
      hooks: (p: string[]) => unknown = () => undefined
    ) {
      let value = initial
      mockedRun.mockImplementation(
        async ({ commandParts: p }: { commandParts: string[] }) => {
          const h = hooks(p)
          if (h !== undefined) return h
          if (isGfx(p)) {
            if (p[1] === 'add') value = at(p, 8)
            if (p[1] === 'delete') value = null
            if (p[1] === 'query')
              return value === null
                ? { code: 1, stdout: '', stderr: '' }
                : {
                    code: 0,
                    stdout: `${DRIVERS}\r\n    Graphics    REG_SZ    ${value}\r\n`,
                    stderr: ''
                  }
            return { code: 0, stdout: '', stderr: '' }
          }
          if (p[0] === 'reg' && p[1] === 'query')
            return { code: 1, stdout: '', stderr: '' }
          return { code: 0, stdout: '', stderr: '' }
        }
      )
      return () => value
    }
    const mutations = () => graphicsCalls().filter((p) => p[1] !== 'query')
    const order = (fn: jest.Mock, i: number) =>
      at(fn.mock.invocationCallOrder, i)

    it('orders session ends around the installer', async () => {
      mockedDownload.mockResolvedValue(ok([dx()]))
      gfxWine(null)
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      const calls = mockedRun.mock.calls.map(
        ([a]) => a.commandParts as string[]
      )
      const findIdx = (pred: (p: string[]) => boolean) => calls.findIndex(pred)
      const addIdx = findIdx((p) => isGfx(p) && p[1] === 'add')
      const instIdx = findIdx((p) => p[0] !== 'reg')
      const delIdx = findIdx((p) => isGfx(p) && p[1] === 'delete')
      const o = mockedRun.mock.invocationCallOrder
      expect(mockedEnd).toHaveBeenCalledTimes(2)
      expect(order(mockedEnd, 0)).toBeGreaterThan(at(o, addIdx))
      expect(order(mockedEnd, 0)).toBeLessThan(at(o, instIdx))
      expect(order(mockedEnd, 1)).toBeGreaterThan(at(o, delIdx + 1))
      expect(ledger().displayDriver).toBeUndefined()
      expect(ledger().settled).toBeDefined()
    })

    it('switches once for two entries', async () => {
      mockedDownload.mockResolvedValue(ok([vc2010()]))
      gfxWine(null)
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      expect(installerCalls()).toHaveLength(2)
      expect(mutations().map((p) => p[1])).toEqual(['add', 'delete'])
    })

    it('restores a pre-existing value with reg add', async () => {
      mockedDownload.mockResolvedValue(ok([dx()]))
      const get = gfxWine('mac')
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      expect(mutations().map((p) => [p[1], p[8]])).toEqual([
        ['add', 'null'],
        ['add', 'mac']
      ])
      expect(get()).toBe('mac')
      expect(ledger().displayDriver).toBeUndefined()
    })

    it.each([
      [
        'non-success exit',
        (p: string[]) =>
          at(p, 0).endsWith('DXSETUP.exe')
            ? { code: 5, stdout: '', stderr: '' }
            : undefined
      ],
      [
        'throw',
        (p: string[]) => {
          if (at(p, 0).endsWith('DXSETUP.exe')) throw new Error('boom')
          return undefined
        }
      ]
    ])('restores after an installer %s', async (_n, hook) => {
      mockedDownload.mockResolvedValue(ok([dx()]))
      const get = gfxWine('mac', hook)
      await expect(
        installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      ).resolves.toBeUndefined()
      expect(get()).toBe('mac')
      expect(mutations().pop()).toEqual(expect.arrayContaining(['add', 'mac']))
      expect(mockedEnd).toHaveBeenCalledTimes(2)
      expect(ledger().displayDriver).toBeUndefined()
    })

    it('restores after an abort between entries', async () => {
      const ctl = new AbortController()
      mockedDownload.mockResolvedValue(ok([vc2010(), dx()]))
      const get = gfxWine(null, (p) => {
        if (at(p, 0).endsWith('vcredist_x86.exe')) ctl.abort()
        return undefined
      })
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS, ctl.signal)
      expect(get()).toBeNull()
      expect(mutations().map((p) => p[1])).toEqual(['add', 'delete'])
      expect(mockedEnd).toHaveBeenCalledTimes(2)
    })

    it(
      'restores after an installer timeout',
      async () => {
        jest.useFakeTimers({ doNotFake: ['setImmediate', 'nextTick'] })
        mockedDownload.mockResolvedValue(ok([vc2010()]))
        const get = gfxWine(null, (p) =>
          p[0] !== 'reg' ? new Promise(() => undefined) : undefined
        )
        const pr = installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        await yieldUntil(() => installerCalls().length > 0)
        expect(installerCalls()).toHaveLength(1)
        await jest.advanceTimersByTimeAsync(REDIST_PROCESS_TIMEOUT_MS)
        await pr
        expect(get()).toBeNull()
        expect(mutations().map((p) => p[1])).toEqual(['add', 'delete'])
        expect(mockedEnd).toHaveBeenCalledTimes(2)
        expect(ledger().displayDriver).toBeUndefined()
      },
      LOADED_RUNNER_TEST_TIMEOUT_MS
    )

    describe('no switch', () => {
      const none = () => {
        expect(graphicsCalls()).toEqual([])
        expect(mockedEnd).not.toHaveBeenCalled()
      }
      it('settled fast path', async () => {
        mockedDownload.mockResolvedValue(ok([]))
        await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        jest.clearAllMocks()
        await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        none()
      })
      it('offline', async () => {
        mockedDownload.mockResolvedValue({
          status: 'offline',
          depots: [],
          failed: [],
          skipped: []
        })
        await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        none()
      })
      it('every entry already marked', async () => {
        mockedDownload.mockResolvedValue(ok([dx()]))
        defaultWine((p) =>
          p[1] === 'query'
            ? {
                code: 0,
                stdout: '    dxsetup    REG_DWORD    0x1\r\n',
                stderr: ''
              }
            : undefined
        )
        await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        none()
      })
      it('rejected-only run', async () => {
        const d = dx()
        mockedDownload.mockResolvedValue(ok([d]))
        writeFileSync(
          ledgerPath(),
          JSON.stringify({
            version: 1,
            done: {},
            timedOut: {},
            rejected: {
              'hkey_local_machine\\software\\valve\\steam\\apps\\commonredist\\directx\\jun2010|dxsetup':
                d.gid
            }
          })
        )
        await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        none()
      })
      it('backed-off-only run', async () => {
        const d = dx()
        const k =
          'hkey_local_machine\\software\\valve\\steam\\apps\\commonredist\\directx\\jun2010|dxsetup'
        mockedDownload.mockResolvedValue(ok([d]))
        writeFileSync(
          ledgerPath(),
          JSON.stringify({
            version: 1,
            done: {},
            timedOut: {},
            failures: {
              [k]: {
                gid: d.gid,
                count: REDIST_FAILURE_BACKOFF_AFTER,
                at: new Date().toISOString()
              }
            }
          })
        )
        await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        none()
      })
      it('shared bottle', async () => {
        mockedDownload.mockResolvedValue(ok([dx()]))
        await installSteamBridgeSharedRedists(DEPS, APP, {
          wineCrossoverBottle: 'GameLibSteamBridge'
        } as GameSettings)
        expect(installerCalls()).toHaveLength(1)
        none()
      })
      it('Graphics query exits 0 with unparseable stdout', async () => {
        mockedDownload.mockResolvedValue(ok([dx()]))
        defaultWine((p) =>
          isGfx(p) && p[1] === 'query'
            ? { code: 0, stdout: 'garbage', stderr: '' }
            : undefined
        )
        await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
        expect(mutations()).toEqual([])
        expect(mockedEnd).not.toHaveBeenCalled()
        expect(installerCalls()).toHaveLength(1)
      })
      it(
        'Graphics query times out',
        async () => {
          jest.useFakeTimers({ doNotFake: ['setImmediate', 'nextTick'] })
          mockedDownload.mockResolvedValue(ok([dx()]))
          defaultWine((p) =>
            isGfx(p) && p[1] === 'query'
              ? new Promise(() => undefined)
              : undefined
          )
          const pr = installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
          await yieldUntil(() => graphicsCalls().length > 0)
          expect(graphicsCalls()).toHaveLength(1)
          await jest.advanceTimersByTimeAsync(15_000)
          await pr
          expect(mutations()).toEqual([])
          expect(mockedEnd).not.toHaveBeenCalled()
          expect(installerCalls()).toHaveLength(1)
        },
        LOADED_RUNNER_TEST_TIMEOUT_MS
      )
    })

    it('add-null failure: warns, restores, installers still run', async () => {
      mockedDownload.mockResolvedValue(ok([dx()]))
      const get = gfxWine(null, (p) =>
        isGfx(p) && p[1] === 'add' && p[8] === 'null'
          ? { code: 1, stdout: '', stderr: '' }
          : undefined
      )
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      expect(installerCalls()).toHaveLength(1)
      expect(get()).toBeNull()
      expect(Object.keys(ledger().done)).toHaveLength(1)
      expect(ledger().displayDriver).toBeUndefined()
      expect(mockedWarn).toHaveBeenCalledWith(
        expect.stringContaining('null display driver'),
        'Steam'
      )
    })

    it('first session end false: restores immediately and continues', async () => {
      mockedDownload.mockResolvedValue(ok([dx()]))
      mockedEnd.mockResolvedValueOnce(false)
      gfxWine(null)
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      expect(mutations().map((p) => p[1])).toEqual(['add', 'delete'])
      expect(installerCalls()).toHaveLength(1)
      expect(mockedEnd).toHaveBeenCalledTimes(2)
      expect(Object.keys(ledger().done)).toHaveLength(1)
    })

    it('restore failure: two attempts, loud warning, marker kept, next launch recovers', async () => {
      mockedDownload.mockResolvedValue(ok([dx()]))
      // The value stays "null" whatever the restore does.
      defaultWine((p) => {
        if (!isGfx(p)) return undefined
        if (p[1] === 'query')
          return {
            code: 0,
            stdout: `${DRIVERS}\r\n    Graphics    REG_SZ    ${mockedRun.mock.calls.some(([a]) => a.commandParts[8] === 'null') ? 'null' : 'x'}\r\n`,
            stderr: ''
          }
        return { code: 0, stdout: '', stderr: '' }
      })
      // prior must be absent for the scenario: first query says code 1.
      let first = true
      const base = mockedRun.getMockImplementation()!
      mockedRun.mockImplementation(async (a: { commandParts: string[] }) => {
        if (isGfx(a.commandParts) && a.commandParts[1] === 'query' && first) {
          first = false
          return { code: 1, stdout: '', stderr: '' }
        }
        return base(a)
      })
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      expect(mutations().filter((p) => p[1] === 'delete')).toHaveLength(2)
      expect(mockedWarn).toHaveBeenCalledWith(
        expect.stringMatching(/may start with no display/),
        'Steam'
      )
      expect(ledger().displayDriver).toMatchObject({ prior: null })

      // Next launch: settled ledger plus marker restores first, no download.
      jest.clearAllMocks()
      mockedEnd.mockResolvedValue(true)
      gfxWine(null)
      await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
      expect(mockedDownload).not.toHaveBeenCalled()
      expect(mutations().map((p) => p[1])).toEqual(['delete'])
      expect(mockedEnd).toHaveBeenCalledTimes(1)
      expect(ledger().displayDriver).toBeUndefined()
    })
  })
})

describe('ledger versioning (quick 261109-uv4)', () => {
  const DX_KEY =
    'hkey_local_machine\\software\\valve\\steam\\apps\\commonredist\\directx\\jun2010|dxsetup'
  const pendingRestore = (version: number) =>
    JSON.stringify({
      version,
      done: { [DX_KEY]: 'gid-228990' },
      timedOut: {},
      failures: {},
      rejected: {},
      markPending: {},
      displayDriver: { prior: 'mac', at: '2026-01-01T00:00:00.000Z' }
    })
  /** Wine fake whose Graphics value starts as "null" (an interrupted null window). */
  function nullGfxWine() {
    let value: string | null = 'null'
    mockedRun.mockImplementation(
      async ({ commandParts: p }: { commandParts: string[] }) => {
        if (isGfx(p)) {
          if (p[1] === 'add') value = at(p, 8)
          if (p[1] === 'delete') value = null
          if (p[1] === 'query')
            return value === null
              ? { code: 1, stdout: '', stderr: '' }
              : {
                  code: 0,
                  stdout: `${DRIVERS}\r\n    Graphics    REG_SZ    ${value}\r\n`,
                  stderr: ''
                }
        }
        if (p[0] === 'reg' && p[1] === 'query')
          return { code: 1, stdout: '', stderr: '' }
        return { code: 0, stdout: '', stderr: '' }
      }
    )
  }
  const restoredToMac = () =>
    graphicsCalls().some((p) => p[1] === 'add' && p[8] === 'mac')

  it('restores a legacy v1 pending displayDriver and keeps a single top-level stamp', async () => {
    writeFileSync(ledgerPath(), pendingRestore(1))
    mockedDownload.mockResolvedValue(ok([dx()]))
    nullGfxWine()
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(restoredToMac()).toBe(true)
    expect(installerCalls()).toHaveLength(0)
    expect(ledger().version).toBe(1)
    expect(ledger()).not.toHaveProperty('__internal__')
    expect(ledger().displayDriver).toBeUndefined()
    expect(backupsOf()).toEqual([])
  })

  it('round trips: a fresh install is stamped and the second call is settled', async () => {
    mockedDownload.mockResolvedValue(ok([dx()]))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(ledger().version).toBe(BOTTLE_FILE_VERSION)
    jest.clearAllMocks()
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(mockedDownload).not.toHaveBeenCalled()
    expect(mockedRun).not.toHaveBeenCalled()
  })

  it('leaves a newer ledger untouched and skips the pass', async () => {
    writeFileSync(ledgerPath(), pendingRestore(99))
    const before = readFileSync(ledgerPath())
    mockedDownload.mockResolvedValue(ok([dx()]))
    await expect(
      installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    ).resolves.toBeUndefined()
    expect(mockedWarn).toHaveBeenCalled()
    expect(mockedDownload).not.toHaveBeenCalled()
    expect(mockedRun).not.toHaveBeenCalled()
    expect(readFileSync(ledgerPath()).equals(before)).toBe(true)
    expect(backupsOf()).toEqual([])
  })

  it('asks Rust about the ledger by its path and chain before it reads or writes it', async () => {
    mockedDownload.mockResolvedValue(ok([dx()]))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(gateRust.calls[0]).toEqual({
      channel: 'store_version_gate',
      args: [{ path: ledgerPath(), chain: 'steam_bridge/shared-redists' }]
    })
    expect(ledger().version).toBe(1)
  })

  it('skips the pass and leaves the ledger alone when Rust says newer, whatever the file says', async () => {
    writeFileSync(ledgerPath(), pendingRestore(1))
    const before = readFileSync(ledgerPath())
    gateRust = createFakeBottleGateRust({ answer: 'newer' })
    mockedDownload.mockResolvedValue(ok([dx()]))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(mockedDownload).not.toHaveBeenCalled()
    expect(mockedRun).not.toHaveBeenCalled()
    expect(readFileSync(ledgerPath()).equals(before)).toBe(true)
    expect(backupsOf()).toEqual([])
  })

  it('skips the pass and writes nothing when Rust cannot be asked', async () => {
    writeFileSync(ledgerPath(), pendingRestore(1))
    const before = readFileSync(ledgerPath())
    gateRust = createFakeBottleGateRust({ rejectGate: true })
    mockedDownload.mockResolvedValue(ok([dx()]))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(mockedWarn).toHaveBeenCalled()
    expect(mockedDownload).not.toHaveBeenCalled()
    expect(readFileSync(ledgerPath()).equals(before)).toBe(true)
  })

  it('backs an unreadable ledger up through store_backup_file, then starts empty and writes it', async () => {
    writeFileSync(ledgerPath(), '{nope')
    mockedDownload.mockResolvedValue(ok([dx()]))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(gateRust.backups).toEqual([{ path: ledgerPath(), fromVersion: 0 }])
    expect(readFileSync(at(backupsOf(), 0), 'utf8')).toBe('{nope')
    expect(ledger().version).toBe(1)
    expect(installerCalls()).toHaveLength(1)
  })

  it('backs up a wrong-shape ledger with its version before starting empty', async () => {
    writeFileSync(ledgerPath(), JSON.stringify({ version: 1, done: 'x' }))
    mockedDownload.mockResolvedValue(ok([dx()]))
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    const backups = backupsOf()
    expect(backups).toHaveLength(1)
    expect(at(backups, 0)).toMatch(/\.v1\..*\.bak\.json$/)
    expect(installerCalls()).toHaveLength(1)
  })

  it('skips the pass and does not clobber when the backup cannot be written', async () => {
    writeFileSync(ledgerPath(), '{nope')
    mockedDownload.mockResolvedValue(ok([dx()]))
    gateRust = createFakeBottleGateRust({ rejectBackup: true })
    await expect(
      installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    ).resolves.toBeUndefined()
    expect(mockedWarn).toHaveBeenCalledWith(
      expect.stringContaining('could not back up'),
      'Steam'
    )
    expect(mockedDownload).not.toHaveBeenCalled()
    expect(readFileSync(ledgerPath(), 'utf8')).toBe('{nope')
  })
})

// Kept before 'Phase 54': that block's last test leaves a never-settling in-flight run for APP.
describe('Phase 54: allowLogon threading', () => {
  it('passes no allowLogon at Play time and allowLogon: true when the install asks', async () => {
    mockedDownload.mockResolvedValue({
      status: 'offline',
      depots: [],
      failed: [],
      skipped: []
    })
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(mockedDownload.mock.calls[0][0].allowLogon).toBeUndefined()

    mockedDownload.mockClear()
    await installSteamBridgeSharedRedists(DEPS, APP, SETTINGS, undefined, {
      allowLogon: true
    })
    expect(mockedDownload.mock.calls[0][0].allowLogon).toBe(true)
  })

  it('a Play-time call joining an install-time in-flight run returns the same promise', () => {
    mockedDownload.mockReturnValue(new Promise(() => undefined))
    const a = installSteamBridgeSharedRedists(DEPS, APP, SETTINGS, undefined, {
      allowLogon: true
    })
    const b = installSteamBridgeSharedRedists(DEPS, APP, SETTINGS)
    expect(b).toBe(a)
  })
})

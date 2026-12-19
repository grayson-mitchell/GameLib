import {
  nextSteamLibraryTestRev,
  steamLibraryTestHandle
} from 'backend/testUtils/steamLibrarySeed'
import { createSteamLibShimFake } from 'backend/testUtils/steamLibShimFake'
import { steamGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { RUST_STEAMLIB_MAC_ARCH } from 'common/types/sidecarTransport'
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'
/**
 * Unit tests for steam/library/macArch.ts (Mach-O ground-truth check, i386
 * recovery). Moved out of library.test.ts by Phase 65 plan 03 (D-03); mock
 * preamble copied.
 */

// ── Imports ───────────────────────────────────────────────────────────────────
import { createTestHostServices } from 'backend/testUtils/testHostServices'
import { verifyMacArchGroundTruth } from '../library/macArch'
import { existsSync, readdirSync } from 'graceful-fs'
import { mockedFsSteamFiles } from '../localFiles/__tests__/fixtures/mockedFsSteamFiles'
const sendFrontendMessage = jest.fn()
import { t as i18nextT } from 'i18next'
import { listReadyBridgeBottleNames } from '../bridgeBottle'
import { join } from 'path'
import type { ManagerDeps, Stores } from 'backend/services/types'

const { steamMetadataStore } = jest.requireMock<Stores['steam']>('../stores')
const steamStoresModule = jest.requireMock<Stores['steam']>('../stores')

// The lipo/file probes run on the runner. `probe(cmd, argv)` scripts them in the shape the
// pre-runner tests used: a return value is a clean exit's stdout, a throw is a failed tool.
const probe = jest.fn<string, [string, readonly string[]]>()
const archRunner = {
  run: (cmd: string, argv: readonly string[]) => {
    try {
      return Promise.resolve({
        code: 0,
        signal: null,
        stdout: String(probe(cmd, argv) ?? ''),
        stderr: '',
        timedOut: false,
        aborted: false,
        truncated: false,
        pid: undefined
      })
    } catch {
      return Promise.resolve({
        code: 1,
        signal: null,
        stdout: '',
        stderr: '',
        timedOut: false,
        aborted: false,
        truncated: false,
        pid: undefined
      })
    }
  }
} as unknown as ManagerDeps['runner']

// 66.3-15: the bottle helpers are read through the deps slice, so they are plain mocks here.
const getSteamBottleSettings = jest.fn()
const isSteamBottleProvisioned = jest.fn()
// The i386-recovery confirm goes through deps.dialogs; this recording fake is what it calls.
const dialog = { showMessageBox: jest.fn() }
// Rust owns the Mach-O read; its verdict is scripted from the same lipo output the cases set on
// `probe`: an x86_64 slice is '64', an i386-only list is '32', anything else is inconclusive.
const fsInvoke = mockedFsSteamFiles().requestRustInvoke
// The library owner is a recording double (Phase 89), with its replies scripted per case.
const steamLib = createSteamLibShimFake()
const requestRustInvoke = (
  channel: string,
  argv: readonly unknown[]
): Promise<unknown> => {
  if (channel.startsWith('steamlib_')) {
    return steamLib.requestRustInvoke(channel, argv)
  }
  if (channel !== 'steampoll_mac_arch_verdict') return fsInvoke(channel, argv)
  try {
    const archs = String(probe('lipo', ['-archs']) ?? '').split(/\s+/)
    if (archs.includes('x86_64')) return Promise.resolve('64')
    return Promise.resolve(archs.includes('i386') ? '32' : null)
  } catch {
    return Promise.resolve(null)
  }
}
const steamTestDeps = createTestManagerDeps({
  config: createTestGlobalConfig({ defaultSteamPath: '/steam' }),
  requestRustInvoke: requestRustInvoke as never,
  sendFrontendMessage,
  steamBottle: { getSteamBottleSettings, isSteamBottleProvisioned } as never,
  dialogs: {
    ...createTestHostServices().dialogs,
    showMessageBox: (...a: unknown[]) => dialog.showMessageBox(...a)
  },
  stores: createTestStores({ steam: steamStoresModule }),
  runner: archRunner
})

// The boot-owned Steam library state the code under test reads (D-66.3-13): one instance per file.
const library = steamLibraryTestHandle(steamTestDeps.steamSession.libraryState)
// ── Logger mock (factory form — prevents transitive fs-extra native crash) ───
// steam/games.ts imports the shared shortcuts module, whose import graph does not load under
// this file's mocks (quick 261026-c7r).
jest.mock('backend/logger', () => ({
  logDebug: jest.fn(),
  logInfo: jest.fn(),
  logError: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: {
    Steam: 'Steam',
    Backend: 'Backend'
  }
}))

// ── backend/utils mock — provides getSteamLibraries() and getFileSize() ─────
// Note: resetMocks:true wipes any factory-provided implementation before each
// test, so getFileSize's return value must be re-established per-describe
// (see beforeEach blocks below) — same pattern as games.test.ts.
jest.mock('backend/utils', () => ({
  getSteamLibraries: jest.fn(),
  getFileSize: jest.fn()
}))

// ── graceful-fs mock — readdirSync, readFileSync, existsSync ─────────────────
jest.mock('graceful-fs')

// ── dialog/dialog mock — notify (GAME-02/03: poller fires confirmed toast) ───
jest.mock('../../../dialog/dialog', () => ({
  notify: jest
    .requireActual('backend/testUtils/propsOnlyMock')
    .propsOnly(jest.fn())
}))

// ── i18next mock — returns the fallback string for body assertions ────────────
// 23.2-04: t is a jest.fn (not a plain function) so its call args are
// inspectable — the fallback-string return value is unchanged, so every
// pre-existing body-text assertion in this file keeps passing byte-for-byte.
// This is what makes the interpolation options object provable: the fallback
// alone can only ever show the raw {{depots}} placeholder, never the actual
// depot id.
// The named `t` is the same jest.fn as `default.t`, so a test can reference it
// without a default-import member access (import-x/no-named-as-default-member).
jest.mock('i18next', () => {
  const t = jest.fn((_key: string, fallback = '') => fallback)
  return { __esModule: true, t, default: { t } }
})

// ── backend/constants/environment mock — platform-switching for reader tests ──
jest.mock('backend/constants/environment', () => ({
  isWindows: false,
  isMac: false,
  isLinux: true
}))

// ── stores mock — steamMetadataStore, etc. ───────────────────────────
jest.mock('../stores', () => ({
  configStore: {
    get: jest.fn(),
    get_nodefault: jest.fn(),
    set: jest.fn(),
    clear: jest.fn()
  },
  steamMetadataStore: {
    get: jest.fn(),
    set: jest.fn(),
    entries: jest.fn()
  }
}))

// ── bottle mock — getBottleSteamappsDir/getSteamBottleSettings/isBottleProvisioned ─
jest.mock('../bottle', () => ({
  getBottleSteamappsDir: jest.fn()
}))
jest.mock('../bridgeBottle', () => ({
  createDrmBridgeRunners: () => ({}),
  getBridgeBottleSettings: jest.fn(),
  listReadyBridgeBottleNames: jest.fn(),
  bridgeBottleNameFor: (appId: string) => `GameLibSteamBridge-${appId}`
}))

// ── backend/launcher mock — runWineCommand (D-05 no-auto-drive regression) ────

// ── bridge/allowlist mock — bridgeAllowlist.has (D-UAT-24-02, 24-17) ────────
// Defaulted to false in the shared beforeEach below so EVERY pre-existing
// test is unaffected — non-eligible by default means the existing
// native ?? bottle ?? bridge precedence holds unless a test explicitly
// opts a game into bridge eligibility.
jest.mock('../bridge/allowlist', () => ({
  // seedIds is a plain function: the reconcile shim reads it on every pass, and resetMocks would blank a jest.fn.
  bridgeAllowlist: {
    has: jest.fn(),
    knownBadReason: jest.fn(),
    seedIds: () => []
  }
}))

// ── platformCapture mock — only the queue factory survives (79-41) ─────────
jest.mock('../platformCapture', () => ({
  createPlatformCaptureQueue: () => ({})
}))

// ── Shared fixtures ───────────────────────────────────────────────────────────

// 23.2-04: this project's jest config sets `resetMocks: true`, which strips
// jest.fn() implementations (not just call history) before EVERY test — so
// the i18nextT mock's fallback-returning implementation (set once at
// jest.mock() factory time, above) must be re-established file-wide, or any
// test anywhere in this file that asserts on a notify() body derived from
// i18nextT would see `undefined` instead of the fallback string. A plain
// (non-jest.fn) function is immune to resetMocks, which is why this was not
// needed before this key was added to observe the call args.
beforeEach(() => {
  ;(i18nextT as jest.Mock).mockImplementation(
    (_key: string, fallback = '') => fallback
  )
  // quick/261016-u1w (D-C): default to "no ready bridge bottle" so every
  // describe block that doesn't care about the bridge path (and therefore
  // never arms this mock) gets the same falsy short-circuit the old
  // isBridgeBottleReady()-returns-undefined default gave it, rather than a
  // TypeError from calling .length on an un-mocked return value.
  jest.mocked(listReadyBridgeBottleNames).mockReturnValue([])
})

// ── MAC32-03: Mach-O classification primitives ───────────────────────────────

/** Flush pending microtask/macrotask queues (real timers only). */
const flushAsync = () => new Promise<void>((resolve) => setImmediate(resolve))

describe('verifyMacArchGroundTruth() — MAC32-03', () => {
  const APP_ID = '226840'
  const INSTALL_PATH = join('/steam', 'steamapps', 'common', 'oldgame')

  let envMock: any
  /** What the scripted owner answers a `check` with. */
  let needed = true
  /** The entry the scripted owner answers a verdict with (`null` when it holds none). */
  let verdictEntry: ReturnType<typeof steamGameInfoFixture> | null = null

  /** The `steamlib_mac_arch` ops, in order. */
  const macArchOps = () =>
    steamLib.callsOn(RUST_STEAMLIB_MAC_ARCH).map((c) => c.args[0])

  beforeEach(() => {
    envMock = jest.requireMock('backend/constants/environment')
    envMock.isWindows = false
    envMock.isMac = true
    envMock.isLinux = false
    ;(existsSync as jest.Mock).mockReset()
    ;(readdirSync as jest.Mock).mockReset()
    probe.mockReset()
    ;(steamMetadataStore.get as jest.Mock).mockReset()
    ;(steamMetadataStore.set as jest.Mock).mockReset()
    dialog.showMessageBox.mockReset()
    dialog.showMessageBox.mockResolvedValue({ response: 1 })
    sendFrontendMessage.mockReset()
    steamLib.calls.length = 0
    needed = true
    verdictEntry = null
    steamLib.reply(RUST_STEAMLIB_MAC_ARCH, (args) => {
      const op = (args[0] as { op: string }).op
      if (op === 'check') return { needed }
      return { rev: nextSteamLibraryTestRev(), entry: verdictEntry }
    })
  })

  afterEach(() => {
    envMock.isWindows = false
    envMock.isMac = false
    envMock.isLinux = true
    library.delete(APP_ID)
  })

  // The gate (native source, a Mac host, not already verified or Mach-O 32) is the owner's (`golden/mac_arch` pins its
  // truth table); the TS asks it, and runs the probe only on a yes.
  it('asks the owner whether a check is needed, naming the source, and does nothing more on a no', async () => {
    needed = false
    probe.mockReturnValue('i386\n')

    await verifyMacArchGroundTruth(
      steamTestDeps,
      APP_ID,
      INSTALL_PATH,
      'bottle'
    )

    expect(macArchOps()).toEqual([
      { appId: APP_ID, op: 'check', source: 'bottle' }
    ])
    expect(probe).not.toHaveBeenCalled()
    expect(steamMetadataStore.set).not.toHaveBeenCalled()
  })

  it("i386-only binary: sends the '32' verdict after the probe and the mirror holds the entry the owner answers", async () => {
    probe.mockReturnValue('i386\n')
    verdictEntry = steamGameInfoFixture({
      app_name: APP_ID,
      title: 'Old Game',
      mac_arch: '32'
    })

    await verifyMacArchGroundTruth(
      steamTestDeps,
      APP_ID,
      INSTALL_PATH,
      'native'
    )

    expect(macArchOps()).toEqual([
      { appId: APP_ID, op: 'check', source: 'native' },
      { appId: APP_ID, op: 'verdict', verdict: '32' }
    ])
    expect(library.get(APP_ID)?.mac_arch).toBe('32')
  })

  it("x86_64 present: sends the '64' verdict", async () => {
    probe.mockReturnValue('x86_64 arm64\n')

    await verifyMacArchGroundTruth(
      steamTestDeps,
      APP_ID,
      INSTALL_PATH,
      'native'
    )

    expect(macArchOps()).toEqual([
      { appId: APP_ID, op: 'check', source: 'native' },
      { appId: APP_ID, op: 'verdict', verdict: '64' }
    ])
  })

  it('an inconclusive probe sends no verdict and leaves mac_arch alone (T-18-03-03)', async () => {
    probe.mockImplementation(() => {
      throw new Error('lipo failed')
    })

    await verifyMacArchGroundTruth(
      steamTestDeps,
      APP_ID,
      INSTALL_PATH,
      'native'
    )

    expect(macArchOps()).toEqual([
      { appId: APP_ID, op: 'check', source: 'native' }
    ])
  })

  it("never writes the stores, pushes the entry, reports a known fix or prompts: those are the owner's and the verdict frame's (D-04, T-89-34)", async () => {
    probe.mockReturnValue('i386\n')
    verdictEntry = steamGameInfoFixture({ app_name: APP_ID, mac_arch: '32' })

    await verifyMacArchGroundTruth(
      steamTestDeps,
      APP_ID,
      INSTALL_PATH,
      'native'
    )
    await flushAsync()

    expect(steamMetadataStore.set).not.toHaveBeenCalled()
    expect(sendFrontendMessage).not.toHaveBeenCalled()
    expect(dialog.showMessageBox).not.toHaveBeenCalled()
  })

  it('a verdict for an app the owner holds no entry for applies nothing and does not throw', async () => {
    probe.mockReturnValue('i386\n')
    verdictEntry = null

    await verifyMacArchGroundTruth(
      steamTestDeps,
      APP_ID,
      INSTALL_PATH,
      'native'
    )

    expect(library.has(APP_ID)).toBe(false)
  })

  it('a rejected check or verdict is logged and never thrown (the callers are fire and forget)', async () => {
    steamLib.reply(RUST_STEAMLIB_MAC_ARCH, () =>
      Promise.reject(new Error('owner down'))
    )
    await expect(
      verifyMacArchGroundTruth(steamTestDeps, APP_ID, INSTALL_PATH, 'native')
    ).resolves.toBeUndefined()

    probe.mockReturnValue('i386\n')
    steamLib.reply(RUST_STEAMLIB_MAC_ARCH, (args) =>
      (args[0] as { op: string }).op === 'check'
        ? { needed: true }
        : Promise.reject(new Error('owner down'))
    )
    await expect(
      verifyMacArchGroundTruth(steamTestDeps, APP_ID, INSTALL_PATH, 'native')
    ).resolves.toBeUndefined()
  })
})

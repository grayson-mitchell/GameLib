/**
 * Unit tests for steam/library/installRoot.ts (resolveInstallRoot, hostInstallPlatform).
 * Moved out of library.test.ts by Phase 65 plan 02 (D-03); mock preamble copied.
 */

// ── Imports ───────────────────────────────────────────────────────────────────
import {
  hostInstallPlatform,
  isPathContainedIn,
  resolveInstallRoot
} from '../library/installRoot'
import { mockedFsSteamFiles } from '../localFiles/__tests__/fixtures/mockedFsSteamFiles'
import { getSteamLibraries } from 'backend/utils'
import { t as i18nextT } from 'i18next'
import { backfillBridgeLaunchTargets } from '../bridge/launchTarget'
import { getBottleSteamappsDir } from '../bottle'
import { listReadyBridgeBottleNames } from '../bridgeBottle'
import { join, resolve } from 'path'

import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestSteamLaunchRuntime } from 'backend/testUtils/testSteamLaunchRuntime'

// 66.3-15: the bottle settings are read through the deps slice, so they are a plain mock here.
const getSteamBottleSettings = jest.fn()
const libDeps = {
  requestRustInvoke: mockedFsSteamFiles().requestRustInvoke,
  config: createTestGlobalConfig(),
  steamBottle: { getSteamBottleSettings, resolveCrossoverWine: jest.fn() },
  paths: { userHome: '/test-gamelib/home' },
  steamLaunchRuntime: createTestSteamLaunchRuntime()
}

// ── Logger mock (factory form — prevents transitive fs-extra native crash) ───
// steam/games.ts imports the shared shortcuts module, whose import graph does not load under
// this file's mocks (quick 261026-c7r).
jest.mock('../../../humbleshortcuts/shortcuts', () => ({
  addShortcuts: jest.fn(),
  removeShortcuts: jest.fn(),
  shortcutFiles: jest.fn()
}))

jest.mock('backend/launchrust/knownFixes', () => ({
  reportDetectedFix: jest.fn()
}))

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
  resolveBridgeBottleName: jest.fn()
}))

// ── depot mock — downloadSteamDepots
// (must NEVER be invoked from startup resume — Pitfall 4, no silent re-download) ─
jest.mock('../depot', () => ({
  downloadSteamDepots: jest.fn()
}))

// ── backend/launcher mock — runWineCommand (D-05 no-auto-drive regression) ────

// ── bridge/allowlist mock — bridgeAllowlist.has (D-UAT-24-02, 24-17) ────────
// Defaulted to false in the shared beforeEach below so EVERY pre-existing
// test is unaffected — non-eligible by default means the existing
// native ?? bottle ?? bridge precedence holds unless a test explicitly
// opts a game into bridge eligibility.
jest.mock('../bridge/allowlist', () => ({
  bridgeAllowlist: { has: jest.fn(), knownBadReason: jest.fn() }
}))

// ── platformCapture mock — only the queue factory survives (79-41) ─────────
jest.mock('../bridge/launchTarget', () => ({
  backfillBridgeLaunchTargets: jest.fn()
}))
jest.mock('../platformCapture', () => ({
  createPlatformCaptureQueue: () => ({})
}))
// D-UAT-13: the install poller asks which Steam client PIDs are alive when a
// native handoff finalizes. A bare jest.fn() resolves undefined = "inconclusive"
// = fail open (no hold), so every pre-existing test keeps its old behaviour;
// the D-UAT-13 describe below drives it explicitly. Never a real child spawn.
// quick 261029-sex: bare jest.fn = undefined = no live signal = ACF behaviour.
jest.mock('../steamClientProcess', () => ({
  listSteamClientPids: jest.fn()
}))

/** Bottle steamapps root used consistently across the bottle-path tests below. */
const BOTTLE_STEAMAPPS_ROOT = join(
  '/Users/tester/Library/Application Support/CrossOver/Bottles',
  'GameLibSteam',
  'drive_c/Program Files (x86)/Steam/steamapps'
)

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
  jest.mocked(backfillBridgeLaunchTargets).mockResolvedValue(0)
})

// ── debug/steam-bottle-uninstall-reverts (OPERATOR PRODUCT DECISION, LOCKED):
// resolveInstallRoot(libDeps) — the SOLE source of truth games.ts's uninstall()
// consults for bottle-vs-native-vs-refuse routing. ──────────────────────────

describe('resolveInstallRoot(libDeps) (debug/steam-bottle-uninstall-reverts, OPERATOR DECISION LOCKED)', () => {
  let envMock: any

  beforeEach(() => {
    envMock = jest.requireMock('backend/constants/environment')
    envMock.isMac = true
    jest
      .mocked(getSteamBottleSettings)
      .mockReturnValue({ wineCrossoverBottle: 'GameLibSteam' } as any)
    jest.mocked(getBottleSteamappsDir).mockReturnValue(BOTTLE_STEAMAPPS_ROOT)
  })

  afterEach(() => {
    envMock.isMac = false
  })

  it('returns "bottle" for an install_path inside the bottle steamapps/common/', async () => {
    const installPath = join(BOTTLE_STEAMAPPS_ROOT, 'common', 'Hoard')
    await expect(resolveInstallRoot(libDeps, installPath)).resolves.toBe(
      'bottle'
    )
  })

  it('returns "native" for an install_path inside a registered native library steamapps/common/', async () => {
    jest.mocked(getSteamLibraries).mockResolvedValue(['/steam'])
    const installPath = join('/steam', 'steamapps', 'common', 'CS:GO')
    await expect(resolveInstallRoot(libDeps, installPath)).resolves.toBe(
      'native'
    )
  })

  it('checks EVERY registered native library root, not just the first', async () => {
    jest
      .mocked(getSteamLibraries)
      .mockResolvedValue(['/steam-primary', '/mnt/second-drive/SteamLibrary'])
    const installPath = join(
      '/mnt/second-drive/SteamLibrary',
      'steamapps',
      'common',
      'CS:GO'
    )
    await expect(resolveInstallRoot(libDeps, installPath)).resolves.toBe(
      'native'
    )
  })

  it('returns null for a stale/empty install_path — never falls through to a root', async () => {
    jest.mocked(getSteamLibraries).mockResolvedValue(['/steam'])
    await expect(resolveInstallRoot(libDeps, undefined)).resolves.toBeNull()
    await expect(resolveInstallRoot(libDeps, '')).resolves.toBeNull()
    await expect(resolveInstallRoot(libDeps, '   ')).resolves.toBeNull()
  })

  it('returns null for an install_path resolving OUTSIDE every known root (bottle AND all native libraries)', async () => {
    jest.mocked(getSteamLibraries).mockResolvedValue(['/steam'])
    await expect(
      resolveInstallRoot(libDeps, '/completely/unrelated/place/Game')
    ).resolves.toBeNull()
  })

  it('never treats the bottle/native common/ root itself as "contained" (no installdir segment)', async () => {
    jest.mocked(getSteamLibraries).mockResolvedValue([])
    await expect(
      resolveInstallRoot(libDeps, join(BOTTLE_STEAMAPPS_ROOT, 'common'))
    ).resolves.toBeNull()
  })

  it('rejects a traversal attempt disguised as a bottle-common child ("path.join is not containment", Phase 18)', async () => {
    jest.mocked(getSteamLibraries).mockResolvedValue([])
    const traversal = join(
      BOTTLE_STEAMAPPS_ROOT,
      'common',
      '..',
      '..',
      'etc',
      'passwd'
    )
    await expect(resolveInstallRoot(libDeps, traversal)).resolves.toBeNull()
  })

  it('never consults the bottle root at all on a non-mac host — a bottle-shaped path still resolves null there', async () => {
    envMock.isMac = false
    jest.mocked(getSteamLibraries).mockResolvedValue([])
    const installPath = join(BOTTLE_STEAMAPPS_ROOT, 'common', 'Hoard')
    await expect(resolveInstallRoot(libDeps, installPath)).resolves.toBeNull()
    expect(getSteamBottleSettings).not.toHaveBeenCalled()
  })
})

// ── DETAIL-01 GAP2: hostInstallPlatform() — install.platform reflects host OS ──
//
// The install-state diff that stamps `install.platform` on an entry is the Rust owner's since Phase 89 (its goldens
// pin the platform per host); this pins the TS helper for each OS.

describe('hostInstallPlatform() — install.platform reflects host OS (DETAIL-01 GAP2)', () => {
  let envMock: any

  beforeEach(() => {
    envMock = jest.requireMock('backend/constants/environment')
    // Default to Linux (matches the top-level module mock declaration)
    envMock.isWindows = false
    envMock.isMac = false
    envMock.isLinux = true
  })

  afterEach(() => {
    envMock.isWindows = false
    envMock.isMac = false
    envMock.isLinux = true
  })

  it('resolves to "Mac" when host OS is macOS', () => {
    envMock.isMac = true
    envMock.isLinux = false
    expect(hostInstallPlatform()).toBe('Mac')
  })

  it('resolves to "linux" when host OS is Linux', () => {
    expect(hostInstallPlatform()).toBe('linux')
  })

  it('resolves to "Windows" when host OS is Windows', () => {
    envMock.isWindows = true
    envMock.isLinux = false
    expect(hostInstallPlatform()).toBe('Windows')
  })
})

describe('isPathContainedIn (quick 261204-9n7)', () => {
  const root = resolve('/lib/steamapps/common')

  it('a child named like ..x is inside', () => {
    expect(isPathContainedIn(root, join(root, '..x'))).toBe(true)
    expect(isPathContainedIn(root, join(root, '..x', 'y'))).toBe(true)
  })

  it('controls', () => {
    expect(isPathContainedIn(root, root)).toBe(false)
    expect(isPathContainedIn(root, resolve(root, '..'))).toBe(false)
    expect(isPathContainedIn(root, resolve(root, '..', 'other'))).toBe(false)
    expect(isPathContainedIn(root, root + '-evil')).toBe(false)
  })
})

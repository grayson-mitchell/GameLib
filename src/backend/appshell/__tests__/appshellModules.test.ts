/**
 * Direct-call behavior tests for the D-07/D-08 extracted app-shell modules
 * (Phase 34.1 Plan 02, REQ-34.1-04). Every exported function is invoked
 * DIRECTLY -- never through `backend/main`, never through IPC/RPC -- proving
 * the same observable behavior the Electron `main.ts` handlers had before
 * extraction. A by-construction source gate also proves the modules stay
 * Electron-free (D-09), mirroring `downloadQueueFlows.test.ts`'s own gate.
 */

import { readFileSync as readSourceFile, readdirSync } from 'fs'
import { join } from 'path'
import { stripSourceComments as stripComments } from 'backend/testUtils/stripSourceComments'

// ── graceful-fs mock (themes.ts) — deterministic fs behavior, no real disk ──
jest.mock('graceful-fs', () => ({
  existsSync: jest.fn(),
  readdirSync: jest.fn(),
  readFileSync: jest.fn()
}))

// ── backend/utils mock (releases.ts) — proves the thin startup-gating
// closure reaches (or doesn't reach) the real getLatestReleases/
// getCurrentChangelog exports without exercising their own internals ───────
jest.mock('../../utils', () => ({
  getLatestReleases: jest.fn(),
  getCurrentChangelog: jest.fn()
}))

// ── i18next mock (language.ts) — mirrors
// downloadmanager/__tests__/utils.test.ts's own __esModule default shape ────
jest.mock('i18next', () => ({
  __esModule: true,
  default: {
    changeLanguage: jest.fn().mockResolvedValue(undefined)
  }
}))

// ── backend/logger mock (language.ts) — heroicLogWriter is unset until
// bootstrap.ts's init() runs (this repo's own documented gotcha); mocked so
// logInfo() is a no-op rather than throwing on the unset writer ────────────
jest.mock('../../logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Backend: 'Backend' }
}))

import {
  getLatestReleases as mockedGetLatestReleases,
  getCurrentChangelog as mockedGetCurrentChangelog
} from '../../utils'
import i18next from 'i18next'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestAppRuntime } from 'backend/testUtils/testAppRuntime'

import {
  getLatestReleasesForStartup,
  getCurrentChangelogEntry
} from '../releases'
import { changeLanguage } from '../language'
import {
  RUST_LEGENDARY_CLEAR_CACHE,
  RUST_SETTINGS_SET
} from 'common/types/sidecarTransport'
import { defined } from 'backend/testUtils/indexed'
import { logWarning } from 'backend/logger'

const mockedI18nextChangeLanguage = i18next.changeLanguage as jest.Mock
// The settings write is the Rust writer's (98.1-05) and the Epic game info cache is Rust's (91.2-10): both are rustInvoke
// calls through the transport stub, so no disk I/O happens.
const mockedRequestRustInvoke = jest.fn()
const languageDeps = {
  requestRustInvoke: mockedRequestRustInvoke as never
}

/** The settings write `changeLanguage` sends for `language`. */
const languageWrite = (language: string) => [
  RUST_SETTINGS_SET,
  [{ appName: 'default', key: 'language', value: language }]
]

/** A config slice over a fresh settings object. */
function mockAppSettings(partial: Record<string, unknown>) {
  return { config: { getSettings: () => partial as never } }
}

describe('backend/appshell/releases.ts (REQ-34.1-04)', () => {
  beforeEach(() => {
    jest.clearAllMocks()
  })

  it('REQ-34.1-04 getLatestReleasesForStartup returns [] and does not call getLatestReleases when checkForUpdatesOnStartup is false', async () => {
    const { config } = mockAppSettings({ checkForUpdatesOnStartup: false })

    const result = await getLatestReleasesForStartup({ config })

    expect(result).toEqual([])
    expect(mockedGetLatestReleases).not.toHaveBeenCalled()
  })

  it("REQ-34.1-04 getLatestReleasesForStartup forwards getLatestReleases()'s result when checkForUpdatesOnStartup is true", async () => {
    const { config } = mockAppSettings({ checkForUpdatesOnStartup: true })
    const releases = [{ id: 1, tag_name: 'v1.0.0' }]
    ;(mockedGetLatestReleases as jest.Mock).mockResolvedValue(releases)

    const result = await getLatestReleasesForStartup({ config })

    expect(result).toBe(releases)
    expect(mockedGetLatestReleases).toHaveBeenCalledTimes(1)
  })

  it("REQ-34.1-04 getCurrentChangelogEntry forwards to backend/utils's getCurrentChangelog", async () => {
    const changelog = { id: 2, tag_name: 'v1.1.0' }
    ;(mockedGetCurrentChangelog as jest.Mock).mockResolvedValue(changelog)

    const result = await getCurrentChangelogEntry({
      paths: createTestAppPaths('/fake/root')
    })

    expect(result).toBe(changelog)
    expect(mockedGetCurrentChangelog).toHaveBeenCalledTimes(1)
  })
})

describe('backend/appshell/language.ts (REQ-34.1-04)', () => {
  beforeEach(() => {
    jest.clearAllMocks()
  })

  it('REQ-34.1-04 changeLanguage calls i18next.changeLanguage, writes the language setting through Rust, clears the Epic game info cache, and emits languageChanged, in that order', async () => {
    const appRuntime = createTestAppRuntime()
    const emitSpy = jest.spyOn(appRuntime.events, 'emit')

    await changeLanguage({ ...languageDeps, appRuntime }, 'fr')

    expect(mockedI18nextChangeLanguage).toHaveBeenCalledWith('fr')
    expect(mockedRequestRustInvoke.mock.calls).toEqual([
      languageWrite('fr'),
      [RUST_LEGENDARY_CLEAR_CACHE, ['gameinfo']]
    ])
    expect(emitSpy).toHaveBeenCalledWith('languageChanged')
    const clearOrder = defined(
      mockedRequestRustInvoke.mock.invocationCallOrder[1],
      'clear call order'
    )
    const emitOrder = defined(
      emitSpy.mock.invocationCallOrder[0],
      'emit call order'
    )
    expect(clearOrder).toBeLessThan(emitOrder)

    emitSpy.mockRestore()
  })

  it('WR-31 changeLanguage persists at once and emits languageChanged only after the held Epic game info clear resolves', async () => {
    let release: () => void = () => undefined
    mockedRequestRustInvoke.mockImplementation((channel: string) =>
      channel === RUST_LEGENDARY_CLEAR_CACHE
        ? new Promise<void>((resolve) => {
            release = resolve
          })
        : Promise.resolve(true)
    )
    const appRuntime = createTestAppRuntime()
    const emitSpy = jest.spyOn(appRuntime.events, 'emit')

    const done = changeLanguage({ ...languageDeps, appRuntime }, 'it')
    await new Promise((resolve) => setImmediate(resolve))

    expect(mockedRequestRustInvoke.mock.calls[0]).toEqual(languageWrite('it'))
    expect(emitSpy).not.toHaveBeenCalledWith('languageChanged')

    release()
    await done
    expect(emitSpy).toHaveBeenCalledTimes(1)
    expect(emitSpy).toHaveBeenCalledWith('languageChanged')

    mockedRequestRustInvoke.mockReset()
    emitSpy.mockRestore()
  })

  it('WR-31 changeLanguage still emits languageChanged when the Epic game info clear rejects', async () => {
    mockedRequestRustInvoke
      .mockResolvedValueOnce(true)
      .mockRejectedValueOnce(
        new Error('legendary_clear_cache:store-unavailable')
      )
    const appRuntime = createTestAppRuntime()
    const emitSpy = jest.spyOn(appRuntime.events, 'emit')

    await changeLanguage({ ...languageDeps, appRuntime }, 'es')

    expect(mockedRequestRustInvoke.mock.calls[0]).toEqual(languageWrite('es'))
    expect(emitSpy).toHaveBeenCalledWith('languageChanged')
    expect(logWarning).toHaveBeenCalledWith(
      ['Could not clear the Epic game info cache:', expect.any(Error)],
      'Backend'
    )

    emitSpy.mockRestore()
  })

  it('98.1-05 changeLanguage logs a refused language write and still clears the cache and emits languageChanged', async () => {
    mockedRequestRustInvoke.mockRejectedValueOnce(
      new Error('settings_set: BadValue')
    )
    const appRuntime = createTestAppRuntime()
    const emitSpy = jest.spyOn(appRuntime.events, 'emit')

    await changeLanguage({ ...languageDeps, appRuntime }, 'pl')

    expect(logWarning).toHaveBeenCalledWith(
      ['Could not save the language setting:', expect.any(Error)],
      'Backend'
    )
    expect(mockedRequestRustInvoke).toHaveBeenLastCalledWith(
      RUST_LEGENDARY_CLEAR_CACHE,
      ['gameinfo']
    )
    expect(emitSpy).toHaveBeenCalledWith('languageChanged')

    emitSpy.mockRestore()
  })
})

describe('backend/appshell source gate (REQ-34.1-04)', () => {
  // Comment-stripping now delegates to the shared
  // `backend/testUtils/stripSourceComments` util (strips block comments
  // first, then the line-prefix filter), imported above as `stripComments`.

  it('REQ-34.1-04 source gate: no file under src/backend/appshell/ imports the real electron module', () => {
    const appshellDir = join(__dirname, '..')
    const files = readdirSync(appshellDir, { withFileTypes: true })
      .filter((entry) => entry.isFile() && entry.name.endsWith('.ts'))
      .map((entry) => entry.name)

    expect(files.length).toBeGreaterThan(0)

    for (const file of files) {
      const stripped = stripComments(
        readSourceFile(join(appshellDir, file), 'utf-8')
      )
      expect(stripped).not.toMatch(/from\s+['"]electron['"]/)
      expect(stripped).not.toMatch(/require\(\s*['"]electron['"]\s*\)/)
    }
  })
})

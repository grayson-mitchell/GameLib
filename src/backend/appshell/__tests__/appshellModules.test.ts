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

import {
  getLatestReleases as mockedGetLatestReleases,
  getCurrentChangelog as mockedGetCurrentChangelog
} from '../../utils'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'

import {
  getLatestReleasesForStartup,
  getCurrentChangelogEntry
} from '../releases'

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

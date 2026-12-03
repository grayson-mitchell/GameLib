import {
  nextSteamLibraryTestRev,
  steamLibraryTestHandle
} from 'backend/testUtils/steamLibrarySeed'
import {
  createSteamLibShimFake,
  routeSteamLib
} from 'backend/testUtils/steamLibShimFake'
import { steamGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { fsBackedSteamFiles } from '../localFiles/__tests__/fixtures/stubRustSteamFiles'
import { fakeSafetyRustInvoke } from 'backend/testUtils/fakeSafetyRust'
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'
/**
 * Regression for the 73-18 incident chain (todo
 * 2026-11-09-stale-steam-queue-head-cancel-deletes-complete-install, quick
 * 261110-9db): a queued head whose manifest flips to StateFlags 4 while it is
 * queued, started, cancelled with Delete Files, must leave the tree and the
 * manifest in place.
 *
 * Real: resumeBreadcrumbs, queueHeadRevalidation. Mocked: boundaries only.
 *
 * 90.1-22: the two layer-2 tests (start then cancel with Delete Files, and a first-time cancel) drove
 * runNativeDepotDownloadLeased, which is deleted with gameInstallDepot.ts. The install start's
 * installedAtStart breadcrumb is Rust's (install.rs, golden install_flow--installed-at-start) and so is the
 * cancel-delete refusal (cancel_delete.rs, golden resume_cancel--cancel-refuses-installed-at-start), so those
 * tests are deleted; layer 1 (the queue-head revalidation, still TS until 93) stays.
 */
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { getSteamLibraries } from 'backend/utils'
import { getBottleSteamappsDir } from '../bottle'
import { getBridgeBottleSteamappsRoot } from '../library/installRoot'
import { findOtherManifestsWithInstalldir } from '../library/acfState'
import { steamQueueHeadAlreadyInstalled } from '../queueHeadRevalidation'
import type { Stores } from 'backend/services/types'

const steamStoresModule = jest.requireMock<Stores['steam']>('../stores')

// 66.3-15: the bottle settings are read through the deps slice, not a module import.
const getSteamBottleSettings = jest.fn()

// The abort registry is injected into the manager deps (66.4-13).
const createAbortController = jest.fn()

// Phase 89 (89-16): the breadcrumb writes are `steamlib_resume` calls to the owner; the fake answers them.
const steamLibFake = createSteamLibShimFake()

const steamTestDeps = createTestManagerDeps({
  // Phase 82: the cancelled-install cleanup asks the safety channels before it deletes.
  requestRustInvoke: routeSteamLib(
    steamLibFake,
    fakeSafetyRustInvoke({
      base: fsBackedSteamFiles().requestRustInvoke
    }).requestRustInvoke
  ),
  aborts: {
    create: (id: string) => createAbortController(id),
    delete: () => undefined,
    getSignal: () => undefined,
    has: () => false,
    call: () => undefined,
    abortAll: () => undefined
  },
  steamBottle: { getSteamBottleSettings } as never,
  stores: createTestStores({ steam: steamStoresModule })
})

// The boot-owned Steam library state the code under test reads (D-66.3-13): one instance per file.
const library = steamLibraryTestHandle(steamTestDeps.steamSession.libraryState)

/**
 * The owner's answer to a resume op, scripted just far enough for the cancel-delete decision, which reads the
 * breadcrumb back from the mirror: what Rust does to an entry is pinned by its goldens, not re-derived here.
 */
function scriptOwnerResume(): void {
  steamLibFake.reply('steamlib_resume', (args) => {
    const a = args[0] as {
      appId: string
      op: 'markStarted' | 'markIncomplete' | 'clear'
      targetSteamappsDir?: string
      installdir?: string
      installedAtStart?: boolean
    }
    const existing = library.get(a.appId)
    if (!existing) return { rev: nextSteamLibraryTestRev(), entry: null }
    const install = { ...existing.install }
    if (a.op === 'markStarted') {
      install.steamResumePending = true
      install.steamResumeTargetSteamappsDir = a.targetSteamappsDir
      install.steamResumeInstalldir = a.installdir
      install.steamResumeInstalledAtStart = a.installedAtStart
    } else if (a.op === 'markIncomplete') {
      install.steamResumePending = true
      return {
        rev: nextSteamLibraryTestRev(),
        entry: steamGameInfoFixture({
          ...existing,
          is_installed: false,
          install
        })
      }
    } else {
      delete install.steamResumeTargetSteamappsDir
      delete install.steamResumeInstalldir
      delete install.steamResumeInstalledAtStart
      install.steamResumePending = false
    }
    return {
      rev: nextSteamLibraryTestRev(),
      entry: steamGameInfoFixture({ ...existing, install })
    }
  })
}
// The boot-owned in-flight map is a plain object, so the per-session probe is spied on the instance (D-66.3-13).
const inFlightSpy = () =>
  jest.spyOn(steamTestDeps.steamSession.gameSession, 'isNativeInstallInFlight')

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logError: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: { Steam: 'Steam', Backend: 'Backend' }
}))
jest.mock('backend/utils', () => ({
  getSteamLibraries: jest.fn(),
  sendProgressUpdate: jest.fn()
}))
jest.mock('backend/constants/environment', () => ({
  isWindows: false,
  isMac: false,
  isLinux: true
}))
jest.mock('../stores', () => ({}))
jest.mock('../bottle', () => ({
  getBottleSteamappsDir: jest.fn()
}))
jest.mock('../library/installRoot', () => ({
  getBridgeBottleSteamappsRoot: jest.fn()
}))
jest.mock('../library/acfState', () => ({
  findOtherManifestsWithInstalldir: jest.fn()
}))

const APP_ID = '108600'

describe('stale queue head cancel regression (73-18)', () => {
  let tmp: string
  let steamapps: string
  const acfPath = () => join(steamapps, `appmanifest_${APP_ID}.acf`)
  const treeFile = () => join(steamapps, 'common', 'ProjectZomboid', 'game.bin')
  const acfText = (flags: string) =>
    `"AppState"\n{\n\t"appid"\t"${APP_ID}"\n\t"StateFlags"\t"${flags}"\n\t"buildid"\t"25485521"\n\t"installdir"\t"ProjectZomboid"\n}\n`

  beforeEach(() => {
    tmp = mkdtempSync(join(tmpdir(), 'staleHead-'))
    steamapps = join(tmp, 'lib', 'steamapps')
    mkdirSync(join(steamapps, 'common', 'ProjectZomboid'), { recursive: true })
    writeFileSync(treeFile(), 'x')
    // The queue-time state: GameLib's own 1026 manifest, breadcrumb set.
    writeFileSync(acfPath(), acfText('1026'))
    library.clear()
    steamLibFake.calls.length = 0
    scriptOwnerResume()
    library.set(
      APP_ID,
      steamGameInfoFixture({
        app_name: APP_ID,
        is_installed: false,
        install: {
          steamResumePending: true,
          steamResumeTargetSteamappsDir: steamapps,
          steamResumeInstalldir: 'ProjectZomboid'
        }
      })
    )
    jest.mocked(getSteamLibraries).mockResolvedValue([join(tmp, 'lib')])
    inFlightSpy().mockReturnValue(false)
    jest.mocked(findOtherManifestsWithInstalldir).mockResolvedValue([])
    jest
      .mocked(getBridgeBottleSteamappsRoot)
      .mockReturnValue(join(tmp, 'nobridge', 'steamapps'))
    jest
      .mocked(getBottleSteamappsDir)
      .mockReturnValue(join(tmp, 'nobottle', 'steamapps'))
    jest
      .mocked(getSteamBottleSettings)
      .mockReturnValue({ wineCrossoverBottle: 'b' } as never)
    // Steam finishes the download itself while the head is queued.
    writeFileSync(acfPath(), acfText('4'))
  })

  afterEach(() => {
    rmSync(tmp, { recursive: true, force: true })
  })

  it('layer 1 would have dropped the flipped head', async () => {
    expect(
      await steamQueueHeadAlreadyInstalled(steamTestDeps, APP_ID, {})
    ).toBe(true)
    // Dropping the head clears the breadcrumb through the owner.
    expect(steamLibFake.callsOn('steamlib_resume').map((c) => c.args)).toEqual([
      [{ appId: APP_ID, op: 'clear' }]
    ])
  })
})

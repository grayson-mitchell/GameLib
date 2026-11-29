/**
 * Unit tests for steam/library/resumeBreadcrumbs.ts. Since Phase 89 (89-16) the three writers are awaited calls to the
 * owner's resume op (`steamlib_resume`) and the mirror holds Rust's reply; what Rust does to the entry is pinned by
 * its goldens (`golden/resume`), so these tests assert the call (channel and args) and the mirror after the reply they
 * script, never a TS re-derivation of the entry.
 */
import type { SteamGameInfo } from 'common/types/steam'
import { RUST_STEAMLIB_RESUME } from 'common/types/sidecarTransport'
import { steamGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import {
  nextSteamLibraryTestRev,
  steamLibraryTestHandle
} from 'backend/testUtils/steamLibrarySeed'
import { createSteamLibShimFake } from 'backend/testUtils/steamLibShimFake'
import { createSteamLibraryState } from '../state'
import {
  clearSteamResumeBreadcrumb,
  getSteamResumeBreadcrumbAppIds,
  markSteamInstallIncomplete,
  markSteamNativeInstallStarted
} from '../library/resumeBreadcrumbs'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_t, k) => String(k) })
}))

const game = (
  appId: string,
  over: Partial<SteamGameInfo> = {}
): SteamGameInfo =>
  steamGameInfoFixture({ app_name: appId, title: `Game ${appId}`, ...over })

function setup() {
  const fake = createSteamLibShimFake()
  const libraryState = createSteamLibraryState()
  const deps = {
    requestRustInvoke: fake.requestRustInvoke,
    steamSession: { libraryState }
  }
  return { fake, deps, library: steamLibraryTestHandle(libraryState) }
}

describe('markSteamInstallIncomplete()', () => {
  it('sends markIncomplete and the mirror holds the entry Rust answered', async () => {
    const { fake, deps, library } = setup()
    library.set('730', game('730', { is_installed: true }))
    const answered = game('730', {
      is_installed: false,
      install: { steamResumePending: true }
    })
    fake.reply(RUST_STEAMLIB_RESUME, () => ({
      rev: nextSteamLibraryTestRev(),
      entry: answered
    }))

    await markSteamInstallIncomplete(deps, '730')

    expect(fake.calls).toEqual([
      {
        channel: RUST_STEAMLIB_RESUME,
        args: [{ appId: '730', op: 'markIncomplete' }]
      }
    ])
    expect(library.get('730')).toEqual(answered)
  })

  it('leaves the mirror alone when the owner holds no such entry', async () => {
    const { fake, deps, library } = setup()
    fake.reply(RUST_STEAMLIB_RESUME, () => ({ rev: 0, entry: null }))
    await expect(
      markSteamInstallIncomplete(deps, 'nonexistent')
    ).resolves.toBeUndefined()
    expect(library.size).toBe(0)
  })
})

describe('steamResumeInstalledAtStart breadcrumb field (todo 2026-11-09)', () => {
  it('markStarted carries installedAtStart true and clear sends the clear op', async () => {
    const { fake, deps } = setup()
    await markSteamNativeInstallStarted(deps, '730', {
      targetSteamappsDir: '/s/steamapps',
      installdir: 'csgo',
      installedAtStart: true
    })
    await clearSteamResumeBreadcrumb(deps, '730')
    expect(fake.calls.map((c) => c.args)).toEqual([
      [
        {
          appId: '730',
          op: 'markStarted',
          targetSteamappsDir: '/s/steamapps',
          installdir: 'csgo',
          installedAtStart: true
        }
      ],
      [{ appId: '730', op: 'clear' }]
    ])
  })

  it('a start without the flag sends installedAtStart false, never undefined', async () => {
    const { fake, deps } = setup()
    await markSteamNativeInstallStarted(deps, '730', {
      targetSteamappsDir: '/s/steamapps',
      installdir: 'csgo'
    })
    expect(fake.calls[0]?.args).toEqual([
      expect.objectContaining({ op: 'markStarted', installedAtStart: false })
    ])
  })

  it('markStarted resolves only after its reply is in the mirror (read-your-writes)', async () => {
    const { fake, deps, library } = setup()
    const answered = game('730', {
      install: {
        steamResumePending: true,
        steamResumeTargetSteamappsDir: '/s/steamapps',
        steamResumeInstalldir: 'csgo',
        steamResumeInstalledAtStart: true
      }
    })
    fake.reply(RUST_STEAMLIB_RESUME, () => ({
      rev: nextSteamLibraryTestRev(),
      entry: answered
    }))
    await markSteamNativeInstallStarted(deps, '730', {
      targetSteamappsDir: '/s/steamapps',
      installdir: 'csgo',
      installedAtStart: true
    })
    expect(library.get('730')?.install?.steamResumeInstalledAtStart).toBe(true)
    expect(getSteamResumeBreadcrumbAppIds(deps)).toEqual(['730'])
  })
})

describe('getSteamResumeBreadcrumbAppIds()', () => {
  it('reads the mirror: only an entry with both breadcrumb fields counts', () => {
    const { deps, library } = setup()
    library.set(
      '1',
      game('1', {
        install: {
          steamResumeInstalldir: 'a',
          steamResumeTargetSteamappsDir: '/s'
        }
      })
    )
    library.set('2', game('2', { install: { steamResumeInstalldir: 'b' } }))
    library.set('3', game('3'))
    expect(getSteamResumeBreadcrumbAppIds(deps)).toEqual(['1'])
  })
})

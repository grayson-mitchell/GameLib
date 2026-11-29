/**
 * The install and resume shims (Phase 89-16, D-01, D-02, D-10): each is one typed call to the owner, and the reply
 * `{ rev, entry }` is in the mirror before the promise resolves, so a caller that awaits its write reads it back.
 * What Rust does with each op is pinned by the owner's goldens, not here.
 */
import type { SteamGameInfo } from 'common/types/steam'
import {
  RUST_STEAMLIB_BRIDGE_INSTALLED,
  RUST_STEAMLIB_BRIDGE_UNINSTALLED,
  RUST_STEAMLIB_INSTALL_CLEAR,
  RUST_STEAMLIB_RESUME,
  RUST_STEAMLIB_UNINSTALL_OBSERVE
} from 'common/types/sidecarTransport'
import { steamGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { nextSteamLibraryTestRev } from 'backend/testUtils/steamLibrarySeed'
import { createSteamLibShimFake } from 'backend/testUtils/steamLibShimFake'
import { createSteamLibraryState } from '../../state'
import {
  steamlibBridgeInstalled,
  steamlibBridgeUninstalled,
  steamlibInstallClear,
  steamlibResume,
  steamlibUninstallObserve
} from '../libraryShims'
import { logWarning } from 'backend/logger'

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
  const steamSession = { libraryState: createSteamLibraryState() }
  return {
    fake,
    steamSession,
    mirror: steamSession.libraryState.library,
    deps: { requestRustInvoke: fake.requestRustInvoke, steamSession }
  }
}

describe('steamlibResume', () => {
  test('sends the resume op and the mirror holds the reply entry when it resolves', async () => {
    const { fake, mirror, deps } = setup()
    const entry = game('730', {
      install: { steamResumePending: true, steamResumeInstalldir: 'csgo' }
    })
    fake.reply(RUST_STEAMLIB_RESUME, () => ({
      rev: nextSteamLibraryTestRev(),
      entry
    }))

    const answered = await steamlibResume(deps, '730', {
      op: 'markStarted',
      targetSteamappsDir: '/s/steamapps',
      installdir: 'csgo',
      installedAtStart: true
    })

    expect(fake.calls).toEqual([
      {
        channel: RUST_STEAMLIB_RESUME,
        args: [
          {
            appId: '730',
            op: 'markStarted',
            targetSteamappsDir: '/s/steamapps',
            installdir: 'csgo',
            installedAtStart: true
          }
        ]
      }
    ])
    expect(answered).toEqual(entry)
    expect(mirror.get('730')).toEqual(entry)
  })

  test('the reply is applied before the promise resolves, not after a later tick', async () => {
    const { fake, mirror, deps } = setup()
    fake.reply(RUST_STEAMLIB_RESUME, async () => {
      await Promise.resolve()
      return { rev: nextSteamLibraryTestRev(), entry: game('730') }
    })
    const pending = steamlibResume(deps, '730', { op: 'clear' })
    expect(mirror.has('730')).toBe(false)
    await pending
    expect(mirror.has('730')).toBe(true)
  })

  test('a reply with an older rev does not regress a newer entry the mirror already holds', async () => {
    const { fake, mirror, deps } = setup()
    const older = nextSteamLibraryTestRev()
    const newer = nextSteamLibraryTestRev()
    mirror.applyFrame({
      rev: newer,
      full: false,
      upserts: [game('730', { title: 'newer' })],
      removed: []
    })
    fake.reply(RUST_STEAMLIB_RESUME, () => ({
      rev: older,
      entry: game('730', { title: 'older' })
    }))

    await steamlibResume(deps, '730', { op: 'clearPending' })

    expect(mirror.get('730')?.title).toBe('newer')
  })

  test('a reply for an entry the owner does not hold removes nothing the mirror has newer', async () => {
    const { fake, mirror, deps } = setup()
    mirror.applyFrame({
      rev: nextSteamLibraryTestRev(),
      full: false,
      upserts: [game('730')],
      removed: []
    })
    fake.reply(RUST_STEAMLIB_RESUME, () => ({ rev: 0, entry: null }))
    await steamlibResume(deps, '730', { op: 'markIncomplete' })
    expect(mirror.has('730')).toBe(true)
  })

  test('a Rust rejection propagates and the mirror is untouched (no TS fallback)', async () => {
    const { fake, mirror, deps } = setup()
    fake.reply(RUST_STEAMLIB_RESUME, () =>
      Promise.reject(new Error('no owner'))
    )
    await expect(steamlibResume(deps, '730', { op: 'clear' })).rejects.toThrow(
      'no owner'
    )
    expect(mirror.size).toBe(0)
  })

  test('a reply that is not { rev, entry } is logged by kind and not applied', async () => {
    const { fake, mirror, deps } = setup()
    fake.reply(RUST_STEAMLIB_RESUME, () => ({ rev: 'x', entry: 5 }))
    await expect(
      steamlibResume(deps, '730', { op: 'clear' })
    ).resolves.toBeNull()
    expect(mirror.size).toBe(0)
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(jest.mocked(logWarning).mock.calls[0]?.[0]).toContain(
      RUST_STEAMLIB_RESUME
    )
  })
})

describe('the install-group shims', () => {
  test('steamlibInstallClear sends the appId and applies the reply', async () => {
    const { fake, mirror, deps } = setup()
    const entry = game('10', { is_installed: false, install: {} })
    fake.reply(RUST_STEAMLIB_INSTALL_CLEAR, () => ({
      rev: nextSteamLibraryTestRev(),
      entry
    }))
    await steamlibInstallClear(deps, '10')
    expect(fake.calls).toEqual([
      { channel: RUST_STEAMLIB_INSTALL_CLEAR, args: [{ appId: '10' }] }
    ])
    expect(mirror.get('10')).toEqual(entry)
  })

  test('steamlibBridgeInstalled sends the install path and applies the reply', async () => {
    const { fake, mirror, deps } = setup()
    const entry = game('10', { is_installed: true })
    fake.reply(RUST_STEAMLIB_BRIDGE_INSTALLED, () => ({
      rev: nextSteamLibraryTestRev(),
      entry
    }))
    await steamlibBridgeInstalled(deps, '10', '/b/common/Game')
    expect(fake.calls).toEqual([
      {
        channel: RUST_STEAMLIB_BRIDGE_INSTALLED,
        args: [{ appId: '10', installPath: '/b/common/Game' }]
      }
    ])
    expect(mirror.get('10')?.is_installed).toBe(true)
  })

  test('steamlibBridgeUninstalled sends the appId and applies the reply', async () => {
    const { fake, mirror, deps } = setup()
    const entry = game('10', { is_installed: false, install: {} })
    fake.reply(RUST_STEAMLIB_BRIDGE_UNINSTALLED, () => ({
      rev: nextSteamLibraryTestRev(),
      entry
    }))
    await steamlibBridgeUninstalled(deps, '10')
    expect(fake.calls).toEqual([
      { channel: RUST_STEAMLIB_BRIDGE_UNINSTALLED, args: [{ appId: '10' }] }
    ])
    expect(mirror.get('10')?.is_installed).toBe(false)
  })
})

describe('steamlibUninstallObserve', () => {
  test('gathers the roots and sends one call with the source and the bridge flag', async () => {
    const { fake, steamSession, mirror } = setup()
    const entry = game('10', { is_installed: false, install: {} })
    fake.reply(RUST_STEAMLIB_UNINSTALL_OBSERVE, () => ({
      rev: nextSteamLibraryTestRev(),
      entry
    }))
    const deps = {
      requestRustInvoke: fake.requestRustInvoke,
      steamSession,
      config: {
        getSettings: () => ({ defaultSteamPath: "'/steam'" })
      },
      stores: {
        steam: { steamMetadataStore: { get: () => undefined } }
      },
      // The bottle roots do not resolve on this fake host; `pollRootsFor` records them as null (best effort).
      steamBottle: {
        getSteamBottleSettings: () => {
          throw new Error('no bottle')
        }
      },
      paths: {}
    }
    await steamlibUninstallObserve(deps as never, '10', 'native')
    expect(fake.calls).toHaveLength(1)
    expect(fake.calls[0]?.channel).toBe(RUST_STEAMLIB_UNINSTALL_OBSERVE)
    expect(fake.calls[0]?.args).toEqual([
      {
        appId: '10',
        source: 'native',
        roots: expect.objectContaining({ steamRoot: '/steam' }),
        bridgeAuthoritative: false
      }
    ])
    expect(mirror.get('10')).toEqual(entry)
  })
})

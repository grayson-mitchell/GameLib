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
  steamlibUninstallObserve
} from '../libraryShims'
import * as logger from 'backend/logger'

beforeEach(() => {
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
})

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

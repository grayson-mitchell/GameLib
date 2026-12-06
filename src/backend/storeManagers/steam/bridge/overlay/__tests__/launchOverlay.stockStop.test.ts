/**
 * Debug steam-fallback-engine-relaunch (item 2 of the 2026-12-03 relaunch todo; twin of a947febd2).
 *
 * `prepareTcpOverlay` stops the bottle's STOCK CrossOver wineserver before the game's wine client spawns, because the
 * engine pre-flight's `wine --demo-status` probe boots that server and leaves it up for about 3 s. The stop used to be
 * skipped for every built-in-engine launch on the assumption that "a different wine build never shares the probe's
 * server". The assumption is false in the way that matters: the Staging client does not join the server, it exits 1 at
 * once ("wine client error:0: version mismatch 1809/965", reproduced by hand with the real binaries), which the monitor
 * reports as "launcher exited before any game process matched".
 *
 * The probe runs only when the decision pre-flights CrossOver: an engine OVERRIDE to a pin or a Wine Manager build is
 * never probed (decision/launch.rs), and `cx-missing` has no CrossOver to probe. So the stop is owed exactly when the
 * selection is CrossOver, or a built-in engine chosen BECAUSE the probe said expired / broken / inconclusive. The
 * engine switch's own kill does not cover it: it only runs on a real engine change (crossover -> pinned, launch 1),
 * and a relaunch finds the marker already on the pin.
 */
import type { GameSettings } from 'common/types'
import type { EngineSelection } from 'common/types/engine'
import { engineSelectionView } from 'backend/enginewine/selectionView'
import * as lifecycle from '../../../bridgeBottleLifecycle'
import { DRM_END_SESSION_TIMEOUT_MS } from '../../drm/drmLaunchSetup'
import { prepareTcpOverlay } from '../launchOverlay'
import { at } from '../../../__tests__/fixtures/indexed'

// A spy, not jest.mock: the backend DI ceilings (meta/backendDiCeilings) are shrink-only on jest.mock calls.
const stop = jest.spyOn(lifecycle, 'endPerGameBridgeBottleSessionWith')

let counter = 910000
const freshId = () => String(++counter)

const ENGINE = {
  wineBin: '/e/bin/wine',
  wineserverBin: '/e/bin/wineserver',
  label: 'Built-in engine wine-staging-11.20',
  version: '11.20',
  dxvk: null
}
const pinned = (
  reason:
    | 'cx-missing'
    | 'cx-expired'
    | 'cx-broken'
    | 'cx-inconclusive'
    | 'override'
): EngineSelection => ({
  kind: 'pinned',
  pinId: 'wine-staging-11.20',
  reason,
  ...ENGINE
})
const wineManager = (
  reason: 'override' | 'cx-inconclusive'
): EngineSelection => ({
  kind: 'wine-manager',
  managerVersion: '11.20',
  reason,
  ...ENGINE
})
const crossover = (
  reason: 'cx-healthy' | 'cx-inconclusive' | 'override'
): EngineSelection => ({
  kind: 'crossover',
  reason,
  crossoverBuild: '26.3.0.39832',
  binDir: '/cx/bin'
})

function makeGame(appId: string) {
  return {
    appId,
    deps: {
      paths: {
        appFolder: '/tmp/GameLib',
        userHome: '/tmp/home',
        builtOverlayShimPath: '/tmp/overlay_shim.dylib'
      },
      steamLaunchRuntime: {
        drmRunners: {
          setOverlayBridgeRunner: jest.fn(() => true),
          clearDrmBridgeRunner: jest.fn()
        }
      }
    },
    getGameInfo: jest.fn(() => ({})),
    findGameInfo: jest.fn(),
    restorePinEngine: jest.fn()
  }
}

const bottleFor = (id: string) => `GameLibSteamBridge-${id}`
const settingsFor = (id: string): GameSettings =>
  ({
    wineCrossoverBottle: bottleFor(id),
    wineVersion: { type: 'crossover', bin: '/cx/bin/wine', name: 'CrossOver' }
  }) as unknown as GameSettings

/** One launch's prepareTcpOverlay with the overlay off, so only the stop logic runs. */
async function launch(
  id: string,
  sel: EngineSelection | undefined,
  previousRunner?: unknown
) {
  if (sel) engineSelectionView.apply(id, sel)
  const game = makeGame(id)
  return prepareTcpOverlay(
    game as never,
    settingsFor(id),
    previousRunner as never,
    { overlayOff: true }
  )
}

beforeEach(() => {
  // resetMocks is on: a spy needs its implementation again for every test.
  stop.mockResolvedValue(true)
  engineSelectionView.reset()
})

describe('prepareTcpOverlay: the probe-started stock wineserver is stopped before the client spawns', () => {
  describe('built-in engine chosen because the CrossOver pre-flight said so (the probe ran)', () => {
    test.each([
      ['pinned, cx-expired', () => pinned('cx-expired')],
      ['pinned, cx-broken', () => pinned('cx-broken')],
      ['pinned, cx-inconclusive', () => pinned('cx-inconclusive')],
      ['wine-manager, cx-inconclusive', () => wineManager('cx-inconclusive')]
    ])(
      '%s: ends the stock wineserver (bin dir undefined)',
      async (_n, make) => {
        const id = freshId()
        await launch(id, make())
        expect(stop).toHaveBeenCalledTimes(1)
        expect(stop).toHaveBeenCalledWith(
          expect.anything(),
          id,
          bottleFor(id),
          undefined,
          DRM_END_SESSION_TIMEOUT_MS
        )
      }
    )

    test('a relaunch (marker already on the pin, no engine change) still gets the stop: it does not depend on a switch', async () => {
      const id = freshId()
      await launch(id, pinned('cx-expired'))
      await launch(id, pinned('cx-expired'))
      expect(stop).toHaveBeenCalledTimes(2)
      for (const call of stop.mock.calls) expect(call[3]).toBeUndefined()
    })

    test('after a previous clone runner: the clone is stopped with its own bin dir first, then the stock server', async () => {
      const id = freshId()
      await launch(id, pinned('cx-expired'), {
        kind: 'overlay',
        runner: { runnerDir: '/ov/runner', cxRoot: '/ov/runner/CrossOver' }
      })
      expect(stop).toHaveBeenCalledTimes(2)
      expect(at(stop.mock.calls, 0)[3]).toBe('/ov/runner/CrossOver/bin')
      expect(at(stop.mock.calls, 1)[3]).toBeUndefined()
    })
  })

  describe('built-in engine with no probe behind it: nothing of CrossOver is running, so nothing is stopped', () => {
    test.each([
      ['pinned override', () => pinned('override')],
      ['wine-manager override', () => wineManager('override')],
      ['pinned, cx-missing (no CrossOver to ask)', () => pinned('cx-missing')]
    ])('%s', async (_n, make) => {
      const id = freshId()
      await launch(id, make())
      expect(stop).not.toHaveBeenCalled()
    })

    test('no selection registered and settings that are not CrossOver: unchanged, no stop', async () => {
      const id = freshId()
      const game = makeGame(id)
      await prepareTcpOverlay(
        game as never,
        {
          ...settingsFor(id),
          wineVersion: { type: 'wine', bin: '/e/bin/wine', name: 'e' }
        } as unknown as GameSettings,
        undefined,
        { overlayOff: true }
      )
      expect(stop).not.toHaveBeenCalled()
    })
  })

  describe('CrossOver launches (a947febd2), pinned here because no other test covers prepareTcpOverlay at HEAD', () => {
    test.each([
      ['cx-healthy', () => crossover('cx-healthy')],
      ['override', () => crossover('override')],
      ['cx-inconclusive', () => crossover('cx-inconclusive')]
    ])('%s: ends the stock wineserver once', async (_n, make) => {
      const id = freshId()
      await launch(id, make())
      expect(stop).toHaveBeenCalledTimes(1)
      expect(stop).toHaveBeenCalledWith(
        expect.anything(),
        id,
        bottleFor(id),
        undefined,
        DRM_END_SESSION_TIMEOUT_MS
      )
    })
  })
})

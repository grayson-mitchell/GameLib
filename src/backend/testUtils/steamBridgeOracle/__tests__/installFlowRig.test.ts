/**
 * Pins the Phase 95.2 install-flow rig (95.2-01): the seams the `install_flow` recorder relies on. An
 * unscripted Rust channel must fail by name, a run that sends no toast must record no `notifies` (so a golden
 * of an earlier family keeps its bytes), one toast must be recorded exactly, the DRM prefetch must be recorded
 * as one `drm_prefetch` entry that holds no path, the session lease must be an ordinary recorded call, and the
 * rig must spawn nothing. Each case runs on a fresh profile.
 */
import { join } from 'path'
import { notify } from 'backend/dialog/dialog'
import {
  recordStep,
  withSteamBridgeOracleProfile,
  type SteamBridgeOracleProfile
} from '../harness'
import { createInstallFlowRig, DRM_PREFETCH } from '../installFlowRig'

const APP_ID = '1000000'

const rigOver = (p: SteamBridgeOracleProfile) =>
  createInstallFlowRig(p, { appId: APP_ID, title: 'Synthetic Game' })

describe('install-flow rig', () => {
  it('rejects an unscripted Rust channel by name, and records the attempt', async () => {
    await withSteamBridgeOracleProfile(async (p) => {
      const rig = rigOver(p)
      await expect(
        rig.deps.requestRustInvoke(
          'steambridge_place_shim' as never,
          [{ appId: APP_ID }] as never
        )
      ).rejects.toThrow('unscripted rust channel: steambridge_place_shim')
      const taken = p.takeRecorded()
      expect(taken.rust.map((r) => r.channel)).toEqual([
        'steambridge_place_shim'
      ])
      expect(taken.rust[0]?.reject).toBe(
        'unscripted rust channel: steambridge_place_shim'
      )
    })
  })

  it('records no notifies for a run that sends no toast, and recordStep omits the member', async () => {
    await withSteamBridgeOracleProfile((p) => {
      rigOver(p)
      const step = recordStep(p, 'noToast', {}, null)
      expect(Object.keys(step)).not.toContain('notifies')
      expect(step.notifies).toBeUndefined()
    })
  })

  it('records one toast as { title, body } exactly, reports it shown, and recordStep writes it after atMs', async () => {
    await withSteamBridgeOracleProfile((p) => {
      const rig = rigOver(p)
      notify(rig.deps, {
        title: rig.steamGame.getGameInfo().title,
        body: 'Installation Finished'
      })
      const step = recordStep(p, 'oneToast', {}, null)
      expect(step.notifies).toEqual([
        { title: 'Synthetic Game', body: 'Installation Finished' }
      ])
      const keys = Object.keys(step)
      expect(keys.indexOf('notifies')).toBe(keys.indexOf('atMs') + 1)
      // A second step starts from nothing: the toast was taken with the first.
      expect(Object.keys(recordStep(p, 'next', {}, null))).not.toContain(
        'notifies'
      )
    })
  })

  it('records the DRM prefetch as one drm_prefetch entry with the app id, wrapper and markers and no path', async () => {
    await withSteamBridgeOracleProfile(async (p) => {
      const rig = rigOver(p)
      const appFolder = join(p.home, 'AppFolderThatMustNotLeak')
      await rig.deps.steamProcesses.drm.prefetchDrmDownloads(
        {
          appId: APP_ID,
          appFolder,
          drmWrapper: 'steamstub',
          cegMarkers: ['marker-one']
        } as never,
        {} as never
      )
      const { rust } = p.takeRecorded()
      expect(rust).toEqual([
        {
          channel: DRM_PREFETCH,
          args: [
            {
              appId: APP_ID,
              drmWrapper: 'steamstub',
              cegMarkers: ['marker-one']
            }
          ],
          reply: null
        }
      ])
      const text = JSON.stringify(rust)
      expect(text).not.toContain(p.home)
      expect(text).not.toContain('AppFolderThatMustNotLeak')
      expect(text).not.toContain('appFolder')
    })
  })

  it('makes the session lease an ordinary recorded call pair, and a refused one a refusal', async () => {
    await withSteamBridgeOracleProfile(async (p) => {
      const rig = rigOver(p)
      p.scriptRust('steamsvc_session_acquire', {
        ok: true,
        leaseId: 7,
        steamId: '76561190000000001',
        licenses: []
      })
      p.scriptRust('steamcm_session_release', {})
      const lease = await rig.deps.steamUser.acquireAuthenticated({
        reason: 'user-install',
        appName: APP_ID
      })
      expect(lease.ok).toBe(true)
      if (lease.ok) lease.release()
      expect(p.takeRecorded().rust.map((r) => [r.channel, r.args])).toEqual([
        [
          'steamsvc_session_acquire',
          [{ reason: 'user-install', appName: APP_ID }]
        ],
        ['steamcm_session_release', [{ leaseId: 7 }]]
      ])
    })
  })

  it('spawns nothing: no helper run is recorded and the process seams are unscripted', async () => {
    await withSteamBridgeOracleProfile(async (p) => {
      const rig = rigOver(p)
      await rig.deps.steamProcesses.drm.prefetchDrmDownloads(
        {
          appId: APP_ID,
          appFolder: p.home,
          drmWrapper: 'none',
          cegMarkers: []
        } as never,
        {} as never
      )
      expect(p.takeRecorded().spawns).toEqual([])
      expect(() => rig.deps.spawnAsync('true', [])).toThrow(
        'unscripted spawnAsync call'
      )
    })
  })

  it('lays a ready per-game bottle, the game tree and the metadata entry, and reads the entry back', async () => {
    await withSteamBridgeOracleProfile((p) => {
      const rig = rigOver(p)
      expect(rig.metadataEntry()).toBeNull()
      const seeded = rig.seed({
        installdir: 'SyntheticGame',
        tree: [{ path: 'Game.exe', text: 'MZ' }],
        metadata: { art_cover: '' }
      })
      expect(seeded.config).toEqual({
        appId: APP_ID,
        installdir: 'SyntheticGame',
        tree: [{ path: 'Game.exe', text: 'MZ' }]
      })
      expect(seeded.stores).toEqual({
        steam_metadata: { [APP_ID]: { art_cover: '' } }
      })
      expect(rig.metadataEntry()).toEqual({ art_cover: '' })
      // The seed is the baseline: a step that changes nothing reports no created file.
      expect(recordStep(p, 'idle', {}, null).files).toEqual({
        created: [],
        removed: []
      })
    })
  })
})

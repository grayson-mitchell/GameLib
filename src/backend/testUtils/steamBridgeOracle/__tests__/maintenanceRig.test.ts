/**
 * Pins the Phase 95.3 maintenance rig (95.3-01): the seams the `update_flow`, `verify_flow` and `uninstall_flow`
 * recorders rely on. An unscripted Rust channel must fail by name, the running seam must move the bottle's process
 * monitor, the in-flight seam must put an entry in the join table, the DRM prefetch must be recorded as one
 * `drm_prefetch` entry that holds no path, the free-disk read must be recorded as one `disk_free` entry in true call
 * order and answer the scripted bytes, the rig must spawn nothing, and a toast must be recorded as rendered English.
 * Each case runs on a fresh profile.
 */
import i18next from 'i18next'
import { join } from 'path'
import { existsSync } from 'fs'
import { notify } from 'backend/dialog/dialog'
import { getDiskInfo_unix } from 'backend/utils/filesystem/unix'
import { Path } from 'backend/schemas'
import {
  withSteamBridgeOracleProfile,
  type SteamBridgeOracleProfile
} from '../harness'
import {
  createMaintenanceRig,
  DISK_FREE,
  DRM_PREFETCH,
  initMaintenanceI18n
} from '../maintenanceRig'

// The backend jest project shadows i18next with a key-echoing mock; the toast proof needs the real one.
jest.unmock('i18next')

const LOCALES_DIR = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  '..',
  'public',
  'locales'
)

const APP_ID = '1000000'
const TITLE = 'Synthetic Game'
const GIB = 1024 ** 3

const rigOver = (p: SteamBridgeOracleProfile, freeBytes?: number) =>
  createMaintenanceRig(p, {
    appId: APP_ID,
    title: TITLE,
    ...(freeBytes === undefined ? {} : { freeBytes })
  })

describe('maintenance rig', () => {
  beforeAll(async () => {
    await initMaintenanceI18n(LOCALES_DIR)
  })

  it('rejects an unscripted Rust channel by name, and records the attempt', async () => {
    await withSteamBridgeOracleProfile(async (p) => {
      const rig = rigOver(p)
      await expect(
        rig.deps.requestRustInvoke(
          'steaminstall_cancel' as never,
          [{ appId: APP_ID }] as never
        )
      ).rejects.toThrow('unscripted rust channel: steaminstall_cancel')
      const taken = p.takeRecorded()
      expect(taken.rust.map((r) => r.channel)).toEqual(['steaminstall_cancel'])
      expect(taken.rust[0]?.reject).toBe(
        'unscripted rust channel: steaminstall_cancel'
      )
    })
  })

  it('makes the bottle monitor answer a phase while running and none when not', async () => {
    await withSteamBridgeOracleProfile((p) => {
      const rig = rigOver(p)
      const phase = () =>
        rig.deps.steamLaunchRuntime.monitors.getBottleProcessMonitorPhase(
          APP_ID
        )
      expect(phase()).toBeNull()
      rig.setRunning(true)
      expect(phase()).not.toBeNull()
      rig.setRunning(false)
      expect(phase()).toBeNull()
    })
  })

  it('puts an entry in nativeInstallsInFlight with setInFlight and takes it out with null', async () => {
    await withSteamBridgeOracleProfile((p) => {
      const rig = rigOver(p)
      const table = rig.deps.steamSession.gameSession.nativeInstallsInFlight
      expect(table.has(APP_ID)).toBe(false)
      const entry = {
        promise: Promise.resolve({ status: 'done' as const }),
        aborted: false
      }
      rig.setInFlight(entry)
      expect(table.get(APP_ID)).toBe(entry)
      rig.setInFlight(null)
      expect(table.has(APP_ID)).toBe(false)
    })
  })

  it('records the DRM prefetch as one drm_prefetch entry with the app id, wrapper and markers and no path', async () => {
    await withSteamBridgeOracleProfile(async (p) => {
      const rig = rigOver(p)
      await rig.deps.steamProcesses.drm.prefetchDrmDownloads(
        {
          appId: APP_ID,
          appFolder: join(p.home, 'AppFolderThatMustNotLeak'),
          drmWrapper: 'steamstub',
          cegMarkers: ['marker-one']
        },
        {} as never
      )
      const { rust } = p.takeRecorded()
      expect(rust).toHaveLength(1)
      expect(rust[0]?.channel).toBe(DRM_PREFETCH)
      expect(rust[0]?.args).toEqual([
        { appId: APP_ID, drmWrapper: 'steamstub', cegMarkers: ['marker-one'] }
      ])
      expect(JSON.stringify(rust)).not.toContain(p.home)
      expect(JSON.stringify(rust)).not.toContain('AppFolderThatMustNotLeak')
    })
  })

  it('records the free-disk read as one disk_free entry in call order and answers the scripted bytes', async () => {
    await withSteamBridgeOracleProfile(async (p) => {
      const rig = rigOver(p)
      p.scriptRust('steaminstall_cancel', {})
      p.scriptRust('steamlib_update_invalidate', {})
      await rig.deps.requestRustInvoke(
        'steaminstall_cancel' as never,
        [{ appId: APP_ID }] as never
      )
      rig.setFreeBytes(7 * GIB)
      const seeded = rig.seed({ installdir: 'SyntheticGame' })
      // The real TS read: `getDiskInfo`'s unix arm runs `df -P -k <dir>` through the deps' runner.
      const disk = await getDiskInfo_unix(
        rig.deps,
        Path.parse(seeded.steamappsDir)
      )
      await rig.deps.requestRustInvoke(
        'steamlib_update_invalidate' as never,
        [{ appId: APP_ID }] as never
      )
      expect(disk.freeSpace).toBe(7 * GIB)
      const { rust } = p.takeRecorded()
      expect(rust.map((r) => r.channel)).toEqual([
        'steaminstall_cancel',
        DISK_FREE,
        'steamlib_update_invalidate'
      ])
      expect(rust[1]?.args).toEqual([{ path: seeded.steamappsDir }])
      expect(rust[1]?.reply).toEqual({ freeBytes: 7 * GIB })
    })
  })

  it('spawns nothing for real: a process run other than the df read rejects by name and is not recorded as a spawn', async () => {
    await withSteamBridgeOracleProfile(async (p) => {
      const rig = rigOver(p)
      await expect(rig.deps.runner.run('wineserver', ['-k'])).rejects.toThrow(
        'unscripted process run: wineserver -k'
      )
      await rig.deps.runner.run('df', ['-P', '-k', p.home])
      expect(p.takeRecorded().spawns).toEqual([])
    })
  })

  it('records a toast as { title, body } with the English the user reads', async () => {
    await withSteamBridgeOracleProfile((p) => {
      const rig = rigOver(p)
      notify(rig.deps, {
        title: rig.steamGame.getGameInfo().title,
        // eslint-disable-next-line import-x/no-named-as-default-member
        body: i18next.t('gamelib:steam.update.finished')
      })
      expect(p.takeRecorded().notifies).toEqual([
        { title: TITLE, body: 'Update finished' }
      ])
    })
  })

  it('seeds the bottle, the mirror entry, the update state and the metadata entry, and lays no bottle when told not to', async () => {
    await withSteamBridgeOracleProfile((p) => {
      const rig = rigOver(p)
      const state = {
        appId: APP_ID,
        kind: 'bridge' as const,
        state: 'stale' as const,
        installedBuild: '100',
        targetBuild: '200',
        branch: 'public',
        checkedAt: 1
      }
      const seeded = rig.seed({
        installdir: 'SyntheticGame',
        tree: [{ path: 'Game.exe', text: 'MZ' }],
        metadata: { art_cover: '' },
        updateState: state
      })
      expect(existsSync(join(seeded.gameDir, 'Game.exe'))).toBe(true)
      expect(
        existsSync(join(seeded.steamappsDir, `appmanifest_${APP_ID}.acf`))
      ).toBe(true)
      expect(rig.steamGame.getGameInfo().title).toBe(TITLE)
      expect(rig.steamGame.findGameInfo()?.title).toBe(TITLE)
      expect(
        rig.deps.steamSession.libraryState.library.updateState(APP_ID)
      ).toEqual(state)
      expect(rig.metadataEntry()).toEqual({ art_cover: '' })
      expect(seeded.stores.steamUpdateOwner?.[APP_ID]).toEqual({
        state,
        picsAt: 1
      })
      expect(seeded.library[APP_ID]).toMatchObject({ title: TITLE })
    })
    await withSteamBridgeOracleProfile((p) => {
      const rig = rigOver(p)
      const seeded = rig.seed({ installdir: 'SyntheticGame', bottle: false })
      expect(existsSync(seeded.bottleDir)).toBe(false)
      expect(seeded.config.bottle).toBe(false)
      expect(rig.metadataEntry()).toBeNull()
    })
  })
})

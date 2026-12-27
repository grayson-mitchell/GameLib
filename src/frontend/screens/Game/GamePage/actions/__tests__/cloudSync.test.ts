/**
 * Phase 100 (D-03, D-21): cloudSync is pure apart from `window.api`, which each
 * test assigns, and the injected `syncSaves`. Mock-free.
 */
import type { SyncDirection } from 'common/types'
import type { GOGCloudSavesLocation } from 'common/types/gog'
import {
  cloudSavesPathMissing,
  cloudSavesValue,
  executeCloudSync,
  needsForceConfirm,
  resolveCloudSavePaths,
  SYNC_TYPES
} from '../cloudSync'

const api = {
  getDefaultSavePath: jest.fn(),
  syncGOGSaves: jest.fn(),
  logError: jest.fn(),
  logInfo: jest.fn()
}

beforeEach(() => {
  jest.resetAllMocks()
  ;(globalThis as unknown as { window: { api: typeof api } }).window = {
    api
  }
})

const gogLocation = (location: string): GOGCloudSavesLocation => ({
  name: 'saves',
  location
})

describe('cloudSavesValue', () => {
  it('reads each state', () => {
    expect(cloudSavesValue({ supported: false })).toBe('unsupported')
    expect(cloudSavesValue({ supported: true, isSyncing: true })).toBe(
      'syncing'
    )
    expect(cloudSavesValue({ supported: true, autoSync: true })).toBe('auto')
    expect(cloudSavesValue({ supported: true, autoSync: false })).toBe('manual')
  })

  it('unsupported outranks syncing', () => {
    expect(cloudSavesValue({ supported: false, isSyncing: true })).toBe(
      'unsupported'
    )
  })
})

describe('needsForceConfirm', () => {
  it('confirms only the two overwriting commands (T-100-14)', () => {
    expect(needsForceConfirm('--force-download')).toBe(true)
    expect(needsForceConfirm('--force-upload')).toBe(true)
    expect(needsForceConfirm('--skip-upload')).toBe(false)
    expect(needsForceConfirm('--skip-download')).toBe(false)
  })

  it('lists exactly the four commands, two of them forced', () => {
    expect(SYNC_TYPES).toHaveLength(4)
    expect(SYNC_TYPES.filter(needsForceConfirm)).toHaveLength(2)
  })
})

describe('cloudSavesPathMissing', () => {
  it('legendary needs a saves path', () => {
    expect(
      cloudSavesPathMissing({
        runner: 'legendary',
        savesPath: '',
        gogSaves: [],
        resolvedNone: true
      })
    ).toBe(true)
    expect(
      cloudSavesPathMissing({
        runner: 'legendary',
        savesPath: '/saves',
        gogSaves: [],
        resolvedNone: true
      })
    ).toBe(false)
  })

  it('gog needs a location with a path', () => {
    expect(
      cloudSavesPathMissing({
        runner: 'gog',
        savesPath: '',
        gogSaves: [gogLocation('')],
        resolvedNone: true
      })
    ).toBe(true)
    expect(
      cloudSavesPathMissing({
        runner: 'gog',
        savesPath: '',
        gogSaves: [gogLocation('/saves')],
        resolvedNone: true
      })
    ).toBe(false)
  })

  it('a folder nobody has worked out yet is not missing (G-100-8)', () => {
    expect(
      cloudSavesPathMissing({
        runner: 'gog',
        savesPath: '',
        gogSaves: [],
        resolvedNone: false
      })
    ).toBe(false)
    expect(
      cloudSavesPathMissing({
        runner: 'legendary',
        savesPath: '',
        gogSaves: [],
        resolvedNone: false
      })
    ).toBe(false)
  })
})

describe('resolveCloudSavePaths', () => {
  it('gog returns a saved location without a lookup', async () => {
    const saved = [gogLocation('/mine')]

    await expect(
      resolveCloudSavePaths({
        appName: 'g1',
        runner: 'gog',
        savesPath: '',
        gogSaves: saved
      })
    ).resolves.toEqual({ savesPath: '', gogSaves: saved, fresh: false })
    expect(api.getDefaultSavePath).not.toHaveBeenCalled()
  })

  it('gog with nothing saved looks up the default', async () => {
    const defaults = [gogLocation('/s')]
    api.getDefaultSavePath.mockResolvedValue(defaults)

    await expect(
      resolveCloudSavePaths({
        appName: 'g1',
        runner: 'gog',
        savesPath: '',
        gogSaves: []
      })
    ).resolves.toEqual({ savesPath: '', gogSaves: defaults, fresh: true })
    expect(api.getDefaultSavePath).toHaveBeenCalledWith('g1', 'gog', [])
  })

  it.each([[[{ name: '', location: '' }]], [[]]])(
    'gog answers null when the lookup finds no folder (%j)',
    async (answer) => {
      api.getDefaultSavePath.mockResolvedValue(answer)

      await expect(
        resolveCloudSavePaths({
          appName: 'g1',
          runner: 'gog',
          savesPath: '',
          gogSaves: []
        })
      ).resolves.toBeNull()
    }
  )

  it('legendary with an empty savesPath looks up the default', async () => {
    api.getDefaultSavePath.mockResolvedValue('/s')

    await expect(
      resolveCloudSavePaths({
        appName: 'e1',
        runner: 'legendary',
        savesPath: '',
        gogSaves: []
      })
    ).resolves.toEqual({ savesPath: '/s', gogSaves: [], fresh: true })
    expect(api.getDefaultSavePath).toHaveBeenCalledWith('e1', 'legendary', [])
  })

  it('legendary answers null when the lookup finds no folder', async () => {
    api.getDefaultSavePath.mockResolvedValue('')

    await expect(
      resolveCloudSavePaths({
        appName: 'e1',
        runner: 'legendary',
        savesPath: '',
        gogSaves: []
      })
    ).resolves.toBeNull()
  })

  it('another runner keeps its persisted values and looks nothing up', async () => {
    await expect(
      resolveCloudSavePaths({
        appName: 'n1',
        runner: 'nile',
        savesPath: '',
        gogSaves: []
      })
    ).resolves.toEqual({ savesPath: '', gogSaves: [], fresh: false })
    expect(api.getDefaultSavePath).not.toHaveBeenCalled()
  })

  it('lets a failed lookup reject, so the hook owns the catch', async () => {
    api.getDefaultSavePath.mockRejectedValue(new Error('offline'))

    await expect(
      resolveCloudSavePaths({
        appName: 'g1',
        runner: 'gog',
        savesPath: '',
        gogSaves: []
      })
    ).rejects.toThrow('offline')
  })
})

describe('executeCloudSync', () => {
  const syncType = '--skip-upload' as SyncDirection

  it("gog with no saved locations asks for the default, syncs and keeps gogdl's output out of the log", async () => {
    const defaults = [gogLocation('/default')]
    api.getDefaultSavePath.mockResolvedValue(defaults)
    api.syncGOGSaves.mockResolvedValue('some stderr')
    const syncSaves = jest.fn()

    await executeCloudSync({
      appName: 'g1',
      runner: 'gog',
      syncType,
      savesPath: '',
      gogSaves: [],
      syncSaves
    })

    expect(api.getDefaultSavePath).toHaveBeenCalledWith('g1', 'gog', [])
    expect(api.syncGOGSaves).toHaveBeenCalledWith(defaults, 'g1', syncType)
    // gamelib.log is a file a person can upload, and this text is unredacted (T-99-14).
    expect(api.logInfo.mock.calls).toEqual([['GOG save sync finished']])
    expect(api.logError).not.toHaveBeenCalled()
    expect(syncSaves).not.toHaveBeenCalled()
  })

  it('gog with saved locations skips the default lookup', async () => {
    const saved = [gogLocation('/mine')]
    api.syncGOGSaves.mockResolvedValue('')

    await executeCloudSync({
      appName: 'g1',
      runner: 'gog',
      syncType,
      savesPath: '',
      gogSaves: saved,
      syncSaves: jest.fn()
    })

    expect(api.getDefaultSavePath).not.toHaveBeenCalled()
    expect(api.syncGOGSaves).toHaveBeenCalledWith(saved, 'g1', syncType)
  })

  it('legendary with an empty savesPath asks for the default and syncs through the injected helper', async () => {
    api.getDefaultSavePath.mockResolvedValue('/default/saves')
    const syncSaves = jest.fn().mockResolvedValue('')

    await executeCloudSync({
      appName: 'e1',
      runner: 'legendary',
      syncType,
      savesPath: '',
      gogSaves: [],
      syncSaves
    })

    expect(api.getDefaultSavePath).toHaveBeenCalledWith('e1', 'legendary', [])
    expect(syncSaves).toHaveBeenCalledWith(
      '/default/saves',
      'e1',
      'legendary',
      syncType
    )
  })

  it('rejects when the sync rejects, so the row owns the failure', async () => {
    const syncSaves = jest.fn().mockRejectedValue(new Error('boom'))

    await expect(
      executeCloudSync({
        appName: 'e1',
        runner: 'legendary',
        syncType,
        savesPath: '/saves',
        gogSaves: [],
        syncSaves
      })
    ).rejects.toThrow('boom')
  })
})

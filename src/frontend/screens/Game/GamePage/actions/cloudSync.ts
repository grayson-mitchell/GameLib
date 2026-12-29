import { create } from 'zustand'
import { subscribeWithSelector } from 'zustand/middleware'
import { isStore } from 'common/storeCapabilities'
import type { Runner, SyncDirection } from 'common/types'
import type { GOGCloudSavesLocation } from 'common/types/gog'
import useSetting from 'frontend/hooks/useSetting'
import { bindStoreHooks, registerStoreForReset } from 'frontend/state/storeKit'
import { reportRowActionFailure } from './rowAction'

/**
 * Phase 100 (D-03, D-21): the Cloud saves row's pure helpers and its sync
 * runner. The runner is the try-block body CloudSavesSync's `executeSync` held,
 * moved here with the renderer's `syncSaves` helper injected so this module
 * never imports `frontend/helpers`. It lets a rejection propagate: the row's
 * `useRowAction` owns the failure state and shows fixed text instead of the
 * old error dialog (D-12, D-18).
 *
 * G-100-8: a game's saves folder is worked out only when something needs it.
 * The lookup is click-driven (`useCloudSavePaths().ensure()`, never an effect),
 * because the Legendary lookup runs legendary and may verify the Wine prefix.
 */

/** The four existing sync commands, in the order the Sync now menu lists them. */
export const SYNC_TYPES = [
  '--skip-upload',
  '--skip-download',
  '--force-download',
  '--force-upload'
] as const satisfies readonly SyncDirection[]

export type CloudSavesValue = 'unsupported' | 'syncing' | 'auto' | 'manual'

/**
 * Which value the Cloud saves row reads. These are the states that exist
 * today; no last-sync time is recorded anywhere, so none is invented (D-21).
 */
export function cloudSavesValue({
  supported,
  isSyncing,
  autoSync
}: {
  supported: boolean
  isSyncing?: boolean
  autoSync?: boolean
}): CloudSavesValue {
  if (!supported) return 'unsupported'
  if (isSyncing) return 'syncing'
  return autoSync ? 'auto' : 'manual'
}

/** Force download erases local saves and force upload overwrites the cloud's. */
export function needsForceConfirm(syncType: string): boolean {
  return syncType === '--force-download' || syncType === '--force-upload'
}

/**
 * True when the game has no saves folder to sync with. A folder nobody has
 * worked out yet is not missing (G-100-8): it is missing only once a lookup
 * found nothing (`resolvedNone`) and none is saved. Legendary needs a path, GOG
 * needs at least one location with a path.
 */
export function cloudSavesPathMissing({
  runner,
  savesPath,
  gogSaves,
  resolvedNone
}: {
  runner: Runner
  savesPath: string
  gogSaves: GOGCloudSavesLocation[]
  resolvedNone: boolean
}): boolean {
  return (
    resolvedNone &&
    ((isStore(runner, 'legendary') && savesPath === '') ||
      (isStore(runner, 'gog') && !gogSaves.some((save) => save.location)))
  )
}

export interface CloudSavePaths {
  savesPath: string
  gogSaves: GOGCloudSavesLocation[]
}

/**
 * The saves folder to act on: the saved one, else the store's default
 * (`fresh`, so the caller persists it). Null when the lookup finds none. A
 * rejected lookup rejects.
 */
export async function resolveCloudSavePaths({
  appName,
  runner,
  savesPath,
  gogSaves
}: CloudSavePaths & { appName: string; runner: Runner }): Promise<
  (CloudSavePaths & { fresh: boolean }) | null
> {
  if (isStore(runner, 'gog')) {
    const saved = gogSaves.filter((save) => save.location)
    if (saved.length) return { savesPath, gogSaves: saved, fresh: false }

    const defaults = (await window.api.getDefaultSavePath(
      appName,
      'gog',
      []
    )) as GOGCloudSavesLocation[]
    const found = defaults.filter((save) => save.location)
    return found.length ? { savesPath, gogSaves: found, fresh: true } : null
  }

  if (isStore(runner, 'legendary') && !savesPath) {
    const found = (await window.api.getDefaultSavePath(
      appName,
      'legendary',
      []
    )) as string
    return found ? { savesPath: found, gogSaves, fresh: true } : null
  }

  return { savesPath, gogSaves, fresh: false }
}

/**
 * Why a lookup gave no folder: it finished and found nothing ('none'), or it
 * rejected ('error'), which says nothing about the folder (WR-14).
 */
type CloudSavesMiss = 'none' | 'error'

type CloudSavesLookup =
  | ({ found: true } & CloudSavePaths)
  | { found: false; miss: CloudSavesMiss }

// appName -> how the last lookup missed; undefined once it found a folder. A
// store, not component state, so a lookup from one row reaches all three
// controls.
const useRawMiss = create<Partial<Record<string, CloudSavesMiss>>>()(
  subscribeWithSelector((): Partial<Record<string, CloudSavesMiss>> => ({}))
)
registerStoreForReset(useRawMiss)
const useMiss = bindStoreHooks(useRawMiss)

// One lookup per game at a time: a second click joins it, so legendary and its
// Wine prefix check never run twice at once.
const inFlight = new Map<string, Promise<CloudSavesLookup>>()

/**
 * The saved saves folder, how the last lookup missed (`miss`, undefined while a
 * folder is saved), whether it found none (`missing`) and `ensure()`, which
 * looks the folder up if needed and saves it through the same per-game settings
 * ⚙ → Cloud Saves Sync writes. `ensure()` never throws: React does not await an
 * onClick promise. Call it from a click only.
 *
 * Only a lookup that finished and found nothing is `missing`, which disables
 * controls. One that errored says nothing about the folder, so it disables
 * nothing (WR-14).
 */
export function useCloudSavePaths(appName: string, runner: Runner) {
  const [savesPath, setSavesPath] = useSetting('savesPath', '')
  const [gogSaves, setGogSaves] = useSetting('gogSaves', [])
  const lastMiss = useMiss((state) => state[appName])

  const missed = (miss: CloudSavesMiss, error: unknown): CloudSavesLookup => {
    reportRowActionFailure({ action: 'getDefaultSavePath', appName, error })
    useRawMiss.setState({ [appName]: miss })
    return { found: false, miss }
  }

  const lookUp = async (): Promise<CloudSavesLookup> => {
    let paths: Awaited<ReturnType<typeof resolveCloudSavePaths>>
    try {
      paths = await resolveCloudSavePaths({
        appName,
        runner,
        savesPath,
        gogSaves
      })
    } catch (error) {
      return missed('error', error)
    }
    if (!paths) return missed('none', new Error('no saves folder found'))

    useRawMiss.setState({ [appName]: undefined })
    if (paths.fresh) {
      if (isStore(runner, 'gog')) setGogSaves(paths.gogSaves)
      else setSavesPath(paths.savesPath)
    }
    return {
      found: true,
      savesPath: paths.savesPath,
      gogSaves: paths.gogSaves
    }
  }

  const ensure = (): Promise<CloudSavesLookup> => {
    let pending = inFlight.get(appName)
    if (!pending) {
      pending = lookUp().finally(() => inFlight.delete(appName))
      inFlight.set(appName, pending)
    }
    return pending
  }

  // `resolvedNone: true` asks only whether a folder is saved.
  const miss = cloudSavesPathMissing({
    runner,
    savesPath,
    gogSaves,
    resolvedNone: true
  })
    ? lastMiss
    : undefined
  const missing = miss === 'none'

  return { savesPath, gogSaves, miss, missing, ensure }
}

interface ExecuteCloudSyncOptions {
  appName: string
  runner: Runner
  syncType: SyncDirection
  savesPath: string
  gogSaves: GOGCloudSavesLocation[]
  syncSaves: (
    savesPath: string,
    appName: string,
    runner: Runner,
    syncType?: SyncDirection
  ) => Promise<string>
}

/** Runs one sync. GOG goes through `syncGOGSaves`, the others through `syncSaves`. */
export async function executeCloudSync({
  appName,
  runner,
  syncType,
  savesPath,
  gogSaves,
  syncSaves
}: ExecuteCloudSyncOptions): Promise<void> {
  if (isStore(runner, 'gog')) {
    let locations = gogSaves
    if (!locations.length) {
      locations = (await window.api.getDefaultSavePath(
        appName,
        'gog',
        []
      )) as GOGCloudSavesLocation[]
    }

    await window.api.syncGOGSaves(locations, appName, syncType)
    // The answer is everything gogdl printed, unredacted (gamelib-gog `sync_saves`), and
    // gamelib.log is a file a person can upload, so only the fact is logged.
    window.api.logInfo('GOG save sync finished')
    return
  }

  let path = savesPath
  if (!path) {
    path = (await window.api.getDefaultSavePath(
      appName,
      'legendary',
      []
    )) as string
  }

  await syncSaves(path, appName, runner, syncType)
}

import type { ManagerDeps } from 'backend/services/types'
import type { CallRunnerOptions } from 'common/types'
import axios, { AxiosError, AxiosResponse } from 'axios'
import { GOGUser } from './user'
import { ExecResult, LaunchOption } from 'common/types'
import type { GOGImportData } from 'common/types/gog'
import {
  GogGameInfo,
  GogInstalledInfo,
  GOGCloudSavesLocation,
  GOGGameDotInfoFile,
  GogInstallInfo,
  GOGGameDotIdFile,
  GOGClientsResponse,
  GamesDBData,
  Library,
  BuildItem,
  GalaxyLibraryEntry,
  ProductsEndpointData,
  GOGDLInstallInfo,
  GOGCredentials,
  GOGv1Manifest,
  GOGv2Manifest,
  UserData,
  GOGSessionSyncQueueItem
} from 'common/types/gog'
import { basename, dirname, join } from 'node:path'
import { existsSync, readFileSync } from 'graceful-fs'

import {
  getRunnerLogWriter,
  logDebug,
  logError,
  logInfo,
  LogPrefix,
  logWarning
} from 'backend/logger'
import { getGOGdlBin, getFileSize, axiosClient } from '../../utils'
import i18next from 'i18next'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { unzipSync } from 'node:zlib'
import { readdirSync, rmSync, writeFileSync } from 'node:fs'
import { checkForRedistUpdates } from './redist'
import { deriveGogPaths } from './constants'
import GOGGame from './games'
import type { LibraryManager } from 'common/types/game_manager'
import { recordedMacArch, scheduleMacArchSweep } from 'backend/macArch/recovery'
import { readdir } from 'fs/promises'
import { statSync } from 'fs'

/**
 * Applies a native-Mac arch verdict (quick 261029-t39) to the in-memory entry
 * and, IN PLACE by app_name, the persisted libraryStore 'games' array the
 * frontend reads, then pushes the merged GameInfo live. Never rebuilds the
 * persisted array from the Map.
 */
export function applyGogMacArch(
  deps: Pick<GOGManagerDeps, 'stores' | 'gogRuntime' | 'sendFrontendMessage'>,
  appName: string,
  verdict: '32' | '64'
) {
  const { libraryStore } = deps.stores.gog
  const state = deps.gogRuntime.libraryState
  const cached = state.library.get(appName)
  if (cached) state.library.set(appName, { ...cached, mac_arch: verdict })

  const stored = libraryStore.get('games', [])
  const idx = stored.findIndex((g) => g.app_name === appName)
  const entry = stored[idx]
  if (entry) {
    stored[idx] = { ...entry, mac_arch: verdict }
    libraryStore.set('games', stored)
  }

  const base = state.library.get(appName) ?? (entry ? stored[idx] : undefined)
  if (!base) return
  const installed = state.installedGames.get(appName)
  const updated: GogGameInfo = installed
    ? { ...base, is_installed: true, install: installed }
    : base
  deps.sendFrontendMessage('pushGameToLibrary', updated)
}

/** The collaborators GOGLibraryManager uses; narrowed by its own plan. */
export type GOGManagerDeps = ManagerDeps

/** What a refresh pass returns when a GOG cache clear landed in it and it wrote nothing. */
const CACHES_CLEARED = Symbol('gog-caches-cleared-during-refresh')
/** Passes one refresh() call may spend on clears landing in it, so a boot-time refresh stays bounded. */
const MAX_REFRESH_PASSES = 3

export default class GOGLibraryManager implements LibraryManager {
  constructor(private readonly deps: GOGManagerDeps) {}

  private readonly gameCache: Map<string, GOGGame> = new Map()

  private get gogdlConfigPath() {
    return deriveGogPaths(this.deps.paths).gogdlConfigPath
  }

  private get library() {
    return this.deps.gogRuntime.libraryState.library
  }

  private get installedGames() {
    return this.deps.gogRuntime.libraryState.installedGames
  }

  async init() {
    await this.refresh()

    // Based on installed games scan for missing manifests and attempt to pull
    // them
    logInfo('Checking for existing gog manifests', { prefix: LogPrefix.Gog })
    const installedGamesList = Array.from(this.installedGames.keys())
    const manifestDir = join(this.gogdlConfigPath, 'manifests')
    if (!existsSync(manifestDir)) {
      await mkdir(manifestDir, { recursive: true })
    }

    this.deps.onlineMonitor.runOnceWhenOnline(async () => {
      const credentials = await GOGUser.getCredentials(this.deps)
      for (const appName of installedGamesList) {
        await this.createMissingGogdlManifest(appName, credentials)
      }
    })
    this.deps.onlineMonitor.runOnceWhenOnline(() =>
      checkForRedistUpdates(this.deps)
    )

    scheduleMacArchSweep(
      this.deps,
      'gog',
      () =>
        [...this.installedGames.values()]
          .filter((i) => i.platform === 'osx' && i.appName)
          .map((i) => ({
            appName: i.appName!,
            installPath: i.install_path,
            title: this.library.get(i.appName!)?.title
          })),
      (appName, verdict) => applyGogMacArch(this.deps, appName, verdict)
    )
  }

  getGame(id: string): GOGGame {
    const cached = this.gameCache.get(id)
    if (cached) return cached

    const game = new GOGGame(id, this.deps)
    this.gameCache.set(id, game)
    return game
  }

  private async createMissingGogdlManifest(
    appName: string,
    credentials?: GOGCredentials
  ) {
    const manifestDir = join(this.gogdlConfigPath, 'manifests')

    const manifestPath = join(manifestDir, appName)
    const installedData = this.installedGames.get(appName)! // It exists for sure
    if (existsSync(manifestPath) || installedData?.platform === 'linux') {
      return
    }
    // Pull the data, read info file from install dir if possible
    const res = await this.runRunnerCommand(
      ['import', installedData.install_path],
      {
        abortId: `${appName}-manifest-restore`,
        logMessagePrefix: `Getting data of ${appName}`
      }
    )

    try {
      const importData: GOGImportData = JSON.parse(res.stdout)
      const builds = await this.getBuilds(
        appName,
        installedData.platform,
        credentials?.access_token
      )
      const buildItems: BuildItem[] = builds.data.items

      // Find our build in the list

      const currentBuild = importData.buildId
        ? buildItems.find((item) => item.build_id === importData.buildId)
        : buildItems.find((item) => !item.branch)
      if (!currentBuild || !currentBuild.urls) {
        logError(`Unable to get current build of ${appName}`, {
          prefix: LogPrefix.Gog
        })
        return
      }

      // Get meta
      const url = currentBuild.urls[0]
      if (!url) {
        logError(`Unable to get current build of ${appName}`, {
          prefix: LogPrefix.Gog
        })
        return
      }

      const response = await axiosClient.get(url.url, {
        responseType: 'arraybuffer'
      })
      let manifestDataRaw = response.data.toString()
      if (currentBuild.generation === 2) {
        manifestDataRaw = unzipSync(response.data)
      }
      const manifestData = JSON.parse(manifestDataRaw.toString())

      manifestData.HGLPlatform = importData.platform
      manifestData.HGLInstallLanguage = importData.installedLanguage
      manifestData.HGLdlcs = importData.dlcs.map((dlc) => ({ id: dlc }))

      writeFileSync(manifestPath, JSON.stringify(manifestData), {
        encoding: 'utf8'
      })
    } catch (e) {
      logError([`Unable to get data of ${appName}:`, e], LogPrefix.Gog)
      return
    }
  }

  async syncQueuedPlaytime() {
    // finding A1 (quick-260907-odi): `playtimeSyncQueue` is a file-backed `CacheStore`
    // (`gog/stores.ts:42`) that survives process restarts. `CacheStore` evaluates its
    // lifespan/expiry only inside `get()` (`cache.ts:64-88`, which deletes the stale key and
    // returns the fallback) -- the guard below uses `has()` (`cache.ts:142`), a raw
    // `current_store.has(key)` passthrough with NO expiry check at all. Nothing ever calls
    // `get('lock')`, so the expiring path is unreachable for this key: a stranded `lock` never
    // ages out on its own. This is LEG 1 of a two-leg fix -- see the `finally` below for an
    // in-process throw, and `bootstrap.ts`'s `clearStrandedPlaytimeSyncLock` (Block D) for the
    // companion leg that clears a lock left behind by process death, which `finally` cannot
    // observe.
    if (this.deps.stores.gog.playtimeSyncQueue.has('lock')) {
      return
    }
    const userData: UserData | undefined =
      this.deps.stores.gog.configStore.get_nodefault('userData')
    if (!userData) {
      logError('Unable to syncQueued playtime, userData not present', {
        prefix: LogPrefix.Gog
      })
      return
    }
    const queue = this.deps.stores.gog.playtimeSyncQueue.get(
      userData.galaxyUserId,
      []
    )
    if (queue.length === 0) {
      return
    }
    this.deps.stores.gog.playtimeSyncQueue.set('lock', [])
    const failed = []

    try {
      for (const session of queue) {
        if (!this.deps.onlineMonitor.isOnline()) {
          failed.push(session)
        }
        const response = await this.postPlaytimeSession(session)

        if (!response || response.status !== 201) {
          logError('Failed to post session', { prefix: LogPrefix.Gog })
          failed.push(session)
        }
      }
      this.deps.stores.gog.playtimeSyncQueue.set(userData.galaxyUserId, failed)
    } finally {
      // LOAD-BEARING: `set(userData.galaxyUserId, failed)` stays inside the `try`, as its last
      // statement, deliberately -- NOT here. If the loop throws, that line never runs, so the
      // queue keeps its original, un-overwritten contents and no session is lost; only the lock
      // is released. Moving the `set` into this `finally` would overwrite the full queue with a
      // partial `failed` array on every throw, silently discarding whichever sessions the loop
      // had not yet reached. Do not "improve" this.
      this.deps.stores.gog.playtimeSyncQueue.delete('lock')
    }
    logInfo(
      [
        'Finished posting sessions to gameplay.gog.com',
        'failed:',
        failed.length
      ],
      {
        prefix: LogPrefix.Gog
      }
    )
  }

  async postPlaytimeSession({
    session_date,
    time,
    appName
  }: GOGSessionSyncQueueItem) {
    const userData: UserData | undefined =
      this.deps.stores.gog.configStore.get_nodefault('userData')
    if (!userData) {
      logError('No userData, unable to post new session', {
        prefix: LogPrefix.Gog
      })
      return null
    }
    const credentials = await GOGUser.getCredentials(this.deps).catch(
      () => null
    )

    if (!credentials) {
      logError("Couldn't fetch credentials, unable to post new session", {
        prefix: LogPrefix.Gog
      })
      return null
    }

    return axios
      .post(
        `https://gameplay.gog.com/games/${appName}/users/${userData?.galaxyUserId}/sessions`,
        { session_date, time },
        {
          headers: {
            Authorization: `Bearer ${credentials.access_token}`
          }
        }
      )
      .catch((e: AxiosError) => {
        // T-92-55: the status (the axios `code` when there was no response) only. The AxiosError snapshot
        // (`toJSON()`) carries the request config, whose Authorization header is the access token.
        logDebug(['Failed to post session', e.response?.status ?? e.code], {
          prefix: LogPrefix.Gog
        })
        return null
      })
  }

  async getSaveSyncLocation(
    appName: string,
    install: GogInstalledInfo
  ): Promise<GOGCloudSavesLocation[] | undefined> {
    let syncPlatform: 'Windows' | 'MacOS' = 'Windows'
    const platform = install.platform
    switch (platform) {
      case 'windows':
        syncPlatform = 'Windows'
        break
      case 'osx':
        syncPlatform = 'MacOS'
        break
    }

    let clientId

    const manifestPath = join(this.gogdlConfigPath, 'manifests', appName)
    if (existsSync(manifestPath)) {
      try {
        const dataRaw = readFileSync(manifestPath, { encoding: 'utf-8' })
        const data: GOGv1Manifest | GOGv2Manifest = JSON.parse(dataRaw)
        if (data.version === 2) {
          clientId = data.clientId
        }
      } catch (err) {
        clientId = undefined
        logWarning(
          [
            'Was not able to read clientId from manifest, falling back to info file:',
            err
          ],
          LogPrefix.Gog
        )
        clientId = this.readInfoFile(appName, install.install_path)?.clientId
      }
    } else {
      clientId = this.readInfoFile(appName, install.install_path)?.clientId
    }

    if (!clientId) {
      logWarning(
        `No clientId in goggame-${appName}.info file. Cannot resolve save path`
      )
      return
    }

    let response: GOGClientsResponse | undefined
    try {
      response = (
        await axiosClient.get(
          `https://remote-config.gog.com/components/galaxy_client/clients/${clientId}?component_version=2.0.45`
        )
      ).data
    } catch (error) {
      logError(
        ['Failed to get remote config information for', appName, ':', error],
        LogPrefix.Gog
      )
    }
    if (!response) {
      return
    }
    const platformInfo = response.content[syncPlatform]
    const savesInfo = platformInfo.cloudStorage
    if (!savesInfo.enabled) {
      return
    }
    return savesInfo.locations
  }

  private defaultExecResult = {
    stderr: '',
    stdout: ''
  }

  // `credentials` is passed in rather than fetched here -- debug/gog-spawn-reduction.md
  // fix 2. The caller (refresh()) already fetches credentials once; re-deriving them on
  // every recursive pagination call was live-log-confirmed to spawn a redundant `gogdl
  // auth` subprocess per page (each carrying the ~5-13s tax documented in
  // resolved/gogdl-spawn-tax.md).
  private async getGalaxyLibrary(
    credentials: GOGCredentials,
    page_token?: string
  ): Promise<Array<GalaxyLibraryEntry>> {
    const headers = {
      Authorization: `Bearer ${credentials.access_token}`
    }
    const url = new URL(
      `https://galaxy-library.gog.com/users/${credentials.user_id}/releases`
    )
    if (page_token) {
      url.searchParams.set('page_token', page_token)
    }
    const objects: GalaxyLibraryEntry[] = []
    const data = await axios
      .get<Library>(url.toString(), { headers })
      .then(({ data }) => data)
      .catch((e: AxiosError) => {
        logError(
          ['There was an error getting games library data', e.message],
          LogPrefix.Gog
        )
        return null
      })

    const gamesItems = data?.items
    if (gamesItems) {
      objects.push(...gamesItems)
    }

    if (data?.next_page_token) {
      const nextPageGames = await this.getGalaxyLibrary(
        credentials,
        data.next_page_token
      )
      if (nextPageGames.length) {
        objects.push(...nextPageGames)
      } else {
        return []
      }
    }

    return objects
  }

  private async loadLocalLibrary() {
    for (const game of this.deps.stores.gog.libraryStore.get('games', [])) {
      const copyObject = { ...game }
      if (this.installedGames.has(game.app_name)) {
        if (this.deps.onlineMonitor.isOnline()) {
          await this.checkForOfflineInstallerChanges(game.app_name)
        }
        copyObject.install = this.installedGames.get(game.app_name)!
        copyObject.is_installed = true
      }
      this.library.set(game.app_name, copyObject)
    }
    this.deps.stores.gog.installedGamesStore.set(
      'installed',
      Array.from(this.installedGames.values())
    )
  }

  async checkForOfflineInstallerChanges(appName: string) {
    // game could've been updated
    // DLC may've been installed etc..
    const installedGame = this.installedGames.get(appName)
    if (
      !installedGame ||
      installedGame.platform === 'linux' ||
      !existsSync(installedGame.install_path) ||
      existsSync(join(installedGame.install_path, '.gogdl-resume'))
    ) {
      return
    }

    // Update installed DLCs
    const installedProducts = this.listInstalledProducts(appName)
    const dlcs = installedProducts
      .filter((product) => product !== appName)
      .sort()
    const installedDLCs = (installedGame.installedDLCs || []).sort()
    let dlcChanged = installedDLCs.length !== dlcs.length

    if (!dlcChanged) {
      for (const index in installedDLCs) {
        dlcChanged = installedDLCs[index] !== dlcs[index]
        if (dlcChanged) {
          break
        }
      }
    }

    if (dlcChanged) {
      installedGame.installedDLCs = dlcs
      // Update gogdl manifest
      try {
        const manifestPath = join(this.gogdlConfigPath, 'manifests', appName)
        if (existsSync(manifestPath)) {
          const manifestDataRaw = await readFile(manifestPath, {
            encoding: 'utf8'
          })
          const manifestData = JSON.parse(manifestDataRaw)
          manifestData['HGLdlcs'] = dlcs.map((dlc) => ({ id: dlc }))
          const newData = JSON.stringify(manifestData)
          await writeFile(manifestPath, newData, { encoding: 'utf8' })
        }
      } catch (e) {
        logWarning(['Failed to update gogdl manifest', e], {
          prefix: LogPrefix.Gog
        })
      }
      this.installedGames.set(appName, installedGame)
    }
    // Check buildId
    const data = this.readInfoFile(appName)
    if (!data?.buildId) {
      return
    }

    if (data.buildId !== installedGame.buildId) {
      // The game was updated, remove gogdl
      // manifest and re-import it
      const manifestPath = join(this.gogdlConfigPath, 'manifests', appName)
      if (existsSync(manifestPath)) {
        rmSync(manifestPath)
      }
      const credentials = await GOGUser.getCredentials(this.deps)
      await this.createMissingGogdlManifest(appName, credentials)
      installedGame.buildId = data.buildId
    }
    this.installedGames.set(appName, installedGame)
  }

  /**
   * Runs refresh passes until one finishes without a GOG cache clear landing in it, at most
   * MAX_REFRESH_PASSES. The cap keeps this inside the bounded-boot-work rule: init() runs
   * refresh() at boot, and a clear on every pass must end in an error, not a loop.
   */
  refresh(): Promise<ExecResult> {
    // One pass runs at a time: a second pass would call use_in_memory() on apiInfoCache again,
    // replacing the first pass's batch, and the first pass's commit() or discard() would then
    // take the second out of in-memory mode. A caller arriving mid-pass (the sidecar's
    // refreshLibrary handler, a getInstallInfo fallback) waits on the one in flight, restart loop
    // included, so a refresh asked for after a clear gets the post-clear pass.
    if (this.refreshInFlight) return this.refreshInFlight
    const run = this.refreshUntilNoClear().finally(() => {
      if (this.refreshInFlight === run) this.refreshInFlight = undefined
    })
    this.refreshInFlight = run
    return run
  }

  private refreshInFlight: Promise<ExecResult> | undefined

  private async refreshUntilNoClear(): Promise<ExecResult> {
    for (let pass = 1; pass <= MAX_REFRESH_PASSES; pass++) {
      const result = await this.refreshPass()
      if (result !== CACHES_CLEARED) return result
      if (pass < MAX_REFRESH_PASSES) {
        logInfo(
          'GOG caches were cleared during the library refresh, refreshing again',
          LogPrefix.Gog
        )
      }
    }
    logError(
      `GOG caches were cleared during each of ${MAX_REFRESH_PASSES} library refresh passes, leaving them empty`,
      LogPrefix.Gog
    )
    return this.defaultExecResult
  }

  /** What a clear of the two GOG library caches has moved: each clear() raises one of them. */
  private cacheClearGeneration(): number {
    const { apiInfoCache, libraryStore } = this.deps.stores.gog
    return apiInfoCache.clearGeneration + libraryStore.clearGeneration
  }

  private async refreshPass(): Promise<ExecResult | typeof CACHES_CLEARED> {
    if (!GOGUser.isLoggedIn(this.deps)) {
      // Signed out, the library cache still lists the installed games a sign-out kept
      // (debug/signed-out-installed-games-hidden). Their install records need no account, so load the
      // overlay `getInstallAndGameInfo` and `getListOfGames` put on those entries; without it a restart
      // while signed out would show them as not installed.
      this.refreshInstalled()
      return this.defaultExecResult
    }
    this.refreshInstalled()
    await this.loadLocalLibrary()
    const redistGameInfo: GogGameInfo = {
      app_name: 'gog-redist',
      runner: 'gog',
      title: 'Galaxy Common Redistributables',
      canRunOffline: true,
      install: { is_dlc: true },
      is_installed: true,
      art_cover:
        'https://images.gog-statics.com/516af877f6a03199526d1ce5a76358b8f85f6b828764cf46c820f77ae8832fc5.jpg',
      art_square:
        'https://cdn2.steamgriddb.com/file/sgdb-cdn/grid/5fa80a0fb5ff0b2aaca6730ba213219b.png'
    }

    this.library.set('gog-redist', redistGameInfo)

    if (!this.deps.onlineMonitor.isOnline()) {
      return this.defaultExecResult
    }

    // This gets games ibrary
    // Handles multiple pages
    const credentials = await GOGUser.getCredentials(this.deps)
    if (!credentials) {
      return this.defaultExecResult
    }
    logInfo('Getting GOG library', LogPrefix.Gog)
    const gameApiArray: GalaxyLibraryEntry[] =
      await this.getGalaxyLibrary(credentials)
    if (!gameApiArray.length) {
      logError('There was an error Loading games library', LogPrefix.Gog)
      return this.defaultExecResult
    }

    const filteredApiArray = gameApiArray.filter(
      (entry) => entry.platform_id === 'gog'
    )

    const gamesObjects: GogGameInfo[] = [redistGameInfo]
    // A cache clear (the version change, Clear Cache, a GOG sign-out) can land while this pass
    // awaits the per-game fetches below. The batch and `gamesObjects` then predate it: committing
    // them wrote an emptied gog_api_info.json next to a full gog_library.json, and the renderer's
    // empty-cache guard never refetched (todo 2026-11-25-version-change-clear-races-startup-gog-refresh).
    // Snapshot the clear generation with nothing awaited between here and use_in_memory(), so
    // every clear after it is seen; a pass that finds the generation moved drops its batch,
    // writes nothing and lets refresh() run again from the caches the clear left.
    const clearedAt = this.cacheClearGeneration()
    // What the store holds now: a game whose fetch fails below keeps this entry rather than
    // vanishing from the library (debug/gog-offline-empties-cache.md).
    const cachedGames = new Map(
      this.deps.stores.gog.libraryStore
        .get('games', [])
        .map((cached) => [cached.app_name, cached])
    )
    let failedFetches = 0
    this.deps.stores.gog.apiInfoCache.use_in_memory() // Prevent blocking operations
    for (const game of filteredApiArray) {
      // A clear landed: the games fetched so far are about to be thrown away, and the next pass
      // refetches every one of them, so do not fetch the rest.
      if (this.cacheClearGeneration() !== clearedAt) break
      let retries = 5
      let fetched = false
      while (retries > 0) {
        let gdbData
        try {
          const { data } = await this.getGamesdbData(
            'gog',
            game.external_id,
            false,
            game.certificate,
            credentials.access_token
          )
          gdbData = data
        } catch {
          retries -= 1
          logError(
            `Error getting gamesdb data for ${game.external_id} retries: ${retries}/5`,
            LogPrefix.Gog
          )
          await new Promise((resolve) => setTimeout(resolve, 2000))
          continue
        }

        const unifiedObject = await this.gogToUnifiedInfo(gdbData)
        if (unifiedObject.app_name) {
          const oldData = this.library.get(unifiedObject.app_name)
          if (oldData) {
            unifiedObject.folder_name = oldData.folder_name
          }
          gamesObjects.push(unifiedObject)

          const installedInfo = this.installedGames.get(
            String(game.external_id)
          )
          // If game is installed, verify if installed game supports cloud saves
          if (installedInfo && installedInfo?.platform !== 'linux') {
            const saveLocations = await this.getSaveSyncLocation(
              unifiedObject.app_name,
              installedInfo
            )

            if (saveLocations) {
              unifiedObject.cloud_save_enabled = true
              unifiedObject.gog_save_location = saveLocations
            }
          }
          // Create new object to not write install data into library store
          const copyObject = Object.assign({}, unifiedObject)
          if (installedInfo) {
            copyObject.is_installed = true
            copyObject.install = installedInfo
          }
          this.library.set(copyObject.app_name, copyObject)
        }
        fetched = true
        break
      }

      if (!fetched) {
        failedFetches += 1
        const cachedGame = cachedGames.get(String(game.external_id))
        if (cachedGame) gamesObjects.push(cachedGame)
      }
    }

    if (this.cacheClearGeneration() !== clearedAt) {
      this.deps.stores.gog.apiInfoCache.discard()
      return CACHES_CLEARED
    }

    // Every fetch failed (a connection that dropped, GOG answering with errors): there is nothing
    // new to store, and what was assembled holds only what the cache already had. Writing it would
    // at best rewrite the cache for nothing and at worst replace it with the redistributables
    // entry alone, so leave both cache files exactly as they were.
    if (
      filteredApiArray.length > 0 &&
      failedFetches === filteredApiArray.length
    ) {
      logError(
        `Could not get data for any of the ${filteredApiArray.length} GOG games, keeping the cached library`,
        LogPrefix.Gog
      )
      this.deps.stores.gog.apiInfoCache.discard()
      return this.defaultExecResult
    }

    this.deps.stores.gog.apiInfoCache.commit() // Sync cache to drive
    this.deps.stores.gog.libraryStore.set('games', gamesObjects)

    void new Promise(() => {
      const logLines: string[] = []
      gamesObjects.forEach((gameData) => {
        if (gameData.title == 'Galaxy Common Redistributables') return

        let line = `* ${gameData.title} (App name: ${gameData.app_name})`
        if (gameData.install.is_dlc) line += ' - DLC'
        logLines.push(line)
      })
      const sortedTitles = logLines.sort((a, b) =>
        a.toLowerCase().localeCompare(b.toLowerCase())
      )

      const logContent = `Games List:\n${sortedTitles.join('\n')}\n\nTotal: ${logLines.length}\n`
      const gogLogWriter = getRunnerLogWriter('gog', {
        disableLogs: this.deps.config.getSettings().disableLogs
      })
      void gogLogWriter.logInfo(logContent)
    })

    logInfo('Saved games data', LogPrefix.Gog)

    return this.defaultExecResult
  }

  getGameInfo(slug: string): GogGameInfo | undefined {
    return this.library.get(slug) || this.getInstallAndGameInfo(slug)
  }

  /**
   * The persisted entries carry no install data, so each installed entry gets the
   * installed.json overlay (`this.installedGames`, loaded by `refreshInstalled()`), the same
   * overlay `loadLocalLibrary` builds the in-memory library from. Entries are copies and the
   * store is never written. The cross-store removal guard (`collectKnownInstalls`) reads installs
   * from this list; before the first `refresh()` the overlay is empty (never-loaded-is-empty).
   */
  getListOfGames(): GogGameInfo[] {
    return this.deps.stores.gog.libraryStore.get('games', []).map((game) => {
      const installedInfo = this.installedGames.get(game.app_name)
      return installedInfo
        ? { ...game, is_installed: true, install: installedInfo }
        : game
    })
  }

  getInstallAndGameInfo(slug: string): GogGameInfo | undefined {
    const lib = this.deps.stores.gog.libraryStore.get('games', [])
    const game = lib.find((value) => value.app_name === slug)

    if (!game) {
      return
    }
    const installedInfo = this.installedGames.get(game.app_name)
    if (installedInfo) {
      game.is_installed = true
      game.install = installedInfo
    }

    return game
  }

  /**
   * Gets data metadata about game using gogdl info for current system,
   * gogdl data for linux contains different fields than windows and mac
   * this is handled but some fields may be unexepectedly empty, so watch out
   * Contains data like download size
   * @param appName
   * @param installPlatform
   * @param options object with a `branch` ('null' if undefined) and `build` properties
   * @returns InstallInfo object
   */
  async getInstallInfo(
    appName: string,
    installPlatform = 'windows',
    options?: { branch?: string; build?: string }
  ): Promise<GogInstallInfo | undefined> {
    const branch = options?.branch || 'null'
    const build = options?.build

    installPlatform = installPlatform.toLowerCase()
    if (installPlatform === 'mac') {
      installPlatform = 'osx'
    }

    const privateBranchPassword = this.deps.stores.gog.privateBranchesStore.get(
      appName,
      ''
    )

    const installInfoStoreKey = `${appName}_${installPlatform}_${branch}_${build}_${privateBranchPassword}`

    if (this.deps.stores.gog.installInfoStore.has(installInfoStoreKey)) {
      const cache =
        this.deps.stores.gog.installInfoStore.get(installInfoStoreKey)
      if (cache) {
        logInfo(
          [
            'Got install info from cache for',
            appName,
            'on',
            installPlatform,
            'platform'
          ],
          LogPrefix.Gog
        )
        return cache
      }
    }

    if (!this.deps.onlineMonitor.isOnline()) {
      logWarning('App offline, unable to get install info', LogPrefix.Gog)
      return
    }

    // Login gate only -- debug/gog-spawn-reduction.md fix 4. This used to call
    // GOGUser.getCredentials(this.deps), spawning a `gogdl auth` subprocess purely to check
    // login state; the returned credentials were never used anywhere else in this
    // function (the `gogdl info` call below manages its own auth independently from
    // the same auth-config-path file). isLoggedIn() is a synchronous local config read
    // with zero subprocess spawns. See reasoning_checkpoint in the debug session file
    // for the evidence this pre-check was not load-bearing for token freshness.
    if (!GOGUser.isLoggedIn(this.deps)) {
      logError('Not logged in, cannot get install info', LogPrefix.Gog)
      return
    }
    const gameData = this.getGameInfo(appName)

    if (!gameData) {
      logError('Game data falsy in getInstallInfo', LogPrefix.Gog)
      return
    }

    // We can't calculate install sizes for Linux-native games, so call gogdl info with "windows"
    const commandParts = [
      'info',
      appName,
      '--os',
      installPlatform,
      ...(branch !== 'null' ? ['--branch', branch] : []),
      ...(build ? ['--build', build] : [])
    ]

    if (privateBranchPassword.length) {
      commandParts.push('--password', privateBranchPassword)
    }

    const res = await this.runRunnerCommand(commandParts, {
      abortId: appName,
      logMessagePrefix: 'Getting game metadata'
    })

    if (!res.stdout || res.abort) {
      logError(
        `stdout = ${!!res.stdout} and res.abort = ${!!res.abort} in getInstallInfo`,
        LogPrefix.Gog
      )
      if (res.stderr.includes("Game doesn't support content system api")) {
        return {
          game: {
            app_name: appName,
            title: gameData.title,
            launch_options: [],
            owned_dlc: [],
            version: '',
            branches: [],
            buildId: ''
          },
          manifest: {
            app_name: appName,
            disk_size: 0,
            download_size: 0,
            languages: [],
            versionEtag: '',
            dependencies: [],
            perLangSize: { '*': { download_size: 0, disk_size: 0 } }
          }
        }
      }
      return
    }

    const errorMessage = (error: string) => {
      logError(
        ['Failed to get game metadata for', `${appName}:`, error],
        LogPrefix.Gog
      )
    }

    if (res.error) {
      errorMessage(res.error)
    }

    let gogInfo: GOGDLInstallInfo
    try {
      gogInfo = JSON.parse(res.stdout)
    } catch (error) {
      logError(
        ['Error when parsing JSON file on getInstallInfo', error],
        LogPrefix.Gog
      )
      return
    }

    let libraryArray = this.deps.stores.gog.libraryStore.get('games', [])
    let gameObjectIndex = libraryArray.findIndex(
      (value) => value.app_name === appName
    )

    if (gameObjectIndex === -1) {
      await this.refresh()
      libraryArray = this.deps.stores.gog.libraryStore.get('games', [])
      gameObjectIndex = libraryArray.findIndex(
        (value) => value.app_name === appName
      )
      if (gameObjectIndex === -1) {
        logWarning(
          ['getInstallInfo:', appName, 'not found in libraryStore'],
          LogPrefix.Gog
        )
        return
      }
    }

    const libraryEntry = libraryArray[gameObjectIndex]
    if (!libraryEntry) {
      logWarning(
        ['getInstallInfo:', appName, 'not found in libraryStore'],
        LogPrefix.Gog
      )
      return
    }

    if (
      !libraryEntry.gog_save_location &&
      this.installedGames.get(appName) &&
      this.installedGames.get(appName)?.platform !== 'linux'
    ) {
      gameData.gog_save_location = await this.getSaveSyncLocation(
        appName,
        this.installedGames.get(appName)!
      )
    }

    libraryEntry.folder_name = gogInfo.folder_name
    libraryEntry.gog_save_location = gameData?.gog_save_location
    gameData.folder_name = gogInfo.folder_name
    this.deps.stores.gog.libraryStore.set('games', libraryArray)
    this.library.set(appName, gameData)

    let language = gogInfo.languages[0]
    const foundPreffered = i18next.languages.find((plang) =>
      gogInfo.languages.some((alang) => alang.startsWith(plang))
    )
    if (foundPreffered) {
      const foundAvailable = gogInfo.languages.find((alang) =>
        alang.startsWith(foundPreffered)
      )
      if (foundAvailable) {
        language = foundAvailable
      }
    }

    // Calculate highest possible size (with DLCs) for display on game page
    const download_size = gogInfo.download_size
      ? gogInfo.download_size
      : (gogInfo.size['*']?.download_size || 0) + // Universal depot
        (language !== undefined
          ? gogInfo.size[language]?.download_size || 0
          : 0) + // Language depot
        gogInfo.dlcs.reduce(
          (acc, dlc) =>
            acc +
            (dlc.size['*']?.download_size || 0) + // Universal
            (language !== undefined
              ? dlc.size[language]?.download_size || 0
              : 0), // Lanuage
          0
        )
    const disk_size = gogInfo.disk_size
      ? gogInfo.disk_size
      : (gogInfo.size['*']?.disk_size || 0) +
        (language !== undefined ? gogInfo.size[language]?.disk_size || 0 : 0) +
        gogInfo.dlcs.reduce(
          (acc, dlc) =>
            acc +
            (dlc.size['*']?.disk_size || 0) +
            (language !== undefined ? dlc.size[language]?.disk_size || 0 : 0),
          0
        )

    const info: GogInstallInfo = {
      game: {
        app_name: appName,
        title: gameData.title,
        owned_dlc: gogInfo.dlcs.map((dlc) => ({
          app_name: dlc.id,
          title: dlc.title,
          perLangSize: dlc.size
        })),
        version: gogInfo.versionName,
        launch_options: [],
        branches: gogInfo.available_branches,
        buildId: gogInfo.buildId
      },
      manifest: {
        download_size: download_size,
        disk_size: disk_size,
        perLangSize: gogInfo.size,
        app_name: appName,
        languages: gogInfo.languages,
        versionEtag: gogInfo.versionEtag,
        builds: gogInfo?.builds?.items,
        dependencies: gogInfo.dependencies
      }
    }
    this.deps.stores.gog.installInfoStore.set(installInfoStoreKey, info)
    return info
  }

  /**
   * Loads installed data and adds it into a Map
   */
  refreshInstalled() {
    const installedArray = this.deps.stores.gog.installedGamesStore.get(
      'installed',
      []
    )
    this.installedGames.clear()
    installedArray.forEach((value) => {
      if (!value.appName) {
        return
      }
      this.installedGames.set(value.appName, value)
    })
  }

  async changeGameInstallPath(appName: string, newInstallPath: string) {
    const cachedGameData = this.library.get(appName)

    if (
      !cachedGameData ||
      !cachedGameData.install ||
      !cachedGameData.folder_name
    ) {
      logError(
        "Changing game install path failed: Game data couldn't be found",
        LogPrefix.Gog
      )
      return
    }

    const installedArray = this.deps.stores.gog.installedGamesStore.get(
      'installed',
      []
    )

    const gameIndex = installedArray.findIndex(
      (value) => value.appName === appName
    )

    const installedEntry = installedArray[gameIndex]
    if (!installedEntry) {
      logError(
        [
          'Changing game install path failed:',
          appName,
          'not in installed store'
        ],
        LogPrefix.Gog
      )
      return
    }

    // D-35-19-16: this append exists for the `changeInstallPath` caller
    // (`gamedetails/dispatch.ts:230`), which hands over the raw directory the user
    // picked in the dialog -- on macOS necessarily the PARENT, because a directory
    // picker cannot select a `.app` bundle. But `moveInstall` (`games.ts:794`)
    // reaches the same function with `moveResult.installPath`, which `moveOnUnix`
    // has ALREADY completed to `join(newInstallPath, basename(install_path))`.
    // Appending unconditionally doubled the bundle name for that second caller and
    // recorded `.../Endless Sky.app/Endless Sky.app`, a path that does not exist, so
    // the moved game could not launch.
    //
    // GOG installs are created as `join(path, folder_name)` (`games.ts:433`), so the
    // standing invariant is that `install_path` ENDS WITH `folder_name`. Appending
    // only when it does not already satisfies both callers without changing the
    // shared `LibraryManager` signature.
    if (
      cachedGameData.install.platform === 'osx' &&
      basename(newInstallPath) !== cachedGameData.folder_name
    ) {
      newInstallPath = join(newInstallPath, cachedGameData.folder_name)
    }

    installedEntry.install_path = newInstallPath
    cachedGameData.install.install_path = newInstallPath
    this.deps.stores.gog.installedGamesStore.set('installed', installedArray)
  }

  async importGame(data: GOGImportData, executablePath: string) {
    const gameInfo = await this.getInstallInfo(data.appName)

    if (!gameInfo) {
      return
    }

    // 260907-ppy: re-importing an already-installed game used to overwrite its
    // record wholesale, silently dropping fields this function does not own --
    // live evidence: a re-import dropped a previous record's `versionEtag` and
    // `pinnedVersion`, degrading update detection for a game the user never
    // touched. Spread the previous record first so fields this function doesn't
    // set (manifest, isDosbox, dosboxConf, versionEtag, branch, pinnedVersion,
    // cyberpunk, ...) survive, then layer the import-owned fields on top so they
    // still always win. `this.installedGames.get()` is undefined on a fresh import,
    // and spreading `undefined` is legal -- no branch needed for that case.
    const previous = this.installedGames.get(data.appName)
    const installInfo: GogInstalledInfo = {
      ...previous,
      appName: data.appName,
      install_path: executablePath,
      executable: executablePath,
      install_size: getFileSize(gameInfo.manifest?.disk_size),
      is_dlc: false,
      version: data.versionName,
      platform: data.platform,
      buildId: data.buildId,
      language: data.installedLanguage,
      installedDLCs: data.dlcs,
      installedWithDLCs: !!data.dlcs.length
    }
    this.installedGames.set(data.appName, installInfo)
    const gameData = this.library.get(data.appName)!
    gameData.install = installInfo
    gameData.is_installed = true
    this.library.set(data.appName, gameData)
    this.deps.stores.gog.installedGamesStore.set(
      'installed',
      Array.from(this.installedGames.values())
    )
    this.refreshInstalled()
    await this.createMissingGogdlManifest(data.appName)
    await checkForRedistUpdates(this.deps)
    this.deps.sendFrontendMessage('pushGameToLibrary', gameData)
  }

  // This checks for updates of Windows and Mac titles
  // Linux installers need to be checked differently
  async listUpdateableGames(): Promise<string[]> {
    if (!this.deps.onlineMonitor.isOnline() || !GOGUser.isLoggedIn(this.deps)) {
      return []
    }
    const credentials = await GOGUser.getCredentials(this.deps)
    const installed = Array.from(this.installedGames.values())
    const updateable: Array<string> = []
    for (const game of installed) {
      if (!game.appName) {
        continue
      }

      if (game.pinnedVersion) {
        logWarning(
          ['Game', game.appName, 'has pinned version, update check skipped'],
          { prefix: LogPrefix.Gog }
        )
        continue
      }
      // use different check for linux games
      if (game.platform === 'linux') {
        if (
          !(await this.checkForLinuxInstallerUpdate(game.appName, game.version))
        )
          updateable.push(game.appName)
        continue
      }
      const hasUpdate = await this.checkForGameUpdate(
        game.appName,
        game.platform,
        game?.versionEtag,
        credentials?.access_token
      )
      if (hasUpdate) {
        updateable.push(game.appName)
      }
    }
    logInfo(`Found ${updateable.length} game(s) to update`, LogPrefix.Gog)
    return updateable
  }

  async checkForLinuxInstallerUpdate(
    appName: string,
    version: string
  ): Promise<boolean> {
    const response = await this.getProductApi(appName, ['downloads'])
    if (!response) return false

    const installers = response.data?.downloads?.installers ?? []
    for (const installer of installers) {
      if (installer.os === 'linux') {
        return installer.version === version
      }
    }
    return false
  }

  async getBuilds(appName: string, platform: string, access_token?: string) {
    const url = new URL(
      `https://content-system.gog.com/products/${appName}/os/${platform}/builds?generation=2&_version=2`
    )
    const password = this.deps.stores.gog.privateBranchesStore.get(appName, '')

    if (password.length) {
      url.searchParams.set('password', password)
    }

    const headers: Record<string, string> = {}
    if (access_token) {
      headers.Authorization = `Bearer ${access_token}`
    }

    return axiosClient.get(url.toString(), { headers })
  }

  async getMetaResponse(
    appName: string,
    platform: string,
    etag?: string,
    access_token?: string
  ) {
    const buildData = await this.getBuilds(appName, platform, access_token)
    const headers = etag
      ? {
          'If-None-Match': etag
        }
      : undefined
    const metaUrls =
      buildData.data?.items?.find((build: BuildItem) => !build.branch)?.urls ||
      buildData.data?.items[0]?.urls ||
      []

    for (const metaUrl of metaUrls) {
      try {
        const metaResponse = await axiosClient.get(metaUrl.url, {
          headers,
          validateStatus: (status) => status === 200 || status === 304
        })

        return { status: metaResponse.status, etag: metaResponse.headers.etag }
      } catch (e) {
        logDebug(
          `Failed to obtain manifest from CDN for ${appName}, ignoring ${e}`,
          {
            prefix: LogPrefix.Gog
          }
        )
        continue
      }
    }

    return { status: 304, etag: etag }
  }

  async checkForGameUpdate(
    appName: string,
    platform: string,
    etag?: string,
    access_token?: string
  ) {
    const metaResponse = await this.getMetaResponse(
      appName,
      platform,
      etag,
      access_token
    )

    return metaResponse.status === 200 && metaResponse.etag !== etag
  }

  /**
   * Convert GamesDBData and ProductEndpointData objects to GameInfo
   * That way it will be easly accessible on frontend
   */
  async gogToUnifiedInfo(info: GamesDBData | undefined): Promise<GogGameInfo> {
    if (
      !info ||
      !['game', 'mod'].includes(info.type) ||
      !info.game.visible_in_library
    ) {
      // @ts-expect-error TODO: Handle this somehow
      return {}
    }
    const background = info.game.background?.url_format
      .replace('{formatter}', '')
      .replace('{ext}', 'webp')

    const art_cover =
      info.game?.logo?.url_format
        ?.replace('{formatter}', '')
        .replace('{ext}', 'jpg') ?? background

    const icon = (
      info.game?.square_icon?.url_format || info.game?.icon?.url_format
    )
      ?.replace('{formatter}', '')
      .replace('{ext}', 'jpg')

    const object: GogGameInfo = {
      runner: 'gog',
      developer: info.game.developers.map((dev) => dev.name).join(', '),
      app_name: String(info.external_id),
      art_cover,
      art_square:
        info.game.vertical_cover?.url_format
          .replace('{formatter}', '')
          .replace('{ext}', 'jpg') || art_cover, // fallback to art_cover if undefined
      art_background: background,
      cloud_save_enabled: false,
      art_icon: icon,
      extra: {
        about: { description: info.summary['*'], shortDescription: '' },
        reqs: [],
        genres: info.game.genres.map((genre) => genre.name['*'])
      },
      folder_name: '',
      install: {
        is_dlc: false
      },
      is_installed: false,
      save_folder: '',
      title: ((info.title['*'] || info.game.title['*']) ?? '').trim(),
      canRunOffline: true,
      is_mac_native: Boolean(
        info.supported_operating_systems.find((os) => os.slug === 'osx')
      ),
      is_linux_native: Boolean(
        info.supported_operating_systems.find((os) => os.slug === 'linux')
      ),
      thirdPartyManagedApp: undefined,
      mac_arch: recordedMacArch(this.deps, 'gog', String(info.external_id))
    }

    return object
  }
  /**
   * Fetches data from gog about game
   * https://api.gog.com/v2/games
   * @param appName
   * @param lang optional language (falls back to english if is not supported)
   * @returns plain API response
   */
  async getGamesData(appName: string, lang?: string) {
    const url = `https://api.gog.com/v2/games/${appName}?locale=${
      lang || 'en-US'
    }`

    const response: AxiosResponse | null = await axiosClient
      .get(url)
      .catch(() => {
        return null
      })
    if (!response) {
      return null
    }

    return response.data
  }
  /**
   * Creates Array based on returned from API
   * If no recommended data is present it just stays empty
   * There always should be minumum requirements
   * @param apiData
   * @param os
   * @returns parsed data used when rendering requirements on GamePage
   */
  async createReqsArray(appName: string, os: 'windows' | 'linux' | 'osx') {
    if (!this.deps.onlineMonitor.isOnline()) {
      return []
    }
    const apiData = await this.getGamesData(appName)
    if (!apiData) {
      return []
    }
    const operatingSystems = apiData._embedded.supportedOperatingSystems
    let requirements = operatingSystems.find(
      (value: { operatingSystem: { name: string } }) =>
        value.operatingSystem.name === os
    )

    if (!requirements) {
      return []
    } else {
      requirements = requirements.systemRequirements
    }
    if (requirements.length === 0) {
      return []
    }
    const minimum = requirements[0]
    const recommended = requirements.length > 1 ? requirements[1] : null
    const returnValue = []
    for (let i = 0; i < minimum.requirements.length; i++) {
      const object = {
        title: minimum.requirements[i].name.replace(':', ''),
        minimum: minimum.requirements[i].description,
        recommended: recommended && recommended.requirements[i]?.description
      }
      if (!object.minimum) {
        continue
      }
      returnValue.push(object)
    }
    return returnValue
  }

  /* Get product ids installed in for given game
   */
  listInstalledProducts(appName: string): string[] {
    const installedData = this.installedGames.get(appName)
    if (!installedData) {
      return []
    }

    let root = installedData.install_path
    if (installedData.platform === 'osx') {
      root = join(root, 'Contents', 'Resources')
    }
    if (!existsSync(root)) {
      return []
    }

    const files = readdirSync(root)
    return files.reduce((acc, file) => {
      const matcher = file.match(/goggame-(\d+)\.info/)
      const appId = matcher?.[1]
      if (appId) {
        acc.push(appId)
      }
      return acc
    }, [] as string[])
  }

  /**
   * Reads goggame-appName.info file and returns JSON object of it
   * @param appName
   */
  readInfoFile(
    appName: string,
    installPath?: string
  ): GOGGameDotInfoFile | undefined {
    const gameInfo = this.getGameInfo(appName)
    if (!gameInfo) {
      return
    }

    installPath = installPath ?? gameInfo?.install.install_path
    if (!installPath) {
      return
    }

    const infoFileName = `goggame-${appName}.info`
    let infoFilePath = join(installPath, infoFileName)

    if (gameInfo.install.platform === 'osx') {
      // Since mac games can only be installed on mac we don't need to check for current platfrom
      infoFilePath = join(installPath, 'Contents', 'Resources', infoFileName)
    }

    if (!existsSync(infoFilePath)) {
      return
    }

    let infoFileData: GOGGameDotInfoFile | undefined
    try {
      infoFileData = JSON.parse(readFileSync(infoFilePath, 'utf-8'))
    } catch (error) {
      logError(
        [`Error reading ${infoFilePath}, could not complete operation:`, error],
        LogPrefix.Gog
      )
    }
    if (!infoFileData) {
      return
    }

    if (!infoFileData.buildId) {
      const idFilePath = join(dirname(infoFilePath), `goggame-${appName}.id`)
      if (existsSync(idFilePath)) {
        try {
          const { buildId }: GOGGameDotIdFile = JSON.parse(
            readFileSync(idFilePath, 'utf-8')
          )
          infoFileData.buildId = buildId
        } catch (error) {
          logError(
            [
              `Error reading ${idFilePath}, not adding buildId to game metadata:`,
              error
            ],
            LogPrefix.Gog
          )
        }
      }
    }

    return infoFileData
  }

  getExecutable(appName: string): string {
    const jsonData = this.readInfoFile(appName)
    if (!jsonData) {
      throw new Error('No game metadata, cannot get executable')
    }
    const playTasks = jsonData.playTasks

    let primary = playTasks.find((task) => task.isPrimary)

    if (!primary) {
      primary = playTasks[0]
      if (!primary) {
        throw new Error('No play tasks in game metadata')
      }
    }

    if (primary.type === 'URLTask') {
      throw new Error(
        'Primary play task is an URL task, not sure what to do here'
      )
    }

    const workingDir = primary.workingDir

    if (workingDir) {
      return join(workingDir, primary.path)
    }
    return primary.path
  }

  /**
   * This function can be also used with outher stores
   * This endpoint doesn't require user to be authenticated.
   * @param store Indicates a store we have game_id from, like: epic, itch, humble, gog, uplay
   * @param game_id ID of a game
   * @param forceUpdate (optional) force data update check
   * @param certificate (optional) Galaxy library certificate
   * @param accessToken (optional) GOG Galaxy access token
   * multiple entries)
   * @returns object {isUpdated, data}, where isUpdated is true when Etags match
   */
  async getGamesdbData(
    store: string,
    game_id: string,
    forceUpdate?: boolean,
    certificate?: string,
    accessToken?: string
  ): Promise<{ isUpdated: boolean; data?: GamesDBData | undefined }> {
    const pieceId = `${store}_${game_id}`
    const cachedData = !forceUpdate
      ? this.deps.stores.gog.apiInfoCache.get(pieceId)
      : null
    if (cachedData && cachedData?.id && !forceUpdate) {
      return {
        isUpdated: false,
        data: this.deps.stores.gog.apiInfoCache.get(pieceId)
      }
    }
    const url = `https://gamesdb.gog.com/platforms/${store}/external_releases/${game_id}`
    const headers = {
      ...(cachedData?.etag ? { 'If-None-Match': cachedData.etag } : {}),
      ...(certificate ? { 'X-GOG-Library-Cert': certificate } : {}),
      ...(accessToken ? { Authorization: `Bearer ${accessToken}` } : {})
    }

    const response = await axiosClient
      .get<GamesDBData>(url, { headers: headers })
      .catch((error: AxiosError) => {
        logError(
          [
            `Was not able to get GamesDB data for ${game_id}`,
            error.response?.data
          ],
          LogPrefix.ExtraGameInfo
        )
        if (error.response?.status === 404) {
          return null
        }
        throw new Error('connection error', { cause: error })
      })

    if (!response) {
      return { isUpdated: false }
    }
    const resEtag = response.headers?.etag
    const isUpdated = cachedData?.etag === resEtag
    const data = response.data

    data.etag = resEtag
    this.deps.stores.gog.apiInfoCache.set(pieceId, data)
    return {
      isUpdated,
      data
    }
  }

  /**
   * Handler of https://api.gog.com/products/ endpoint
   * @param appName id of game
   * @param expand expanded results to be returned
   * @returns raw axios response, or null if there was a error
   */
  async getProductApi(
    appName: string,
    expand?: string[],
    accessToken?: string
  ): Promise<AxiosResponse<ProductsEndpointData> | null> {
    expand = expand ?? []
    const language = i18next.language
    const url = new URL(`https://api.gog.com/products/${appName}`)
    url.searchParams.set('locale', language)
    if (expand.length > 0) {
      url.searchParams.set('expand', expand.join(','))
    }

    const headers: Record<string, string> = {}
    if (accessToken) {
      headers.Authorization = `Bearer ${accessToken}`
    }

    // `https://api.gog.com/products/${appName}?locale=${language}${expandString}`
    const response = await axiosClient
      .get<ProductsEndpointData>(url.toString(), { headers })
      .catch(() => null)

    return response
  }

  /**
   * Gets array of possible installer languages
   * @param appName
   */
  async getLinuxInstallersLanguages(appName: string) {
    const response = await this.getProductApi(appName, ['downloads'])
    if (response) {
      const installers = response.data?.downloads?.installers ?? []
      const linuxInstallers = installers.filter((value) => value.os === 'linux')
      const possibleLanguages: string[] = []

      for (const installer of linuxInstallers) {
        possibleLanguages.push(installer.language)
      }

      return possibleLanguages
    } else {
      return ['en-US']
    }
  }

  /**
   * For now returns a version (we can extend it later)
   * @param appName
   * @returns
   */
  async getLinuxInstallerInfo(appName: string): Promise<
    | {
        version: string
      }
    | undefined
  > {
    const response = await this.getProductApi(appName, ['downloads'])
    if (!response) {
      return
    }
    const installers = response.data?.downloads?.installers ?? []

    for (const installer of installers) {
      if (installer.os === 'linux')
        return {
          version: installer.version
        }
    }
    return
  }

  /**
   * Runs GOGDL with the given command
   * Note: For more comments, see runLegendaryCommand
   * @param commandParts The command to run, e. g. 'update', 'install'...
   */
  async runRunnerCommand(
    commandParts: string[],
    options?: CallRunnerOptions
  ): Promise<ExecResult> {
    const { dir, bin } = getGOGdlBin(this.deps)
    const authConfig = deriveGogPaths(this.deps.paths).gogdlAuthConfig

    if (!options) {
      options = {}
    }
    if (!options.env) {
      options.env = {}
    }
    options.env.GOGDL_CONFIG_PATH = dirname(this.gogdlConfigPath)

    return this.deps.commandRunner.callRunner(
      ['--auth-config-path', authConfig, ...commandParts],
      { name: 'gog', logPrefix: LogPrefix.Gog, bin, dir },
      options
    )
  }

  /* eslint-disable @typescript-eslint/no-unused-vars */

  installState(appName: string, state: boolean) {
    logWarning(`installState not implemented on GOG Library Manager`)
  }

  getLaunchOptions(appName: string): LaunchOption[] {
    const newLaunchOptions: LaunchOption[] = []
    const infoFile = this.readInfoFile(appName)
    infoFile?.playTasks.forEach((task, index) => {
      if (
        task.type === 'FileTask' &&
        !task?.isHidden &&
        task.category !== 'document'
      ) {
        newLaunchOptions.push({
          name: task?.name || infoFile.name || '',
          parameters: `--prefer-task ${index}` // gogdl parameter to launch specific task
        })
      }
    })
    if (newLaunchOptions.length < 2) {
      return []
    }

    return newLaunchOptions
  }

  changeVersionPinnedStatus(appName: string, status: boolean) {
    const game = this.library.get(appName)
    const installed = this.installedGames.get(appName)
    if (!game || !installed) {
      return
    }
    game.install.pinnedVersion = status
    installed.pinnedVersion = status
    this.library.set(appName, game)
    this.installedGames.set(appName, installed)

    const installedArray = this.deps.stores.gog.installedGamesStore.get(
      'installed',
      []
    )

    const index = installedArray.findIndex((iGame) => iGame.appName === appName)

    if (index > -1) {
      installedArray.splice(index, 1, installed)
    }
    this.deps.stores.gog.installedGamesStore.set('installed', installedArray)
    this.deps.sendFrontendMessage('pushGameToLibrary', game)
  }

  setCyberpunkModConfig(props: { enabled: boolean; modsToLoad: string[] }) {
    const cpId = '1423049311'
    const game = this.library.get(cpId)
    const installed = this.installedGames.get(cpId)
    if (!game || !installed) {
      return
    }

    installed.cyberpunk = {
      modsEnabled: props.enabled,
      modsToLoad: props.modsToLoad
    }

    game.install = installed
    const installedArray = this.deps.stores.gog.installedGamesStore.get(
      'installed',
      []
    )

    const index = installedArray.findIndex((iGame) => iGame.appName === cpId)

    if (index > -1) {
      installedArray.splice(index, 1, installed)
    }

    this.library.set(cpId, game)
    this.installedGames.set(cpId, installed)
    this.deps.stores.gog.installedGamesStore.set('installed', installedArray)
    this.deps.sendFrontendMessage('pushGameToLibrary', game)
  }

  async getCyberpunkMods(): Promise<string[]> {
    const gameInfo = this.deps.libraryManagers.gog.getGameInfo('1423049311')
    if (!gameInfo || !gameInfo?.install?.install_path) {
      return []
    }

    const modsPath = join(gameInfo.install.install_path, 'mods')
    if (!existsSync(modsPath)) {
      return []
    }
    const modsPathContents = await readdir(modsPath)

    return modsPathContents.reduce((acc, next) => {
      const modPath = join(modsPath, next)
      const infoFilePath = join(modPath, 'info.json')

      const modStat = statSync(modPath)

      if (modStat.isDirectory() && existsSync(infoFilePath)) {
        acc.push(next)
      }

      return acc
    }, [] as string[])
  }
}

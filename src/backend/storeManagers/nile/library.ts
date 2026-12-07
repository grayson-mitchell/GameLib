import type { ManagerDeps } from 'backend/services/types'
import type { CallRunnerOptions } from 'common/types'
import JSON5 from 'json5'
import {
  LogPrefix,
  logDebug,
  logError,
  logInfo,
  logWarning
} from 'backend/logger'
import { ExecResult } from 'common/types'
import type { NileGameInfo } from 'common/types/nile'
import {
  FuelSchema,
  NileGameDownloadInfo,
  NileLibraryEntry,
  NileInstallInfo,
  NileInstallMetadataInfo
} from 'common/types/nile'
import { existsSync, readFileSync, writeFileSync } from 'graceful-fs'
import { getFileSize, getNileBin, removeSpecialcharacters } from 'backend/utils'
import { dirname, join } from 'path'
import { isDeepStrictEqual } from 'util'
import { copySync } from 'fs-extra'
import { NileUser } from './user'
import { deriveNilePaths } from './constants'
import NileGame from './games'
import type { LibraryManager } from 'common/types/game_manager'

/** The collaborators NileLibraryManager uses; narrowed by its own plan. */
export type NileManagerDeps = ManagerDeps

export default class NileLibraryManager implements LibraryManager {
  constructor(private readonly deps: NileManagerDeps) {}

  private get nilePaths() {
    return deriveNilePaths(this.deps.paths)
  }

  private installedGames: Map<string, NileInstallMetadataInfo> = new Map()
  private library: Map<string, NileGameInfo> = new Map()
  private readonly gameCache: Map<string, NileGame> = new Map()

  async init() {
    // Migrate user data from global Nile config if necessary
    const globalNileConfig = join(this.deps.paths.appData, 'nile')
    if (
      !existsSync(this.nilePaths.nileConfigPath) &&
      existsSync(globalNileConfig)
    ) {
      copySync(globalNileConfig, this.nilePaths.nileConfigPath)
      await NileUser.getUserData(this.deps)
    }

    this.refresh()
  }

  getGame(id: string): NileGame {
    const cached = this.gameCache.get(id)
    if (cached) return cached

    const game = new NileGame(id, this.deps)
    this.gameCache.set(id, game)
    return game
  }

  /**
   * The `is_installed` and `install` pair of a library entry, built from the game's installed.json
   * metadata (none when it is not installed). Shared by `loadGamesInAccount` and `installState`, so
   * what `installState` writes is what the next `refresh()` would build.
   */
  private nileInstallFields(
    info: NileInstallMetadataInfo | undefined
  ): Pick<NileGameInfo, 'install' | 'is_installed'> {
    return {
      install: info
        ? {
            install_path: info.path,
            // For some time size was undefined in installed.json, that's why we
            // need to keep this fallback to 0
            install_size: getFileSize(info.size ?? 0),
            version: info.version,
            platform: 'Windows' // Amazon Games only supports Windows
          }
        : {},
      is_installed: info !== undefined
    }
  }

  /**
   * Loads all the user's games into `library`
   */
  loadGamesInAccount() {
    if (!existsSync(this.nilePaths.nileLibrary)) {
      return
    }
    const libraryJSON: NileLibraryEntry[] = JSON.parse(
      readFileSync(this.nilePaths.nileLibrary, 'utf-8')
    )
    libraryJSON.forEach((game) => {
      const { product } = game
      const { title, productDetail } = product
      const {
        details: {
          shortDescription,
          developer,
          genres,
          releaseDate,
          backgroundUrl1,
          backgroundUrl2,
          logoUrl
        },
        iconUrl
      } = productDetail

      const { install, is_installed } = this.nileInstallFields(
        this.installedGames.get(product.id)
      )
      // Create save folder name like nile
      const safeFolderName = removeSpecialcharacters(title ?? '')
      this.library.set(product.id, {
        app_name: product.id,
        art_cover: backgroundUrl2 || iconUrl,
        art_logo: logoUrl,
        art_background: backgroundUrl1 || backgroundUrl2,
        art_square: iconUrl,
        canRunOffline: true, // Amazon Games only has offline games
        install,
        folder_name: safeFolderName,
        is_installed,
        runner: 'nile',
        title: title ?? '???',
        description: shortDescription,
        developer,
        extra: {
          reqs: [],
          genres,
          releaseDate
        },
        is_linux_native: false,
        is_mac_native: false
      })
    })
  }

  /**
   * Removes a game entry directly from Niles' installed.json config file
   *
   * @param appName The id of the app entry to remove
   */
  removeFromInstalledConfig(appName: string) {
    this.installedGames.clear()
    if (existsSync(this.nilePaths.nileInstalled)) {
      try {
        const installed: NileInstallMetadataInfo[] = JSON.parse(
          readFileSync(this.nilePaths.nileInstalled, 'utf-8')
        )
        const newInstalled = installed.filter((game) => game.id !== appName)
        writeFileSync(
          this.nilePaths.nileInstalled,
          JSON.stringify(newInstalled),
          'utf-8'
        )
      } catch (error) {
        logError(
          ['Corrupted installed.json file, cannot load installed games', error],
          LogPrefix.Nile
        )
      }
    }
  }

  /**
   * Fetches and parses the game's `fuel.json` file
   */
  fetchFuelJSON(appName: string, installedPath?: string): FuelSchema | null {
    const game = this.getGameInfo(appName)
    const basePath = installedPath ?? game?.install.install_path
    if (!basePath) {
      logError(['Could not find install path for', appName], LogPrefix.Nile)
      return null
    }

    const fuelJSONPath = join(basePath, 'fuel.json')
    logDebug(['fuel.json path:', fuelJSONPath], LogPrefix.Nile)

    if (!existsSync(fuelJSONPath)) {
      return null
    }

    try {
      return JSON5.parse(readFileSync(fuelJSONPath, 'utf-8'))
    } catch (error) {
      logError(['Could not read', `${fuelJSONPath}:`, error], LogPrefix.Nile)
    }

    return null
  }

  /**
   * Obtain a list of updateable games.
   *
   * @returns App names of updateable games.
   */
  async listUpdateableGames(): Promise<string[]> {
    if (!NileUser.isLoggedIn(this.deps)) {
      return []
    }
    logInfo('Looking for updates...', LogPrefix.Nile)

    const { stdout: output } = await this.runRunnerCommand(
      ['list-updates', '--json'],
      { abortId: 'nile-list-updates' }
    )

    if (!output) {
      /*
       * Nothing installed: nothing to update, output will be empty and JSON.parse can't
       * handle empty strings (they aren't proper JSON).
       */
      return []
    }

    const updates: string[] = JSON.parse(output)
    if (updates.length) {
      logInfo(['Found', `${updates.length}`, 'games to update'], LogPrefix.Nile)
    }
    return updates
  }

  /**
   * Refresh games in the user's library.
   *
   * Quick 261016-n7s: this spawn already proves the Amazon credential on
   * every successful run, so it also carries the Amazon sign-in latch's only
   * clear path -- the expiry probe's zero-installed `list-updates` run is
   * `unknown` by design (A4, F-49-R1-4) and never writes, so without this the
   * flag could only ever clear via a Reconnect login. Observing a spawn that
   * already happens on every refresh is not the pass triggering a sync, so
   * D-16 still holds. The signInProbe modules are imported lazily, never
   * statically, to stay out of the storeManagers import cycle (F2; the same
   * reason runnerProbes.ts gives).
   *
   * Sidecar exit contract: this observer creates no timer, watcher, socket or
   * child of its own -- the one child is the pre-existing `callRunner` spawn
   * below, already bounded by the `'nile-refresh'` abort id.
   */
  private async refreshNile(): Promise<ExecResult> {
    logInfo('Refreshing Amazon Games...', LogPrefix.Nile)

    try {
      const { createBoundedOutputCapture, classifyNileLibrarySync } =
        await import('backend/signInProbe/classify')
      const { applySignInVerdict } = await import('backend/signInProbe/verdict')
      const { epochs, outcomes } = this.deps.signIn

      // Captured before the spawn starts: a sign-in that completes while it
      // is in flight moves the epoch and the verdict is refused (T-49-10).
      const epoch = epochs.capture('nile')
      const capture = createBoundedOutputCapture()

      const res = await this.runRunnerCommand(['library', 'sync'], {
        abortId: 'nile-refresh',
        onOutput: (chunk) => capture.onOutput(chunk)
      })

      if (res.error) {
        logError(['Failed to refresh library:', res.error], LogPrefix.Nile)
      }

      const outcome = classifyNileLibrarySync({
        output: capture.text(),
        observed: capture.observed(),
        errored: Boolean(res.error),
        aborted: Boolean(res.abort)
      })
      const result = applySignInVerdict(
        {
          stores: { nile: this.deps.stores.nile },
          epochs,
          sendFrontendMessage: this.deps.sendFrontendMessage
        },
        'nile',
        outcome,
        epoch
      )
      // Mirrors pass.ts: only a non-stale verdict is recorded and published
      // (T-49-10).
      if (result !== 'stale') {
        outcomes.record('nile', outcome)
        outcomes.publish()
      }
    } catch {
      // refresh() awaits refreshNile() (261102-s32), so this catch is what
      // keeps a throw from rejecting out of refresh() into the
      // steamFlowRegistration handler (init()'s unawaited refresh() would
      // otherwise turn it into an unhandled rejection at boot). It is
      // load-bearing, not defensive decoration. The captured text must never
      // be logged, not even on this path (T-49-15) -- only what
      // applySignInVerdict already logs (the store and the verdict label).
    }

    return {
      stderr: '',
      stdout: ''
    }
  }

  getInstallMetadata(appName: string): NileInstallMetadataInfo | undefined {
    if (!existsSync(this.nilePaths.nileInstalled)) {
      return
    }

    try {
      const installed: NileInstallMetadataInfo[] = JSON.parse(
        readFileSync(this.nilePaths.nileInstalled, 'utf-8')
      )
      return installed.find((game) => game.id === appName)
    } catch (error) {
      logError(
        ['Corrupted installed.json file, cannot load installed games', error],
        LogPrefix.Nile
      )
    }
    return
  }

  /**
   * Refresh `installedGames` from file.
   */
  refreshInstalled() {
    this.installedGames.clear()
    if (existsSync(this.nilePaths.nileInstalled)) {
      try {
        const installed: NileInstallMetadataInfo[] = JSON.parse(
          readFileSync(this.nilePaths.nileInstalled, 'utf-8')
        )
        installed.forEach((metadata) => {
          this.installedGames.set(metadata.id, metadata)
        })
      } catch (error) {
        logError(
          ['Corrupted installed.json file, cannot load installed games', error],
          LogPrefix.Nile
        )
      }
    }
  }

  private defaultExecResult = {
    stderr: '',
    stdout: ''
  }

  /**
   * Get the game info of all games in the library
   *
   * @returns Array of objects.
   */
  async refresh(): Promise<ExecResult | null> {
    if (!NileUser.isLoggedIn(this.deps)) {
      return this.defaultExecResult
    }
    logInfo('Refreshing library...', LogPrefix.Nile)

    // Quick 261102-s32 / F3: await the sync so the list published below is
    // the post-sync library.json. This lengthens a nile refresh by the sync
    // duration (about 4-7s measured), which is accepted; init() still does
    // not await refresh(), so boot is unaffected.
    await this.refreshNile()
    this.refreshInstalled()
    this.loadGamesInAccount()

    const arr = Array.from(this.library.values())
    this.deps.stores.nile.libraryStore.set('library', arr)
    logInfo(
      ['Game list updated, got', `${arr.length}`, 'games'],
      LogPrefix.Nile
    )

    return this.defaultExecResult
  }

  /**
   * Get game info for a particular game.
   *
   * @param appName The AppName of the game you want the info of
   * @param forceReload Discards game info in `library` and always reads info from metadata files
   * @returns NileGameInfo
   */
  getGameInfo(appName: string, forceReload = false): NileGameInfo | undefined {
    if (!forceReload) {
      const gameInMemory = this.library.get(appName)
      if (gameInMemory) {
        return gameInMemory
      }
    }

    logInfo(['Loading', appName, 'from metadata files'], LogPrefix.Nile)
    this.refreshInstalled()
    this.loadGamesInAccount()

    const game = this.library.get(appName)
    if (!game) {
      logError(
        ['Could not find game with id', appName, `in user's library`],
        LogPrefix.Nile
      )
      return
    }
    return game
  }

  getListOfGames(): NileGameInfo[] {
    return this.deps.stores.nile.libraryStore.get('library', [])
  }

  /**
   * Get game info for a particular game.
   */
  async getInstallInfo(appName: string): Promise<NileInstallInfo> {
    const cache = this.deps.stores.nile.installStore.get(appName)
    if (cache) {
      logDebug('Using cached install info', LogPrefix.Nile)
      return cache
    }

    logInfo('Getting more details', LogPrefix.Nile)
    this.refreshInstalled()

    const game = this.library.get(appName)
    if (game) {
      const metadata = this.installedGames.get(appName)
      // Get size info from Nile
      const { stdout: output } = await this.runRunnerCommand(
        ['install', '--info', '--json', appName],
        { abortId: appName }
      )

      const { download_size }: NileGameDownloadInfo = JSON.parse(output)
      const installInfo = {
        game: {
          id: appName,
          path: '',
          version: '',
          launch_options: [],
          owned_dlc: [],
          app_name: game.app_name,
          cloud_saves_supported: false,
          external_activation: '',
          is_dlc: false,
          platform_versions: {
            Windows: metadata?.version ?? ''
          },
          title: game.title,
          ...metadata
        },
        manifest: {
          download_size,
          disk_size: download_size
        }
      }
      this.deps.stores.nile.installStore.set(appName, installInfo)
      return installInfo
    }

    logError(['Could not find game with id', appName], LogPrefix.Nile)
    return {
      game: {
        app_name: '',
        cloud_saves_supported: false,
        external_activation: '',
        id: '',
        is_dlc: false,
        launch_options: [],
        owned_dlc: [],
        path: '',
        platform_versions: {
          Windows: ''
        },
        title: '',
        version: ''
      },
      manifest: {
        disk_size: 0,
        download_size: 0
      }
    }
  }

  /**
   * Change the install path for a given game.
   *
   * @param appName
   * @param newPath
   */
  async changeGameInstallPath(appName: string, newAppPath: string) {
    const libraryGameInfo = this.library.get(appName)
    if (libraryGameInfo) libraryGameInfo.install.install_path = newAppPath
    else {
      logWarning(
        `library game info not found in changeGameInstallPath for ${appName}`,
        LogPrefix.Nile
      )
    }

    this.updateInstalledPathInJSON(appName, newAppPath)
  }

  private updateInstalledPathInJSON(appName: string, newAppPath: string) {
    // Make sure we get the latest installed info
    this.refreshInstalled()

    const installedGameInfo = this.installedGames.get(appName)
    if (installedGameInfo) installedGameInfo.path = newAppPath
    else {
      logWarning(
        `installed game info not found in changeGameInstallPath for ${appName}`,
        LogPrefix.Nile
      )
    }

    if (!existsSync(this.nilePaths.nileInstalled)) {
      logError(
        ['Could not find installed.json in', this.nilePaths.nileInstalled],
        LogPrefix.Nile
      )
      return
    }

    writeFileSync(
      this.nilePaths.nileInstalled,
      JSON.stringify(Array.from(this.installedGames.values())),
      'utf-8'
    )
    logInfo(
      ['Updated install path for', appName, 'in', this.nilePaths.nileInstalled],
      LogPrefix.Nile
    )
  }

  /**
   * Change the install state of a game without a complete library reload.
   *
   * Also brings the game's in-memory entry (what `getGameInfo` returns) and its entry in the stored
   * library list (what the renderer mirrors) in step with `installedGames`, so both are right as
   * soon as an install or an uninstall answers, not only after the next `refresh()` (90.3-11).
   *
   * @param appName
   * @param state true if its installed, false otherwise.
   */
  installState(appName: string, state: boolean) {
    if (!state) {
      this.installedGames.delete(appName)
      this.deps.stores.nile.installStore.delete(appName)
      this.syncEntryInstallFields(appName)
      return
    }

    const metadata = this.getInstallMetadata(appName)
    if (!metadata) {
      logError(['Could not find install metadata for', appName], LogPrefix.Nile)
      return
    }
    this.installedGames.set(appName, metadata)
    this.syncEntryInstallFields(appName)
  }

  /**
   * Replaces the install fields of one game's in-memory entry and of its entry in the stored list.
   * The in-memory entry is replaced, never mutated: the same object sits in the stored list. The
   * stored list is read, patched on a copy and written back only when the game is in it and its
   * fields differ. The in-memory map is never written to the store: it is empty or partial until the
   * first `refresh()` ends, and writing it would shrink the stored list.
   */
  private syncEntryInstallFields(appName: string) {
    const fields = this.nileInstallFields(this.installedGames.get(appName))

    const inMemory = this.library.get(appName)
    if (inMemory) this.library.set(appName, { ...inMemory, ...fields })

    const { libraryStore } = this.deps.stores.nile
    const stored = libraryStore.get('library', [])
    const index = stored.findIndex((game) => game.app_name === appName)
    const entry = stored[index]
    if (!entry) return
    if (
      entry.is_installed === fields.is_installed &&
      isDeepStrictEqual(entry.install, fields.install)
    ) {
      return
    }
    const next = [...stored]
    next[index] = { ...entry, ...fields }
    libraryStore.set('library', next)
  }

  async runRunnerCommand(
    commandParts: string[],
    options?: CallRunnerOptions
  ): Promise<ExecResult> {
    const { dir, bin } = getNileBin(this.deps)

    // Set NILE_CONFIG_PATH to a custom, Heroic-specific location so user-made
    // changes to Nile's main config file don't affect us
    if (!options) {
      options = {}
    }
    if (!options.env) {
      options.env = {}
    }
    options.env.NILE_CONFIG_PATH = dirname(this.nilePaths.nileConfigPath)

    return this.deps.commandRunner.callRunner(
      commandParts,
      { name: 'nile', logPrefix: LogPrefix.Nile, bin, dir },
      options
    )
  }

  getLaunchOptions = () => []

  /* eslint-disable-next-line @typescript-eslint/no-unused-vars */
  changeVersionPinnedStatus(appName: string, status: boolean) {
    logWarning(
      'changeVersionPinnedStatus not implemented on Nile Library Manager'
    )
  }
}

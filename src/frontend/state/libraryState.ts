import { create } from 'zustand'
import { subscribeWithSelector } from 'zustand/middleware'

import type {
  FavouriteGame,
  GameInfo,
  GameStatus,
  HiddenGame,
  RefreshOptions,
  Runner
} from 'common/types'
import type { RunsForMeState } from 'common/runsForMe'
import type { SteamSyncStatus } from 'common/types/ipc'
import {
  configStore,
  gameOverridesStore,
  gogInstalledGamesStore,
  gogLibraryStore,
  libraryStore,
  nileLibraryStore,
  sideloadLibrary,
  steamLibraryStore
} from 'frontend/helpers/stores'
import { getLegendaryConfig } from 'frontend/helpers'
import { attachGameOverrides } from 'frontend/helpers/gameOverrides'
import { isStore } from 'common/storeCapabilities'
import useAuthState from './authState'
import { bindStoreHooks, registerStoreForReset } from './storeKit'
import { useBottleLaunchWaiting } from './BottleLaunchWaiting'

// Phase 69 D-09: library domain store. authState (D-10 puts auth before
// library) reaches refreshLibrary, resetRunnerLibrary and setRefreshing through
// this store's real actions.

// GAP CYCLE 4 (34.5-33): `origin` identifies which call site triggered a
// refresh. Kept local rather than added to the shared RefreshOptions.
//
// debug/store-login-no-library-refresh: `rerunIfBusy` marks a request that must not be lost to the
// in-flight guard. A sign-in finishes after the running refresh began, so that refresh asked the
// store's backend while it was still signed out and cannot have loaded the store; dropping the
// sign-in's own request left the store empty until a manual Refresh. With the flag set the request
// is remembered and runs once the running refresh ends. Every other caller keeps the drop: a
// repeated click, a push or a store-exit refresh adds nothing the running one has not covered.
export type RefreshLibraryOptions = RefreshOptions & {
  origin?: string
  rerunIfBusy?: boolean
}

type GameOverride = NonNullable<GameInfo['overrides']>

export interface LibraryState {
  // Phase 69-19: the per-game operation status list (formerly the last field
  // of the GlobalState class) and its push handler, the hot path.
  libraryStatus: GameStatus[]
  handleGameStatus: (status: GameStatus) => Promise<void>
  refreshLibrary: (options: RefreshLibraryOptions) => Promise<void>
  steamMetadataSyncing: boolean
  // Phase 34.15 (34.15-02), D-06: tri-state driver of the Steam sync
  // indicator; deliberately independent of refreshingInTheBackground (the
  // old boolean defaults true and resets true after every unscoped refresh,
  // so it never meant "a refresh is running"). refreshingByRunner.steam was
  // rejected as the carrier: a boolean cannot tell "failed" from
  // "succeeded-and-empty", and the mount-time refresh is unscoped.
  steamSyncStatus: SteamSyncStatus
  setSteamMetadataSyncing: (syncing: boolean) => void
  setSteamSyncStatus: (status: SteamSyncStatus) => void
  resetRunnerLibrary: (runner: Runner) => void
  /**
   * debug/signed-out-installed-games-hidden: a sign-out's counterpart of `resetRunnerLibrary`. Empties the
   * runner's array of everything but its installed games, which need no account (the Steam sign-out
   * already does this inline). The backend keeps the same entries in the persisted cache the array
   * follows, so the two agree.
   */
  keepInstalledRunnerLibrary: (runner: Runner) => void
  setRefreshing: (value: boolean) => void

  epicLibrary: GameInfo[]
  gogLibrary: GameInfo[]
  amazonLibrary: GameInfo[]
  steamLibrary: GameInfo[]
  sideloadedLibrary: GameInfo[]
  gameUpdates: string[]
  refreshing: boolean
  refreshingInTheBackground: boolean
  // debug/login-logout-wipes-library: per-runner scoped refresh tracking, kept
  // SEPARATE from the two global flags. A single-runner refresh (login/logout of
  // ONE platform) writes here instead of `refreshing`/`refreshingInTheBackground`
  // -- those two remain reserved for a genuine all-runners refresh (mount-time
  // load, manual "Refresh Library"), so Library/index.tsx's merged-grid gate
  // never blanks every platform's games just because one platform logged in or
  // out.
  refreshingByRunner: Partial<Record<Runner, boolean>>

  updateGameOverrides: (overrides: Record<string, GameOverride>) => void
  applyGamePush: (info: GameInfo) => void
  /**
   * Applies a burst of pushes with ONE store write per library (the Mac Steam
   * Refresh pushes ~400 entries back to back; one write each re-rendered the
   * whole Library 400 times and froze typing for ~5 s).
   */
  applyGamePushes: (infos: GameInfo[]) => void
  /**
   * Drops Steam entries the backend no longer holds. Pushes only upsert, so a
   * Refresh that shrinks the set (the Mac-path demos and F2P extras after the
   * path was turned off) left the boot-time persisted extras on screen.
   * Installed entries stay, as on a signed-out boot.
   */
  reconcileSteamLibrary: (ownedAppNames: ReadonlySet<string>) => void
  /**
   * G-90.2-2-STALE: drops one appId from `gameUpdates` and from the localStorage `updates` copy, for a
   * game whose update the backend now answers is not stale (the game page's `getSteamUpdateInfo` read
   * of the ACF). `source` names the caller in the drop's log line. A game not listed is left alone.
   */
  dropGameUpdate: (appName: string, source: string) => void
  refresh: (
    library?: Runner | 'all',
    checkUpdates?: boolean,
    overridesArg?: Record<string, GameOverride>,
    origin?: string,
    /**
     * True when the caller has just awaited `window.api.refreshLibrary` for
     * exactly the runners this call includes. An empty snapshot then means
     * that write's `storeChanged` push has not landed yet (85-17 Pitfall 8),
     * not that nothing was fetched. So `refresh()` commits what the snapshot
     * holds and leaves the fill to `registerLibraryStoreFollowers`, rather
     * than fetching again.
     */
    afterBackendRefresh?: boolean
  ) => Promise<void>

  hiddenGames: HiddenGame[]
  favouriteGames: FavouriteGame[]
  customCategories: Record<string, string[]>
  currentCustomCategories: string[]

  setCurrentCustomCategories: (categories: string[]) => void
  hideGame: (appName: string, title: string) => void
  unhideGame: (appName: string) => void
  addGameToFavourites: (appName: string, title: string) => void
  removeGameFromFavourites: (appName: string) => void
  getCustomCategories: () => string[]
  getCurrentCustomCategories: () => string[]
  setCustomCategory: (newCategory: string) => void
  removeCustomCategory: (category: string) => void
  renameCustomCategory: (oldName: string, newName: string) => void
  addGameToCustomCategory: (category: string, appName: string) => void
  removeGameFromCustomCategory: (category: string, appName: string) => void

  gameOverrides: Record<string, GameOverride>
  setGameOverrides: (overrides: Record<string, GameOverride>) => void

  // Phase 19 (Plan 06), D-11/D-16: display-only three-state CrossOver
  // rating map (`number` = matched rating, `null` = looked-up-but-absent,
  // key-absent = never looked up). The grid reads this synchronously — no
  // component writes back to it, and reading it never triggers a fetch.
  crossoverRatings: Record<string, number | null>
  setCrossoverRatings: (ratings: Record<string, number | null>) => void

  // Quick 261029-mkz: per-game "Runs for me" override map, keyed
  // `${app_name}_${runner}`. Backend-persisted; this slice mirrors it.
  runsForMe: Record<string, RunsForMeState>
  setRunsForMe: (map: Record<string, RunsForMeState>) => void
}

// function to load the new key or fallback to the old one
const loadCurrentCategories = (): string[] => {
  const storage = window.localStorage
  const currentCategories = storage.getItem('current_custom_categories') || null
  if (!currentCategories) {
    const currentCategory = storage.getItem('current_custom_category') || null
    if (!currentCategory) {
      return []
    } else {
      return [currentCategory]
    }
  } else {
    return JSON.parse(currentCategories) as string[]
  }
}

const currentOverrides = () => useLibraryStateRaw.getState().gameOverrides

const applyGameOverrides = (
  lib: GameInfo[],
  overrides: Record<string, GameOverride> = currentOverrides()
) => attachGameOverrides(lib, overrides)

const loadLegendaryLibrary = (
  overrides: Record<string, GameOverride> = currentOverrides()
): GameInfo[] => applyGameOverrides(libraryStore.get('library', []), overrides)

const loadGOGLibrary = (
  overrides: Record<string, GameOverride> = currentOverrides()
): GameInfo[] => {
  const games = gogLibraryStore.get('games', [])

  const installedGames = gogInstalledGamesStore.get('installed', [])
  for (const game of games) {
    for (const installedGame of installedGames) {
      if (installedGame.appName === game.app_name) {
        game.install = installedGame
        game.is_installed = true
      }
    }
  }

  return applyGameOverrides(games, overrides)
}

const loadAmazonLibrary = (
  overrides: Record<string, GameOverride> = currentOverrides()
): GameInfo[] =>
  applyGameOverrides(nileLibraryStore.get('library', []), overrides)

const loadSteamLibrary = (
  overrides: Record<string, GameOverride> = currentOverrides()
): GameInfo[] =>
  applyGameOverrides(steamLibraryStore.get('games', []), overrides)

const loadSideloadedLibrary = (
  overrides: Record<string, GameOverride> = currentOverrides()
): GameInfo[] => applyGameOverrides(sideloadLibrary.get('games', []), overrides)

/** The library array each store-backed runner owns. A runner with no entry has no array to reset. */
const RUNNER_LIBRARY_KEY: Partial<
  Record<
    Runner,
    'epicLibrary' | 'gogLibrary' | 'amazonLibrary' | 'steamLibrary'
  >
> = {
  legendary: 'epicLibrary',
  gog: 'gogLibrary',
  nile: 'amazonLibrary',
  steam: 'steamLibrary'
}

/** Upserts a batch: one copy, O(n + k) via an index map. */
const upsertManyByAppName = (
  library: GameInfo[],
  infos: GameInfo[]
): GameInfo[] => {
  const next = [...library]
  const index = new Map<string, number>()
  next.forEach((game, i) => index.set(game.app_name, i))
  for (const info of infos) {
    const at = index.get(info.app_name)
    if (at !== undefined) {
      next[at] = info
    } else {
      index.set(info.app_name, next.length)
      next.push(info)
    }
  }
  return next
}

/**
 * Re-reads the persisted library state at boot (R5). `gameOverrides` is read
 * here, post-hydration (formerly at `create()`, before the snapshot landed; see
 * the 2026-11-10 import-time-mirror-reads todo), and passed explicitly to every
 * loader because the store still holds the stale `{}` when they run.
 */
export function readInitialLibrary(): Pick<
  LibraryState,
  | 'hiddenGames'
  | 'favouriteGames'
  | 'customCategories'
  | 'currentCustomCategories'
  | 'epicLibrary'
  | 'gogLibrary'
  | 'amazonLibrary'
  | 'steamLibrary'
  | 'sideloadedLibrary'
  | 'gameOverrides'
> {
  const gameOverrides = gameOverridesStore.get('overrides', {})
  return {
    gameOverrides,
    hiddenGames: configStore.get('games.hidden', []),
    favouriteGames: configStore.get('games.favourites', []),
    customCategories: configStore.get('games.customCategories', {}),
    currentCustomCategories: loadCurrentCategories(),
    epicLibrary: loadLegendaryLibrary(gameOverrides),
    gogLibrary: loadGOGLibrary(gameOverrides),
    amazonLibrary: loadAmazonLibrary(gameOverrides),
    steamLibrary: loadSteamLibrary(gameOverrides),
    sideloadedLibrary: loadSideloadedLibrary(gameOverrides)
  }
}

// 74 UAT 12: a Steam hand-off 'done' starts a checkForUpdates refresh seconds before Steam finishes;
// the completion then removes the badge, and that earlier refresh's stale checkGameUpdates result
// wrote it back. A checkForUpdates request that arrives while a refresh is in flight is therefore
// remembered (single slot, scopes merged to 'all') and run once when the in-flight refresh ends.
// debug/store-login-no-library-refresh: a `rerunIfBusy` request (a sign-in) is remembered the same
// way, whether or not it asks for update checks; `checkForUpdates` is kept only if some request in
// the slot asked for it, so a sign-in does not turn into an update check.
// Module scope, not store state: it is transient and must never persist.
let pendingRerun: {
  library: Runner | 'all' | undefined
  checkForUpdates: boolean
} | null = null

function recordRerun(
  { checkForUpdates, rerunIfBusy }: RefreshLibraryOptions,
  library: Runner | 'all' | undefined
): void {
  if (!checkForUpdates && !rerunIfBusy) return
  if (pendingRerun === null) {
    pendingRerun = { library, checkForUpdates: !!checkForUpdates }
    return
  }
  if (pendingRerun.library !== library) pendingRerun.library = 'all'
  if (checkForUpdates) pendingRerun.checkForUpdates = true
}

function runPendingRerun(
  refreshLibrary: (options: RefreshLibraryOptions) => Promise<void>
): void {
  if (pendingRerun === null) return
  const { library, checkForUpdates } = pendingRerun
  pendingRerun = null
  // Two fixed literals, not a computed origin: a live log must tell a sign-in's rerun from an
  // update check's, and GlobalStateRefreshLibraryOrigin pins every `origin:` to a string literal.
  const rerun = { checkForUpdates, runInBackground: true, library }
  void refreshLibrary(
    checkForUpdates
      ? { ...rerun, origin: 'update-check-rerun' }
      : { ...rerun, origin: 'busy-rerun' }
  )
}

const useLibraryStateRaw = create<LibraryState>()(
  subscribeWithSelector(
    (set, get): LibraryState => ({
      libraryStatus: [],

      handleGameStatus: async ({
        appName,
        status,
        folder,
        context,
        progress,
        runner,
        managedBySteam
      }: GameStatus): Promise<void> => {
        const { libraryStatus, gameUpdates } = get()

        // Phase 51 Plan 08 (D-51-16, folded todo): the "waiting for Steam"
        // state ends either way the launch resolves -- the game's own process
        // appearing (playing) or the launch itself ending (done). Runs before
        // every other branch below (including the !currentApp early return) so
        // neither path can skip it.
        if (status === 'playing' || status === 'done') {
          useBottleLaunchWaiting.getState().clear(appName)
        }

        const currentApp = libraryStatus.find(
          (game) => game.appName === appName
        )

        // add app to libraryStatus if it was not present
        if (!currentApp) {
          return set({
            libraryStatus: [
              ...libraryStatus,
              {
                appName,
                status,
                folder,
                context,
                progress,
                runner,
                ...(managedBySteam ? { managedBySteam } : {})
              }
            ]
          })
        }

        // if the app's status didn't change, do nothing
        if (
          currentApp.status === status &&
          currentApp.context === context &&
          !!currentApp.managedBySteam === !!managedBySteam
        ) {
          return
        }

        // if the app's status did change, remove it from the current list and then handle the new status
        const newLibraryStatus = libraryStatus.filter(
          (game) => game.appName !== appName
        )

        // in these cases we just add the new status
        // A game that ends into its save upload goes playing -> syncing-saves -> done. The funnel no longer sends a
        // done between the first two (quick 261128-dtb), so syncing-saves has to replace the entry; before, the done
        // had removed it first.
        if (
          [
            'installing',
            'updating',
            'playing',
            'extracting',
            'launching',
            'syncing-saves',
            'winetricks',
            'redist',
            'drm-setup',
            'engine-download',
            'steam-starting',
            'queued'
          ].includes(status)
        ) {
          newLibraryStatus.push({
            appName,
            status,
            folder,
            context,
            progress,
            runner,
            ...(managedBySteam ? { managedBySteam } : {})
          })
          set({ libraryStatus: newLibraryStatus })
        }

        // when error or done we remove it from the status info
        if (['error', 'done'].includes(status)) {
          // also remove from updates if it was updating
          if (currentApp.status === 'updating') {
            const updatedGamesUpdates = gameUpdates.filter(
              (game) => game !== appName
            )
            // This avoids calling legendary again before the previous process is killed when canceling
            void get().refreshLibrary({
              checkForUpdates: true,
              runInBackground: true,
              library: runner,
              origin: 'game-status'
            })

            window.localStorage.setItem(
              'updates',
              JSON.stringify(updatedGamesUpdates)
            )
            if (gameUpdates.includes(appName)) {
              window.api.logInfo(
                `[gameUpdates] dropped appIds=${appName} path=handleGameStatus prior=${currentApp.status} new=${status} runner=${runner}`
              )
            }
            set({ gameUpdates: updatedGamesUpdates })
            return set({ libraryStatus: newLibraryStatus })
          }

          void get().refreshLibrary({
            runInBackground: true,
            library: runner,
            origin: 'game-status'
          })

          set({ libraryStatus: newLibraryStatus })
        }
      },

      refreshLibrary: async ({
        checkForUpdates,
        runInBackground = true,
        library = undefined,
        origin = 'unknown',
        rerunIfBusy = false
      }: RefreshLibraryOptions): Promise<void> => {
        const libraryAtStart = get()
        if (libraryAtStart.refreshing) {
          recordRerun({ checkForUpdates, rerunIfBusy }, library)
          return
        }

        // GAP CYCLE 4 (34.5-33, item 2): this line used to be
        // `Refreshing ${library} Library`, which printed the literal word
        // `undefined` whenever `library` was omitted — indistinguishable from a
        // genuine runner name in a live log. `library ?? 'all'` matches the
        // semantics `window.api.refreshLibrary(undefined)` already carries at
        // main.ts:1051 and (gap cycle 4, plan 34.5-33) now carries in the
        // sidecar handler too — the runner-less case IS "all", never a mystery
        // value. `origin` names the call site so a live log can attribute a
        // refresh to its trigger.
        const runnerScope = library ?? 'all'
        window.api.logInfo(
          `[refreshLibrary] runner=${runnerScope} origin=${origin}`
        )

        // debug/login-logout-wipes-library: a SCOPED call (a specific runner,
        // never `undefined`/`'all'`) tracks its own `refreshingByRunner` entry
        // instead of the two GLOBAL flags below — see `.refresh()`'s matching
        // final `setState` and `StateProps.refreshingByRunner`'s doc comment for
        // why. The guard mirrors the top-of-function `if (this.state.refreshing)
        // return` above, but scoped to this ONE runner, so two overlapping
        // scoped refreshes of the SAME runner (e.g. a double-click) can't step
        // on each other; it does NOT block a DIFFERENT runner's scoped refresh
        // from starting concurrently — that's the whole point of this fix.
        const scopedRunner = library && library !== 'all' ? library : undefined
        if (scopedRunner && libraryAtStart.refreshingByRunner[scopedRunner]) {
          recordRerun({ checkForUpdates, rerunIfBusy }, library)
          return
        }

        if (scopedRunner) {
          set((prevState) => ({
            refreshingByRunner: {
              ...prevState.refreshingByRunner,
              [scopedRunner]: true
            }
          }))
        } else {
          set({
            refreshing: true,
            refreshingInTheBackground: runInBackground
          })
        }

        try {
          await window.api.refreshLibrary(library, origin)
          await get().refresh(library, checkForUpdates, undefined, origin, true)
          // Quick 261029-quw item 2: every login triggers a refresh, so a login
          // that finished in the backend heals here at the latest.
          useAuthState.getState().resyncSignInIdentityFromStores()
          runPendingRerun(get().refreshLibrary)
          return
        } catch (error) {
          window.api.logError(`Library refresh failed: ${String(error)}`)
          // debug/steam-relogin-no-autorefresh: this method's own guard above
          // (`if (this.state.refreshing) return`) means a failure here — from
          // ANY store, not just the one that just errored — permanently wedges
          // every future refreshLibrary() call (including the automatic
          // post-login refresh AND the manual Refresh button in the Games
          // tier-2 panel's Header, which calls this exact method) until
          // something outside this
          // function happens to reset `refreshing`. Reset it here so a failed
          // refresh never blocks the next attempt.
          set({ refreshing: false })
          // debug/login-logout-wipes-library: mirror that same never-wedge
          // guarantee for the scoped path — a failed scoped refresh must clear
          // its OWN `refreshingByRunner` entry, or that one runner's future
          // scoped refreshes wedge forever behind the guard just above.
          if (scopedRunner) {
            set((prevState) => ({
              refreshingByRunner: {
                ...prevState.refreshingByRunner,
                [scopedRunner]: false
              }
            }))
          }
          runPendingRerun(get().refreshLibrary)
        }
      },

      steamMetadataSyncing: false,
      steamSyncStatus: 'idle',
      setSteamMetadataSyncing: (syncing) =>
        set({ steamMetadataSyncing: syncing }),
      setSteamSyncStatus: (status) => set({ steamSyncStatus: status }),

      resetRunnerLibrary: (runner) => {
        const key = RUNNER_LIBRARY_KEY[runner]
        if (key) set({ [key]: [] })
      },
      keepInstalledRunnerLibrary: (runner) => {
        const key = RUNNER_LIBRARY_KEY[runner]
        if (!key) return
        const installed = get()[key].filter((game) => game.is_installed)
        set({ [key]: installed })
      },
      setRefreshing: (value) => set({ refreshing: value }),

      epicLibrary: [],
      gogLibrary: [],
      amazonLibrary: [],
      steamLibrary: [],
      sideloadedLibrary: [],
      gameUpdates: [],
      refreshing: false,
      refreshingInTheBackground: true,
      refreshingByRunner: {},

      updateGameOverrides: (overrides) => {
        set({
          gameOverrides: overrides,
          epicLibrary: loadLegendaryLibrary(overrides),
          gogLibrary: loadGOGLibrary(overrides),
          amazonLibrary: loadAmazonLibrary(overrides),
          sideloadedLibrary: loadSideloadedLibrary(overrides)
        })
      },

      applyGamePush: (info) => get().applyGamePushes([info]),

      applyGamePushes: (infos) => {
        const gog: GameInfo[] = []
        const epic: GameInfo[] = []
        const steam: GameInfo[] = []
        for (const info of infos) {
          if (!info.app_name) continue
          if (isStore(info, 'gog')) gog.push(info)
          else if (isStore(info, 'legendary')) epic.push(info)
          else if (isStore(info, 'steam')) steam.push(info)
        }
        const next: Partial<LibraryState> = {}
        if (gog.length)
          next.gogLibrary = upsertManyByAppName(get().gogLibrary, gog)
        if (epic.length)
          next.epicLibrary = upsertManyByAppName(get().epicLibrary, epic)
        if (steam.length)
          next.steamLibrary = upsertManyByAppName(get().steamLibrary, steam)
        if (Object.keys(next).length) set(next)
      },

      dropGameUpdate: (appName, source) => {
        const { gameUpdates } = get()
        if (!gameUpdates.includes(appName)) return
        const remaining = gameUpdates.filter((game) => game !== appName)
        window.localStorage.setItem('updates', JSON.stringify(remaining))
        window.api.logInfo(
          `[gameUpdates] dropped appIds=${appName} path=${source}`
        )
        set({ gameUpdates: remaining })
      },

      reconcileSteamLibrary: (ownedAppNames) => {
        const current = get().steamLibrary
        const kept = current.filter(
          (g) => ownedAppNames.has(g.app_name) || g.is_installed
        )
        if (kept.length !== current.length) set({ steamLibrary: kept })
      },

      refresh: async (
        library,
        checkUpdates = false,
        overridesArg,
        origin = 'unknown',
        afterBackendRefresh = false
      ) => {
        console.log('refreshing')

        const {
          epicLibrary: startEpic,
          gogLibrary: startGog,
          amazonLibrary: startAmazon,
          gameUpdates
        } = get()
        const auth = useAuthState.getState()

        const overrides = overridesArg || currentOverrides()

        // `library` names the ONE runner this refresh is scoped to. `undefined`
        // (or 'all') means "no scope": touch everything.
        const scopedRunner = library && library !== 'all' ? library : undefined
        const includesEpic = !scopedRunner || isStore(scopedRunner, 'legendary')
        const includesGog = !scopedRunner || isStore(scopedRunner, 'gog')
        const includesAmazon = !scopedRunner || isStore(scopedRunner, 'nile')

        let updates = gameUpdates
        let updatesSource:
          | 'checkGameUpdates'
          | 'start-snapshot'
          | 'start-snapshot-after-check-failed' = 'start-snapshot'
        if (checkUpdates) {
          try {
            updates = await window.api.checkGameUpdates()
            updatesSource = 'checkGameUpdates'
          } catch (error) {
            updatesSource = 'start-snapshot-after-check-failed'
            window.api.logError(`Game update check failed: ${String(error)}`)
          }
        }

        const currentLibraryLength = startEpic?.length

        // This reads the caches. For GOG and Amazon it never asks the backend to
        // refresh the runner: `refreshLibrary` has already asked it for the same
        // scope before it calls `refresh()`. Testing the length of the in-memory
        // array too made a fresh login (which empties it before refreshing)
        // refetch data the cache already held (measured:
        // debug/resolved/gog-login-ui-never-updates.md, ~10s for nothing). Since
        // 85-17 the RPC reply and the store push have no relative order, so an
        // empty read here means the refill has not landed yet, and
        // `registerLibraryStoreFollowers` applies it when it does
        // (debug/scoped-refresh-stale-library). Asking the backend again for it
        // cost a second full GOG library + gamesdb fetch on every reconnect after
        // an offline version-change launch
        // (todo 2026-11-25-gog-double-refresh-on-reconnect).
        //
        // Epic's empty-cache fill is not only a read: `readConfig('library')`
        // runs a legendary refresh in the backend. So it is skipped after a
        // backend refresh (`afterBackendRefresh`, quick 261128-u6z) and kept for
        // a standalone call. Each block is also gated on its `includesX` flag: a
        // runner-scoped call never re-reads the other runners' caches, and a
        // variable that was not recomputed defaults to the UNCHANGED current
        // value, never an empty placeholder.
        let epicLibrary = startEpic
        if (includesEpic) {
          epicLibrary = libraryStore.get('library', [])
          if (
            auth.epicUsername &&
            !epicLibrary.length &&
            !afterBackendRefresh
          ) {
            window.api.logInfo('No cache found, getting data from legendary...')
            const { library: legendaryLibrary } = await getLegendaryConfig()
            epicLibrary = legendaryLibrary
          }
        }

        let gogLibrary = startGog
        if (includesGog) {
          gogLibrary = loadGOGLibrary(overrides)
          // Diagnostic for the intermittent empty library after sign-in (G-92.2-5, G-92.2-6b), booleans and counts only.
          window.api.logInfo(
            `[refreshLibrary:read] runner=gog origin=${origin} signedIn=${Boolean(auth.gogUsername)} cached=${gogLibrary.length}`
          )
          if (auth.gogUsername && !gogLibrary.length) {
            window.api.logInfo(
              'GOG cache is empty after the library refresh; the library shows it when the store write lands'
            )
          }
        }

        let amazonLibrary = startAmazon
        if (includesAmazon) {
          amazonLibrary = nileLibraryStore.get('library', [])
          // Diagnostic for the intermittent empty library after sign-in (G-92.2-5, G-92.2-6b), booleans and counts only.
          window.api.logInfo(
            `[refreshLibrary:read] runner=nile origin=${origin} signedIn=${Boolean(auth.amazonUserId)} cached=${amazonLibrary.length}`
          )
          if (auth.amazonUserId && !amazonLibrary.length) {
            window.api.logInfo(
              'Amazon cache is empty after the library refresh; the library shows it when the store write lands'
            )
          }
        }

        const updatedSideload = sideloadLibrary.get('games', [])

        // Functional form: two scoped refreshes can overlap, so the flag map is
        // read at commit time, not from a snapshot taken when this started.
        let droppedUpdates: string[] = []
        let snapshotStale = false
        set((prev) => {
          // The check lists the games before it asks the stores, so a game
          // pinned meanwhile can still be in its answer.
          const pinned = new Set(
            (includesGog ? gogLibrary : prev.gogLibrary)
              .filter(
                (game) => isStore(game, 'gog') && game.install?.pinnedVersion
              )
              .map((game) => game.app_name)
          )
          updates = updates.filter((id) => !pinned.has(id))
          droppedUpdates = prev.gameUpdates.filter(
            (id) => !updates.includes(id)
          )
          // true: another write landed during this refresh's awaits (the race)
          snapshotStale = prev.gameUpdates !== gameUpdates
          const next: Partial<LibraryState> = {
            gameUpdates: updates,
            sideloadedLibrary: applyGameOverrides(updatedSideload, overrides)
          }

          if (includesEpic) {
            next.epicLibrary = applyGameOverrides(epicLibrary, overrides)
          }
          if (includesGog) {
            next.gogLibrary = gogLibrary
          }
          if (includesAmazon) {
            next.amazonLibrary = amazonLibrary
          }

          // A no-scope call clears the two GLOBAL flags; a single-runner call
          // clears ONLY that runner's own entry, so the merged-grid gate that
          // reads the global flags is unaffected by one platform finishing.
          if (!scopedRunner) {
            next.refreshing = false
            next.refreshingInTheBackground = true
          } else {
            next.refreshingByRunner = {
              ...prev.refreshingByRunner,
              [scopedRunner]: false
            }
          }

          return next
        })

        // Diagnostic for the 2026-11-13 stale-badge todo; intentionally
        // permanent (fires only on a shrink, which is rare).
        if (droppedUpdates.length > 0) {
          window.api.logInfo(
            `[gameUpdates] dropped appIds=${droppedUpdates.join(',')} path=refresh origin=${origin} runner=${library ?? 'all'} checkUpdates=${checkUpdates} source=${updatesSource} snapshotStale=${snapshotStale}`
          )
        }

        if (currentLibraryLength !== epicLibrary.length) {
          // The class forced a re-render here; the store's set() already
          // notified every subscriber and the bridge.
          window.api.logInfo('Force Update')
        }
      },

      hiddenGames: [],
      favouriteGames: [],
      customCategories: {},
      currentCustomCategories: [],

      setCurrentCustomCategories: (newCustomCategories) => {
        window.localStorage.setItem(
          'current_custom_categories',
          JSON.stringify(newCustomCategories)
        )
        set({ currentCustomCategories: newCustomCategories })
      },

      hideGame: (appNameToHide, appTitle) => {
        const newHiddenGames = [
          ...get().hiddenGames,
          { appName: appNameToHide, title: appTitle }
        ]
        set({ hiddenGames: newHiddenGames })
        configStore.set('games.hidden', newHiddenGames)
      },

      unhideGame: (appNameToUnhide) => {
        const newHiddenGames = get().hiddenGames.filter(
          ({ appName }) => appName !== appNameToUnhide
        )
        set({ hiddenGames: newHiddenGames })
        configStore.set('games.hidden', newHiddenGames)
      },

      addGameToFavourites: (appNameToAdd, appTitle) => {
        const newFavouriteGames = [
          ...get().favouriteGames.filter((fav) => fav.appName !== appNameToAdd),
          { appName: appNameToAdd, title: appTitle }
        ]
        set({ favouriteGames: newFavouriteGames })
        configStore.set('games.favourites', newFavouriteGames)
      },

      removeGameFromFavourites: (appNameToRemove) => {
        const newFavouriteGames = get().favouriteGames.filter(
          ({ appName }) => appName !== appNameToRemove
        )
        set({ favouriteGames: newFavouriteGames })
        configStore.set('games.favourites', newFavouriteGames)
      },

      getCustomCategories: () =>
        Array.from(new Set(Object.keys(get().customCategories))).sort(),

      getCurrentCustomCategories: () =>
        Array.from(new Set(get().currentCustomCategories)).sort(),

      setCustomCategory: (newCategory) => {
        const newCustomCategories = {
          ...get().customCategories,
          [newCategory]: []
        }

        // when adding a new category, if there are categories selected, select the new
        // one too so the game doesn't disappear form the library
        let newCurrentCustomCategories = get().currentCustomCategories
        if (get().currentCustomCategories.length > 0) {
          newCurrentCustomCategories = [
            ...newCurrentCustomCategories,
            newCategory
          ]
        }

        set({
          customCategories: newCustomCategories,
          currentCustomCategories: newCurrentCustomCategories
        })
        configStore.set('games.customCategories', newCustomCategories)
      },

      removeCustomCategory: (category) => {
        if (!get().customCategories[category]) return

        const newCustomCategories = Object.fromEntries(
          Object.entries(get().customCategories).filter(
            ([key]) => key !== category
          )
        )
        set({ customCategories: newCustomCategories })

        const updatedCategories = get()
          .getCurrentCustomCategories()
          .filter((cat) => cat !== category)
        get().setCurrentCustomCategories(updatedCategories)
        const numberOfCategories = updatedCategories.length

        if (numberOfCategories < 1) {
          get().setCurrentCustomCategories(['preset_uncategorized'])
        }
        configStore.set('games.customCategories', newCustomCategories)
      },

      renameCustomCategory: (oldName, newName) => {
        const games = get().customCategories[oldName]
        if (!games) return

        const newCustomCategories = {
          ...Object.fromEntries(
            Object.entries(get().customCategories).filter(
              ([key]) => key !== oldName
            )
          ),
          [newName]: games
        }

        set({ customCategories: newCustomCategories })
        configStore.set('games.customCategories', newCustomCategories)

        const newCurrentCustomCategories = get().currentCustomCategories.map(
          (cat) => (cat === oldName ? newName : cat)
        )
        get().setCurrentCustomCategories(newCurrentCustomCategories)
      },

      addGameToCustomCategory: (category, appName) => {
        const gamesInCategory = [
          ...(get().customCategories[category] || []),
          appName
        ]

        const newCustomCategories = {
          ...get().customCategories,
          [category]: gamesInCategory
        }

        set({ customCategories: newCustomCategories })
        configStore.set('games.customCategories', newCustomCategories)
      },

      removeGameFromCustomCategory: (category, appName) => {
        if (!get().customCategories[category]) return

        const newCustomCategories: Record<string, string[]> = {}
        for (const [key, games] of Object.entries(get().customCategories)) {
          if (key === category)
            newCustomCategories[key] = games.filter((game) => game !== appName)
          else newCustomCategories[key] = games
        }

        set({ customCategories: newCustomCategories })
        configStore.set('games.customCategories', newCustomCategories)
      },

      // Create-time read preserved (import-time timing, see
      // .planning/todos/pending/2026-11-10-import-time-mirror-reads-before-hydration.md)
      gameOverrides: {},
      setGameOverrides: (gameOverrides) => set({ gameOverrides }),

      crossoverRatings: {},
      setCrossoverRatings: (crossoverRatings) => set({ crossoverRatings }),

      runsForMe: {},
      setRunsForMe: (runsForMe) => set({ runsForMe })
    })
  )
)

registerStoreForReset(useLibraryStateRaw)

/** True only while a legendary (Epic) game is in the 'installing' status. */
export const selectInstallingEpicGame = (
  state: Pick<LibraryState, 'libraryStatus'>
): boolean =>
  state.libraryStatus.some(
    (game) => game.status === 'installing' && isStore(game, 'legendary')
  )

/**
 * D-08: persists `gameUpdates` to localStorage 'updates' on every change. It
 * fires immediately to reproduce the class's componentDidUpdate write on its
 * first post-mount pass.
 */
export function registerLibrarySideEffects(): void {
  useLibraryStateRaw.subscribe(
    (state) => state.gameUpdates,
    (gameUpdates) => {
      window.localStorage.setItem('updates', JSON.stringify(gameUpdates))
    },
    { fireImmediately: true }
  )
}

/**
 * One library array and the snapshot values it is derived from (debug/scoped-refresh-stale-library).
 * `raw` returns the snapshot values themselves, never a fallback built per call, so two reads of an
 * unchanged snapshot compare identical.
 */
interface LibraryFollower {
  subscribe: ReadonlyArray<(callback: () => void) => () => void>
  raw: () => readonly unknown[]
  /**
   * `state` is the library state at commit time; `previous` and `raw` are the snapshot values the
   * follower last applied and the ones it applies now. A follower that rebuilds its whole list from
   * the snapshot ignores all three.
   */
  derive: (
    state: LibraryState,
    previous: readonly unknown[],
    raw: readonly unknown[]
  ) => Partial<LibraryState>
  /** Runs before this follower applies a snapshot (Steam: the buffered per-game pushes). */
  flushFirst?: boolean
  /** Diagnostic for the intermittent empty library after sign-in (G-92.2-5, G-92.2-6b): log each commit's count. */
  trace?: 'gog' | 'nile'
}

/** One Steam entry as the snapshot holds it; unchanged entries compare equal however they were parsed. */
const sameSteamEntry = (a: GameInfo, b: GameInfo): boolean =>
  a === b || JSON.stringify(a) === JSON.stringify(b)

/**
 * Applies the entries the Steam snapshot itself changed since the one last applied: the entries it
 * gained or changed are upserted (with the current overrides) and the ones it no longer holds are
 * dropped. Every other entry in `steamLibrary` is left as it is, so a per-game push that ran ahead
 * of the snapshot survives a snapshot that changed something else (T-90.2-83, Pitfall 8).
 */
function deriveSteamFromSnapshot(
  state: LibraryState,
  previous: readonly unknown[],
  raw: readonly unknown[]
): Partial<LibraryState> {
  const before = (previous[0] as GameInfo[] | undefined) ?? []
  const after = (raw[0] as GameInfo[] | undefined) ?? []
  if (!Array.isArray(after)) return {}

  const beforeByName = new Map(before.map((g) => [g.app_name, g]))
  const afterNames = new Set(after.map((g) => g.app_name))
  const dropped = new Set(
    before.map((g) => g.app_name).filter((name) => !afterNames.has(name))
  )
  const changed = after.filter((g) => {
    const old = beforeByName.get(g.app_name)
    return old === undefined || !sameSteamEntry(old, g)
  })

  let library = state.steamLibrary
  if (dropped.size) library = library.filter((g) => !dropped.has(g.app_name))
  if (changed.length) {
    library = upsertManyByAppName(
      library,
      applyGameOverrides(changed, state.gameOverrides)
    )
  }
  return library === state.steamLibrary ? {} : { steamLibrary: library }
}

const LIBRARY_FOLLOWERS: readonly LibraryFollower[] = [
  {
    subscribe: [(cb) => libraryStore.onChange(cb)],
    raw: () => [libraryStore.get('library')],
    derive: () => ({ epicLibrary: loadLegendaryLibrary() })
  },
  {
    subscribe: [
      (cb) => gogLibraryStore.onChange(cb),
      (cb) => gogInstalledGamesStore.onChange(cb)
    ],
    raw: () => [
      gogLibraryStore.get('games'),
      gogInstalledGamesStore.get_nodefault('installed')
    ],
    derive: () => ({ gogLibrary: loadGOGLibrary() }),
    trace: 'gog'
  },
  {
    subscribe: [(cb) => nileLibraryStore.onChange(cb)],
    raw: () => [nileLibraryStore.get('library')],
    derive: () => ({ amazonLibrary: loadAmazonLibrary() }),
    trace: 'nile'
  },
  {
    subscribe: [(cb) => steamLibraryStore.onChange(cb)],
    raw: () => [steamLibraryStore.get('games')],
    derive: deriveSteamFromSnapshot,
    flushFirst: true
  }
]

/**
 * Keeps the Epic, GOG, Amazon and Steam library arrays following the renderer's store snapshot, so a list
 * the backend writes becomes visible however its push is ordered against the RPC that caused it.
 *
 * Why this exists: `refresh()` reads each runner's cache from the snapshot, and a scoped
 * `refreshLibrary` calls it the moment its RPC resolves. The shell announces a sidecar store write
 * only after persisting it, while it answers the RPC the instant the response line is read (85-17;
 * Pitfall 8: an event and an invoke response have no relative order). The RPC therefore routinely
 * wins, `refresh()` commits the pre-refresh list, and nothing looked again when the push landed: the
 * game a store-exit or sign-in refresh had just fetched stayed missing until a full refresh slow
 * enough to run after the push. The library state now re-derives a list whenever its snapshot
 * values change, as `updateGameOverrides` already does from the same loaders, so `refresh()` can
 * keep reading the snapshot without having to be the only thing that does.
 *
 * Steam follows too, but at entry level (G-90.2-X-REFRESH). Its list is also fed by per-game pushes
 * that run ahead of the persisted set (`applyGamePushes`), so rebuilding the whole array from a
 * snapshot could undo a newer push with an older value. The Steam follower applies only the entries
 * the snapshot changed since the one it last applied (`deriveSteamFromSnapshot`); a pushed entry the
 * snapshot did not touch keeps its pushed state. Before it applies, `flushPendingGamePushes` runs so
 * pushes buffered in the renderer land first, as `reconcileSteamLibraryWithBackend` does. That
 * reconcile stays a removal-only pass (`reconcileSteamLibrary` never adds an entry), so it cannot
 * resurrect an app the follower removed.
 *
 * A cache write arrives as two pushes (the value, then its `__timestamp`), so a change is applied
 * only when one of the raw values differs from the last one seen: one commit per write. The
 * returned function unsubscribes (tests); the app registers once and never disposes (D-07).
 */
export function registerLibraryStoreFollowers(
  flushPendingGamePushes: () => void = () => undefined
): () => void {
  const disposers: Array<() => void> = []
  for (const follower of LIBRARY_FOLLOWERS) {
    let seen = follower.raw()
    const onChange = () => {
      const raw = follower.raw()
      if (raw.every((value, i) => value === seen[i])) return
      const previous = seen
      seen = raw
      if (follower.flushFirst) flushPendingGamePushes()
      const next = follower.derive(useLibraryStateRaw.getState(), previous, raw)
      if (Object.keys(next).length) useLibraryStateRaw.setState(next)
      if (follower.trace) {
        const list =
          follower.trace === 'gog' ? next.gogLibrary : next.amazonLibrary
        window.api.logInfo(
          `[libraryFollow] runner=${follower.trace} count=${list?.length ?? 0}`
        )
      }
    }
    for (const subscribe of follower.subscribe) {
      disposers.push(subscribe(onChange))
    }
  }
  return () => {
    for (const dispose of disposers) dispose()
  }
}

const useLibraryState = bindStoreHooks(useLibraryStateRaw)
export default useLibraryState

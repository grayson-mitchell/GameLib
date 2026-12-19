import './index.css'

import React, {
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  useLayoutEffect
} from 'react'

import { createPortal } from 'react-dom'

import ArrowDropUp from '@mui/icons-material/ArrowDropUp'
import { Header, UpdateComponent } from 'frontend/components/UI'
import { useTranslation } from 'react-i18next'
import Fuse from 'fuse.js'

import {
  useAmazonAccount,
  useCustomCategories,
  useEpicAccount,
  useFavouriteGames,
  useGogAccount,
  useHiddenGames,
  useSteamAccount
} from 'frontend/state/accountHooks'
import useSettingsState from 'frontend/state/settingsState'
import useUiState from 'frontend/state/uiState'

import GamesList from './components/GamesList'
import { GameInfo, Runner } from 'common/types'
import ErrorComponent from 'frontend/components/UI/ErrorComponent'
import { countUnfilteredGames, findSilentlyExcludedGames } from './gameCount'
import { normalizeTitle } from 'frontend/helpers/library'
import FocusRowStrip from './components/FocusRowStrip'
import LibraryContext from './LibraryContext'
import {
  readLibrarySessionSearch,
  writeLibrarySessionSearch
} from './librarySessionSearch'
import {
  FilterEngineDeps,
  FilterEngineState,
  FilterMode,
  NoStorePageMode,
  RunnabilityTier,
  StoreFacetValue
} from 'frontend/types'
import useLibraryState from 'frontend/state/libraryState'
import { reconcileNonAvailableGames } from 'frontend/hooks/constants'
import EmptyLibraryMessage from './components/EmptyLibrary'
import CategoriesManager from './components/CategoriesManager'
import LibraryTour from './components/LibraryTour'
import AlphabetFilter from './components/AlphabetFilter'
import FilterChipRow from './components/FilterChipRow'
import { renderableActiveFilters } from './components/FilterChipRow/chipLabels'
import FilterZeroResult from './components/FilterZeroResult'
import { openInstallGameModal } from 'frontend/state/InstallGameModal'
import { Tier2PortalContext } from 'frontend/components/UI/NavShell/Tier2PortalContext'
import { configStore } from 'frontend/helpers/stores'
import { collectSignInInputs } from 'frontend/helpers/signInInputs'
import useAuthState from 'frontend/state/authState'
import {
  defaultDirectionFor,
  readLibrarySortPrefs,
  sortAndGroupLibrary,
  writeLibraryGroupBy,
  writeLibrarySortDirection,
  writeLibrarySortField
} from './librarySort'
import type {
  LibraryGroupBy,
  LibrarySortDirection,
  LibrarySortField
} from './librarySort'
import SteamSyncNotice from './components/SteamSyncNotice'
import LibrarySignInNotice from './components/LibrarySignInNotice'
import { resolveSteamSyncIndicator } from './librarySyncIndicator'
import { resolveSteamVisibility } from './steamLibraryVisibility'
import { resolveStoreVisibility } from './storeLibraryVisibility'
// Namespace import: filterEngine's helpers are referenced as
// `filterEngine.xxx` throughout this file rather than named imports, so a
// call site is this identifier's only appearance in the file (see the
// acceptance criteria on 34.11-04-PLAN.md Tasks 2/3 -- each migration
// helper and describeActiveFilters must be called exactly once, provably,
// with no separate import-line match to conflate with a real call).
import * as filterEngine from './filterEngine'
// CR-01: the grid/count call shape lives in this React-free module, not
// inline here, so a unit test can exercise the REAL production wiring
// instead of a hand-written replica of it.
import {
  buildEngineDeps,
  buildGridPipeline,
  collectionIsStale
} from './engineWiring'
import { applyLibraryTileWidth, readLibraryTileWidth } from './libraryTileSize'
import { useNonSteamLastPlayed } from './useNonSteamLastPlayed'
import { useWikiMetacriticScores } from './useWikiMetacriticScores'

const storage = window.localStorage

type SearchableGame = {
  original: GameInfo
  title: string
  normalizedTitle: string
}

export default React.memo(function Library(): JSX.Element {
  const { t } = useTranslation()
  const { target: tier2PortalTarget, setFilled: setTier2PortalFilled } =
    useContext(Tier2PortalContext)

  const {
    refreshing,
    refreshingInTheBackground,
    sideloadedLibrary,
    gameUpdates,
    steamSyncStatus,
    libraryStatus
  } = useLibraryState.keys(
    'refreshing',
    'refreshingInTheBackground',
    'sideloadedLibrary',
    'gameUpdates',
    'steamSyncStatus',
    'libraryStatus'
  )
  const epic = useEpicAccount()
  const gog = useGogAccount()
  const amazon = useAmazonAccount()
  const steam = useSteamAccount()
  const signInProbeOutcomes = useAuthState((s) => s.signInProbeOutcomes)
  const favouriteGames = useFavouriteGames()
  const customCategories = useCustomCategories()
  const hiddenGames = useHiddenGames()
  const platform = useUiState((s) => s.platform)
  const focusRow = useSettingsState((s) => s.focusRow)

  const [layout, setLayout] = useState(storage.getItem('layout') || 'grid')
  const handleLayout = (layout: string) => {
    storage.setItem('layout', layout)
    setLayout(layout)
  }

  // Restore the saved tile width before the first Library paint so nothing
  // flashes at the default. The slider writes the same property on change.
  useLayoutEffect(() => {
    applyLibraryTileWidth(
      document.documentElement,
      readLibraryTileWidth(storage)
    )
  }, [])

  // Quick 261029-riq: the single-select `libraryView` is retired. A saved
  // 'installed' view becomes the independent Installed toggle; 'recentlyPlayed'
  // and 'favourites' fall back to All (they remain Focus row options). The
  // migration is one-shot and idempotent: the result is persisted under
  // `libraryInstalledOnly` and the old key removed.
  const [installedOnly, setInstalledOnly_] = useState<boolean>(() => {
    const migrated = filterEngine.migrateLegacyLibraryView(
      storage.getItem('libraryView'),
      storage.getItem('libraryInstalledOnly')
    )
    storage.setItem('libraryInstalledOnly', JSON.stringify(migrated))
    storage.removeItem('libraryView')
    return migrated
  })
  const setInstalledOnlyPersisted = (value: boolean) => {
    storage.setItem('libraryInstalledOnly', JSON.stringify(value))
    setInstalledOnly_(value)
  }

  // D-01: opt-in store facet, migrated from the legacy opt-out
  // storesFilters shape via filterEngine's D-02 migration helper (discards,
  // never translates).
  const [storeFacet, setStoreFacet_] = useState<StoreFacetValue[]>(() =>
    filterEngine.migrateStoreFacetSelection(
      storage.getItem('storeFacet'),
      storage.getItem('storesFilters')
    )
  )
  const setStoreFacetPersisted = (value: StoreFacetValue[]) => {
    storage.setItem('storeFacet', JSON.stringify(value))
    setStoreFacet_(value)
  }

  // D-01: opt-in runnability facet, migrated from the legacy
  // platformsFilters shape.
  // Quick 261029-riq (D-riq-2): 'native' left this facet group for the Native
  // chip. A persisted facet containing it is split once, in this initialiser
  // (`platform` comes from the app stores and is already in scope): 'native'
  // is stripped and persisted, and `libraryNativeOnly` is set before the
  // nativeOnly state below reads it (initialisers run in declaration order).
  const [runnabilityFacet, setRunnabilityFacet_] = useState<RunnabilityTier[]>(
    () => {
      const migrated = filterEngine.migrateRunnabilityFacetSelection(
        storage.getItem('runnabilityFacet'),
        storage.getItem('platformsFilters')
      )
      const split = filterEngine.splitNativeFromRunnabilityFacet(
        migrated,
        platform
      )
      if (split.tiers.length !== migrated.length) {
        storage.setItem('runnabilityFacet', JSON.stringify(split.tiers))
        if (split.nativeOnly) {
          storage.setItem('libraryNativeOnly', 'true')
        }
      }
      return split.tiers
    }
  )
  const setRunnabilityFacetPersisted = (value: RunnabilityTier[]) => {
    storage.setItem('runnabilityFacet', JSON.stringify(value))
    setRunnabilityFacet_(value)
  }

  // Quick 261029-riq: the All/Native pair (false = All). Forced off on win32
  // in `engineState` (D-riq-1), so a stale flag from another OS has no effect.
  const [nativeOnly, setNativeOnly_] = useState<boolean>(
    () => storage.getItem('libraryNativeOnly') === 'true'
  )
  const setNativeOnlyPersisted = (value: boolean) => {
    storage.setItem('libraryNativeOnly', JSON.stringify(value))
    setNativeOnly_(value)
  }

  // D-21: single-select collection -- a customCategories key, the literal
  // 'preset_uncategorized', or null for no constraint. An empty string or
  // absent key both yield null.
  const [currentCollection, setCurrentCollection_] = useState<string | null>(
    () => storage.getItem('libraryCollection') || null
  )
  const setCurrentCollectionPersisted = (value: string | null) => {
    storage.setItem('libraryCollection', value ?? '')
    setCurrentCollection_(value)
  }

  // WR-09 (quick 260827-t9c): a renamed or deleted category leaves
  // `currentCollection` naming a key `customCategories` no longer has --
  // `passesCollection` then rejects every game, the grid goes empty, the
  // zero-result sentence names a collection that no longer exists, and the
  // Collections list has no row left to click to clear it. That is an
  // unrecoverable state reachable by ordinary use of `CategoriesManager`
  // (renaming or deleting the category currently selected). This effect
  // clears the persisted selection instead. `setCurrentCollectionPersisted`
  // is a plain function redefined every render -- deliberately NOT in the
  // dependency array below (that would loop); it is stable enough for this
  // purpose because it closes over nothing that changes independently of
  // `currentCollection` itself.
  useEffect(() => {
    if (collectionIsStale(currentCollection, customCategories.list)) {
      setCurrentCollectionPersisted(null)
    }
  }, [currentCollection, customCategories.list])

  // RESEARCH assumption A1, resolved in favour of active removal (D-02):
  // the legacy opt-out filter keys are discarded once, guarded by this
  // sentinel so the effect never races LibraryFilters (still mounted and
  // still writing these keys until plan 09 retires it), and never re-runs
  // (D-02 requires a one-time reset, a claim a re-running effect cannot
  // make). This whole effect plus its sentinel is deletable once plan 09
  // lands.
  useEffect(() => {
    if (storage.getItem('facetOptInMigrated') === '1') {
      return
    }
    storage.removeItem('storesFilters')
    storage.removeItem('platformsFilters')
    storage.removeItem('crossoverRatingFilters')
    storage.setItem('facetOptInMigrated', '1')
  }, [])

  // Recent-games source mirrors RecentlyPlayed/index.tsx's own read -- and,
  // WR-05 (quick 260827-t9c), its own refresh too. This used to be a
  // `useMemo(..., [])`, captured once at mount and never updated: launching
  // or stopping a game during the session left `recentAppNames` (and every
  // downstream consumer via `engineDeps`) frozen at whatever `games.recent`
  // held when Library first mounted. Now state, refreshed on the same
  // `handleRecentGamesChanged` push `RecentlyPlayed/index.tsx` already
  // subscribes to.
  //
  // REJECTED the review's fallback of adding `libraryStatus` to a dependency
  // array instead: `libraryStatus` is the install/download status array,
  // which changes on every progress tick, so depending on it would
  // recompute this (and, through `engineDeps`, invalidate every downstream
  // memo) continuously during any download -- a re-render storm bought for
  // a value that only actually changes when a game is launched or stopped.
  // `handleRecentGamesChanged` fires exactly on that real event and is the
  // review's own primary recommendation.
  const [recentAppNames, setRecentAppNames] = useState<string[]>(() =>
    configStore.get('games.recent', []).map((entry) => entry.appName)
  )
  useEffect(() => {
    const loadRecentAppNames = () => {
      setRecentAppNames(
        configStore.get('games.recent', []).map((entry) => entry.appName)
      )
    }
    const removeRecentGamesChangedListener =
      window.api.handleRecentGamesChanged(loadRecentAppNames)
    return () => {
      removeRecentGamesChangedListener()
    }
  }, [])

  // quick/260924-g7r: the Games-grid half and the Store-facet half of Steam's
  // visibility decision now come from one resolver call, so a memo change
  // upstream cannot leave the two disagreeing. See
  // `steamLibraryVisibility.ts`'s `resolveSteamVisibility` header for the
  // mechanism (threat T-34.11-12, Spoofing).
  const steamVisibility = useMemo(() => {
    return resolveSteamVisibility({
      library: steam?.library ?? [],
      steamUsername: steam?.username,
      steamSyncStatus
    })
  }, [steam?.library, steam?.username, steamSyncStatus])

  // debug/signed-out-installed-games-hidden: Epic, GOG and Amazon now take the
  // same decision Steam takes above, from one resolver call each. A store you
  // are signed out of still shows its INSTALLED games (their install is on
  // local disk and they launch without a session) and still gets a Store row
  // while there is at least one of them; only its owned-but-not-installed
  // games need the account. Before this each of the three read its account
  // identity and nothing else, so a sign-out hid every game of the store and
  // dropped the row. The identity keys are unchanged: `epic.username`,
  // `gog.username`, and `amazon.user_id` for Amazon (review WR-03; operator
  // chose user_id, 2026-08-25). See `storeLibraryVisibility.ts`.
  const epicVisibility = useMemo(() => {
    return resolveStoreVisibility({
      library: epic.library,
      signedIn: !!epic.username
    })
  }, [epic.library, epic.username])
  const gogVisibility = useMemo(() => {
    return resolveStoreVisibility({
      library: gog.library,
      signedIn: !!gog.username
    })
  }, [gog.library, gog.username])
  const amazonVisibility = useMemo(() => {
    return resolveStoreVisibility({
      library: amazon.library,
      signedIn: !!amazon.user_id
    })
  }, [amazon.library, amazon.user_id])

  // D-04: the store facet values whose account is connected, reusing the
  // same gating values makeLibrary() already uses below -- the Store group
  // renders a row only for a store that has games to show, never a
  // permanent 0.
  //
  // That parity is the security control, not a tidiness preference: threat
  // T-34.11-12 (Spoofing) is closed BY the two sites agreeing. Amazon read
  // `amazon.username` here while makeLibrary read `amazon.user_id`, so a
  // username-without-user_id account rendered an Amazon row over a grid with
  // no Amazon games -- the permanent-0 row this comment promises cannot
  // happen (review WR-03; operator chose user_id, 2026-08-25). Every gate
  // below is now pinned against makeLibrary by connectedStoresParity.test.ts;
  // change one site and CI fails until the other follows.
  //
  // Steam had the SAME class of divergence, reopened as T-34.11-12:
  // `connectedStores` read `steam?.username` alone here while `makeLibrary`
  // ran the auth-aware `selectVisibleSteamLibrary`, so an expired session
  // with zero installed games got a permanently-0 Steam row. The parity gate
  // compares gate TEXT, not outcomes, so it could not see this -- both sites
  // read `steam?.username`-derived text and matched. It is closed by both
  // sites reading `steamVisibility.storeConnected`, one shared value rather
  // than two expressions that happen to read alike; the outcome invariant
  // itself is pinned in `steamLibraryVisibility.test.ts`, the only suite that
  // can evaluate it (this file has no jsdom-based test coverage).
  const connectedStores: StoreFacetValue[] = useMemo(() => {
    const stores: StoreFacetValue[] = ['sideload']
    if (gogVisibility.storeConnected) stores.push('gog')
    if (epicVisibility.storeConnected) stores.push('legendary')
    if (amazonVisibility.storeConnected) stores.push('nile')
    if (steamVisibility.storeConnected) stores.push('steam')
    return stores
  }, [
    gogVisibility.storeConnected,
    epicVisibility.storeConnected,
    amazonVisibility.storeConnected,
    steamVisibility.storeConnected
  ])

  // 260926-gs1: D-08a precedent (`:431-436`, quick 260827-vpl) -- when the
  // control that governs a filter is hidden, that filter is cleared. Logging
  // out of a store removes its row from `FilterStoreFacet` (D-04, one row per
  // `connectedStores`), but nothing pruned the still-selected value out of
  // `storeFacet`, leaving a live filter with no panel-side control,
  // persisted across restarts.
  //
  // Prune on TRANSITION only, never on first mount: `previousConnectedStores`
  // starts `null` (never seeded with `connectedStores`) so there is no
  // baseline until this effect has run once with a real value. Seeding it
  // non-null would reintroduce the exact mount-time wipe this guards against
  // -- `gog`/`epic`/`amazon` accounts arrive from the app stores
  // asynchronously, so a bare intersection at mount could wipe a
  // legitimately persisted selection during that account-load window.
  //
  // The reference-inequality guard (`pruned !== storeFacet`) is what stops
  // the `storeFacet` dependency from making this effect self-feeding: once a
  // prune runs, the baseline below is set to `connectedStores` and
  // `setStoreFacetPersisted` fires only when something actually changed. The
  // next pass then finds nothing newly disconnected, `pruneDisconnectedStores`
  // returns `storeFacet` by identity, and the effect goes quiet.
  //
  // `setStoreFacetPersisted` (:150) is deliberately OMITTED from the
  // dependency array, following the same precedent and rationale already
  // written above for `setCurrentCollectionPersisted` (:188-191) -- it is
  // redefined every render, and including it would loop.
  const previousConnectedStores = useRef<StoreFacetValue[] | null>(null)
  useEffect(() => {
    const pruned = filterEngine.pruneDisconnectedStores(
      storeFacet,
      previousConnectedStores.current,
      connectedStores
    )
    previousConnectedStores.current = connectedStores
    if (pruned !== storeFacet) {
      setStoreFacetPersisted(pruned)
    }
  }, [connectedStores, storeFacet])

  // The Runnability rows this host can compute (plan 01). Empty on Windows.
  const runnabilityRows = useMemo(
    () => filterEngine.runnabilityRowsForHost(platform),
    [platform]
  )

  // 19-06 slice: app_name -> rating|null; absent = never looked up (D-16).
  const { crossoverRatings } = useLibraryState.keys('crossoverRatings')
  const { runsForMe } = useLibraryState.keys('runsForMe')

  const [filterText, setFilterText] = useState(
    () => readLibrarySessionSearch().filterText
  )

  // Debug session steam-library-22-games-missing (2026-08-21): bumped by
  // the `reconcileNonAvailableGames` effect below whenever it actually
  // heals a stale `nonAvailableGames` entry, forcing one extra render so
  // `engineDeps`/`libraryToShow` (which re-read localStorage but only on a
  // `libraryUnion` change, not on a timer) pick up the correction without
  // waiting on an unrelated future state change.
  const [reconcileTick, setReconcileTick] = useState(0)
  // Quick 261029-nag: the libraryUnion the reconcile pass last finished for.
  // The silent-exclusion guard waits for it, so it never reports an entry
  // the pass is about to heal.
  const [reconciledUnion, setReconciledUnion] = useState<GameInfo[] | null>(
    null
  )

  // Migration helper: maps legacy 'true'/'false'/null to FilterMode. The rule
  // itself lives in filterEngine alongside the other migrations (and is unit
  // tested there); this closure only supplies the storage read.
  const migrateFilterMode = (key: string, defaultValue: FilterMode) =>
    filterEngine.migrateFilterMode(storage.getItem(key), defaultValue)

  const [showHidden, setShowHidden] = useState<FilterMode>(
    migrateFilterMode('show_hidden', 'off')
  )
  const handleShowHidden = (value: FilterMode) => {
    storage.setItem('show_hidden', value)
    setShowHidden(value)
  }

  const [showFavouritesLibrary, setShowFavourites] = useState(
    JSON.parse(storage.getItem('show_favorites') || 'false')
  )
  const handleShowFavourites = (value: boolean) => {
    storage.setItem('show_favorites', JSON.stringify(value))
    setShowFavourites(value)
  }

  const [showInstalledOnly, setShowInstalledOnly] = useState(
    JSON.parse(storage.getItem('show_installed_only') || 'false')
  )
  const handleShowInstalledOnly = (value: boolean) => {
    storage.setItem('show_installed_only', JSON.stringify(value))
    setShowInstalledOnly(value)
  }

  const [showNonAvailable, setShowNonAvailable] = useState<FilterMode>(
    migrateFilterMode('show_non_available', 'off')
  )
  const handleShowNonAvailable = (value: FilterMode) => {
    storage.setItem('show_non_available', value)
    setShowNonAvailable(value)
  }

  // D-11: the "No store page" facet's own validator. Not a widened
  // `migrateFilterMode` -- that union admits 'show', which is not a valid
  // NoStorePageMode value, including a legacy 'show' written by some future
  // edit.
  const readNoStorePageMode = (
    key: string,
    defaultValue: NoStorePageMode
  ): NoStorePageMode => {
    const stored = storage.getItem(key)
    if (stored === 'off' || stored === 'only' || stored === 'hide')
      return stored
    return defaultValue
  }

  const [noStorePage, setNoStorePage_] = useState<NoStorePageMode>(
    readNoStorePageMode('no_store_page', 'off')
  )
  const handleNoStorePage = (value: NoStorePageMode) => {
    storage.setItem('no_store_page', value)
    setNoStorePage_(value)
  }

  const [showSupportOfflineOnly, setSupportOfflineOnly] = useState(
    JSON.parse(storage.getItem('show_support_offline_only') || 'false')
  )
  const handleShowSupportOfflineOnly = (value: boolean) => {
    storage.setItem('show_support_offline_only', JSON.stringify(value))
    setSupportOfflineOnly(value)
  }

  const [showThirdPartyManagedOnly, setShowThirdPartyManagedOnly] = useState(
    JSON.parse(storage.getItem('show_third_party_managed_only') || 'false')
  )
  const handleShowThirdPartyOnly = (value: boolean) => {
    storage.setItem('show_third_party_managed_only', JSON.stringify(value))
    setShowThirdPartyManagedOnly(value)
  }

  const [showUpdatesOnly, setShowUpdatesOnly] = useState(
    JSON.parse(storage.getItem('show_updates_only') || 'false')
  )
  const handleShowUpdatesOnly = (value: boolean) => {
    storage.setItem('show_updates_only', JSON.stringify(value))
    setShowUpdatesOnly(value)
  }

  // WR-08: the two panel rows that open this dialog ('+ New collection' /
  // 'Manage collections') used to call the same `setShowCategories(true)`
  // and were therefore indistinguishable once open. `categoriesManagerIntent`
  // is set only when opening (never on close) and threaded through
  // LibraryContext so `CategoriesManager` can autoFocus the create input
  // for one intent and not the other, with no new user-facing string.
  const [showCategories, setShowCategoriesRaw] = useState(false)
  const [categoriesManagerIntent, setCategoriesManagerIntent] = useState<
    'manage' | 'create'
  >('manage')
  const setShowCategories = useCallback(
    (value: boolean, intent?: 'manage' | 'create') => {
      if (value) {
        setCategoriesManagerIntent(intent ?? 'manage')
      }
      setShowCategoriesRaw(value)
    },
    [setCategoriesManagerIntent, setShowCategoriesRaw]
  )

  const [showAlphabetFilter, setShowAlphabetFilter] = useState(
    JSON.parse(storage.getItem('showAlphabetFilter') || 'true')
  )
  const handleToggleAlphabetFilter = () => {
    const newValue = !showAlphabetFilter
    storage.setItem('showAlphabetFilter', JSON.stringify(newValue))
    setShowAlphabetFilter(newValue)
    if (!newValue) {
      // D-08a (2026-08-27, quick 260827-vpl): the strip is the letter's only
      // always-visible indicator (DECISION 1's rationale for withholding a
      // chip). Hiding it while a letter stays selected would leave a live
      // filter with nothing on screen representing it -- clear it here.
      setAlphabetFilterLetter(null)
    }
  }
  const [alphabetFilterLetter, setAlphabetFilterLetter] = useState<
    string | null
  >(() => readLibrarySessionSearch().alphabetFilterLetter)

  // Keep the search and letter for the session so a game-page round trip
  // (which remounts Library) does not lose them. Every setter path flows
  // through here, including clearAllFilters.
  useEffect(() => {
    writeLibrarySessionSearch({ filterText, alphabetFilterLetter })
  }, [filterText, alphabetFilterLetter])

  const [sortPrefs, setSortPrefs] = useState(() =>
    readLibrarySortPrefs(storage)
  )
  const { field: sortField, direction: sortDirection, groupBy } = sortPrefs
  // Install-status grouping needs the app_names currently installing. Keyed on
  // a joined string so download progress ticks (which replace `libraryStatus`
  // constantly) do not recompute the sort; the array identity only changes
  // when the installing set itself changes (T-uas-02).
  const installingKey = useMemo(
    () =>
      libraryStatus
        .filter((st) => st.status === 'installing')
        .map((st) => st.appName)
        .sort()
        .join('\n'),
    [libraryStatus]
  )
  const installing = useMemo(
    () => (installingKey ? installingKey.split('\n') : []),
    [installingKey]
  )
  // Switching field also resets direction to that field's natural default
  // (Name asc, Last played / Install size desc); the direction button then
  // flips it, and the last choice is what persists.
  function handleSortField(value: LibrarySortField) {
    const direction = defaultDirectionFor(value)
    writeLibrarySortField(storage, value)
    writeLibrarySortDirection(storage, direction)
    setSortPrefs((prev) => ({ ...prev, field: value, direction }))
  }
  function handleSortDirection(value: LibrarySortDirection) {
    writeLibrarySortDirection(storage, value)
    setSortPrefs((prev) => ({ ...prev, direction: value }))
  }
  function handleGroupBy(value: LibraryGroupBy) {
    writeLibraryGroupBy(storage, value)
    setSortPrefs((prev) => ({ ...prev, groupBy: value }))
  }

  const backToTopElement = useRef(null)

  //Remember scroll position
  useLayoutEffect(() => {
    // F-34.10-06 (34.10-18 Task 2): `.App .content` is now the scroll
    // container (App.css), not `document.body` -- `.App` is fixed at
    // `height: 100vh; overflow: hidden` so body no longer scrolls. Resolved
    // HERE, inside the effect body, not at module scope: `main.content`
    // does not exist until App has mounted. The `?? document.body` fallback
    // is kept for console mode and any future shell that does not render
    // the nav shell (no `main.content` in the DOM at all), and the SAME
    // resolved element is used for both attach and detach below so cleanup
    // can never detach from a different element than it attached to.
    const scrollContainer =
      document.querySelector<HTMLElement>('main.content') ?? document.body

    const scrollPosition = parseInt(storage?.getItem('scrollPosition') || '0')

    const storeScrollPosition = () => {
      storage?.setItem(
        'scrollPosition',
        scrollContainer.scrollTop.toString() || '0'
      )
    }

    scrollContainer.addEventListener('scroll', storeScrollPosition)
    scrollContainer.scrollTo(0, scrollPosition || 0)

    return () => {
      scrollContainer.removeEventListener('scroll', storeScrollPosition)
    }
  }, [])

  // bind back to top button
  useEffect(() => {
    // Same resolution as the effect above -- see its comment for why this
    // must be resolved inside the effect body, not at module scope, and why
    // the `?? document.body` fallback is kept.
    const scrollContainer =
      document.querySelector<HTMLElement>('main.content') ?? document.body

    const btn = document.getElementById('backToTopBtn')
    const topSpan = document.getElementById('top')

    const scrollCallback = () => {
      if (btn && topSpan) {
        btn.style.visibility =
          scrollContainer.scrollTop > 450 ? 'visible' : 'hidden'
      }
    }

    scrollContainer.addEventListener('scroll', scrollCallback)
    return () => scrollContainer.removeEventListener('scroll', scrollCallback)
  }, [])

  const backToTop = () => {
    const anchor = document.getElementById('top')
    if (anchor) {
      // Untouched by 34.10-18: `scrollIntoView` walks up to whatever scroll
      // container actually exists in the DOM (now `.App .content`), so it
      // needs no change for the F-34.10-06 relocation.
      anchor.scrollIntoView({ behavior: 'smooth', block: 'center' })
    }
  }

  function handleModal(
    appName: string,
    runner: Runner,
    gameInfo: GameInfo | null
  ) {
    openInstallGameModal({ appName, runner, gameInfo })
  }

  // NOTE (CR-02, extended Phase 48 Plan 02 Task 3): there is deliberately no
  // `favouritesIds` memo here any more. `engineDeps.favouriteKeys` used to be
  // derived from a `favourites` display memo that only populated when a
  // lane-visibility flag was on -- making the Favourites VIEW return zero
  // games for everyone. The engine now reads `favouriteGames.list` directly
  // (see the engineDeps memo below). The `showRecentGames`/`favouriteGamesList`/
  // `showFavourites`/`favourites` locals that used to feed the top-section
  // RecentlyPlayed and Favourites lanes are gone entirely -- both lanes are
  // replaced below by the single `FocusRowStrip`, which reads the persisted
  // `focusRow` pick through `selectFocusRowGames` instead of either lane flag.

  // --- 34.11 Plan 04/05 (+ CR-01 code-review fix): the filter engine's
  // assembled inputs, computed ONCE here and reused by the grid, the
  // exclude-your-own-facet counts, and the active-descriptor list -- so all
  // three provably read the same inputs and can never drift apart.
  //
  // CR-01 fix, and the reason the declaration order below matters: the
  // UNFILTERED union and the fuzzy-matched key set are both hoisted out of
  // the grid memo and declared FIRST, because the COUNTS need both. The
  // pre-fix arrangement computed them inside the grid memo and handed the
  // grid's filtered OUTPUT to countFor, which made every unselected facet
  // option report a permanent 0 -- skipping a facet on a list that facet has
  // already narrowed cannot recover the games it excluded.
  //
  // `engineState.searchMatchedKeys` now carries the real Fuse match set
  // rather than a placeholder `null`, so REQ-34.11-15 ("facet counts are
  // computed over the fuzzy-matched set") holds because filterLibrary
  // applies the search stage on every pass -- not, as before, by side effect
  // of the search constraint having already been baked into the list being
  // counted. `describeActiveFilters` does not read this field at all (it
  // takes the raw search term as its own argument), so widening it is inert
  // there. ---

  // 34.11 Plan 05: unions every CONNECTED account's library only -- no
  // filter logic lives here. The store FACET is applied downstream in
  // filterLibrary (filterEngine.passesStore) so countFor's skip rule can see
  // the games a store WOULD contribute if selected. Do not reintroduce a
  // store filter here -- leaving the store gate in makeLibrary would make
  // every unselected store's count 0, the "counts that lie" failure the
  // sketch's library-filtering findings warn against.
  // WR-01 (quick 260827-t9c): extracted into a `useCallback` with the
  // complete dependency list, the review's FIRST recommended option -- not
  // its second (add all six login-gate values to `libraryUnion`'s memo
  // array below AND keep `makeLibrary` a plain closure). A plain closure
  // captures whichever `epic.username`/`gog.username`/`amazon.user_id`/
  // `steam?.username` was in scope on the
  // render that created it; `libraryUnion`'s memo only re-invoked it when
  // its OWN array changed, which listed the four `*.library` arrays plus
  // `sideloadedLibrary` but none of the six login-gate reads above -- so a
  // login/logout that changed a `show*` gate without also changing that
  // store's `.library` reference left `libraryUnion` (and everything
  // downstream of it: the grid, both facet counts, `engineDeps`) stale
  // until some unrelated render happened to also change a `.library`
  // reference. `useCallback`'s own dependency array is exhaustive-deps
  // checked the same as any other hook, so the six gate reads are now
  // itemised as real dependencies rather than free variables closed over.
  const makeLibrary = useCallback(() => {
    // debug/signed-out-installed-games-hidden: the same shared-value shape as
    // Steam below. `show<Name>` is the store's `<name>Visibility.storeConnected`
    // -- the very value `connectedStores` pushes the Store row on -- and the
    // slice shown is that resolver's `games` (a signed-out store's installed
    // entries, or the whole library when signed in).
    const showEpic = epicVisibility.storeConnected
    const showGog = gogVisibility.storeConnected
    const showAmazon = amazonVisibility.storeConnected

    const epicLibrary = showEpic ? epicVisibility.games : []
    const gogLibrary = showGog ? gogVisibility.games : []
    const sideloadedApps = sideloadedLibrary
    const amazonLibrary = showAmazon ? amazonVisibility.games : []
    // quick/260924-g7r: `showSteam` is retained in the same `show*` shape as
    // the stores above, because `connectedStoresParity.test.ts` reads
    // this local to prove the Store facet panel and the grid gate every
    // store identically (threat T-34.11-12). Dropping it would blind that
    // gate to Steam entirely.
    //
    // What changed: both this local and the panel's push condition now read
    // the SAME `steamVisibility.storeConnected` value -- computed once, in
    // the memo above `connectedStores` -- rather than each site running its
    // own expression that happened to look alike. So
    // `connectedStoresParity.test.ts`'s string match is now a CONSEQUENCE of
    // a shared value, not a coincidence two independent expressions could
    // silently stop being. The OUTCOME half of the invariant -- that a
    // `'failed'` session with `storeConnected` true always has non-empty
    // `games` -- is proven in `steamLibraryVisibility.test.ts`, the only
    // suite that can evaluate the resolver (this file has no jsdom coverage).
    // See `steamLibraryVisibility.ts`'s `resolveSteamVisibility` header for
    // the full mechanism.
    const showSteam = steamVisibility.storeConnected
    const steamLibrary = showSteam ? steamVisibility.games : []

    return [
      ...sideloadedApps,
      ...epicLibrary,
      ...gogLibrary,
      ...amazonLibrary,
      ...steamLibrary
    ]
  }, [
    epicVisibility,
    gogVisibility,
    amazonVisibility,
    steamVisibility,
    sideloadedLibrary
  ])

  // The UNFILTERED union. This exact array -- never a filtered derivative of
  // it -- is what buildGridPipeline hands to both filterLibrary and countFor.
  // WR-01 (quick 260827-t9c): depends on `makeLibrary` alone now that
  // `makeLibrary` is itself a `useCallback` carrying the complete
  // dependency list (all six login-gate reads plus all `.library` arrays
  // and `sideloadedLibrary`) -- so this memo is exhaustive by construction
  // rather than by a hand-copied list that silently omitted the gate reads.
  const libraryUnion = useMemo(() => makeLibrary(), [makeLibrary])

  // Search-key precompute, built over the FULL (unconstrained) union so
  // search stays order-independent -- what lets filterLibrary's `skip` rule
  // compute correct sibling counts. Moved verbatim out of the grid memo by
  // the CR-01 fix so the counts read the same match set the grid does; the
  // Fuse configuration is byte-identical to the shipped one (D-33 amendment,
  // REQ-34.11-15) -- removing Fuse is out of scope this phase.
  const searchMatchedKeys = useMemo<Set<string> | null>(() => {
    try {
      const searchableLibrary: SearchableGame[] = libraryUnion.map((game) => {
        const title = game.overrides?.title || game.title
        return {
          original: game,
          title,
          normalizedTitle: normalizeTitle(title)
        }
      })

      const options = {
        minMatchCharLength: 1,
        threshold: 0.4,
        useExtendedSearch: true,
        keys: ['title', 'normalizedTitle']
      }
      const fuse = new Fuse(searchableLibrary, options)

      if (!filterText) {
        return null
      }

      return new Set(
        fuse
          .search(filterText)
          .map((result) => filterEngine.gameKey(result.item.original))
      )
    } catch (error) {
      console.log(error)
      // Defensive fallback preserved from the shipped behaviour: a Fuse
      // construction/search failure degrades to "no search constraint"
      // rather than blanking the grid.
      return null
    }
  }, [libraryUnion, filterText])

  // CR-02/WR-15: every field is built by the React-free `buildEngineDeps`,
  // so the whole construction is unit-testable
  // (`__tests__/engineWiring.test.ts`) rather than being an untested inline
  // object literal -- the seam CR-02 lived on, and which no test in the
  // phase touched. `favouriteGames` is passed RAW, straight from
  // the app stores, so the engine's favourite key set can never again be
  // gated on a display setting.
  const engineDeps: FilterEngineDeps = useMemo(
    () =>
      buildEngineDeps({
        hiddenGames: hiddenGames.list,
        favouriteGames: favouriteGames.list,
        libraryUnion,
        nonAvailableGamesRaw: storage.getItem('nonAvailableGames'),
        recentAppNames,
        customCategories: customCategories.list,
        gameUpdates,
        crossoverRatings,
        runsForMe,
        hostPlatform: platform
      }),
    [
      hiddenGames,
      favouriteGames,
      libraryUnion,
      recentAppNames,
      customCategories,
      gameUpdates,
      crossoverRatings,
      runsForMe,
      platform,
      // Debug session steam-library-22-games-missing (2026-08-21): not read
      // inside the factory above -- included purely to invalidate this memo
      // after `reconcileNonAvailableGames` heals a stale `nonAvailableGames`
      // localStorage entry, so `nonAvailableGamesRaw` above is re-read fresh
      // instead of staying pinned to the pre-heal snapshot until some
      // unrelated dependency happens to change.
      reconcileTick
    ]
  )

  const engineState: FilterEngineState = useMemo(
    () => ({
      // The main grid has no view selector since quick 261029-riq; the field
      // serves the Focus row (focusRowSelectors.ts).
      view: 'all',
      installedOnly,
      // D-riq-1: the All/Native pair does not exist on win32.
      nativeOnly: platform !== 'win32' && nativeOnly,
      collection: currentCollection,
      stores: storeFacet,
      runnability: runnabilityFacet,
      // CR-01 fix: the REAL fuzzy-matched key set (or null when the search
      // box is empty), no longer a placeholder the grid alone overrode. The
      // grid and both counts now read the identical search constraint.
      searchMatchedKeys,
      showHidden,
      showNonAvailable,
      noStorePage,
      showSupportOfflineOnly,
      showThirdPartyManagedOnly,
      showUpdatesOnly
    }),
    [
      installedOnly,
      nativeOnly,
      platform,
      currentCollection,
      storeFacet,
      runnabilityFacet,
      searchMatchedKeys,
      showHidden,
      showNonAvailable,
      noStorePage,
      showSupportOfflineOnly,
      showThirdPartyManagedOnly,
      showUpdatesOnly
    ]
  )

  // 34.11 Plan 05 + CR-01 fix: the grid's ONLY pipeline, and the counts',
  // built by one call to the React-free `buildGridPipeline` -- which is what
  // makes the production call shape directly unit-testable
  // (`__tests__/engineWiring.test.ts`). The grid list and both count
  // accessors come out of the SAME call over the SAME unfiltered union, so a
  // facet count can never disagree with what the grid shows (RESEARCH
  // Anti-Patterns). filterByPlatform (literal platform facet, D-09) and the
  // macOS crossoverRatingFilters branch (D-10, absorbed into the runnability
  // facet as evidence) are retired: neither runs here anymore.
  // showFavouritesLibrary/showInstalledOnly/the legacy currentCustomCategories
  // collection filter/the offline-support/third-party/updates-only toggles/
  // the hidden+non-available tri-state block all now live in filterEngine's
  // per-stage predicates, driven by the opt-in facet state plan 04 declared.
  const gridPipeline = useMemo(
    () => buildGridPipeline(libraryUnion, engineState, engineDeps),
    [libraryUnion, engineState, engineDeps]
  )

  const gamesForAlphabetFilter = gridPipeline.games

  // Last played for non-Steam runners comes from GameLib's lazy timestamp
  // store. Built over the UNFILTERED union so a filter change neither rebuilds
  // it nor leaves newly visible games unmapped (review 261027-jjz WR-02); null
  // until the store has hydrated -- see the hook's header for the retry and
  // re-read triggers (WR-01, WR-05).
  const nonSteamLastPlayedIso = useNonSteamLastPlayed(
    sortField === 'lastPlayed',
    libraryUnion,
    recentAppNames
  )

  // Quick 261029-sbi: PCGamingWiki scores already in the wiki cache, read
  // from the local snapshot only (no network). Unfiltered union, same WR-02
  // reasoning as above; null while hydrating.
  const wikiMetacriticByTitle = useWikiMetacriticScores(
    sortField === 'metacritic',
    libraryUnion
  )

  // select library
  const libraryToShow = useMemo(() => {
    let library = [...gamesForAlphabetFilter]

    // Alphabetical filter
    if (alphabetFilterLetter) {
      library = library.filter((game) => {
        const title = game.overrides?.title || game.title
        if (!title) return false

        const processedTitle = title.replace(/^the\s/i, '')
        const firstCharMatch = processedTitle.match(/[a-zA-Z0-9]/)
        if (!firstCharMatch) return false
        const firstChar = firstCharMatch[0].toUpperCase()

        if (alphabetFilterLetter === '#') {
          return /[0-9]/.test(firstChar)
        } else {
          return firstChar === alphabetFilterLetter
        }
      })
    }

    // Not hydrated yet is NOT "never played": rather than rank every
    // non-Steam game last for the round-trip, show a plain Name A-Z order
    // until the real last-played order can be computed (WR-02).
    const lastPlayedPending =
      sortField === 'lastPlayed' && nonSteamLastPlayedIso === null
    const metacriticPending =
      sortField === 'metacritic' && wikiMetacriticByTitle === null
    const pending = lastPlayedPending || metacriticPending
    return sortAndGroupLibrary(library, {
      field: pending ? 'name' : sortField,
      direction: pending ? 'asc' : sortDirection,
      groupBy,
      installing,
      nonSteamLastPlayedIso: nonSteamLastPlayedIso ?? {},
      wikiMetacriticByTitle: wikiMetacriticByTitle ?? {}
    })
  }, [
    gamesForAlphabetFilter,
    alphabetFilterLetter,
    sortField,
    sortDirection,
    groupBy,
    installing,
    nonSteamLastPlayedIso,
    wikiMetacriticByTitle
  ])

  // Reports to the shell that the Games tier-2 column has content, so it can
  // collapse an empty column on routes where Library isn't mounted (REQ-34.10-09).
  useEffect(() => {
    setTier2PortalFilled(true)
    return () => {
      setTier2PortalFilled(false)
    }
  }, [setTier2PortalFilled])

  // D-28: exclude-your-own-facet counts. These come off the SAME
  // `gridPipeline` object the grid list above does, which is the whole point
  // of the CR-01 fix: there is no longer a call site here that could pick
  // the wrong list to count over. Both accessors close over the unfiltered
  // union inside `buildGridPipeline`; passing the grid's filtered output was
  // the defect, and this component can no longer express that mistake.
  const { countForStore, countForRunnability } = gridPipeline
  const { totalForStore } = gridPipeline

  // D-26: the descriptor list and its count come from ONE call -- the count
  // is that list's `.length`, never a second independent computation, so
  // the chip row can never disagree with what the panel claims is active.
  // WR-12 (quick 260827-t9c): the raw `describeActiveFilters` output is run
  // through `renderableActiveFilters` before anything else sees it, so the
  // published list only ever contains descriptors `chipLabelSpec` can name
  // -- a count greater than zero now always implies at least one renderable
  // label, which is what makes D-26's "one call, the count IS that list's
  // length" property true of a list every consumer can actually render.
  const activeFilterDescriptors = useMemo(
    () =>
      renderableActiveFilters(
        filterEngine.describeActiveFilters(engineState, filterText)
      ),
    [engineState, filterText]
  )
  const activeFilterCount = activeFilterDescriptors.length

  // D5: the library header's DENOMINATOR -- "how many games would I see if I
  // cleared every filter". Deliberately a SEPARATE `filterLibrary` call
  // against the default state rather than `libraryUnion.length`: the union
  // carries hidden and non-available entries the default state never shows,
  // so its length names a total the user can never reach by clearing
  // filters. This number is reachable by definition -- it is exactly what
  // `Clear all` produces -- and that self-consistency IS the feature.
  //
  // It also deliberately does NOT go through `buildGridPipeline`: that seam
  // is pinned by `engineWiring.test.ts` to exactly three engine calls, and
  // this pass skips no stage, so routing it through the pipeline would buy
  // nothing and put a second caller on a contract built for one.
  //
  // The engine call itself lives in `countUnfilteredGames`, NOT inline here:
  // `libraryPipeline.test.ts` gates this component against holding any
  // `filterLibrary(`/`countFor(` call shape, because an engine call sitting
  // in this file is one no behavioural test can reach with the real
  // arguments (that was CR-01). The helper is unit-tested directly instead.
  //
  // Accepted nuance (D8): `alphabetFilterLetter` is applied downstream in
  // `libraryToShow` and emits no `ActiveFilterDescriptor`, so it is not in
  // this denominator. With only a letter picked, `activeFilterCount` is 0
  // and the header renders exactly as it always has.
  const unfilteredGameCount = useMemo(
    () => countUnfilteredGames(libraryUnion, engineDeps),
    [libraryUnion, engineDeps]
  )

  // Debug session steam-library-22-games-missing (2026-08-21), fix for both
  // compounding defects:
  //
  //   Defect #1 (backend): a Steam game's `isGameAvailable()` verdict can be
  //   computed before the in-memory library Map is hydrated by
  //   SteamLibraryManager.refresh()'s CM sync, resolving false for an owned,
  //   previously-installed game. Fixed at the source in
  //   `SteamGame.getGameInfo()` (steam/games.ts) via a persisted-cache
  //   fallback -- this effect does not (and cannot, from the frontend) fix
  //   defect #1 itself, but it is what makes the fix's correction actually
  //   reach an already-excluded game.
  //
  //   Defect #2 (frontend, this effect): once a false-negative verdict is
  //   persisted into the `nonAvailableGames` localStorage list, nothing
  //   re-checks it -- the ONLY call site for the self-healing check
  //   (`handleNonAvailableGames`) is inside the excluded game's own
  //   GameCard, which the exclusion itself prevents from ever mounting
  //   again. `reconcileNonAvailableGames` runs that same check from here
  //   instead, keyed on the unfiltered `libraryUnion` -- a component that
  //   renders regardless of any single game's exclusion state -- so a
  //   stale/incorrect entry gets re-verified (and removed, if now correct)
  //   without depending on the excluded card ever rendering.
  //
  // `bumpReconcileTick` forces exactly one extra render when something was
  // actually healed: this render's `engineDeps`/`libraryToShow` were already
  // built from the PRE-heal localStorage snapshot (buildEngineDeps re-reads
  // localStorage on every `libraryUnion` change, not on a timer), so healing
  // localStorage alone would not otherwise be picked up until some UNRELATED
  // future state change happened to re-run this component.
  useEffect(() => {
    let cancelled = false
    reconcileNonAvailableGames(libraryUnion).then((healed) => {
      if (cancelled) return
      if (healed.length > 0) {
        setReconcileTick((tick) => tick + 1)
      }
      setReconciledUnion(libraryUnion)
    })
    return () => {
      cancelled = true
    }
  }, [libraryUnion])

  // Blind-spot guard (same debug session): logs an anomaly if a Steam,
  // non-DLC game is STILL silently excluded after the reconciliation pass
  // above. 37-REVIEW I-01: this used to say "non-delisted" -- REQ-37-02
  // deleted that carve-out, and `findSilentlyExcludedGames` now deliberately
  // FOLDS delisted games back into the check, since being delisted is no
  // longer a legitimate reason to be missing from the grid -- see `findSilentlyExcludedGames`'s doc
  // comment for why this specific defect class is otherwise invisible to
  // every existing count/gate. `reconcileTick` is in the dependency array
  // (unused directly) so this re-runs against the corrected `engineDeps`
  // after a heal, not just against the pre-heal snapshot.
  useEffect(() => {
    if (reconciledUnion !== libraryUnion) return
    const stillExcluded = findSilentlyExcludedGames(libraryUnion, engineDeps)
    if (stillExcluded.length > 0) {
      window.api.logError(
        `Library: ${stillExcluded.length} owned Steam game(s) silently ` +
          `excluded from the library grid by a stale nonAvailableGames ` +
          `entry: ${stillExcluded.join(', ')}`
      )
    }
  }, [libraryUnion, engineDeps, reconcileTick, reconciledUnion])

  // D-25: clears AND PERSISTS every filter to its default -- "whatever the
  // chip row shows is what comes back next launch". A non-persisting
  // implementation would silently restore the old filters on next launch,
  // which would be a defect, not a simplification.
  const clearAllFilters = () => {
    setInstalledOnlyPersisted(false)
    setNativeOnlyPersisted(false)
    setStoreFacetPersisted([])
    setRunnabilityFacetPersisted([])
    setCurrentCollectionPersisted(null)
    handleShowHidden('off')
    handleShowNonAvailable('off')
    handleNoStorePage('off')
    handleShowSupportOfflineOnly(false)
    handleShowThirdPartyOnly(false)
    handleShowUpdatesOnly(false)
    // filterText and alphabetFilterLetter are session-only (D-22 /
    // WR-11 fix, 2026-08-27 quick 260827-vpl) and have no localStorage key.
    // They are kept across in-app navigation via librarySessionSearch.ts;
    // clearing them here clears the kept copy through the write-back effect.
    // They are the exception to "every one of those goes through its
    // persisted wrapper" --
    // the exception to "every one of those goes through its persisted
    // wrapper". The letter is a filter (DECISION 1) and clearing it here
    // closes the reachable dead end where a user presses this exact button
    // and is left worse informed than before: with a letter and a facet
    // both applied and zero matches, clicking this used to clear only the
    // facet, leaving the letter alone to still match nothing, and
    // `EmptyLibraryMessage` ("your library is empty") replaced the very
    // panel that offered the escape hatch.
    setFilterText('')
    setAlphabetFilterLetter(null)
  }

  // 34.15 D-06/D-08/D-09/D-10: the render decision is delegated wholesale to
  // the pure resolver in `librarySyncIndicator.ts` -- this file must never
  // re-inline the boolean it replaces. See that module's header for the
  // verbatim shipped-defect expression this computation supersedes.
  const { mode: steamSyncMode } = resolveSteamSyncIndicator({
    steamLoggedIn: Boolean(steam?.username),
    steamSyncStatus,
    steamLibraryCount: steam?.library?.length ?? 0,
    // Read through `collectSignInInputs`, the only renderer reader of the flag
    // keys, at render time. The Library redraws when the flag lands because
    // the auth store re-publishes the outcome map it subscribes to (quick
    // 261203-qar), so the general sync-failed notice hides on the same redraw
    // that shows the expired sign-in row.
    steamCredentialsMissing: collectSignInInputs(
      { steamUsername: steam?.username },
      signInProbeOutcomes
    ).steam.expiredFlag
  })

  if (!epic && !gog && !amazon) {
    return (
      <ErrorComponent
        message={t(
          'generic.error.component',
          'No Games found - Try to logout and login again or one of the options bellow'
        )}
      />
    )
  }

  // IN-08: the one statement of when the grid (`GamesList`) is mounted. The
  // mount itself is layout-independent: GamesList switches layouts internally.
  const gridMounted =
    libraryToShow.length > 0 && (!refreshing || refreshingInTheBackground)

  return (
    <LibraryContext.Provider
      value={{
        layout,
        showHidden,
        showFavourites: showFavouritesLibrary,
        showInstalledOnly,
        showNonAvailable,
        noStorePage,
        filterText,
        handleLayout: handleLayout,
        handleSearch: setFilterText,
        setShowHidden: handleShowHidden,
        setShowFavourites: handleShowFavourites,
        setShowInstalledOnly: handleShowInstalledOnly,
        setShowNonAvailable: handleShowNonAvailable,
        setNoStorePage: handleNoStorePage,
        setSortField: handleSortField,
        setSortDirection: handleSortDirection,
        setGroupBy: handleGroupBy,
        showSupportOfflineOnly,
        setShowSupportOfflineOnly: handleShowSupportOfflineOnly,
        showThirdPartyManagedOnly,
        setShowThirdPartyManagedOnly: handleShowThirdPartyOnly,
        showUpdatesOnly,
        setShowUpdatesOnly: handleShowUpdatesOnly,
        sortField,
        sortDirection,
        groupBy,
        handleAddGameButtonClick: () => handleModal('', 'sideload', null),
        setShowCategories,
        categoriesManagerIntent,
        showAlphabetFilter: showAlphabetFilter,
        onToggleAlphabetFilter: handleToggleAlphabetFilter,
        gamesForAlphabetFilter,
        alphabetFilterLetter,
        setAlphabetFilterLetter,

        // 34.11 Plan 04: opt-in facet surface. NOTE: the default-context
        // sentinel field (see LibraryContext.tsx's initialContext) is
        // deliberately NOT set here -- its absence is what lets a consumer
        // tell this real provider apart from that default.
        installedOnly,
        setInstalledOnly: setInstalledOnlyPersisted,
        nativeOnly,
        setNativeOnly: setNativeOnlyPersisted,
        nativeFilterAvailable: platform !== 'win32',
        storeFacet,
        setStoreFacet: setStoreFacetPersisted,
        runnabilityFacet,
        setRunnabilityFacet: setRunnabilityFacetPersisted,
        currentCollection,
        setCurrentCollection: setCurrentCollectionPersisted,
        clearAllFilters,
        activeFilterDescriptors,
        activeFilterCount,
        runnabilityRows,
        connectedStores,
        countForStore,
        totalForStore,
        countForRunnability
      }}
    >
      {tier2PortalTarget
        ? createPortal(
            <Header list={libraryToShow} totalGames={unfilteredGameCount} />,
            tier2PortalTarget
          )
        : null}
      <LibraryTour />

      {/* `data-gamepad-stop-down`: pad Down at the bottom of the library stays in the
          grid instead of escaping to the left panel (tauriGamepadInput.ts). */}
      <div className="listing" data-gamepad-stop-down="">
        <span id="top" />

        {/*
          Quick task 260815-qf0: the active-filter chips render FIRST inside
          `.listing`, the scrolling container. They used to sit fifth (after
          this lane, the Favourites lane, the panel's top line and AlphabetFilter),
          which put them below the fold on relaunch with filters persisted --
          the library looked short and nothing on screen said why. The
          governing rule is `Skill("sketch-findings-gamelib")` ->
          `references/library-filtering.md`: do not hide filter state in the
          panel alone.

          KNOWN NUANCE -- do not "correct" this back. The chips now sit above
          the Played Recently lane, which they only PARTLY govern: that lane
          receives `showHidden` and `onlyInstalled`, but not the store or
          runnability facets. The user was told this and chose the hoist
          anyway; visibility above the fold is the point. Making the recent
          lane honour the remaining facets is NOT the fix and is explicitly
          out of scope. The row self-suppresses at `activeFilterCount === 0`,
          so an unfiltered library's tree is unchanged. Phase 48 Plan 02
          replaced that lane (and the Favourites lane) with `FocusRowStrip`,
          which SPEC R4 deliberately makes independent of every facet except
          `showHidden` -- the asymmetry this paragraph describes is the
          intended design, not a residual gap to close.

          Locked by `__tests__/filterChipRowPlacement.test.ts`.
        */}
        <FilterChipRow />

        {/*
          Quick task 261011-hj6: the sign-in rows sit at the top of the
          Library, above the first shelf, at the operator's request (Phase 49
          live gate Run 1, operator UI notes in 49-LIVE-GATE.md). They are
          below the chip row on purpose (260815-qf0), and the chip row renders
          nothing with no filter active, so in an unfiltered library they are
          the first thing in `.listing`. SteamSyncNotice deliberately stays
          above the grid. Locked by G4 in librarySignInNoticeSource.test.ts and
          L1 in signInTracer.test.ts.
        */}
        <LibrarySignInNotice />

        <FocusRowStrip
          focusRow={focusRow}
          libraryUnion={libraryUnion}
          deps={engineDeps}
          showHidden={showHidden}
          handleModal={handleModal}
        />

        {showAlphabetFilter && <AlphabetFilter />}

        {refreshing && !refreshingInTheBackground && <UpdateComponent />}

        {steamSyncMode !== 'hidden' && <SteamSyncNotice mode={steamSyncMode} />}

        {libraryToShow.length === 0 &&
          // WR-10 (2026-08-27, quick 260827-vpl): the alphabet letter is a
          // filter (DECISION 1) that emits no ActiveFilterDescriptor, so a
          // letter-only zero result must be admitted here explicitly or it
          // falls through to the generic EmptyLibraryMessage instead of
          // FilterZeroResult, which is the only surface that names it.
          (activeFilterCount > 0 || alphabetFilterLetter ? (
            <FilterZeroResult />
          ) : (
            <EmptyLibraryMessage />
          ))}

        {gridMounted && (
          <GamesList
            library={libraryToShow}
            layout={layout}
            handleGameCardClick={handleModal}
            ariaLabel={
              showFavouritesLibrary
                ? t('favourites', 'Favourites')
                : t('title.allGames', 'All Games')
            }
          />
        )}
      </div>

      <button id="backToTopBtn" onClick={backToTop} ref={backToTopElement}>
        <ArrowDropUp id="backToTopArrow" className="material-icons" />
      </button>

      {showCategories && <CategoriesManager />}
    </LibraryContext.Provider>
  )
})

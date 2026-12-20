import React from 'react'

import { GameInfo } from 'common/types'
import { LibraryContextType } from 'frontend/types'
import { DEFAULT_LIBRARY_SORT_PREFS } from './librarySort'

const initialContext: LibraryContextType = {
  filterText: '',
  handleLayout: () => null,
  handleSearch: () => null,
  layout: 'grid',
  showHidden: 'off',
  setShowHidden: () => null,
  showFavourites: false,
  setShowFavourites: () => null,
  showNonAvailable: 'off',
  setShowNonAvailable: () => null,
  noStorePage: 'off',
  setNoStorePage: () => null,
  showInstalledOnly: false,
  setShowInstalledOnly: () => null,
  sortField: DEFAULT_LIBRARY_SORT_PREFS.field,
  setSortField: () => null,
  sortDirection: DEFAULT_LIBRARY_SORT_PREFS.direction,
  setSortDirection: () => null,
  groupBy: DEFAULT_LIBRARY_SORT_PREFS.groupBy,
  setGroupBy: () => null,
  showSupportOfflineOnly: false,
  setShowSupportOfflineOnly: () => null,
  showThirdPartyManagedOnly: false,
  setShowThirdPartyManagedOnly: () => null,
  showUpdatesOnly: false,
  setShowUpdatesOnly: () => null,
  handleAddGameButtonClick: () => null,
  setShowCategories: () => null,
  categoriesManagerIntent: 'manage',
  showAlphabetFilter: false,
  onToggleAlphabetFilter: () => null,
  alphabetFilterLetter: null,
  setAlphabetFilterLetter: () => null,
  gamesForAlphabetFilter: [] as GameInfo[],

  // 34.11 Plan 04: opt-in facet surface defaults. See the field comments on
  // `LibraryContextType` (frontend/types.ts) for what each one is for.
  installedOnly: false,
  setInstalledOnly: () => null,
  nativeOnly: false,
  setNativeOnly: () => null,
  nativeFilterAvailable: false,
  storeFacet: [],
  setStoreFacet: () => null,
  runnabilityFacet: [],
  setRunnabilityFacet: () => null,
  currentCollection: null,
  setCurrentCollection: () => null,
  clearAllFilters: () => null,
  activeFilterDescriptors: [],
  activeFilterCount: 0,
  runnabilityRows: [],
  connectedStores: [],
  countForStore: () => 0,
  totalForStore: () => 0,
  countForRunnability: () => 0,
  // The sentinel: only `initialContext` sets this. The real provider value
  // in `Library/index.tsx` must never set it -- its absence there is the
  // whole signal that a consumer is mounted inside the provider.
  __isDefaultLibraryContext: true
}

export default React.createContext(initialContext)

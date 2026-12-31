import React from 'react'

import { GameContextType } from 'frontend/types'

const initialContext: GameContextType = {
  appName: 'default',
  runner: 'legendary',
  gameInfo: null,
  gameExtraInfo: null,
  gameSettings: null,
  gameInstallInfo: null,
  installInfoFailed: false,
  installInfoFailureCause: undefined,
  retryInstallInfo: () => undefined,
  is: {
    installing: false,
    importing: false,
    installingWinetricksPackages: false,
    installingRedist: false,
    preparingDrm: false,
    downloadingEngine: false,
    startingSteam: false,
    launching: false,
    linux: false,
    linuxNative: false,
    mac: false,
    macNative: false,
    native: false,
    moving: false,
    notAvailable: false,
    notInstallable: false,
    notSupportedGame: false,
    playing: false,
    queued: false,
    reparing: false,
    sideloaded: false,
    settingUpBottle: false,
    syncing: false,
    uninstalling: false,
    updating: false,
    win: false,
    notPlayableOffline: false
  },
  status: undefined,
  wikiInfo: null
}

export default React.createContext(initialContext)

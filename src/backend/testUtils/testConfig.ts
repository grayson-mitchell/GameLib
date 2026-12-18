/**
 * In-memory fakes for the global config and the per-game config registry (66.3-04, D-66.3-03).
 * No file I/O, no jest APIs. A consumer under test receives these through its config /
 * gameConfigs dependency instead of reaching for the static getters.
 */
import type { AppSettings, GameSettings } from 'common/types'
import { currentGameConfigVersion } from '../constants/others'
import type { GlobalConfigSlice } from '../config'
import type { GameConfigSlice, GameConfigs } from '../game_config'

/** A global config that answers `settings`. */
export function createTestGlobalConfig(
  settings: Partial<AppSettings> = {}
): GlobalConfigSlice {
  const current = { ...settings } as AppSettings
  return {
    getSettings: () => ({ ...current }),
    getFactoryDefaults: () => ({}) as AppSettings
  }
}

function createTestGameConfig(
  appName: string,
  initial: Partial<GameSettings>
): GameConfigSlice {
  const current = { ...initial } as GameSettings
  return {
    appName,
    path: `/test/GamesConfig/${appName}.json`,
    version: currentGameConfigVersion,
    getSettings: () => Promise.resolve({ ...current })
  }
}

/** A registry that hands out one in-memory game config per appName, seeded from `perGame`. */
export function createTestGameConfigs(
  perGame: Record<string, Partial<GameSettings>> = {}
): GameConfigs {
  const configs = new Map<string, GameConfigSlice>()
  return {
    get: (appName) => {
      let config = configs.get(appName)
      if (!config) {
        config = createTestGameConfig(appName, perGame[appName] ?? {})
        configs.set(appName, config)
      }
      return config
    },
    forget: (appName) => {
      configs.delete(appName)
    }
  }
}

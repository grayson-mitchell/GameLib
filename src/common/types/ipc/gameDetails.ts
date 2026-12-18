import { z } from 'zod'

import type { GameSettings, InstallInfo, LaunchOption } from '../../types'

import { installPlatform } from './gameInfoSchema'
import {
  absolutePathArg,
  nonEmptyString,
  optionalArg,
  runnerArg,
  type InvokeFns,
  type SendFns
} from './schemaTypes'

export const gameDetailsSyncArgs = {
  changeGameVersionPinnedStatus: z.tuple([
    nonEmptyString(),
    runnerArg(),
    z.boolean()
  ])
  // Phase 98 (98-10): `setGameMetadataOverride` is a native `app-shell` send (`nativeChannels.json`); its strict decode lives in Rust.
}

export const gameDetailsAsyncArgs = {
  kill: z.tuple([nonEmptyString(), runnerArg()]),
  // Phase 98 (98-10): `getGameInfo` is a native `app-shell` channel (`nativeChannels.json`); its strict decode lives in the Rust handler.
  // Phase 98 (98-11): `getExtraInfo` is a native `app-shell` channel (`nativeChannels.json`); its strict decode lives in the Rust handler.
  getGameSettings: z.tuple([nonEmptyString(), runnerArg()]),
  getInstallInfo: z.tuple([
    nonEmptyString(),
    runnerArg(),
    installPlatform,
    optionalArg(z.string().max(1024)),
    optionalArg(z.string().max(1024))
  ]),
  repair: z.tuple([nonEmptyString(), runnerArg()]),
  // Shape only; containment stays with the handler (D-05).
  changeInstallPath: z.tuple([
    z.strictObject({
      appName: nonEmptyString(),
      path: absolutePathArg(),
      runner: runnerArg()
    })
  ]),
  isGameAvailable: z.tuple([
    z.strictObject({ appName: nonEmptyString(), runner: runnerArg() })
  ]),
  getLaunchOptions: z.tuple([nonEmptyString(), runnerArg()])
  // Phase 92.1 (92.1-09, D-21): `getAvailableCyberpunkMods` and `setCyberpunkModConfig` are native `gog` channels
  // (`nativeChannels.json`); their strict decode lives in the Rust handler.
}

export type MetadataOverride = {
  title?: string
  art_cover?: string
  art_square?: string
}

interface GameDetailsAsyncReturns {
  kill: Promise<void>
  getGameSettings: Promise<GameSettings | null>
  getInstallInfo: Promise<InstallInfo | null>
  repair: Promise<void>
  changeInstallPath: Promise<void>
  isGameAvailable: Promise<boolean>
  getLaunchOptions: Promise<LaunchOption[]>
}

export type GameDetailsSync = SendFns<typeof gameDetailsSyncArgs>
export type GameDetailsAsync = InvokeFns<
  typeof gameDetailsAsyncArgs,
  GameDetailsAsyncReturns
>

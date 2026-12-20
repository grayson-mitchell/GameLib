import { z } from 'zod'

import {
  nonEmptyString,
  runnerArg,
  type InvokeFns,
  type SendFns
} from './schemaTypes'

export const gameDetailsSyncArgs = {
  // Phase 98 (98-12): `changeGameVersionPinnedStatus` is a native `app-shell` send (`nativeChannels.json`); its decode lives in Rust.
  // Phase 98 (98-10): `setGameMetadataOverride` is a native `app-shell` send (`nativeChannels.json`); its strict decode lives in Rust.
}

export const gameDetailsAsyncArgs = {
  kill: z.tuple([nonEmptyString(), runnerArg()])
  // Phase 98 (98-10): `getGameInfo` is a native `app-shell` channel (`nativeChannels.json`); its strict decode lives in the Rust handler.
  // Phase 98 (98-11): `getExtraInfo` is a native `app-shell` channel (`nativeChannels.json`); its strict decode lives in the Rust handler.
  // Phase 98.1 (98.1-07): `getGameSettings` is a native `settings` channel (`nativeChannels.json`).
  // Phase 98 (98-11): `getInstallInfo` is a native `app-shell` channel (`nativeChannels.json`); its strict decode lives in the Rust handler.
  // Phase 98.3 (98.3-08): `repair` is a native `app-shell` channel (`nativeChannels.json`); its strict decode lives in the Rust handler.
  // Phase 98 (98-12): `changeInstallPath` and `isGameAvailable` are native `app-shell` channels (`nativeChannels.json`); their strict decode
  // (the path is shape-only, containment stays with the crate that records it) lives in the Rust handlers.
  // Phase 98 (98-11): `getLaunchOptions` is a native `app-shell` channel (`nativeChannels.json`); its strict decode lives in the Rust handler.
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
}

export type GameDetailsSync = SendFns<typeof gameDetailsSyncArgs>
export type GameDetailsAsync = InvokeFns<
  typeof gameDetailsAsyncArgs,
  GameDetailsAsyncReturns
>

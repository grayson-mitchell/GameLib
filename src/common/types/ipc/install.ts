import { z } from 'zod'

import type { StatusPromise } from '../../types'

import { gameInfoSchema, installPlatform } from './gameInfoSchema'
import {
  nonEmptyString,
  plainNameArg,
  runnerArg,
  wineInstallationArg,
  type InvokeFns
} from './schemaTypes'

const stringList = z.array(z.string().max(4096)).max(4096)

// Keys of InstallParams. `updateGame` shares the shape: a retried update re-sends the queue
// element's params, which the backend has already extended with `path` / `platformToInstall`.
const installFields = {
  appName: nonEmptyString(),
  runner: runnerArg(),
  gameInfo: gameInfoSchema,
  path: z.string().max(4096),
  platformToInstall: installPlatform,
  installDlcs: stringList.optional(),
  sdlList: stringList.optional(),
  installLanguage: z.string().max(256).optional(),
  branch: z.string().max(1024).optional(),
  build: z.string().max(1024).optional(),
  dependencies: stringList.optional(),
  steamForceWindowsViaBottle: z.boolean().optional(),
  steamOptInDlc: stringList.optional(),
  size: z.string().max(256).optional()
}

export const installAsyncArgs = {
  checkGameUpdates: z.tuple([]),
  // listSteamLibraryTargets, getSteamDeleteRoute and getSteamInstallAppTargets are native invokes of the Rust
  // `steamlaunch` slice since 90.2-22 (native.ts, `nativeChannels.json`).
  install: z.tuple([z.strictObject(installFields)]),
  uninstall: z.tuple([plainNameArg(), runnerArg(), z.boolean(), z.boolean()]),
  // `path` is a bounded string, deliberately NOT absolutePathArg(): the handler's
  // assertPlausibleAbsolutePath owns the rejection, and that is what emits the localisable
  // dialog and the terminal 'done' status (T-34.6-31). A boundary reject would skip both (D-05).
  moveInstall: z.tuple([
    z.strictObject({
      appName: nonEmptyString(),
      path: z.string().max(4096),
      runner: runnerArg()
    })
  ]),
  importGame: z.tuple([
    z.strictObject({
      appName: nonEmptyString(),
      path: z.string().max(4096),
      runner: runnerArg(),
      platform: installPlatform,
      winePrefix: z.string().max(4096).optional(),
      wineVersion: wineInstallationArg().optional(),
      wineCrossoverBottle: z.string().max(1024).optional(),
      engineOverride: z.string().max(256).optional()
    })
  ]),
  updateGame: z.tuple([
    z.strictObject({
      ...installFields,
      path: installFields.path.optional(),
      platformToInstall: installPlatform.optional()
    })
  ])
}

interface InstallAsyncReturns {
  checkGameUpdates: Promise<string[]>
  install: Promise<void>
  uninstall: Promise<void>
  moveInstall: Promise<void>
  importGame: StatusPromise
  updateGame: Promise<void>
}

export type InstallAsync = InvokeFns<
  typeof installAsyncArgs,
  InstallAsyncReturns
>

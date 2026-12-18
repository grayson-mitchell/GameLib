import { z } from 'zod'

import type { StatusPromise } from '../../types'

import { installPlatform } from './gameInfoSchema'
import {
  nonEmptyString,
  plainNameArg,
  runnerArg,
  wineInstallationArg,
  type InvokeFns
} from './schemaTypes'

export const installAsyncArgs = {
  checkGameUpdates: z.tuple([]),
  // listSteamLibraryTargets, getSteamDeleteRoute and getSteamInstallAppTargets are native invokes of the Rust
  // `steamlaunch` slice since 90.2-22 (native.ts, `nativeChannels.json`).
  // `install` and `updateGame` are native invokes of the Rust `downloads` slice since 93-17.
  uninstall: z.tuple([plainNameArg(), runnerArg(), z.boolean(), z.boolean()]),
  // `path` is a bounded string, deliberately not a shape-checked absolute path (98-12: the one such schema left with `changeInstallPath`): the handler's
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
  ])
}

interface InstallAsyncReturns {
  checkGameUpdates: Promise<string[]>
  uninstall: Promise<void>
  moveInstall: Promise<void>
  importGame: StatusPromise
}

export type InstallAsync = InvokeFns<
  typeof installAsyncArgs,
  InstallAsyncReturns
>

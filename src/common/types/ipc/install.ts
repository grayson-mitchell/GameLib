import { z } from 'zod'

import { nonEmptyString, runnerArg, type InvokeFns } from './schemaTypes'

export const installAsyncArgs = {
  checkGameUpdates: z.tuple([]),
  // listSteamLibraryTargets, getSteamDeleteRoute and getSteamInstallAppTargets are native invokes of the Rust
  // `steamlaunch` slice since 90.2-22 (native.ts, `nativeChannels.json`).
  // `install` and `updateGame` are native invokes of the Rust `downloads` slice since 93-17.
  // `uninstall` is a native invoke of the Rust `app-shell` slice since 98.2-11 (native.ts, `nativeChannels.json`).
  // `importGame` is a native invoke of the Rust `app-shell` slice since 98.2-13 (native.ts, `nativeChannels.json`).
  // `path` is a bounded string, deliberately not a shape-checked absolute path (98-12: the one such schema left with `changeInstallPath`): the handler's
  // assertPlausibleAbsolutePath owns the rejection, and that is what emits the localisable
  // dialog and the terminal 'done' status (T-34.6-31). A boundary reject would skip both (D-05).
  moveInstall: z.tuple([
    z.strictObject({
      appName: nonEmptyString(),
      path: z.string().max(4096),
      runner: runnerArg()
    })
  ])
}

interface InstallAsyncReturns {
  checkGameUpdates: Promise<string[]>
  moveInstall: Promise<void>
}

export type InstallAsync = InvokeFns<
  typeof installAsyncArgs,
  InstallAsyncReturns
>

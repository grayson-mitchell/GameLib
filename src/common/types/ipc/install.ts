import { z } from 'zod'

import type { InvokeFns } from './schemaTypes'

export const installAsyncArgs = {
  checkGameUpdates: z.tuple([])
  // listSteamLibraryTargets, getSteamDeleteRoute and getSteamInstallAppTargets are native invokes of the Rust
  // `steamlaunch` slice since 90.2-22 (native.ts, `nativeChannels.json`).
  // `install` and `updateGame` are native invokes of the Rust `downloads` slice since 93-17.
  // `uninstall` is a native invoke of the Rust `app-shell` slice since 98.2-11 (native.ts, `nativeChannels.json`).
  // `importGame` is a native invoke of the Rust `app-shell` slice since 98.2-13 (native.ts, `nativeChannels.json`).
  // `moveInstall` is a native invoke of the Rust `app-shell` slice since 98.2-20 (native.ts, `nativeChannels.json`).
}

interface InstallAsyncReturns {
  checkGameUpdates: Promise<string[]>
}

export type InstallAsync = InvokeFns<
  typeof installAsyncArgs,
  InstallAsyncReturns
>

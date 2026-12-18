import { z } from 'zod'

import { nonEmptyString, type InvokeFns, type SendFns } from './schemaTypes'

const noArgs = z.tuple([])

export const settingsSyncArgs = {
  // Phase 98.1 (98.1-07): `setSetting` is a native `settings` channel (`nativeChannels.json`); its shape is decoded in the Rust
  // handler, and its key and value are checked by the Rust writer.
}

export const settingsAsyncArgs = {
  // Phase 98 (98-01): `getMaxCpus` is a native `app-shell` invoke of the Rust router (nativeChannels.json).
  showUpdateSetting: noArgs,
  // Phase 98.1 (98.1-07): `requestAppSettings` is a native `settings` channel (`nativeChannels.json`).
  // Phase 98.1 (98.1-07): `requestGameSettings` is a native `settings` channel too.
  // Phase 98.1 (98.1-17): `writeConfig` is a native `settings` channel; its shape is decoded in the Rust handler, and its
  // keys and values are checked by the Rust writer.
  // Phase 98 (98-12): `isNative` is a native `app-shell` channel (`nativeChannels.json`); its strict decode lives in the Rust handler.
  hasExecutable: z.tuple([nonEmptyString()])
  // Phase 92.1 (92.1-04, D-21): `getPrivateBranchPassword` and `setPrivateBranchPassword` are native `gog` channels
  // (`nativeChannels.json`); their bounds live in the Rust decode (a password of at most 1024 UTF-16 units, never logged).
}

interface SettingsAsyncReturns {
  showUpdateSetting: boolean
  hasExecutable: Promise<boolean>
}

export type SettingsSync = SendFns<typeof settingsSyncArgs>
export type SettingsAsync = InvokeFns<
  typeof settingsAsyncArgs,
  SettingsAsyncReturns
>

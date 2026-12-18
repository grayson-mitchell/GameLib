import { z } from 'zod'

import type { AppSettings, GameSettings } from '../../types'

import { nonEmptyString, type InvokeFns, type SendFns } from './schemaTypes'
import { appSettingsSchema } from './settingsSchema'

const noArgs = z.tuple([])

// D-11: writeConfig carries a strict partial of the full AppSettings shape, which lives in settingsSchema.ts.
const configArg = appSettingsSchema.partial()

export const settingsSyncArgs = {
  // Phase 98.1 (98.1-07): `setSetting` is a native `settings` channel (`nativeChannels.json`); its shape is decoded in the Rust
  // handler, and its key and value are checked by the Rust writer.
}

export const settingsAsyncArgs = {
  // Phase 98 (98-01): `getMaxCpus` is a native `app-shell` invoke of the Rust router (nativeChannels.json).
  showUpdateSetting: noArgs,
  // Phase 98.1 (98.1-07): `requestAppSettings` is a native `settings` channel (`nativeChannels.json`).
  requestGameSettings: z.tuple([nonEmptyString()]),
  writeConfig: z.tuple([
    z.strictObject({ appName: nonEmptyString(), config: configArg })
  ]),
  // Phase 98 (98-12): `isNative` is a native `app-shell` channel (`nativeChannels.json`); its strict decode lives in the Rust handler.
  hasExecutable: z.tuple([nonEmptyString()])
  // Phase 92.1 (92.1-04, D-21): `getPrivateBranchPassword` and `setPrivateBranchPassword` are native `gog` channels
  // (`nativeChannels.json`); their bounds live in the Rust decode (a password of at most 1024 UTF-16 units, never logged).
}

interface SettingsAsyncReturns {
  showUpdateSetting: boolean
  requestGameSettings: Promise<GameSettings>
  writeConfig: void
  hasExecutable: Promise<boolean>
}

export type SettingsSync = SendFns<typeof settingsSyncArgs>
export type SettingsAsync = InvokeFns<
  typeof settingsAsyncArgs,
  SettingsAsyncReturns
>

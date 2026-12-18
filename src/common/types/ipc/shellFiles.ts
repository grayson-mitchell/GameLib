import { z } from 'zod'

import type { DiskSpaceData } from '../../types'
import {
  nonEmptyString,
  optionalArg,
  type InvokeFns,
  type SendFns
} from './schemaTypes'

const noArgs = z.tuple([])

export const shellFilesSyncArgs = {
  // Phase 98 (98-05): `openLoginPage`, `openKofiPage`, `openWinePrefixFAQ` and `openSidInfoPage` are native `app-shell` sends of the
  // Rust router (nativeChannels.json). Phase 98 (98-08): so are `openFolder`, `showConfigFileInFolder` and `showItemInFolder`, and
  // `pathExists` is a native invoke.
  clearCache: z.tuple([optionalArg(z.boolean()), optionalArg(z.boolean())]),
  clearAchievementCache: z.tuple([nonEmptyString()]),
  resetHeroic: noArgs
}

export const shellFilesAsyncArgs = {
  // The empty string is left to the handler's Path.parse (D-05).
  checkDiskSpace: z.tuple([z.string().max(4096)])
}

interface ShellFilesAsyncReturns {
  checkDiskSpace: Promise<DiskSpaceData>
}

export type ShellFilesSync = SendFns<typeof shellFilesSyncArgs>
export type ShellFilesAsync = InvokeFns<
  typeof shellFilesAsyncArgs,
  ShellFilesAsyncReturns
>

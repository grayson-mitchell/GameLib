import { z } from 'zod'

import { nonEmptyString, optionalArg, type SendFns } from './schemaTypes'

const noArgs = z.tuple([])

export const shellFilesSyncArgs = {
  // Phase 98 (98-05): `openLoginPage`, `openKofiPage`, `openWinePrefixFAQ` and `openSidInfoPage` are native `app-shell` sends of the
  // Rust router (nativeChannels.json). Phase 98 (98-08): so are `openFolder`, `showConfigFileInFolder` and `showItemInFolder`, and
  // `pathExists` is a native invoke.
  clearCache: z.tuple([optionalArg(z.boolean()), optionalArg(z.boolean())]),
  clearAchievementCache: z.tuple([nonEmptyString()]),
  resetHeroic: noArgs
}

// Phase 98 (98-08): `checkDiskSpace` is a native `app-shell` invoke of the Rust router (nativeChannels.json), so this module holds no
// invoke channel any more.

export type ShellFilesSync = SendFns<typeof shellFilesSyncArgs>

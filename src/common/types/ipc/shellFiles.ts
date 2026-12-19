import { z } from 'zod'

import { type SendFns } from './schemaTypes'

const noArgs = z.tuple([])

export const shellFilesSyncArgs = {
  // Phase 98 (98-05): `openLoginPage`, `openKofiPage`, `openWinePrefixFAQ` and `openSidInfoPage` are native `app-shell` sends of the
  // Rust router (nativeChannels.json). Phase 98 (98-08): so are `openFolder`, `showConfigFileInFolder` and `showItemInFolder`, and
  // `pathExists` is a native invoke.
  // Phase 98.2 (98.2-23): `clearCache` is a native `app-shell` send of the Rust router (nativeChannels.json).
  // Phase 98.2 (98.2-04): `clearAchievementCache` is a native `gog` send of the Rust router (nativeChannels.json).
  resetHeroic: noArgs
}

// Phase 98 (98-08): `checkDiskSpace` is a native `app-shell` invoke of the Rust router (nativeChannels.json), so this module holds no
// invoke channel any more.

export type ShellFilesSync = SendFns<typeof shellFilesSyncArgs>

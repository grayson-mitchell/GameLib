import { z } from 'zod'

import { READ_ONLY_AREAS, READ_ONLY_REASONS } from '../readOnlyStores'
import {
  REMOVAL_REFUSAL_KINDS,
  REMOVAL_REFUSAL_OUTCOMES
} from '../removalRefusal'
import { REMOVAL_REASONS } from '../safety'

import type {
  ButtonOptions,
  ConnectivitySnapshot,
  DialogType,
  GameStatus,
  RecentGame,
  WineManagerStatus
} from '../../types'
import type { RunsForMeState } from '../../runsForMe'
import type { SignInProbeOutcomeMap } from '../../signInState'
import {
  runnerArg,
  type InvokeFns,
  type PushFns,
  type SendFns
} from './schemaTypes'

const noArgs = z.tuple([])

// Every app-shell send and invoke is native (`nativeChannels.json`), so this domain declares no zod send or invoke: the strict
// decodes live in the Rust parsers beside each channel and their vectors in the manifest.
export const appShellSyncArgs = {
  // Phase 98.4 (98.4-06): the ctrl+q/k/j/l hotkey send is deleted; the renderer serves the keys (`shortcuts.ts`).
  // Phase 98 (98-05): `notify`, `lock`, `unlock`, `openWebviewPage` and `relaunchApp` are native `app-shell` sends of the Rust router
  // (nativeChannels.json); so is `dialogDisplayed` (98-06).
  // Phase 98.4 (98.4-06): `quit` is a native `app-shell` send of the Rust router (nativeChannels.json): it runs the one Rust quit
  // path the OS gestures use.
  // Phase 98.4 (98.4-09): `frontendReady` is a native `app-shell` send too: the Rust shell runs the ready mark and the boot work.
  // Phase 98 (98-01): `openAppManagementSettings` is a native `app-shell` send of the Rust router (nativeChannels.json).
  // Phase 98.2 (98.2-04): `abort` is a native `app-shell` send of the Rust router (nativeChannels.json).
  // Phase 98 (98-05, D-10): `setTitleBarOverlay` is deleted (a logged no-op with no caller left).
  // Phase 98.1 (98.1-09): `changeLanguage` and `changeTrayColor` are native `settings` sends of the Rust router
  // (nativeChannels.json).
}

export const appShellAsyncArgs = {
  // Phase 98 (98-01): `getAppManagementStatus` is a native `app-shell` invoke of the Rust router (nativeChannels.json).
  // Phase 98.4 (98.4-09): so are `getLatestReleases`, `getCurrentChangelog` and `getLoginBackground` (D-08).
}

type AppShellAsyncReturns = Record<never, never>

// D-12: typing only, never parsed at runtime. Every payload originates in the backend.
export const appShellFrontendMessagesArgs = {
  gameStatusUpdate: z.tuple([z.custom<GameStatus>()]),
  showDialog: z.tuple([
    z.string(),
    z.string(),
    z.custom<DialogType>(),
    z.custom<Array<ButtonOptions>>().optional(),
    z.string().optional()
  ]),
  maximized: noArgs,
  unmaximized: noArgs,
  fullscreen: z.tuple([z.boolean()]),
  'connectivity-changed': z.tuple([z.custom<ConnectivitySnapshot>()]),
  launchGame: z.tuple([z.string(), runnerArg(), z.array(z.string())]),
  installGame: z.tuple([z.string(), runnerArg()]),
  recentGamesChanged: z.tuple([z.custom<RecentGame[]>()]),
  // WR-04: a setting write failed (`appName` `default` is the global settings and the language);
  // the renderer says so and re-reads the stored value
  settingWriteFailed: z.tuple([
    z.strictObject({ appName: z.string(), key: z.string() })
  ]),
  // Phase 68 D-05/D-07: read-only stores notice; closed-set ids only, never contents
  readOnlyStoresNotice: z.tuple([
    z.strictObject({
      entries: z.array(
        z.strictObject({
          area: z.enum(READ_ONLY_AREAS),
          reason: z.enum(READ_ONLY_REASONS)
        })
      )
    })
  ]),
  // Phase 82 D-13: a destructive removal was refused or failed; closed-set kind/outcome/reason and
  // game titles only, never a path or raw error text
  removalRefusedNotice: z.tuple([
    z.strictObject({
      kind: z.enum(REMOVAL_REFUSAL_KINDS),
      outcome: z.enum(REMOVAL_REFUSAL_OUTCOMES),
      reason: z.enum(REMOVAL_REASONS),
      title: z.string().max(300).optional(),
      appName: z.string().max(300).optional(),
      runner: runnerArg().optional(),
      otherTitle: z.string().max(300).optional()
    })
  ]),
  progressOfWineManager: z.tuple([z.string(), z.custom<WineManagerStatus>()]),
  metadataChanged: z.tuple([
    z.custom<
      Record<
        string,
        { title?: string; art_cover?: string; art_square?: string }
      >
    >()
  ]),
  // Phase 19 (Plan 06): pushed after a validated background CrossOver-index
  // refresh so the grid picks up freshly resolved ratings without a manual
  // pull. Same three-state shape as `getCrossoverIndex`'s resolved map.
  crossoverIndexChanged: z.tuple([z.custom<Record<string, number | null>>()]),
  // Quick 261029-mkz: full "Runs for me" map, pushed after every change.
  runsForMeChanged: z.tuple([z.custom<Record<string, RunsForMeState>>()]),
  // Phase 49 (49-04), D-08: this launch's per-store sign-in probe outcomes,
  // pushed after each probe settles and after each sign-in or sign-out. The
  // payload carries outcome labels only -- never a token, cookie, error text or
  // account identifier (T-49-09).
  signInProbeOutcomes: z.tuple([
    z.strictObject({ outcomes: z.custom<SignInProbeOutcomeMap>() })
  ]),
  // Used inside tests, so we can be a bit lenient with the type checking here
  message: z.tuple([]).rest(z.unknown())
}

export type AppShellSync = SendFns<typeof appShellSyncArgs>
export type AppShellAsync = InvokeFns<
  typeof appShellAsyncArgs,
  AppShellAsyncReturns
>
export type AppShellFrontendMessages = PushFns<
  typeof appShellFrontendMessagesArgs
>

import { z } from 'zod'

import type { EngineState } from '../engine'
import type { InvokeFns, PushFns } from './schemaTypes'

// Phase 61 Plan 13 (D-12): one store-agnostic engine domain. A game is identified by
// runner + appName. Every engine channel is native since 98.1-13 (`nativeChannels.json`), so this domain
// declares no zod invoke: the strict identity decode lives in the Rust `parse_game_identity`.
export const engineAsyncArgs = {
  // Phase 87 (87-28, D-14): `listEngineOptions` and `getDefaultEngine` are native `engine` channels;
  // the Rust decode accepts a game identity or `{ appName: 'default' }`, strict.
  // Phase 87 (87-28, D-14): so is `getPerGameBottleName`.
  // Phase 87 (87-49, D-14): `dismissEngineNotice` is a native `engine` channel too; its strict three-arm
  // decode lives in the Rust `parse_dismissal_args` and its vectors in `nativeChannels.json`.
  // Phase 98.1 (98.1-13): so is `getEngineState`, whose request Rust builds.
}

type EngineAsyncReturns = Record<never, never>

export type EngineAsync = InvokeFns<typeof engineAsyncArgs, EngineAsyncReturns>

// D-12: typing only, never parsed at runtime. The payload is the backend-built EngineState.
export const engineFrontendMessagesArgs = {
  engineStateChanged: z.tuple([
    z.custom<EngineState>(
      (v) =>
        typeof v === 'object' &&
        v !== null &&
        typeof (v as { runner?: unknown }).runner === 'string' &&
        typeof (v as { appName?: unknown }).appName === 'string'
    )
  ])
}

export type EngineFrontendMessages = PushFns<typeof engineFrontendMessagesArgs>

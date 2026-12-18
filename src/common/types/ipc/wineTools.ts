import { z } from 'zod'

import type { WinetricksLogLine, WinetricksQueueState } from '../../types'
import type { InvokeFns, PushFns } from './schemaTypes'

export const wineToolsAsyncArgs = {
  // The wine tool invokes are all native `wine` channels (`nativeChannels.json`), decoded in Rust: the DXVK toggles
  // and the Winetricks calls since 98.1-12 (the queue state and cancel since 87-35), `runWineCommand` and
  // `runWineCommandForGame` since 98.1-13, and `installWineVersion`, `removeWineVersion`, `refreshWineVersionInfo`,
  // `wine.isValidVersion` and `getAlternativeWine` since Phase 87.
}

type WineToolsAsyncReturns = Record<never, never>

// D-12: push schemas are for typing only; nothing parses them at runtime. `z.custom` carries a
// backend-owned structural type without restating it.
export const wineToolsFrontendMessagesArgs = {
  wineVersionsUpdated: z.tuple([]),
  progressOfWinetricks: z.tuple([
    z.strictObject({
      messages: z.array(z.string()),
      installingComponent: z.string(),
      // Set only on the `['Done']` event: true when winetricks exited non-zero
      // (or by signal). Absent on every intermediate progress event.
      failed: z.boolean().optional(),
      // Populated by Phase 45 Plan 06.
      lines: z.array(z.custom<WinetricksLogLine>()).optional(),
      percent: z.number().optional()
    })
  ]),
  'installing-winetricks-component': z.tuple([z.string()]),
  // Phase 45 Plan 01 (D-11/D-12/D-13): pushed on every queue-state transition for the
  // currently-open game's winetricks tab.
  winetricksQueueChanged: z.tuple([z.custom<WinetricksQueueState>()])
}

export type WineToolsAsync = InvokeFns<
  typeof wineToolsAsyncArgs,
  WineToolsAsyncReturns
>
export type WineToolsFrontendMessages = PushFns<
  typeof wineToolsFrontendMessagesArgs
>

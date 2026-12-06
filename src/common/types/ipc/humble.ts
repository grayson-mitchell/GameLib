import { z } from 'zod'

import type { HumbleAuthState, HumbleKey, HumbleSyncState } from '../humble'
import type { PushFns } from './schemaTypes'

// Phase 94 (94-29, D-16, D-28): every Humble renderer channel (the library and key-state invokes, the override and
// gift-link invokes, the sign-in invokes and the `humbleDisconnect` and `humbleStopLogin` sends) is a native `humble`
// channel (nativeChannels.json, typed in native.ts); the Rust shell answers them over `gamelib-humble`, whose serde
// decode is the schema (key identifiers only: no channel receives a key value, D-10). None has a zod schema or a
// sidecar handler here. The dev-only validation trigger has no native entry: it died with its handler (D-28).
// Only the push messages below stay typed here.

const isObject = (v: unknown) => typeof v === 'object' && v !== null

// D-12: typing only, never parsed at runtime. Every payload is display-safe by type: no
// cookie, no key values.
export const humbleFrontendMessagesArgs = {
  openScreen: z.tuple([z.string()]),
  humbleAuthState: z.tuple([z.custom<HumbleAuthState>(isObject)]),
  humbleKeysUpdated: z.tuple([z.custom<HumbleKey[]>(Array.isArray)]),
  humbleSyncProgress: z.tuple([
    z.strictObject({ done: z.number(), total: z.number() })
  ]),
  humbleSyncStateChanged: z.tuple([z.custom<HumbleSyncState>(isObject)])
}

export type HumbleFrontendMessages = PushFns<typeof humbleFrontendMessagesArgs>

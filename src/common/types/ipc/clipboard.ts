import { z } from 'zod'

import type { SendFns } from './schemaTypes'

export const clipboardSyncArgs = {
  // Empty string is legitimate; the cap is a DoS bound.
  clipboardWriteText: z.tuple([z.string().max(1_000_000)])
}

// Phase 98 (98-01): `clipboardReadText` is a native `app-shell` channel (nativeChannels.json, typed in native.ts); the Rust
// shell answers it, so it has no zod schema or sidecar handler here.

export type ClipboardSync = SendFns<typeof clipboardSyncArgs>

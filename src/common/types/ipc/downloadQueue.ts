import { z } from 'zod'

import type { DMQueueElement, DownloadManagerState } from '../../types'
import type { PushFns } from './schemaTypes'

// D-12: typing only, never parsed at runtime. Originates in the Rust download manager, whose
// channels in the other direction are native (the `downloads` slice of nativeChannels.json).
export const downloadQueueFrontendMessagesArgs = {
  changedDMQueueInformation: z.tuple([
    z.custom<DMQueueElement[]>(Array.isArray),
    z.custom<DownloadManagerState>((v) => typeof v === 'string')
  ])
}

export type DownloadQueueFrontendMessages = PushFns<
  typeof downloadQueueFrontendMessagesArgs
>

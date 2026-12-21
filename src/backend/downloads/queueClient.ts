/**
 * The one way TypeScript code reaches the download queue (93-05, D-12). The queue is the Rust
 * shell's actor; every member is one `downloads_*` `rustInvoke` op (93-17).
 */
import type { DMQueueElement, DownloadManagerState } from 'common/types'
import {
  RUST_DOWNLOADS_ENQUEUE,
  RUST_DOWNLOADS_INFO
} from 'common/types/sidecarTransport'

import type { RequestRustInvoke } from '../host'

interface DownloadQueueInfo {
  elements: DMQueueElement[]
  finished: DMQueueElement[]
  state: DownloadManagerState
}

export interface DownloadQueueClient {
  enqueue(element: DMQueueElement): Promise<void>
  info(): Promise<DownloadQueueInfo>
}

function isInfo(value: unknown): value is DownloadQueueInfo {
  if (typeof value !== 'object' || value === null) return false
  const { elements, finished, state } = value as Record<string, unknown>
  return (
    Array.isArray(elements) &&
    Array.isArray(finished) &&
    (state === 'idle' || state === 'running' || state === 'paused')
  )
}

export function createRustQueueClient(deps: {
  requestRustInvoke: RequestRustInvoke
}): DownloadQueueClient {
  return {
    enqueue: async (element) => {
      await deps.requestRustInvoke(RUST_DOWNLOADS_ENQUEUE, [element])
    },
    info: async () => {
      const answer = await deps.requestRustInvoke(RUST_DOWNLOADS_INFO, [])
      if (!isInfo(answer)) {
        throw new Error(`${RUST_DOWNLOADS_INFO}: unexpected answer shape`)
      }
      return answer
    }
  }
}

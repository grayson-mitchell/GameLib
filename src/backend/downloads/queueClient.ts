/**
 * The one way TypeScript code reaches the download queue (93-05, D-12). The queue is the Rust
 * shell's actor; every member is one `downloads_*` `rustInvoke` op (93-17).
 */
import type { DMQueueElement, DownloadManagerState } from 'common/types'
import {
  RUST_DOWNLOADS_ENQUEUE,
  RUST_DOWNLOADS_INFO,
  RUST_DOWNLOADS_IS_RUNNING,
  RUST_DOWNLOADS_MARK_QUITTING
} from 'common/types/sidecarTransport'

import type { RequestRustInvoke } from '../host'

export interface DownloadQueueInfo {
  elements: DMQueueElement[]
  finished: DMQueueElement[]
  state: DownloadManagerState
}

export interface DownloadQueueClient {
  enqueue(element: DMQueueElement): Promise<void>
  info(): Promise<DownloadQueueInfo>
  isRunning(): Promise<boolean>
  /**
   * Tells the queue the app is quitting, so a run that is killed from here on is an
   * interruption and not a finished download (D-02). Awaited before anything is killed.
   */
  markQuitting(): Promise<void>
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
    },
    isRunning: async () => {
      const answer = await deps.requestRustInvoke(RUST_DOWNLOADS_IS_RUNNING, [])
      if (typeof answer !== 'boolean') {
        throw new Error(`${RUST_DOWNLOADS_IS_RUNNING}: unexpected answer shape`)
      }
      return answer
    },
    markQuitting: async () => {
      await deps.requestRustInvoke(RUST_DOWNLOADS_MARK_QUITTING, [])
    }
  }
}

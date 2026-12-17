/**
 * The one way TypeScript code outside the download queue reaches it (93-05, D-12). Every member
 * is async, so the implementation behind it can become Rust ops without touching a caller.
 */
import type { DMQueueElement, DownloadManagerState } from 'common/types'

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

/** What the TS implementation reads off the TS queue; structural, so nothing here imports it. */
export interface TsQueue {
  addToQueue(element: DMQueueElement): Promise<void>
  getQueueInformation(): DownloadQueueInfo
  isRunning(): boolean
}

export function createTsQueueClient(queue: TsQueue): DownloadQueueClient {
  return {
    enqueue: async (element) => queue.addToQueue(element),
    info: async () => queue.getQueueInformation(),
    isRunning: async () => queue.isRunning(),
    // The TS queue has no quitting state.
    markQuitting: async () => {}
  }
}

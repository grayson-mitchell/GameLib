// The status of a row of the Downloads list, and what a finished row offers. A
// failure and a cancel are told apart because only a failure is worth a Retry.
// Pure and hook-free, so it is tested directly.

import { DMQueueElement, DMStatus, InstallParams } from 'common/types'

interface DMItemStatusInfo {
  finished: boolean
  /** The download did not succeed, and nobody stopped it. */
  failed: boolean
  /** The user stopped it. */
  canceled: boolean
}

export function classifyDMItemStatus(
  status: DMStatus | undefined,
  current: boolean
): DMItemStatusInfo {
  return {
    finished: status === 'done',
    failed: status === 'error',
    canceled: status === 'abort' && !current
  }
}

/** Whether a row offers to queue its download again. */
export function offersRetry(element: DMQueueElement): boolean {
  return element.status === 'error'
}

/** What a Retry sends: the params the queue ran, with every choice in them. */
export function retryParams(element: DMQueueElement): InstallParams {
  const params = { ...element.params }
  // `install` and `updateGame` refuse this key, and a person pressed Retry.
  delete params.unattended
  return params
}

interface WaitingRowInfo {
  /** The download is paused, by the user or by the queue moving past it. */
  paused: boolean
  /** The row has a Resume button of its own. */
  offersResume: boolean
  /** It has started, so removing it asks whether to keep its files. */
  confirmRemove: boolean
}

/** What a row under Up Next offers. A current row and a finished row get nothing from here. */
export function classifyWaitingRow(
  element: DMQueueElement,
  current: boolean,
  finishedRow: boolean
): WaitingRowInfo {
  const waiting = !current && !finishedRow
  const paused = waiting && element.userPaused === true

  return {
    paused,
    offersResume: paused,
    confirmRemove: waiting && element.startTime > 0
  }
}

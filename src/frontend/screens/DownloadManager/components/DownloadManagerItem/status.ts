// The status of a row of the Downloads list, and what a finished row offers. A
// failure and a cancel are told apart because only a failure is worth a Retry.
// Pure and hook-free, so it is tested directly.

import { DMQueueElement, DMStatus, InstallParams } from 'common/types'
import { hasCapability, isStore } from 'common/storeCapabilities'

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

interface RetryFacts {
  /** The same game of the same store is queued or downloading. */
  inQueue: boolean
  /** The library says the game is installed. */
  installed: boolean
  /** The library says the game is kept at its version. */
  pinned: boolean
}

/** Whether a row offers to queue its download again. */
export function offersRetry(
  element: DMQueueElement,
  { inQueue, installed, pinned }: RetryFacts
): boolean {
  if (element.status !== 'error') return false
  // The queue holds one entry per game, so a retry would replace that one.
  if (inQueue) return false
  const { runner, gameInfo } = element.params
  // The queue can not install a sideloaded game.
  if (isStore(runner, 'sideload')) return false
  // `install` and `updateGame` refuse params whose game info names another
  // store. It can be `{}` at run time.
  if (gameInfo?.runner !== runner) return false
  // An update that names no build takes the newest, whatever the pin says.
  if (pinned && element.type === 'update' && !element.params.build) return false
  // A Steam game can read installed while partly downloaded, and its queue
  // asks Steam first.
  if (hasCapability(runner, 'installManagedExternally')) return true
  // An install over an installed copy could make a second one, and an update
  // needs a copy.
  return installed === (element.type === 'update')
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

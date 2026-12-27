// D-UAT-06: a genuine (non-cancel) install/update failure was previously
// rendered identically to a user cancel/abort — "(Canceled)" label, X-remove
// only, no way to retry. Extracted as a pure, hook-free function so it's
// directly unit-testable (this project has no jsdom/react-test-renderer —
// see sibling components' __tests__ for the established pattern of testing
// classification logic in isolation rather than invoking hook-using
// components as plain functions).
//
// Scoped to runner === 'steam' only: gog/epic/amazon keep their existing
// merged error+cancel "(Canceled)" treatment byte-for-byte unchanged
// (D-UAT-06 acceptance: "Do NOT regress GOG/Epic/Amazon").

import { DMQueueElement, DMStatus, Runner } from 'common/types'
import { hasCapability } from 'common/storeCapabilities'

// Not exported: used only within this module (ts-prune / `pnpm find-deadcode`
// flagged the previously-exported form as a used-in-module finding -- there
// is no external consumer, so the export served no purpose).
interface DMItemStatusInfo {
  finished: boolean
  /** True only for a genuine, non-cancel Steam install/update failure. Never
   *  true for an abort (user cancel) — and never true for any other runner. */
  isSteamError: boolean
  /** True for a genuine cancel/abort — or, for every non-steam runner, ALSO
   *  true for a plain error (unchanged legacy behavior, preserved for
   *  gog/epic/amazon parity). */
  canceled: boolean
  /** D-UAT-08: a finished Steam error item needs its OWN, separate remove
   *  affordance — the main-action button for isSteamError is Retry-only (it
   *  re-enqueues via window.api.install/updateGame), so without this a
   *  finished-failed Steam item could never be dismissed without also
   *  re-triggering the install. True only for a non-current (i.e. finished)
   *  Steam error — never for gog/epic/amazon, which keep dismissing a failed
   *  item via the shared "canceled" main-action click, unchanged. */
  showRemoveAction: boolean
}

export function classifyDMItemStatus(
  status: DMStatus | undefined,
  runner: Runner,
  current: boolean
): DMItemStatusInfo {
  const finished = status === 'done'
  const isSteamError =
    hasCapability(runner, 'installManagedExternally') && status === 'error'
  const canceled =
    !isSteamError && (status === 'error' || (status === 'abort' && !current))
  const showRemoveAction = isSteamError && !current

  return { finished, isSteamError, canceled, showRemoveAction }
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

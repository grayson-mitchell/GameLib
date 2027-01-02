import { create } from 'zustand'
import type { Runner, VerifyResult, WineInstallResult } from 'common/types'

/** The game a Verify was run on. */
interface VerifiedGame {
  appName: string
  runner: Runner
  title: string
}

/** How an action the user started ended, when the app has to say so. */
type ActionOutcome =
  | (VerifiedGame & {
      kind: 'verify'
      outcome: VerifyResult['outcome']
      files?: number
      neededBytes?: number
    })
  | {
      kind: 'wineInstall'
      version: string
      step?: WineInstallResult['step']
    }

export type QueuedActionOutcome = ActionOutcome & { id: number }

interface ActionOutcomeNoticeStore {
  notices: QueuedActionOutcome[]
  nextId: number
  push: (notice: ActionOutcome) => void
  dismiss: (id: number) => void
}

// Past this many the oldest is dropped, as with the removal refusals.
const MAX_QUEUED = 5

/** A game's new Verify result takes the place of its earlier one. */
function supersedes(next: ActionOutcome, shown: ActionOutcome): boolean {
  return (
    next.kind === 'verify' &&
    shown.kind === 'verify' &&
    next.appName === shown.appName &&
    next.runner === shown.runner
  )
}

// Quick 261227-hqh: the queue of outcome notices. Unlike the removal refusals it is
// written by the renderer, from the answer of the invoke the user's press started.
export const useActionOutcomeNotice = create<ActionOutcomeNoticeStore>()(
  (set) => ({
    notices: [],
    nextId: 1,
    push: (notice) =>
      set((s) => ({
        notices: [
          ...s.notices.filter((n) => !supersedes(notice, n)),
          { ...notice, id: s.nextId }
        ].slice(-MAX_QUEUED),
        nextId: s.nextId + 1
      })),
    dismiss: (id) =>
      set((s) => ({ notices: s.notices.filter((n) => n.id !== id) }))
  })
)

/** A Verify the user stopped says nothing: they know. */
export function pushVerifyOutcome(
  game: VerifiedGame,
  result: VerifyResult
): void {
  const { outcome, files, neededBytes } = result
  if (outcome === 'stopped') return
  useActionOutcomeNotice.getState().push({
    ...game,
    kind: 'verify',
    outcome,
    ...(files !== undefined ? { files } : {}),
    ...(neededBytes !== undefined ? { neededBytes } : {})
  })
}

/** `step` is absent when the invoke itself failed and no step is known. */
export function pushWineInstallFailure(
  version: string,
  step?: WineInstallResult['step']
): void {
  useActionOutcomeNotice.getState().push({
    kind: 'wineInstall',
    version,
    ...(step !== undefined ? { step } : {})
  })
}

import { create } from 'zustand'
import type {
  SteamDirectExitDialogKind,
  SteamRequestNoticePayload
} from 'common/types/steam'

// 90.5 D-12 case (b): the early-exit dialog has one variant, the offer to play, shown only when
// the game quit early and nothing came back (the Rust brings GameLib to the front with it). A
// retract closes it when the game was taken over. Steam's takeover is the took-over notice in the
// toast slot (case (a)), never a dialog. These kinds arrive on the same `steamRequestNotice` push
// as the toast kinds but never reach the toast slot (D-08); SteamRequestNotice.ts hands them to
// this store after its common validation.
export const DIRECT_EXIT_KINDS: ReadonlySet<string> =
  new Set<SteamDirectExitDialogKind>([
    'direct-launch-exit-offer-play',
    'direct-launch-exit-retract'
  ])

interface SteamDirectExitDialogStore {
  /** The offer the dialog shows; null when closed. Never holds a retract. */
  open: SteamRequestNoticePayload | null
  /** The newest seq this stream saw. `close` never resets it, so a stale push cannot reopen. */
  lastSeq: number
  show: (payload: SteamRequestNoticePayload) => void
  /** A retract closes the dialog only when it names the game the dialog shows. */
  retract: (appId: string, seq: number) => void
  close: () => void
}

export const useSteamDirectExitDialog = create<SteamDirectExitDialogStore>()(
  (set, get) => ({
    open: null,
    lastSeq: 0,
    show: (payload) => set({ open: payload, lastSeq: payload.seq }),
    retract: (appId, seq) => {
      const current = get().open
      set({
        lastSeq: seq,
        ...(current && current.appId === appId ? { open: null } : {})
      })
    },
    close: () => set({ open: null })
  })
)

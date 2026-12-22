import { create } from 'zustand'

interface HumbleRefreshFailedNoticeStore {
  /** True while a notice is owed (a Refresh the person pressed ended in a failure). */
  visible: boolean
  /** Bumped by every `show`, so a repeat failure re-shows a dismissed notice. */
  seq: number
  show: () => void
  dismiss: () => void
}

// 98.5-25, 98.5-29: written only by the Humble Keys screen, when a Refresh the person pressed ends
// in anything but success (the sync's own answer is `partial` or `failed`, or the call rejects). The
// notice carries no data, so the store holds none. The notice itself lives in the bottom-right
// stack.
export const useHumbleRefreshFailedNotice =
  create<HumbleRefreshFailedNoticeStore>()((set) => ({
    visible: false,
    seq: 0,
    show: () => set((s) => ({ visible: true, seq: s.seq + 1 })),
    dismiss: () => set({ visible: false })
  }))

import { create } from 'zustand'
import { useHumbleRefreshFailedNotice } from 'frontend/state/HumbleRefreshFailedNotice'

interface HumblePressedRefreshStore {
  /** True from a Refresh press until the sync it started has answered (or the call rejected). */
  pending: boolean
  /** The one press handler: starts a sync, unless the one a press started is still running. */
  press: () => void
}

// 98.5-35 (gap G-98.5-18), carrying 98.5-29's reasoning here. Whether a Refresh the person pressed is
// still running lives in a store, not in the screen, for two reasons:
//
// - It outlives the screen. The person can leave the Keys screen and come back while the sync runs,
//   and the button must still spin and stay disabled. A screen's own state is gone by then.
// - `humble.syncing` cannot stand in for it. That flag turns true only on a progress push, and none
//   comes before the whole library was fetched, so it stays false for the whole of a failing sync
//   and for most of a good one.
//
// The failure notice comes from the sync's own answer, not from the account store. A repeat failure
// leaves `syncing` and `syncError` exactly as they were (the fetch fails before any progress push,
// and the boot-time sync already wrote `network`), so an effect watching them never runs. The Rust
// handler answers when the sync it started or joined has ended: anything but `ok`, or a rejected
// call, is a failure the person asked for, and shows the notice once per press.
export const useHumblePressedRefresh = create<HumblePressedRefreshStore>()(
  (set, get) => ({
    pending: false,
    press: () => {
      if (get().pending) return
      set({ pending: true })
      const end = (failed: boolean) => {
        set({ pending: false })
        if (failed) useHumbleRefreshFailedNotice.getState().show()
      }
      let sync: ReturnType<typeof window.api.humbleSync>
      try {
        sync = window.api.humbleSync()
      } catch {
        // A call that throws before it returns a promise ends the wait as a rejection does.
        end(true)
        return
      }
      sync.then(
        (answer) => end(answer?.status !== 'ok'),
        () => end(true)
      )
    }
  })
)

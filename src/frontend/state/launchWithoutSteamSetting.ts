// 90.5 D-12: the one writer of a game's Launch without Steam setting for the early-exit flow.
//
// The write is confirmed by a read. `setSetting` is a `send` (preload/api/settings.ts ->
// makeListenerCaller -> tauriTransport.send, a fire-and-forget SIDECAR_SEND invoke), and the
// invokes that follow it (a `launch`, a settings read) carry no ordering guarantee against it
// (90.5-11 A5). So after sending, poll the per-game settings read until it shows the value the
// write set. A notice that says "turned off" must only say so once a read agrees.
export const SETTING_POLL_INTERVAL_MS = 100
export const SETTING_POLL_TIMEOUT_MS = 2000

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms))

// Games whose write is being confirmed here. This writer's callers report their own failure, so
// the app-wide failed-write dialog stays out of those (SettingWriteFailed.ts).
const pendingWrites = new Set<string>()

export const isLaunchWithoutSteamWritePending = (appName: string): boolean =>
  pendingWrites.has(appName)

/**
 * Sets Launch without Steam for one game and resolves true once a read shows it. A read that
 * rejects is a miss, and the poll carries on until the deadline.
 */
export const setLaunchWithoutSteam = async (
  appName: string,
  on: boolean
): Promise<boolean> => {
  pendingWrites.add(appName)
  try {
    window.api.setSetting({
      appName,
      key: 'launchWithoutSteam',
      value: on
    })
    const deadline = Date.now() + SETTING_POLL_TIMEOUT_MS
    for (;;) {
      try {
        const settings = await window.api.requestGameSettings(appName)
        if (settings && (settings.launchWithoutSteam === true) === on) {
          return true
        }
      } catch {
        // a failed read is a miss; the loop retries until the deadline
      }
      if (Date.now() >= deadline) return false
      await sleep(SETTING_POLL_INTERVAL_MS)
    }
  } finally {
    pendingWrites.delete(appName)
  }
}

/** The setting port the early-exit handler and the took-over notice's Undo write through. */
export interface LaunchWithoutSteamSetting {
  set(appName: string, on: boolean): Promise<boolean>
}

export const liveLaunchWithoutSteamSetting: LaunchWithoutSteamSetting = {
  set: setLaunchWithoutSteam
}

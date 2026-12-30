import type { IpcRendererEvent } from 'common/types/hostTypes'
import { create } from 'zustand'
import type {
  SteamRequestNoticePayload,
  SteamRequestToastNoticePayload
} from 'common/types/steam'
import {
  DIRECT_EXIT_KINDS,
  useSteamDirectExitDialog
} from './SteamDirectExitDialog'
import {
  liveLaunchWithoutSteamSetting,
  type LaunchWithoutSteamSetting
} from './launchWithoutSteamSetting'

interface SteamRequestNoticeStore {
  latest: SteamRequestToastNoticePayload | null
  set: (payload: SteamRequestToastNoticePayload) => void
}

// quick 261106-pvk: the newest "Steam never started your request" notice.
// Written ONLY from the backend `steamRequestNotice` push; the frontend never
// derives it. Consumed by SteamEngineLaunchNotice's request slot.
export const useSteamRequestNotice = create<SteamRequestNoticeStore>()(
  (set) => ({
    latest: null,
    set: (payload) => set({ latest: payload })
  })
)

// Closed set (T-pvk-01): the renderer maps each kind to a catalogue string.
const REQUEST_KINDS: ReadonlySet<string> = new Set([
  'install-not-started',
  'uninstall-not-started',
  'uninstall-refused-running',
  'uninstall-steam-error',
  'uninstall-check-failed',
  'verify-helper-failed',
  'uninstall-refused-unverified',
  'uninstall-refused-installing',
  // quick 261231-cdj: the bridge bottle holds more than the uninstall box showed.
  'uninstall-refused-bottle-contents',
  'uninstall-failed',
  // quick 261230-l5r: a removal could not delete the bridge bottle it had named.
  'uninstall-bottle-left',
  // quick 261231-cdj: a removal kept the bridge bottle it had named, for what it holds.
  'uninstall-bottle-kept',
  // quick 261231-cdj: the game in a bridge bottle has an unfinished download or update.
  'uninstall-refused-unfinished',
  'adopt-restart-game-running',
  'adopt-restart-busy',
  'adopt-restart-quit-timeout',
  'direct-launch-failed',
  'direct-launch-needs-steam',
  'stop-not-permitted',
  // quick 261227-hqg: a launch through Steam ended with no game.
  'launch-steam-updating',
  'launch-steam-other-account',
  'launch-not-started',
  // debug bridged-launch-steam-signed-out: the persistent "waiting for Steam" notice and its retraction.
  'bridge-wait-steam-not-running',
  'bridge-wait-steam-not-signed-in',
  'bridge-wait-end',
  // 90.5 D-12 case (b): the early-exit dialog's kinds, the offer to play and its retract.
  // Validated here with the rest, then routed to the dialog store below; the toast never holds
  // one (D-08). There is no turn-off dialog kind: Steam's takeover is the took-over notice below.
  'direct-launch-exit-offer-play',
  'direct-launch-exit-retract',
  // 90.5 D-12 case (a): Steam started the game. A toast kind, but the handler also closes the
  // game's dialog and turns the setting off before it publishes (see the route below).
  'direct-launch-exit-steam-took-over'
])

// Standalone so tests can simulate the push without mounting GlobalState.
// T-pvk-01: malformed payloads are dropped; an older/equal seq never replaces
// a newer one. The setting port is injected through this factory, never a listener
// argument: the IPC listener receives the frame's rest arguments, so a push could fill a
// third positional parameter. Tests and the dev preview build their own over a fake.
export const createSteamRequestNoticeHandler =
  (setting: LaunchWithoutSteamSetting) =>
  (_e: IpcRendererEvent, payload: SteamRequestNoticePayload): void => {
    if (!payload || typeof payload !== 'object') return
    if (typeof payload.appId !== 'string') return
    if (!/^[0-9]{1,10}$/.test(payload.appId)) return
    if (!REQUEST_KINDS.has(payload.kind)) return
    // quick 261107-td5: the steam-error notice interpolates the code.
    if (payload.kind === 'uninstall-steam-error') {
      if (!Number.isInteger(payload.code)) return
    }
    // quick 261230-l5r: a bottle notice names a bottle, and only a game's own bridge bottle.
    if (
      payload.kind === 'uninstall-bottle-left' ||
      payload.kind === 'uninstall-bottle-kept'
    ) {
      if (typeof payload.bottle !== 'string') return
      if (!/^GameLibSteamBridge-[0-9]{1,10}$/.test(payload.bottle)) return
    }
    if (typeof payload.seq !== 'number' || !Number.isFinite(payload.seq)) return
    if (typeof payload.title !== 'string') return
    if (DIRECT_EXIT_KINDS.has(payload.kind)) {
      const dialog = useSteamDirectExitDialog.getState()
      if (payload.seq <= dialog.lastSeq) return
      if (payload.kind === 'direct-launch-exit-retract') {
        dialog.retract(payload.appId, payload.seq)
      } else {
        dialog.show(payload)
      }
      return
    }
    const current = useSteamRequestNotice.getState().latest
    if (current && payload.seq <= current.seq) return
    if (payload.kind === 'direct-launch-exit-steam-took-over') {
      // 90.5 D-12 case (a), T-90.5-43: Steam is already running the game, so no question is asked.
      // Close the game's offer dialog (and advance its lastSeq so an older offer cannot reopen),
      // turn Launch without Steam off for THIS game only (the app id passed the 1-10 digit check
      // above: never the global default, never a path), and publish the notice once a read
      // confirms the write. Only the off direction is written here; Undo is the user's click.
      const dialog = useSteamDirectExitDialog.getState()
      if (payload.seq > dialog.lastSeq) {
        dialog.retract(payload.appId, payload.seq)
      }
      const { appId, title, kind, seq } = payload
      const turnOff = setting.set(payload.appId, false)
      void turnOff
        .catch(() => false)
        .then((turnedOff) => {
          const now = useSteamRequestNotice.getState().latest
          // A newer notice may have arrived while the write settled. This one is about a write that
          // stood (the setting changed, and Undo or the by-hand instruction is only here), so it is
          // never dropped as stale: it goes in just above the newer one's seq, which later pushes
          // (a whole seq up) still exceed. 90.5 WR-05.
          const publishSeq = now && now.seq >= seq ? now.seq + 0.5 : seq
          useSteamRequestNotice
            .getState()
            .set({ appId, title, kind, seq: publishSeq, turnedOff })
        })
      return
    }
    // turnedOff is the handler's own member: a pushed value is never stored.
    const { turnedOff: _pushed, ...rest } = payload
    useSteamRequestNotice.getState().set(rest as SteamRequestToastNoticePayload)
  }

// The listener's handler: createSteamRequestNoticeHandler(liveLaunchWithoutSteamSetting).
export const handleSteamRequestNoticeSignal = createSteamRequestNoticeHandler(
  liveLaunchWithoutSteamSetting
)

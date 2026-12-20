import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { getGameInfo } from 'frontend/helpers'
import { useSteamDirectExitDialog } from 'frontend/state/SteamDirectExitDialog'
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader
} from 'frontend/components/UI/Dialog'

// 90.5 D-07: the early-exit dialog. A Mac-native game started without Steam closed right after
// it started (offer-play), or Steam ended up running a game whose Launch without Steam is on
// (offer-setting-off). The Rust side pushes the kind on `steamRequestNotice`; the dialog store
// holds it; nothing is written or launched without a click (T-90.5-29).
//
// "Play with Steam" turns Launch without Steam off for this game, then starts it through the
// normal Steam route with the existing `launch` invoke. It never goes through the game page's
// Play button handler: that treats a click on a playing game as Stop, and the follow keeps the
// card on playing. "Turn off" only writes the setting and closes (D-09): Steam already runs the
// game, so there is nothing to relaunch.

// A5, measured by reading the transport: `setSetting` is a `send` (preload/api/settings.ts ->
// makeListenerCaller -> tauriTransport.send, a fire-and-forget SIDECAR_SEND invoke) while `launch`
// is a separate `invoke`. Two independent Tauri commands carry no ordering guarantee, and Play's
// dispatch reads the stored setting when it runs. So the order is not guaranteed and the write is
// confirmed instead: poll the per-game settings read until Launch without Steam is no longer on.
export const SETTING_POLL_INTERVAL_MS = 100
export const SETTING_POLL_TIMEOUT_MS = 2000

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms))

/** Turns Launch without Steam off for one game; true once a read shows it is not on. */
export const turnOffLaunchWithoutSteam = async (
  appName: string
): Promise<boolean> => {
  window.api.setSetting({
    appName,
    key: 'launchWithoutSteam',
    value: false
  })
  const deadline = Date.now() + SETTING_POLL_TIMEOUT_MS
  for (;;) {
    try {
      const settings = await window.api.requestGameSettings(appName)
      if (settings && settings.launchWithoutSteam !== true) return true
    } catch {
      // a failed read is a miss; the loop retries until the deadline
    }
    if (Date.now() >= deadline) return false
    await sleep(SETTING_POLL_INTERVAL_MS)
  }
}

const SteamDirectExitDialog = () => {
  const { t } = useTranslation('gamelib')
  const { open, close } = useSteamDirectExitDialog()

  const [busy, setBusy] = useState(false)
  const [failed, setFailed] = useState(false)
  const [lookedUpTitle, setLookedUpTitle] = useState<string>()

  const appName = open?.appId
  const payloadTitle = open?.title ?? ''
  const seq = open?.seq

  // A new offer starts clean. The title is looked up only when the push carried none.
  useEffect(() => {
    if (!appName) return
    setBusy(false)
    setFailed(false)
    setLookedUpTitle(undefined)
    if (payloadTitle) return

    let cancelled = false
    void getGameInfo(appName, 'steam').then((info) => {
      if (!cancelled && info) setLookedUpTitle(info.title)
    })
    return () => {
      cancelled = true
    }
  }, [appName, seq, payloadTitle])

  if (!open || !appName) return null

  const game = payloadTitle || lookedUpTitle || appName
  const offerPlay = open.kind === 'direct-launch-exit-offer-play'
  // Literal keys, so the catalogue extractor and the translation gates see every one.
  const copy = offerPlay
    ? {
        title: t('steam.directLaunch.exitDialog.offerPlay.title', { game }),
        body: t('steam.directLaunch.exitDialog.offerPlay.body', { game }),
        confirm: t('steam.directLaunch.exitDialog.offerPlay.confirm'),
        decline: t('steam.directLaunch.exitDialog.offerPlay.decline')
      }
    : {
        title: t('steam.directLaunch.exitDialog.settingOff.title', { game }),
        body: t('steam.directLaunch.exitDialog.settingOff.body', { game }),
        confirm: t('steam.directLaunch.exitDialog.settingOff.confirm'),
        decline: t('steam.directLaunch.exitDialog.settingOff.decline')
      }

  // The dialog may have been retracted or replaced while the write was settling.
  const stillShowing = () => {
    const current = useSteamDirectExitDialog.getState().open
    return current !== null && current.appId === appName
  }

  const handleChoice = async () => {
    setBusy(true)
    setFailed(false)
    let landed = false
    try {
      landed = await turnOffLaunchWithoutSteam(appName)
    } catch {
      landed = false
    }
    setBusy(false)

    if (!landed) {
      setFailed(true)
      return
    }
    if (!stillShowing()) return

    // Closed BEFORE the launch: that call can raise a dialog of its own, and closing after it
    // returned would close that one.
    close()
    if (!offerPlay) return
    try {
      await window.api.launch({ appName, runner: 'steam', args: [] })
    } catch (error) {
      window.api.logError(
        `Steam early-exit dialog: launching ${appName} through Steam failed: ${
          error instanceof Error ? error.message : String(error)
        }`
      )
    }
  }

  return (
    <Dialog onClose={close} showCloseButton className="steamDirectExitDialog">
      <DialogHeader onClose={close}>{copy.title}</DialogHeader>
      <DialogContent>
        <p>{copy.body}</p>
        {failed ? (
          <p className="steamBridgeSetupError" role="alert">
            {t('steam.directLaunch.exitDialog.failed', { game })}
          </p>
        ) : null}
      </DialogContent>
      <DialogFooter>
        <button
          onClick={() => void handleChoice()}
          disabled={busy}
          className="button is-primary"
        >
          {copy.confirm}
        </button>
        <button
          onClick={close}
          disabled={busy}
          className="button is-secondary outline"
        >
          {copy.decline}
        </button>
      </DialogFooter>
    </Dialog>
  )
}

export default SteamDirectExitDialog

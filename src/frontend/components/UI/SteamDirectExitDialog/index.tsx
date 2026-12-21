import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { getGameInfo } from 'frontend/helpers'
import { useSteamDirectExitDialog } from 'frontend/state/SteamDirectExitDialog'
import { setLaunchWithoutSteam } from 'frontend/state/launchWithoutSteamSetting'
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader
} from 'frontend/components/UI/Dialog'

// 90.5 D-12 case (b): the early-exit dialog. A Mac-native game started without Steam quit right
// after it started and nothing came back, so the user is not in the game and can still act. The
// Rust side pushes the offer on `steamRequestNotice` once the grace has passed and brings GameLib
// to the front with it (90.5-17); the dialog store holds it; nothing is written or launched
// without a click (T-90.5-29). When Steam itself takes the launch over there is no dialog at all:
// the renderer turns the setting off and shows a notice with Undo (90.5-18).
//
// "Play with Steam" turns Launch without Steam off for this game through the shared
// write-then-confirm helper (launchWithoutSteamSetting), then starts it through the normal Steam
// route with the existing `launch` invoke. It never goes through the game page's Play button
// handler: that treats a click on a playing game as Stop, and the follow keeps the card on
// playing. "Not now" only closes.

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
  // Literal keys, so the catalogue extractor and the translation gates see every one.
  const copy = {
    title: t('steam.directLaunch.exitDialog.offerPlay.title', { game }),
    body: t('steam.directLaunch.exitDialog.offerPlay.body', { game }),
    confirm: t('steam.directLaunch.exitDialog.offerPlay.confirm'),
    decline: t('steam.directLaunch.exitDialog.offerPlay.decline')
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
      landed = await setLaunchWithoutSteam(appName, false)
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

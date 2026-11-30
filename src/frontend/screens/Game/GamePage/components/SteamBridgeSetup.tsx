import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { cappedSymbolList } from './steamBridgeRouteIssue'
import { getGameInfo } from 'frontend/helpers'
import { useSteamBridgeSetup } from 'frontend/state/SteamBridgeSetup'
import { installSteamGame } from 'frontend/state/InstallGameModal'
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader
} from 'frontend/components/UI/Dialog'
import './SteamBridgeSetup.scss'

// Phase 24 (24-09), R7/D-05: the bridge failure surface. Opened exclusively
// by the global SteamBridgeSetup store (itself only ever opened by the
// backend `steamBridgeSetupRequired` push — see SteamBridgeSetup.ts), this
// is an EXPLICIT error dialog: no silent auto-fallback (a heavy Windows
// Steam client appearing unexplained is confusing, D-05) and no dead-end
// either — "Fall back to bottled Steam" or "Cancel" are the only two ways
// out.
//
// Pitfall 4: the fallback action reuses the EXISTING non-bridge
// install()/launch() entrypoints (window.api.install / window.api.launch —
// the same IPC channels GamePage's own handleInstall/handlePlay funnel
// through) rather than a bespoke fallback path. Because the backend already
// called markBridgeFailedThisSession(appId) before firing this signal
// (24-08, finding #3), isBridgeEligible() is now false for this appId, so
// the SAME entrypoint naturally reaches the proven Phase 17/22 bottled path
// instead of looping back into the failing bridge. D-11: if that bottle was
// never provisioned, the existing bottled-Steam guard chain fires its OWN
// `steamBottleSetupRequired` (SteamBottleSetup.ts/tsx, already mounted in
// App.tsx) and offers on-demand provisioning — no separate provisionBottle
// call is needed here.
const SteamBridgeSetup = () => {
  const { t } = useTranslation('gamepage')
  // D-51-09 (Task 3): the symbols/redownload copy lives in the `gamelib`
  // catalog (steam.bridge.setup.*, 51-04), a separate namespace from this
  // component's existing `gamepage` strings above -- hence the second,
  // differently-named translator rather than reusing `t`.
  const { t: tGamelib } = useTranslation('gamelib')
  const {
    isOpen,
    appName,
    reason,
    fallbackAvailable,
    missingSymbols,
    forceWindowsViaBottle,
    close
  } = useSteamBridgeSetup()

  const [fallingBack, setFallingBack] = useState(false)
  const [fallbackError, setFallbackError] = useState<string>()
  // Debug play-here-other-device: the "Play here" button's pending state and failure line.
  const [playingHere, setPlayingHere] = useState(false)
  const [playHereError, setPlayHereError] = useState<string>()

  // Reset local state whenever a NEW failure surface opens (a different
  // appName may trigger this after a previous one closed).
  useEffect(() => {
    if (!isOpen) return
    setFallingBack(false)
    setFallbackError(undefined)
    setPlayingHere(false)
    setPlayHereError(undefined)
  }, [isOpen, appName])

  if (!isOpen) {
    return null
  }

  const handleCancel = () => {
    close()
  }

  // Debug play-here-other-device: "Play here" disconnects the OTHER device's Steam session (the
  // backend asks the bridge helper, which only kicks when it reads another session playing), then
  // the game is started through the same `launch` channel the fallback below uses -- what pressing
  // Play again would do. A failed disconnect leaves this dialog open with one inline line and
  // launches nothing: starting anyway is the unmediated kick this dialog exists to prevent.
  const handlePlayHere = async () => {
    if (!appName) return

    setPlayingHere(true)
    setPlayHereError(undefined)

    let cleared = false
    try {
      cleared = await window.api.steamPlayHere(appName)
    } catch {
      cleared = false
    } finally {
      setPlayingHere(false)
    }

    if (!cleared) {
      setPlayHereError(
        tGamelib(
          'steam.bridge.setup.playHereFailed',
          'Could not disconnect the other device. Try again, or close the game on that device.'
        )
      )
      return
    }

    // The user may have dismissed the dialog (Escape or the close button) or been shown a
    // different one while the disconnect was running: then there is nothing left to confirm.
    const current = useSteamBridgeSetup.getState()
    if (!current.isOpen || current.appName !== appName) return

    // Closed BEFORE the launch: that call can raise a fresh setup dialog of its own, and closing
    // after it returned would close that one.
    close()
    try {
      await window.api.launch({ appName, runner: 'steam', args: [] })
    } catch (error) {
      window.api.logError(
        `Steam play-here: launch after disconnecting the other device failed for ${appName}: ${
          error instanceof Error ? error.message : String(error)
        }`
      )
    }
  }

  const handleFallback = async () => {
    if (!appName) return

    setFallingBack(true)
    setFallbackError(undefined)

    try {
      const gameInfo = await getGameInfo(appName, 'steam')
      if (!gameInfo) {
        setFallbackError(
          t(
            'bridge.setup.fallbackNotFound',
            'Could not find this game to fall back to bottled Steam.'
          )
        )
        return
      }

      if (!gameInfo.is_installed) {
        // 34.13-08 (D-17 marshalling, site 9 — the fourth hardcoded Steam
        // install-args literal found while planning this rewrite): routes
        // through the same single marshalling point every other Steam
        // install caller now uses, so a future D-17 override can never be
        // bypassed here. Deliberately `installSteamGame`, NOT
        // `startSteamQuickInstall` — this is a post-failure retry inside a
        // setup surface, and degrading it into an options dialog on a D-24
        // check would be new behavior this phase has no decision for.
        //
        // 34.13 review C-01: the original commit claimed this was
        // "byte-identical to the literal it replaces". The FIELDS were; the
        // RETURN CONTRACT was not. `installSteamGame` used to swallow the
        // install promise with a bare `void` and return `undefined`, so this
        // `await` was an ESLint `await-thenable` HARD ERROR, the enclosing
        // `try/catch` could no longer observe a failed fallback, and
        // `bridge.setup.fallbackError` below became dead copy on this branch
        // — on the one surface whose entire job is recovering from a failure.
        // `installSteamGame` now returns the real dispatch promise, so this
        // `await` means what it reads as.
        // quick 261107-lum: replay a forced-Windows request so the fallback
        // never installs the Mac build.
        await installSteamGame(appName, gameInfo, '', forceWindowsViaBottle)
      } else {
        // Same IPC channel the existing launch flow ultimately calls
        // (frontend/helpers/library.ts's checkLaunchOptionsAndLaunch) — the
        // existing non-bridge launch() branch.
        await window.api.launch({ appName, runner: 'steam', args: [] })
      }

      close()
    } catch (error) {
      setFallbackError(
        t('bridge.setup.fallbackError', {
          defaultValue: 'Falling back to bottled Steam failed: {{error}}',
          error: error instanceof Error ? error.message : String(error)
        })
      )
    } finally {
      setFallingBack(false)
    }
  }

  return (
    <Dialog
      onClose={handleCancel}
      showCloseButton
      className="steamBridgeSetupDialog"
    >
      <DialogHeader onClose={handleCancel}>
        {reason === 'other-session-playing'
          ? tGamelib(
              'steam.bridge.setup.otherSessionPlayingTitle',
              'Playing on another device'
            )
          : t('bridge.setup.title', 'Steam bridge unavailable')}
      </DialogHeader>
      <DialogContent>
        {reason === 'other-session-playing' ? (
          // Debug bridged-launch-kicks-other-session: about the account, not the bridge. Nothing
          // was started, so nothing was signed out; Mac Steam's own launch would ask the same.
          // Debug play-here-other-device: "Play here" below answers it the way Mac Steam's prompt
          // does. Measured: the OTHER device is disconnected from Steam and its game is NOT closed,
          // so the copy says that and never claims the game stops.
          <p>
            {tGamelib(
              'steam.bridge.setup.otherSessionPlaying',
              'This Steam account is playing a game on another device. Play here disconnects that device from Steam; its game may keep running offline.'
            )}
          </p>
        ) : reason === 'steam-not-running' ||
          reason === 'steam-not-signed-in' ? (
          // quick 261027-aue: a Steam-state failure, not a bridge failure --
          // the generic message below recommends bottled Steam, which is wrong.
          <p>
            {reason === 'steam-not-running'
              ? tGamelib(
                  'steam.bridge.setup.steamNotRunning',
                  'Steam did not start. GameLib tried to open it and waited a minute. Open Steam, sign in, then press Play again.'
                )
              : tGamelib(
                  'steam.bridge.setup.steamNotSignedIn',
                  'Steam is open but not signed in. GameLib waited a minute for it to finish signing in. Sign in to Steam, then press Play again.'
                )}
          </p>
        ) : (
          <p>
            {t(
              'bridge.setup.message',
              'GameLib could not use the native Steam bridge for this game. You can fall back to the proven bottled-Steam path (a full Windows Steam client running in a dedicated CrossOver/Wine bottle) instead.'
            )}
          </p>
        )}
        {reason === 'not-inited' ? (
          <p className="steamBridgeSetupReason">
            {tGamelib(
              'steam.bridge.setup.notInited',
              'Steam is running but refused to start a session for this game. Check that Steam is signed in to the account that owns it.'
            )}
          </p>
        ) : null}
        {reason === 'steam-client-updated' ? (
          <p className="steamBridgeSetupReason">
            {tGamelib(
              'steam.bridge.setup.steamClientUpdated',
              "Steam updated in a way this version of GameLib's Steam bridge cannot use yet. Update GameLib, or launch the game from Steam for now."
            )}
          </p>
        ) : null}
        {reason && reason !== 'other-session-playing' ? (
          <p className="steamBridgeSetupReason">
            {t('bridge.setup.reason', {
              defaultValue: 'Reason: {{reason}}',
              reason
            })}
          </p>
        ) : null}
        {missingSymbols.length > 0 ? (
          <p className="steamBridgeSetupReason">
            {tGamelib('steam.bridge.setup.missingSymbols', {
              defaultValue: 'The bridge does not cover: {{symbols}}',
              symbols: cappedSymbolList(missingSymbols, (count) =>
                tGamelib('steam.bridge.route.moreSymbols', { count })
              )
            })}
          </p>
        ) : null}
        {reason === 'drm-wrapped' ? (
          // quick 261024-br4: a detected (or bundled) Steam CEG title.
          <p className="steamBridgeSetupReason">
            {tGamelib(
              'steam.bridge.setup.drmCeg',
              'This game uses Steam CEG copy protection, which only the Windows Steam client can satisfy. The native Steam bridge cannot run it.'
            )}
          </p>
        ) : null}
        {reason === 'scan-miss' ||
        reason === 'win64-no-shim' ||
        reason === 'drm-wrapped' ? (
          <p className="steamBridgeSetupReason">
            {tGamelib(
              'steam.bridge.setup.redownloadNote',
              'Falling back downloads the game again into the bottled Windows Steam client.'
            )}
          </p>
        ) : null}
        {fallbackError ? (
          <p className="steamBridgeSetupError">{fallbackError}</p>
        ) : null}
        {playHereError ? (
          <p className="steamBridgeSetupError" role="alert">
            {playHereError}
          </p>
        ) : null}
      </DialogContent>
      <DialogFooter>
        {fallbackAvailable ? (
          /* 34.13 review C-23: `void` on the JSX attribute so no promise
             floats off an event handler — the same rule C-02's fix wrote into
             SteamBottleSetup.tsx one file over. `handleFallback` is safe today
             only incidentally (its body is entirely inside try/catch/finally
             and its only pre-`try` statements are setState calls); one future
             `await` moved above the `try` would reintroduce a floating
             rejection on a failure-RECOVERY surface. */
          <button
            onClick={() => void handleFallback()}
            disabled={fallingBack}
            className="button is-primary"
          >
            {fallingBack
              ? t('bridge.setup.fallingBack', 'Falling back...')
              : t('bridge.setup.fallback', 'Fall back to bottled Steam')}
          </button>
        ) : null}
        {reason === 'other-session-playing' ? (
          <button
            onClick={() => void handlePlayHere()}
            disabled={playingHere}
            className="button is-primary"
          >
            {playingHere
              ? tGamelib(
                  'steam.bridge.setup.playHerePending',
                  'Disconnecting...'
                )
              : tGamelib('steam.bridge.setup.playHere', 'Play here')}
          </button>
        ) : null}
        <button
          onClick={handleCancel}
          disabled={fallingBack || playingHere}
          className="button is-secondary outline"
        >
          {t('bridge.setup.cancel', 'Cancel')}
        </button>
      </DialogFooter>
    </Dialog>
  )
}

export default SteamBridgeSetup

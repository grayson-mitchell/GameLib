import useUiState from 'frontend/state/uiState'
import { useState } from 'react'
import type { KeyboardEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { useNavigate } from 'react-router-dom'
import './index.css'

interface RunnerProps {
  loginUrl: string
  class: string
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  icon: any
  isLoggedIn: boolean
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  logoutAction: () => any
  buttonText: string
  disabled: boolean
  // When provided, the sign-in tile invokes this action instead of navigating to `loginUrl`.
  // Every store passes it today to open its in-app login overlay. Optional, so a runner that
  // omits it navigates to `loginUrl`.
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  primaryLoginAction?: () => any
  // Quick task 261003-u48 (D-3/D-4): a sign-in for THIS tile is currently in
  // flight. Derived by the host PER TILE from its own overlay identity
  // (`openOverlay === '<this tile's overlay id>'`) -- never from the host's
  // screen-wide `loginInFlight` flag, which would spin every tile at once.
  // Drives the spinner and, since quick task 261008-fjj, `aria-busy` on the
  // tile root. It gates no behavior, guards nothing, and must not be
  // consulted in handleLogin().
  busy?: boolean
  // Quick task 261229-c3e: an expired account reads as signed out, so it also
  // gets the Logout control, which is what clears its saved web session.
  expiredLogout?: boolean
}

// Quick task 261008-fjj: the tiles used to be bare `<div onClick>`s -- no role,
// no tabIndex -- so a keyboard-only user could not reach them and assistive
// technology saw no control at all (todo 2026-10-03, found by 261003-u48).
// They stay divs (the CSS cascade and two source gates key on `.runnerLogin`
// being a div) but now carry button semantics. `tabIndex` drops to -1 while
// disabled so a tile that cannot act is not a tab stop either; the handler's
// own `props.disabled` early-return is still the guard that matters and runs
// first regardless. Enter and Space both activate, like a native button;
// Space is prevented so it cannot also scroll the page.
//
// Honest limit, so nobody re-opens the todo expecting more: `busy` is only
// ever true while the host's `loginInFlight` is true, which is exactly when
// `.loginContentWrapper` carries `inert` -- on WebKit >= Safari 15.5 that
// removes this whole subtree from the accessibility tree, so `aria-busy` here
// is correct but masked for as long as it is set. It is exposed on the
// macOS 12.0-12.3 slice that lacks `inert` (F-36-02) and the day the wrapper's
// `inert` is lifted; the AT-perceivable "a sign-in is in progress" state on a
// current macOS is the overlay OUTSIDE the inert wrapper, not this tile.
function tileA11yProps(disabled: boolean, onActivate: () => void) {
  return {
    role: 'button' as const,
    tabIndex: disabled ? -1 : 0,
    'aria-disabled': disabled ? ('true' as const) : undefined,
    onKeyDown: (event: KeyboardEvent<HTMLDivElement>) => {
      if (event.key !== 'Enter' && event.key !== ' ') {
        return
      }
      event.preventDefault()
      onActivate()
    }
  }
}

export default function Runner(props: RunnerProps) {
  const { t } = useTranslation()
  const { t: tGamelib } = useTranslation('gamelib')
  const navigate = useNavigate()
  const showDialogModal = useUiState((s) => s.showDialogModal)
  const [isLoggingOut, setIsLoggingOut] = useState(false)

  async function handleLogout() {
    setIsLoggingOut(true)
    try {
      await props.logoutAction()
    } catch (error) {
      // G-30-01, now covering TWO responsibilities (Phase 35 gap closure,
      // plan 35-22, CR-04 renderer half): (1) a logout action must never
      // latch the button in "Logging out..." forever -- the `finally` below
      // still guarantees that on every path, including this catch and a
      // throwing showDialogModal call; (2) a failed logout is a SECURITY
      // outcome (the session may not have actually cleared), and renderer
      // console logging never reaches `gamelib.log` under Tauri, so it was
      // an invisible failure. Route it through the
      // sidecar logger (recoverable by a support request) and surface it to
      // the user via a dialog -- the error text itself stays out of the
      // dialog body since it may carry an internal path or domain list; only
      // the log line gets that detail.
      window.api.logError(
        `[GameLib] logoutAction failed for ${props.class}: ${String(error)}`
      )
      showDialogModal({
        showDialog: true,
        type: 'ERROR',
        title: tGamelib(
          'gamelib:login.logoutFailedTitle',
          'Sign-out incomplete'
        ),
        message: tGamelib(
          'gamelib:login.logoutFailedMessage',
          "Your account was signed out on this device, but the browser session could not be fully cleared. On a shared computer, sign out again or clear your browser data for this site to make sure your session doesn't stay accessible."
        )
      })
    } finally {
      // FIXME: only delete local storage relate to one store, or only delete if logged out from both
      //window.localStorage.clear()
      setIsLoggingOut(false)
    }
  }

  function handleLogin() {
    if (props.disabled) {
      return
    }

    if (props.primaryLoginAction) {
      // The primary tile runs a custom action instead of navigating to the embedded route
      // (Steam and Humble route it to their in-app login overlays).
      props.primaryLoginAction()
      return
    }

    navigate(props.loginUrl)
  }

  const showExpiredLogout = !props.isLoggedIn && props.expiredLogout

  const logoutControl = isLoggingOut ? (
    <div className="runnerLogin logged">
      {t('userselector.logging_out', 'Logging out')}...
    </div>
  ) : (
    <div
      className="runnerLogin logged"
      onClick={() => {
        handleLogout()
      }}
      {...tileA11yProps(props.disabled, () => {
        handleLogout()
      })}
    >
      {t('userselector.logout', 'Logout')}
    </div>
  )

  return (
    <div
      className={`runnerWrapper ${props.class} ${
        props.disabled ? 'disabled' : ''
      }`}
    >
      <div className={`runnerIcon ${props.class}`}>{props.icon()}</div>
      {/* Quick task 260815-kt0: per-store identity was structurally inconsistent across
          runners (Humble exposed no username at all, Amazon fell back to a literal
          "Unknown", Steam could be undefined) and this screen never needed the
          identity value in the first place -- only connection state. Every logged-in
          tile now shows a single uniform indicator instead. */}
      {props.isLoggedIn && (
        <div className="userData">
          <span className="runnerConnected">
            {tGamelib('gamelib:login.connected', 'Connected')}
          </span>
        </div>
      )}
      <div
        className={`runnerButtons${
          showExpiredLogout ? ' withExpiredLogout' : ''
        }`}
      >
        {!props.isLoggedIn && (
          <div
            className={`runnerLogin${props.busy ? ' busy' : ''}`}
            onClick={() => handleLogin()}
            aria-busy={props.busy ? 'true' : undefined}
            {...tileA11yProps(props.disabled, handleLogin)}
          >
            {props.buttonText}
            {props.busy && (
              <div className="runnerBusySpinner" aria-hidden="true" />
            )}
          </div>
        )}
        {(props.isLoggedIn || props.expiredLogout) && logoutControl}
      </div>
    </div>
  )
}

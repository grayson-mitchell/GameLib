import { useCallback, useEffect, useRef } from 'react'

import { Dialog, DialogHeader } from 'frontend/components/UI/Dialog'
import { useSuppressStoreEmbed } from 'frontend/components/UI/NavShell/StoreEmbedSuppressionContext'
import useAuthState from 'frontend/state/authState'
import { getStoreDisplayName } from 'frontend/helpers/storeDisplayName'
import TauriLoginPanel from '../../../WebView/components/TauriLoginPanel'
import {
  useTauriOAuthLogin,
  type OAuthLoginCompletionPayload,
  type TauriOAuthLoginState
} from '../../../WebView/useTauriOAuthLogin'
import type { OAuthRunner } from 'common/types/oauthLogin'
import './index.scss'

export type OAuthOverlayRunner = OAuthRunner

interface Props {
  runner: OAuthOverlayRunner
  dismiss: () => void
  // Quick task 261008-aoe: re-opens this overlay from the host (see D-5).
  onRetry: () => void
}

// D-3 (operator-decided, 2026-10-03; AMENDS quick task 261003-s04's own D-3
// below rather than predating it): the discriminator for whether this
// overlay renders a Dialog is now NARROWER than "is a native sign-in window
// on screen?" -- it is "is a native sign-in window on screen, OR is the
// wait long enough that a 500ms-transition Dialog is worth the screen space
// it takes?". The post-window token-exchange phase (`finalizing`) moved out
// of the Dialog set because of DURATION, not because a window is up: the
// operator measured it at ~1-2s for GOG and ~4-5s for Amazon on this
// machine on 2026-10-03, against a `Dialog` whose own `transitionDuration`
// is 500ms -- so for that phase the modal spent most of its mounted life
// sliding in and back out, not holding still with content visible. The
// superseded "5-27s" figure the original D-3 cited for this phase appears
// exactly once in the whole repo, is attributed to quick task 260803-eee,
// and names no runner; it does not describe GOG or Amazon specifically, and
// the operator's own fresh measurement supersedes it here. The feedback for
// this now-silenced wait does not disappear -- it moves to a spinner on the
// clicked tile on the Accounts screen (`Runner/index.tsx`, quick task
// 261003-u48), driven per tile off `openOverlay` so only the tile actually
// signing in spins.
//
// AMENDED by quick task 261223-ne2 (operator report, 2026-12-23): `preparing`
// left the Dialog set too, for the same reason as `finalizing`. The ~12.8s
// cited below was the old one-file nile build; the wait is now about 1s, so
// the Dialog only flashed up before the native window. The tile's spinner
// covers it. The next paragraph is kept as history.
//
// `preparing` is DELIBERATELY left alone and stays in the Dialog set: it IS
// measured, at ~12.8s, and is Amazon-only (the nile-auth subprocess spawn,
// quick task 260806-teb) -- long enough, unlike `finalizing`, that the
// modal's content is genuinely visible rather than mostly transitioning.
//
// The `/loginweb/<runner>` route is untouched by this amendment: it still mounts
// `TauriLoginPanel` directly (not through this overlay) and still renders
// that component's `finalizing` branch in full, so no copy and no
// catalogue key died -- this task only stopped THIS overlay from wrapping
// that branch in a Dialog.
//
// Original D-3 (2026-10-03, quick task 261003-s04, now AMENDED above): the
// discriminator was "is a native sign-in window on screen?", NOT "is the
// phase terminal?". A Dialog rendered for the two windowless waits --
// Amazon-only `preparing` and every runner's `finalizing` -- plus the three
// failure phases (`blocked`, `error`, `timeout`), which also have no window
// up. `idle` and the phase where a native window IS on screen rendered
// nothing: an in-app panel behind that window is noise (it mounts
// underneath it, and flashes back on screen for Dialog's own 500ms Slide
// exit on teardown) -- exactly the regression commit `bede817fd` removed
// for Humble. That plan's FIRST draft used "terminal vs non-terminal" as
// the discriminator and put the two windowless waits in the silent set even
// though neither had a window to defer to -- that was wrong, and the
// operator's correction is why this is (and remains) a positive membership
// test listing the Dialog phases, rather than a chain of negations: a phase
// added to the hook's union later fails CLOSED (renders nothing) instead of
// silently falling into the Dialog branch.
const DIALOG_PHASES: ReadonlySet<TauriOAuthLoginState['phase']> = new Set([
  'blocked',
  'error',
  'timeout'
])

/**
 * The Login screen's shared overlay for the three OAuth-capture runners --
 * GOG, Epic (legendary) and Amazon (nile) -- mirroring `HumbleLogin`'s shape
 * as closely as D-1/D-2 allow (quick task 261003-s04).
 *
 * D-1: one component, parameterised by `runner`, not a `renderState`
 * render-prop split like `HumbleLogin`/`HumbleLoginSurface`. That split
 * exists there because `HumbleLoginSurface` lives in `WebView/` and is ALSO
 * used by the `/loginweb/humble` route, so hoisting its conditional into the
 * host would remount the surface (and restart the watch) on every phase
 * change. No such constraint exists here: this component owns
 * `useTauriOAuthLogin` and the phase conditional in the SAME component, so
 * React keeps the hook's state across every render regardless of what this
 * component returns.
 *
 * D-2: `useTauriOAuthLogin`'s effect dependency array is
 * `[runner, onLoginSuccess, onCancelled]`. `Login/index.tsx`'s
 * `dismissLoginOverlay` is a plain function declaration with a fresh
 * identity on every render of that component (which DOES re-render while an
 * overlay is open), so passing it straight into the hook would re-run the
 * capture effect mid-login -- opening a SECOND native sign-in window and
 * discarding a single-use OAuth code. The two callbacks below are therefore
 * built with EMPTY-dependency `useCallback`s that read `dismiss` (and
 * `completeOAuthLogin`) from refs kept current by an effect, rather than
 * closing over the props directly. This is the whole point, not a style
 * choice -- a future "cleanup" that inlines either handler reintroduces the
 * defect.
 *
 * D-5 (superseded by quick task 261008-aoe): Retry is still `TauriLoginPanel`'s
 * one button and this component adds no second retry affordance, but the host
 * now supplies its action instead of the panel's full-app
 * `window.location.reload()`. `onRetry` re-opens THIS overlay through
 * `Login/index.tsx`'s `openLoginOverlay`, which bumps `overlayMountKey` and
 * remounts this component; `useTauriOAuthLogin`'s mount effect then runs a
 * fresh capture. The remount IS the re-trigger, so there is no explicit
 * restart call. `onRetry` is a click handler only: it is deliberately not
 * wrapped in `useCallback`, not routed through a ref, and never enters the
 * hook's dependency array (D-2).
 *
 * D-3 (phase split, amended 2026-10-03 by quick task 261003-u48 -- see the
 * block comment directly above `DIALOG_PHASES` for the full reasoning): a
 * Dialog mounts only for the three failure phases (`blocked`, `error`,
 * `timeout`). The two windowless waits, before the native window opens and
 * during the token exchange after it, are both short now (quick task
 * 261223-ne2); their feedback lives on the clicked Accounts-screen tile
 * instead (`Runner/index.tsx`).
 */
export default function OAuthLogin({ runner, dismiss, onRetry }: Props) {
  const completeOAuthLogin = useAuthState((s) => s.completeOAuthLogin)

  // Acquired directly, mirroring HumbleLogin: the Dialog below (which would
  // otherwise acquire suppression by mounting) is absent for most of this
  // overlay's life, so this call is what keeps the suppression window as
  // wide as the overlay's whole mounted lifetime.
  useSuppressStoreEmbed()

  const dismissRef = useRef(dismiss)
  const completeOAuthLoginRef = useRef(completeOAuthLogin)
  useEffect(() => {
    dismissRef.current = dismiss
    completeOAuthLoginRef.current = completeOAuthLogin
  }, [dismiss, completeOAuthLogin])

  const onLoginSuccess = useCallback((payload: OAuthLoginCompletionPayload) => {
    completeOAuthLoginRef.current(payload)
    dismissRef.current()
  }, [])

  const onCancelled = useCallback(() => {
    dismissRef.current()
  }, [])

  const state = useTauriOAuthLogin(runner, onLoginSuccess, onCancelled)

  if (!DIALOG_PHASES.has(state.phase)) {
    return null
  }

  return (
    <Dialog
      showCloseButton={true}
      onClose={dismiss}
      className="oauthLoginDialog"
    >
      <DialogHeader onClose={dismiss}>
        {getStoreDisplayName(runner, runner)}
      </DialogHeader>
      <div className="oauthLoginBody">
        <TauriLoginPanel runner={runner} state={state} onRetry={onRetry} />
      </div>
    </Dialog>
  )
}

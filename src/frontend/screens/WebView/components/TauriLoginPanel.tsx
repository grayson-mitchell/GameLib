import { useTranslation } from 'react-i18next'

import type { TauriOAuthLoginState } from '../useTauriOAuthLogin'
import { getStoreDisplayName } from 'frontend/helpers/storeDisplayName'
import type { Runner } from 'common/types'
import { isStore } from 'common/storeCapabilities'

interface Props {
  runner?: string
  // Wired by plan 34.4.1-09: the per-runner capture state useTauriOAuthLogin() produces.
  // `undefined` (the default -- also what every plan-05 test still passes) renders the ORIGINAL
  // static declared-blocked copy below, unchanged, so no pre-existing test regresses. A defined
  // `state` layers the real capture phases on top of the SAME render tree, exactly as plan 05
  // reserved this prop to allow.
  state?: TauriOAuthLoginState
  // Quick task 261008-aoe: a host-supplied Retry action. The Login screen's OAuth and Humble
  // overlays pass one that remounts just their own overlay (via `overlayMountKey`), so a retry
  // no longer costs a full app reload. When absent the panel reloads the page, which is what the
  // `/loginweb/<runner>` routes need because they have no overlay to remount.
  onRetry?: () => void
}

// D-04/REQ-34.4.1-08: the backend sign-in channel each OAuth runner's login route is waiting on.
// Nothing about these names is Humble-specific -- the Rust arms this panel's sibling seam drives
// (`humble_login_open` et al., `src-tauri/src/main.rs`) never reference Humble by name either,
// so the SAME mechanism serves all four runners. Plan 34.4.1-09 wires the real per-runner
// capture (`useTauriOAuthLogin.ts`) in front of this panel; this map only names the gap for
// whichever phase still needs to.
const OAUTH_CHANNEL_BY_RUNNER: Record<string, string> = {
  legendary: 'login',
  gog: 'authGOG',
  nile: 'authAmazon'
}

/**
 * WR-02 (34.4-REVIEW.md), fixed by quick task 260823-qsm: this panel used to capitalize the raw
 * runner id, so it showed users internal codenames -- "Legendary" for Epic Games, "Gog" for GOG,
 * "Nile" for Amazon Games -- in a user-facing surface reachable from every OAuth login route.
 *
 * `humble` keeps its explicit 'Humble Bundle' label: `getStoreDisplayName` has no humble case
 * (Humble is not a Runner -- v1.2 locked decision, no library), and this component's own
 * in-progress copy below says "Humble Bundle", so the shared error/timeout branches must agree.
 *
 * Any runner the mapping does not know keeps the OLD capitalize-the-id behavior via the `other`
 * fallback, so this fix changes exactly the four labels it means to and nothing else.
 */
const displayNameFor = (runner?: string): string | undefined => {
  if (!runner) return undefined
  if (isStore(runner, 'humble')) return 'Humble Bundle'
  return getStoreDisplayName(
    runner as Runner,
    runner.charAt(0).toUpperCase() + runner.slice(1)
  )
}

/**
 * D-06/D-04 (REQ-34.4.1-07/REQ-34.4.1-08): the honest embedded-login surface for the Tauri
 * build's login routes.
 *
 * Two top-level surfaces, chosen by `runner`:
 *
 *  - `runner === 'humble'`: an IN-PROGRESS surface for as long as the watch is still running --
 *    a native sign-in window is open; this page updates itself automatically once that watch
 *    resolves. F-34.4.2-19 fix: this is no longer unconditional. `WebView/index.tsx`'s
 *    `runHumbleLoginWatch()` now surfaces `result.status === 'error'`/`'waiting'` (the watch
 *    settling without a completed login -- e.g. the login window became unreachable, or the
 *    WR-03 ten-minute deadline elapsed) as `{ phase: 'error' }`/`{ phase: 'timeout' }`, exactly
 *    the shape the OAuth runners below already produce -- so those two phases fall through to
 *    the SAME generic error/timeout branches, complete with a Retry button, instead of leaving
 *    the static "a sign-in window has opened" copy lying on screen indefinitely after the watch
 *    has already given up. `{ phase: 'refused' }` (Humble answered the sign-in page with a 403)
 *    has its own heading and body, with the same Retry button.
 *
 *  - any other runner (`legendary`/`gog`/`nile`), or no runner at all: the OAuth surface,
 *    now driven by `state` (plan 34.4.1-09):
 *      - `state` undefined/absent, or `{ phase: 'idle' }`: the ORIGINAL plan-05 declared-blocked
 *        copy (byte-identical wording) -- the safe default for a build where the capture hook
 *        was never wired in front of this component at all.
 *      - `{ phase: 'awaiting' }`: a real sign-in window is open and being watched.
 *      - `{ phase: 'blocked', runner, channel }`: a REAL capture just succeeded and the backend
 *        channel rejected it as unported -- REWORDED from plan 05's default so it never implies
 *        nothing was attempted (see the module doc comment in `useTauriOAuthLogin.ts`).
 *      - `{ phase: 'cancelled' | 'timeout' | 'error' }`: their own honest one-liners, each with a
 *        Retry button. Retry calls the host-supplied `onRetry()` (zero arguments) when there is
 *        one -- the Login screen's overlays remount themselves -- and otherwise falls back to
 *        `window.location.reload()`, which the `/loginweb/<runner>` routes rely on. No new hook, so this
 *        component stays invocable as a plain function per this project's hookless/DOM-less test
 *        convention (quick task 261008-aoe).
 *
 * No hooks besides `useTranslation` -- mirrors the `CrossoverBadge.tsx` / `WebviewUnavailablePanel.tsx`
 * extraction pattern so this component can still be invoked directly as a plain function in its
 * own test (no jsdom / react-test-renderer installed).
 *
 * Never calls `navigator.clipboard` -- see `navigator-clipboard-noops-under-tauri`.
 */
const TauriLoginPanel = ({ runner, state, onRetry }: Props) => {
  const { t } = useTranslation()
  const { t: tGamelib } = useTranslation('gamelib')

  // Hoisted above the humble branch (F-34.4.2-19 fix) so 'error'/'timeout' can be checked
  // BEFORE deciding whether humble takes its own static in-progress branch below -- those two
  // phases must fall through to the shared branches further down instead.
  const phase = state?.phase
  const channel = runner ? OAUTH_CHANNEL_BY_RUNNER[runner] : undefined
  // 'Humble Bundle' (not the generic capitalized-runner-id 'Humble') matches this component's
  // own original humble in-progress copy below -- only used once humble reaches the shared
  // error/timeout branches, which name the runner via this same variable.
  const runnerLabel = displayNameFor(runner)
  const channelLabel = channel
    ? `\`${channel}\``
    : tGamelib('webview.login.oauth.genericChannel', 'the sign-in channel')

  if (
    isStore(runner, 'humble') &&
    phase !== 'error' &&
    phase !== 'timeout' &&
    phase !== 'refused'
  ) {
    const heading = tGamelib(
      'webview.login.humble.heading',
      'Signing in to Humble Bundle'
    )
    const body = tGamelib(
      'webview.login.humble.body',
      'A sign-in window has opened. Complete sign-in there — this ' +
        'page updates automatically once it succeeds.'
    )

    return (
      <div className="WebView__unavailablePanel">
        <h2 className="WebView__unavailablePanel-heading">{heading}</h2>
        <p className="WebView__unavailablePanel-body">{body}</p>
      </div>
    )
  }

  const retryButton = (
    <button
      type="button"
      className="WebView__unavailablePanel-retry"
      onClick={() => {
        // Called with NO arguments on purpose: `onClick={onRetry}` would forward React's
        // SyntheticEvent into host code (T-AOE-03). This is the file's single reload site.
        if (onRetry) {
          onRetry()
        } else {
          window.location.reload()
        }
      }}
    >
      {tGamelib('webview.login.oauth.retry', 'Retry')}
    </button>
  )

  if (phase === 'refused') {
    const heading = tGamelib(
      'webview.login.humble.refused.heading',
      'Humble Bundle refused the sign-in page'
    )
    const body = tGamelib(
      'webview.login.humble.refused.body',
      "Humble Bundle's website answered with an error (403) instead of its sign-in page. Wait a while, then try again. If your Humble account shows as expired, Logout on its tile also clears the saved web session."
    )
    return (
      <div className="WebView__unavailablePanel">
        <h2 className="WebView__unavailablePanel-heading">{heading}</h2>
        <p className="WebView__unavailablePanel-body">{body}</p>
        {retryButton}
      </div>
    )
  }

  if (state && phase === 'preparing') {
    // Quick task 260806-teb: covers the wait BEFORE a sign-in window exists at all -- currently
    // only reachable for `runner === 'nile'`, whose login URL costs a real ~12.8s `nile auth`
    // subprocess spawn (pyinstaller-onefile-spawn-tax) to resolve. Placed before `awaiting`
    // because `awaiting`'s copy ("A sign-in window has opened...") would otherwise lie for the
    // whole of this wait. Prefer the runner carried on the state itself over the separately-
    // passed `runner` prop, mirroring the `finalizing`/`blocked` branches above.
    const preparingRunnerLabel = displayNameFor(state.runner) ?? runnerLabel
    const heading = preparingRunnerLabel
      ? tGamelib(
          'webview.login.oauth.preparing.heading',
          'Preparing {{runner}} sign-in…',
          {
            runner: preparingRunnerLabel
          }
        )
      : tGamelib(
          'webview.login.oauth.preparing.headingGeneric',
          'Preparing sign-in…'
        )
    const body = tGamelib(
      'webview.login.oauth.preparing.body',
      "The store's sign-in window is being prepared and will open shortly."
    )
    window.api.logInfo(
      `[TauriLoginPanel] runner=${state.runner} phase=preparing`
    )
    return (
      <div className="WebView__unavailablePanel">
        <div
          className="WebView__unavailablePanel-spinner"
          role="progressbar"
          aria-hidden="true"
        />
        <h2 className="WebView__unavailablePanel-heading">{heading}</h2>
        <p className="WebView__unavailablePanel-body">{body}</p>
      </div>
    )
  }

  if (phase === 'awaiting') {
    const heading = runnerLabel
      ? tGamelib(
          'webview.login.oauth.awaiting.heading',
          'Signing in to {{runner}}',
          {
            runner: runnerLabel
          }
        )
      : tGamelib('webview.login.oauth.awaiting.headingGeneric', 'Signing in')
    const body = tGamelib(
      'webview.login.oauth.awaiting.body',
      'A sign-in window has opened. Complete sign-in there.'
    )
    return (
      <div className="WebView__unavailablePanel">
        <h2 className="WebView__unavailablePanel-heading">{heading}</h2>
        <p className="WebView__unavailablePanel-body">{body}</p>
      </div>
    )
  }

  if (state && phase === 'finalizing') {
    // Quick task 260803-eee: the popup just closed and the token exchange is in flight (roughly
    // 5-27 s). Prefer the runner carried on the state itself (set alongside `phase`) over the
    // separately-passed `runner` prop, mirroring the `blocked` branch below -- the state is the
    // single source of truth for which runner this transient phase belongs to.
    const finalizingRunnerLabel = displayNameFor(state.runner) ?? runnerLabel
    const heading = finalizingRunnerLabel
      ? tGamelib(
          'webview.login.oauth.finalizing.heading',
          'Finalizing sign-in with {{runner}}…',
          { runner: finalizingRunnerLabel }
        )
      : tGamelib(
          'webview.login.oauth.finalizing.headingGeneric',
          'Finalizing sign-in…'
        )
    const body = tGamelib(
      'webview.login.oauth.finalizing.body',
      'Sign-in captured. Completing the exchange with the store — this can take a few seconds.'
    )
    window.api.logInfo(
      `[TauriLoginPanel] runner=${state.runner} phase=finalizing`
    )
    return (
      <div className="WebView__unavailablePanel">
        <div
          className="WebView__unavailablePanel-spinner"
          role="progressbar"
          aria-hidden="true"
        />
        <h2 className="WebView__unavailablePanel-heading">{heading}</h2>
        <p className="WebView__unavailablePanel-body">{body}</p>
      </div>
    )
  }

  if (phase === 'cancelled') {
    const heading = runnerLabel
      ? tGamelib(
          'webview.login.oauth.cancelled.heading',
          'Signing in to {{runner}} was cancelled',
          { runner: runnerLabel }
        )
      : tGamelib(
          'webview.login.oauth.cancelled.headingGeneric',
          'Sign-in was cancelled'
        )
    const body = tGamelib(
      'webview.login.oauth.cancelled.body',
      'The sign-in window was closed before completing. You can try again.'
    )
    window.api.logInfo(
      `[TauriLoginPanel] runner=${runner ?? 'unknown'} phase=cancelled`
    )
    return (
      <div className="WebView__unavailablePanel">
        <h2 className="WebView__unavailablePanel-heading">{heading}</h2>
        <p className="WebView__unavailablePanel-body">{body}</p>
        {retryButton}
      </div>
    )
  }

  if (phase === 'timeout') {
    const heading = runnerLabel
      ? tGamelib(
          'webview.login.oauth.timeout.heading',
          'Signing in to {{runner}} timed out',
          { runner: runnerLabel }
        )
      : tGamelib(
          'webview.login.oauth.timeout.headingGeneric',
          'Sign-in timed out'
        )
    const body = tGamelib(
      'webview.login.oauth.timeout.body',
      'The sign-in window took too long to complete. You can try again.'
    )
    window.api.logInfo(
      `[TauriLoginPanel] runner=${runner ?? 'unknown'} phase=timeout`
    )
    return (
      <div className="WebView__unavailablePanel">
        <h2 className="WebView__unavailablePanel-heading">{heading}</h2>
        <p className="WebView__unavailablePanel-body">{body}</p>
        {retryButton}
      </div>
    )
  }

  if (phase === 'error') {
    const heading = runnerLabel
      ? tGamelib(
          'webview.login.oauth.error.heading',
          'Signing in to {{runner}} failed',
          {
            runner: runnerLabel
          }
        )
      : tGamelib('webview.login.oauth.error.headingGeneric', 'Sign-in failed')
    const body = tGamelib(
      'webview.login.oauth.error.body',
      'Something went wrong while signing in: {{message}}',
      {
        message:
          state?.message ??
          t('webview.login.oauth.error.unknownMessage', 'unknown error')
      }
    )
    window.api.logInfo(
      `[TauriLoginPanel] runner=${runner ?? 'unknown'} phase=error message=${state?.message ?? 'unknown'}`
    )
    return (
      <div className="WebView__unavailablePanel">
        <h2 className="WebView__unavailablePanel-heading">{heading}</h2>
        <p className="WebView__unavailablePanel-body">{body}</p>
        {retryButton}
      </div>
    )
  }

  if (state && phase === 'blocked') {
    // REWORDED (Task 3): plan 05's default copy below is written for a world where no capture
    // happened at all. Once a real capture has succeeded and the backend channel is what
    // rejected it, the copy must say so -- never implying nothing was attempted.
    const heading = runnerLabel
      ? tGamelib(
          'webview.login.oauth.blocked.heading',
          "Signing in to {{runner}} was captured, but can't finish yet",
          { runner: runnerLabel }
        )
      : tGamelib(
          'webview.login.oauth.blocked.headingGeneric',
          "Sign-in was captured, but can't finish yet"
        )
    const body = tGamelib(
      'webview.login.oauth.blocked.body',
      'Your sign-in was captured successfully, but the {{channel}} backend channel is not ' +
        'ported to this build yet. This lands in Phase 34.5.',
      { channel: channelLabel }
    )
    window.api.logInfo(
      `[TauriLoginPanel] captured-blocked: runner=${state.runner} channel=${state.channel} -- lands in Phase 34.5`
    )
    return (
      <div className="WebView__unavailablePanel">
        <h2 className="WebView__unavailablePanel-heading">{heading}</h2>
        <p className="WebView__unavailablePanel-body">{body}</p>
      </div>
    )
  }

  // phase is undefined ('idle') or `state` was never supplied at all -- the ORIGINAL plan-05
  // declared-blocked default, byte-identical wording, so every plan-05 test keeps passing.
  // "logged, never silent" (34.1 D-13): a developer watching the log sees exactly which
  // runner/channel is blocked, even though the user-facing copy below is the primary signal
  // (T-34.4.1-27).
  window.api.logInfo(
    `[TauriLoginPanel] declared-blocked: runner=${
      runner ?? 'unknown'
    } channel=${channel ?? 'unknown'} -- lands in Phase 34.5`
  )

  const heading = runnerLabel
    ? tGamelib(
        'webview.login.blocked.heading',
        'Signing in to {{runner}} is not wired up yet',
        { runner: runnerLabel }
      )
    : tGamelib(
        'webview.login.blocked.headingGeneric',
        'Signing in is not wired up yet'
      )
  const body = tGamelib(
    'webview.login.blocked.body',
    'Your sign-in cannot be completed yet: {{channel}} is not ported ' +
      'to this build. This lands in Phase 34.5.',
    { channel: channelLabel }
  )

  return (
    <div className="WebView__unavailablePanel">
      <h2 className="WebView__unavailablePanel-heading">{heading}</h2>
      <p className="WebView__unavailablePanel-body">{body}</p>
    </div>
  )
}

export default TauriLoginPanel

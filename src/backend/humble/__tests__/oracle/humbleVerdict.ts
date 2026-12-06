/**
 * The Humble arm of `applySignInVerdict` as the TypeScript wrote it, kept as a test-only reference for the oracle
 * tests (Phase 94, 94-29).
 *
 * 94-29 moved the Humble verdict to Rust (`humble_sign_in_probe` applies it), so `signInProbe/verdict.ts` no longer
 * carries a Humble arm. The oracle test of 94-27 still records this arm's behaviour as the reference the Rust port
 * is pinned to, so the arm lives here, verbatim, beside its only caller. 94-30 deletes it with the oracle tests.
 */
import { logInfo, LogPrefix } from 'backend/logger'
import type { SendFrontendMessage } from 'backend/host/frontendMessage'
import type { SignInEpochs } from 'backend/signInProbe/sessionEpoch'
import type { SignInVerdictResult } from 'backend/signInProbe/verdict'
import type { Stores } from 'backend/services/types'
import type { SignInProbeOutcome } from 'common/signInState'

interface HumbleVerdictDeps {
  stores: Pick<Stores, 'humble'>
  epochs: Pick<SignInEpochs, 'isCurrent'>
  sendFrontendMessage: SendFrontendMessage
}

function pushHumbleAuthState(
  { stores, sendFrontendMessage }: HumbleVerdictDeps,
  expired: boolean
): void {
  const userData = stores.humble.configStore.get_nodefault('userData')
  sendFrontendMessage('humbleAuthState', {
    isLoggedIn: true,
    username: userData?.username,
    expired
  })
}

function decide(
  deps: HumbleVerdictDeps,
  outcome: SignInProbeOutcome,
  epochAtStart: number
): SignInVerdictResult {
  if (!deps.epochs.isCurrent('humble', epochAtStart)) {
    return 'stale'
  }
  if (outcome === 'unknown') {
    return 'unchanged'
  }
  const store = deps.stores.humble.configStore
  const isSet = store.get_nodefault('expired') === true
  if (outcome === 'expired') {
    if (isSet) return 'unchanged'
    store.set('expired', true)
    pushHumbleAuthState(deps, true)
    return 'latched'
  }
  if (!isSet) return 'unchanged'
  store.delete('expired')
  pushHumbleAuthState(deps, false)
  return 'cleared'
}

/** The TypeScript `applySignInVerdict(deps, 'humble', outcome, epoch)`, logging the same line. */
export function applyHumbleVerdict(
  deps: HumbleVerdictDeps,
  outcome: SignInProbeOutcome,
  epochAtStart: number
): SignInVerdictResult {
  const result = decide(deps, outcome, epochAtStart)
  logInfo(`[signInProbe] humble verdict=${result}`, LogPrefix.Backend)
  return result
}

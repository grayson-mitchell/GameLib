/**
 * Quick 261203-qar (todo 2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push).
 *
 * The sidecar's sign-in probe owner writes an expiry flag and then publishes the outcome map. Since
 * Phase 85-17 the two reach the renderer by different routes: the shell relays the outcome push the
 * moment it reads the line, and it announces the flag (a `storeChanged` push) only after its
 * `store-frames` worker has persisted it. So the outcome push normally lands first. Every sign-in
 * surface redraws on `signInProbeOutcomes` and reads the flags at that moment through
 * `collectSignInInputs`, which gets the OLD flag, and nothing redrew the surfaces when the new flag
 * landed: an `expired` outcome with no flag yet resolved `unknown` (no row), and a `healthy` outcome
 * while the flag was still set kept the expired row.
 *
 * These tests drive the REAL transport (`tauriTransport` over the real `@tauri-apps/api`, routed by
 * the `tauriIpcRoute` test helper), the REAL frontend stores and the REAL auth state. The outcome push
 * is applied first, as `applySignInProbeOutcomes` (all the outcome listener does), and the flag lands
 * afterwards as a `STORE_CHANGED_CHANNEL` field push: the order the shell produces.
 */
import { tauriRoute, emitTauriEvent } from '../../testUtils/tauriIpcRoute'
import {
  FRONTEND_MESSAGE_EVENT,
  SIDECAR_STORE_SNAPSHOT,
  STORE_CHANGED_CHANNEL,
  STORE_REV_KEY
} from 'common/types/sidecarTransport'
import {
  resolveSignInStates,
  type SignInProbeOutcomeMap,
  type SignInState,
  type SignInStore
} from 'common/signInState'
import { hydrateStoreSnapshot } from 'preload/tauriTransport'
import { collectSignInInputs } from '../../helpers/signInInputs'
import { resetAllStores } from '../storeKit'
import useAuthState, { registerSignInFlagFollower } from '../authState'

const route = tauriRoute

/** Strictly increasing across tests: the transport's stale-push guard remembers the newest rev per store. */
let revCounter = 100
const nextRev = () => ++revCounter

const FLAG_STORES = [
  'legendaryConfigStore',
  'gogConfigStore',
  'nileConfigStore',
  'steamConfigStore'
] as const

interface BootFlags {
  steamCredentialsMissing?: boolean
}

function bootSnapshot(flags: BootFlags = {}) {
  const rev = nextRev()
  return {
    legendaryConfigStore: { expired: false },
    gogConfigStore: { expired: false, userData: { username: 'gog-user' } },
    nileConfigStore: { expired: false },
    steamConfigStore: {
      credentialsMissing: flags.steamCredentialsMissing ?? false,
      userData: { username: 'steam-user' }
    },
    configStore: {},
    [STORE_REV_KEY]: {
      legendaryConfigStore: rev,
      gogConfigStore: rev,
      nileConfigStore: rev,
      steamConfigStore: rev,
      configStore: rev
    }
  }
}

/** The renderer receives one shell `storeChanged` push, as `tauriTransport` does. */
function pushFromShell(store: string, key: string, value: unknown): void {
  emitTauriEvent(FRONTEND_MESSAGE_EVENT, {
    channel: STORE_CHANGED_CHANNEL,
    args: [{ store, key, value, rev: nextRev() }]
  })
}

/** The four sign-in states the surfaces would draw from the current auth state and snapshot. */
function currentStates(): Record<SignInStore, SignInState> {
  const s = useAuthState.getState()
  return resolveSignInStates(
    collectSignInInputs(
      {
        epicUsername: s.epicUsername,
        gogUsername: s.gogUsername,
        amazonUserId: s.amazonUserId,
        humbleLoggedIn: s.humble.isLoggedIn,
        humbleExpired: s.humble.expired,
        steamUsername: s.steamUsername
      },
      s.signInProbeOutcomes
    )
  )
}

/** Records every commit of the outcome map, with the states resolved at that commit. */
function watchOutcomeCommits() {
  const commits: {
    map: SignInProbeOutcomeMap
    states: Record<SignInStore, SignInState>
  }[] = []
  const unsubscribe = useAuthState.subscribe(
    (s) => s.signInProbeOutcomes,
    (map) => commits.push({ map, states: currentStates() })
  )
  return { commits, unsubscribe }
}

async function boot(flags: BootFlags = {}): Promise<void> {
  route.handler = (cmd) =>
    // Every sidecar_invoke (setSetting and the rest) answers at once, with no push.
    Promise.resolve(
      cmd === SIDECAR_STORE_SNAPSHOT ? bootSnapshot(flags) : undefined
    )
  await hydrateStoreSnapshot()
  useAuthState.setState({
    epicUsername: 'epic-user',
    gogUsername: 'gog-user',
    amazonUserId: 'amazon-user',
    steamUsername: 'steam-user',
    signInProbeOutcomes: {},
    dismissedSignInNotices: []
  })
}

let disposeFollower: (() => void) | undefined
let stopWatching: (() => void) | undefined

beforeEach(async () => {
  ;(window as unknown as { localStorage: unknown }).localStorage = {
    getItem: () => null,
    setItem: () => undefined
  }
  await boot()
})

afterEach(() => {
  stopWatching?.()
  stopWatching = undefined
  disposeFollower?.()
  disposeFollower = undefined
  resetAllStores()
})

describe('an expiry flag that lands after its outcome push (quick 261203-qar)', () => {
  it('control: the harness reproduces the race. The snapshot gets the flag, the outcome map is never re-committed, when nothing follows the flags', () => {
    useAuthState.getState().applySignInProbeOutcomes({ steam: 'expired' })
    expect(currentStates().steam).toBe('unknown')

    const { commits, unsubscribe } = watchOutcomeCommits()
    stopWatching = unsubscribe
    pushFromShell('steamConfigStore', 'credentialsMissing', true)

    // The push was applied (not dropped as stale): the snapshot holds the flag...
    expect(window.api.storeGet('steamConfigStore', 'credentialsMissing')).toBe(
      true
    )
    // ...but no surface that redraws on the outcome map is told to look again.
    expect(commits).toHaveLength(0)
  })

  it.each([
    ['legendary', 'legendaryConfigStore', 'expired'],
    ['gog', 'gogConfigStore', 'expired'],
    ['nile', 'nileConfigStore', 'expired'],
    ['steam', 'steamConfigStore', 'credentialsMissing']
  ] as const)(
    '%s: the flag push re-publishes the outcome map once, and the store resolves expired at that commit',
    (store, configStore, key) => {
      disposeFollower = registerSignInFlagFollower()
      useAuthState.getState().applySignInProbeOutcomes({ [store]: 'expired' })
      expect(currentStates()[store]).toBe('unknown')
      const before = useAuthState.getState().signInProbeOutcomes

      const { commits, unsubscribe } = watchOutcomeCommits()
      stopWatching = unsubscribe
      pushFromShell(configStore, key, true)

      expect(commits).toHaveLength(1)
      expect(commits[0]?.map).not.toBe(before)
      expect(commits[0]?.map).toEqual(before)
      expect(commits[0]?.states[store]).toBe('expired')
    }
  )

  it('a healthy outcome while the flag is still set leaves expired when the cleared flag lands', async () => {
    await boot({ steamCredentialsMissing: true })
    disposeFollower = registerSignInFlagFollower()
    useAuthState.getState().applySignInProbeOutcomes({ steam: 'healthy' })
    expect(currentStates().steam).toBe('expired')

    const { commits, unsubscribe } = watchOutcomeCommits()
    stopWatching = unsubscribe
    pushFromShell('steamConfigStore', 'credentialsMissing', false)

    expect(commits).toHaveLength(1)
    expect(commits[0]?.states.steam).toBe('connected')
  })

  it('a push of another key to a followed store, or the same flag value again, commits nothing', () => {
    disposeFollower = registerSignInFlagFollower()
    pushFromShell('steamConfigStore', 'credentialsMissing', true)

    const { commits, unsubscribe } = watchOutcomeCommits()
    stopWatching = unsubscribe
    pushFromShell('steamConfigStore', 'userData', { username: 'renamed' })
    pushFromShell('gogConfigStore', 'userData', { username: 'gog-renamed' })
    pushFromShell('steamConfigStore', 'credentialsMissing', true)

    expect(commits).toHaveLength(0)
  })

  it('a flag that lands re-arms a dismissed sign-in notice for that store', () => {
    disposeFollower = registerSignInFlagFollower()
    useAuthState.setState({ dismissedSignInNotices: ['steam'] })
    useAuthState.getState().applySignInProbeOutcomes({ steam: 'expired' })
    // `unknown` is not a proven expiry, so the outcome push alone keeps the dismissal.
    expect(useAuthState.getState().dismissedSignInNotices).toEqual(['steam'])

    pushFromShell('steamConfigStore', 'credentialsMissing', true)

    expect(useAuthState.getState().dismissedSignInNotices).not.toContain(
      'steam'
    )
  })

  it('the returned disposer stops the outcome map following the flags', () => {
    const dispose = registerSignInFlagFollower()
    dispose()

    const { commits, unsubscribe } = watchOutcomeCommits()
    stopWatching = unsubscribe
    for (const store of FLAG_STORES) {
      pushFromShell(
        store,
        store === 'steamConfigStore' ? 'credentialsMissing' : 'expired',
        true
      )
    }

    expect(commits).toHaveLength(0)
  })
})

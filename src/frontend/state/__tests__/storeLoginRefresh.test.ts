/**
 * debug/store-login-no-library-refresh.
 *
 * Signing in to a store must make that store's library, and so its Store filter row's count, appear
 * with no manual Refresh. A sign-in is not a store-exit refresh: it empties the runner's library
 * array and sets the account name from the login reply, then asks for a runner-scoped refresh, and
 * the sidecar's writes (the account name, then the library) reach the renderer's store snapshot as
 * `storeChanged` pushes that have no order against the RPC replies (85-17, Pitfall 8).
 *
 * The Library screen shows a store's games, and a Store filter row with a count, only while BOTH
 * hold: the account name is set (`makeLibrary`, `connectedStores`) and the library array holds the
 * games (`countForStore` counts the union). Nothing else caches either, so a store whose name and
 * array are both right is shown and its filter row is enabled.
 *
 * These tests drive the REAL transport, stores and states. The test's shell answers every RPC at
 * once and delivers the pushes afterwards, the order the live log shows.
 */
import { tauriRoute, emitTauriEvent } from '../../testUtils/tauriIpcRoute'
import type { GameInfo } from 'common/types'
import {
  FRONTEND_MESSAGE_EVENT,
  SIDECAR_INVOKE,
  SIDECAR_STORE_SNAPSHOT,
  STORE_CHANGED_CHANNEL,
  STORE_REV_KEY
} from 'common/types/sidecarTransport'
import { resolveSignInStates } from 'common/signInState'
import { hydrateStoreSnapshot } from 'preload/tauriTransport'
import { collectSignInInputs } from '../../helpers/signInInputs'
import { resetAllStores } from '../storeKit'
import useAuthState, { registerSignInIdentityFollower } from '../authState'
import useLibraryState, {
  readInitialLibrary,
  registerLibraryStoreFollowers
} from '../libraryState'

const emitToRenderer = (payload: unknown) =>
  emitTauriEvent(FRONTEND_MESSAGE_EVENT, payload)

const game = (name: string, runner: GameInfo['runner']) =>
  ({ app_name: name, runner, title: name }) as GameInfo
const names = (games: GameInfo[]) => games.map((g) => g.app_name)

let revCounter = 1000
const nextRev = () => ++revCounter
const TIMESTAMP = '2026-12-12T00:00:00Z'

/** Every boot-set store, empty: a machine signed out of every store. */
const BOOT_STORES = [
  'configStore',
  'gogConfigStore',
  'gogInstalledGamesStore',
  'nileConfigStore',
  'legendaryConfigStore',
  'steamConfigStore',
  'humbleConfigStore',
  'wineDownloaderInfoStore',
  'sideloadedStore',
  'gameOverridesStore',
  'legendary_library',
  'gog_library',
  'nile_library',
  'steam_library'
]

function signedOutSnapshot() {
  const rev = nextRev()
  return {
    ...Object.fromEntries(BOOT_STORES.map((s) => [s, {}])),
    sideloadedStore: { games: [] },
    gameOverridesStore: { overrides: {} },
    [STORE_REV_KEY]: Object.fromEntries(BOOT_STORES.map((s) => [s, rev]))
  }
}

function pushFromShell(payload: Record<string, unknown>): void {
  emitToRenderer({
    channel: STORE_CHANGED_CHANNEL,
    args: [{ ...payload, rev: nextRev() }]
  })
}

/** What the shell sends for one cache write: the value, then its timestamp. */
function pushCacheWrite(store: string, key: string, value: unknown): void {
  pushFromShell({ store, key, value })
  pushFromShell({ store, key: `__timestamp.${key}`, value: TIMESTAMP })
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0))

let disposers: Array<() => void> = []
let rpcs: { channel: string; args: unknown[] }[] = []
/** Answers to named channels; every other RPC answers at once with nothing. */
let answers: Record<string, () => Promise<unknown>> = {}

beforeEach(async () => {
  ;(window as unknown as { localStorage: unknown }).localStorage = {
    getItem: () => null,
    setItem: () => undefined
  }
  rpcs = []
  answers = { checkGameUpdates: () => Promise.resolve([]) }
  tauriRoute.handler = (cmd, payload) => {
    if (cmd === SIDECAR_INVOKE) {
      const invoke = payload as { channel: string; args: unknown[] }
      rpcs.push(invoke)
      return answers[invoke.channel]?.() ?? Promise.resolve(undefined)
    }
    return Promise.resolve(
      cmd === SIDECAR_STORE_SNAPSHOT ? signedOutSnapshot() : undefined
    )
  }
  await hydrateStoreSnapshot()
  useLibraryState.setState(readInitialLibrary())
  useAuthState.setState({
    epicUsername: undefined,
    gogUsername: undefined,
    amazonUserId: undefined,
    amazonUsername: undefined,
    steamUsername: undefined
  })
  disposers = [
    registerLibraryStoreFollowers(),
    registerSignInIdentityFollower()
  ]
})

afterEach(() => {
  for (const dispose of disposers) dispose()
  disposers = []
  resetAllStores()
})

const refreshRpcs = () =>
  rpcs.filter((r) => r.channel === 'refreshLibrary').map((r) => r.args[0])

type StoreCase = {
  runner: 'legendary' | 'gog' | 'nile'
  login: () => void
  accountSet: () => boolean
  library: () => GameInfo[]
  /** The shell's two post-persist writes for this sign-in. */
  pushIdentity: () => void
  pushLibrary: (games: GameInfo[]) => void
}

const STORES: StoreCase[] = [
  {
    runner: 'legendary',
    login: () =>
      useAuthState
        .getState()
        .completeOAuthLogin({ runner: 'legendary', username: 'Epic Name' }),
    accountSet: () => !!useAuthState.getState().epicUsername,
    library: () => useLibraryState.getState().epicLibrary,
    pushIdentity: () =>
      pushFromShell({
        store: 'configStore',
        key: 'userInfo',
        value: { displayName: 'Epic Name' }
      }),
    pushLibrary: (games) =>
      pushCacheWrite('legendary_library', 'library', games)
  },
  {
    runner: 'gog',
    login: () =>
      useAuthState
        .getState()
        .completeOAuthLogin({ runner: 'gog', username: 'Gog Name' }),
    accountSet: () => !!useAuthState.getState().gogUsername,
    library: () => useLibraryState.getState().gogLibrary,
    pushIdentity: () =>
      pushFromShell({
        store: 'gogConfigStore',
        key: 'userData',
        value: { username: 'Gog Name' }
      }),
    pushLibrary: (games) => pushCacheWrite('gog_library', 'games', games)
  },
  {
    runner: 'nile',
    login: () =>
      useAuthState.getState().completeOAuthLogin({
        runner: 'nile',
        username: 'Amazon Name',
        user_id: 'amzn-1'
      }),
    accountSet: () => !!useAuthState.getState().amazonUserId,
    library: () => useLibraryState.getState().amazonLibrary,
    pushIdentity: () =>
      pushFromShell({
        store: 'nileConfigStore',
        key: 'userData',
        value: { user_id: 'amzn-1', name: 'Amazon Name' }
      }),
    pushLibrary: (games) => pushCacheWrite('nile_library', 'library', games)
  }
]

describe('a sign-in whose store pushes land after the RPC replies', () => {
  it.each(STORES.map((s) => [s.runner, s] as const))(
    '%s: the account and its games are both shown once the pushes land, with no Refresh',
    async (_runner, store) => {
      store.login()
      await flush()
      // The scoped refresh really went out for this store, and only for it.
      expect(refreshRpcs()).toEqual([store.runner])

      store.pushIdentity()
      store.pushLibrary([game('n1', store.runner), game('n2', store.runner)])

      expect(store.accountSet()).toBe(true)
      expect(names(store.library())).toEqual(['n1', 'n2'])
    }
  )

  it.each(STORES.map((s) => [s.runner, s] as const))(
    '%s: the order of the two pushes does not matter (library first)',
    async (_runner, store) => {
      store.login()
      await flush()

      store.pushLibrary([game('n1', store.runner)])
      store.pushIdentity()

      expect(store.accountSet()).toBe(true)
      expect(names(store.library())).toEqual(['n1'])
    }
  )

  it('steam: the account and its games are both shown once the pushes land', async () => {
    await useAuthState
      .getState()
      .steamLogin({ status: 'done', username: 'Steam Name' })
    await flush()
    expect(refreshRpcs()).toEqual(['steam'])

    pushFromShell({
      store: 'steamConfigStore',
      key: 'userData',
      value: { username: 'Steam Name' }
    })
    pushCacheWrite('steam_library', 'games', [
      { ...game('s1', 'steam'), is_installed: false },
      { ...game('s2', 'steam'), is_installed: false }
    ])

    expect(useAuthState.getState().steamUsername).toBe('Steam Name')
    expect(names(useLibraryState.getState().steamLibrary)).toEqual(['s1', 's2'])
  })

  it('a sign-in that the shell announces BEFORE its reply keeps the name (no race)', async () => {
    // The order the follower must not break: the identity write is already in the snapshot when the
    // login reply arrives.
    pushFromShell({
      store: 'configStore',
      key: 'userInfo',
      value: { displayName: 'Epic Name' }
    })
    STORES.find((store) => store.runner === 'legendary')?.login()
    await flush()
    expect(useAuthState.getState().epicUsername).toBe('Epic Name')
  })
})

describe('a sign-in that completes while a refresh is already running', () => {
  /** Holds the in-flight refresh's backend RPC open, as a slow boot refresh does. */
  function holdRefreshOpen(): () => void {
    let release: () => void = () => undefined
    const held = new Promise<unknown>((resolve) => {
      release = () => resolve(undefined)
    })
    let first = true
    answers.refreshLibrary = () => {
      if (!first) return Promise.resolve(undefined)
      first = false
      return held
    }
    return release
  }

  it.each(STORES.map((s) => [s.runner, s] as const))(
    '%s: the sign-in refresh runs once the running one ends instead of being dropped',
    async (_runner, store) => {
      const release = holdRefreshOpen()
      // The mount-time refresh: global, still waiting on the backend.
      const mount = useLibraryState.getState().refreshLibrary({
        checkForUpdates: true,
        runInBackground: true,
        origin: 'mount'
      })
      await flush()
      expect(useLibraryState.getState().refreshing).toBe(true)

      store.login()
      await flush()
      // Dropped or queued, nothing may have gone out yet beside the global one.
      expect(refreshRpcs()).toEqual([undefined])

      release()
      await mount
      await flush()

      // That global refresh started before the sign-in, so it cannot have loaded this store: a
      // scoped refresh for it must follow.
      expect(refreshRpcs()).toEqual([undefined, store.runner])

      store.pushIdentity()
      store.pushLibrary([game('n1', store.runner)])
      expect(store.accountSet()).toBe(true)
      expect(names(store.library())).toEqual(['n1'])
    }
  )

  it('steam: the sign-in refresh runs once the running one ends instead of being dropped', async () => {
    const release = holdRefreshOpen()
    const mount = useLibraryState.getState().refreshLibrary({
      checkForUpdates: true,
      runInBackground: true,
      origin: 'mount'
    })
    await flush()

    await useAuthState
      .getState()
      .steamLogin({ status: 'done', username: 'Steam Name' })
    await flush()
    expect(refreshRpcs()).toEqual([undefined])

    release()
    await mount
    await flush()

    expect(refreshRpcs()).toEqual([undefined, 'steam'])
  })

  it('an ordinary refresh request that arrives mid-flight is still dropped, not queued', async () => {
    const release = holdRefreshOpen()
    const mount = useLibraryState.getState().refreshLibrary({
      checkForUpdates: false,
      runInBackground: true,
      origin: 'mount'
    })
    await flush()

    void useLibraryState
      .getState()
      .refreshLibrary({ library: 'gog', origin: 'push' })
    release()
    await mount
    await flush()

    expect(refreshRpcs()).toEqual([undefined])
  })
})

// Debug library-empty-after-sign-in (G-92.2-5, G-92.2-6b): the log must say when the identity
// follower changes the GOG or Amazon signed-in state, with no account name or user id.
describe('the identity follower trace line (G-92.2-5, G-92.2-6b)', () => {
  const PLANTED_NAME = 'PlantedName-7f3a'

  let logInfo: jest.SpyInstance

  beforeEach(() => {
    logInfo = jest
      .spyOn(window.api, 'logInfo')
      .mockImplementation(() => undefined)
  })

  afterEach(() => {
    logInfo.mockRestore()
  })

  const identityLines = (): string[] =>
    logInfo.mock.calls
      .map(([message]) => String(message))
      .filter((message) => message.startsWith('[identityFollow]'))

  const pushGog = (username: string) =>
    pushFromShell({
      store: 'gogConfigStore',
      key: 'userData',
      value: { username }
    })

  it('logs each change of the GOG or Amazon signed-in state once, and nothing else', () => {
    pushGog(PLANTED_NAME)
    // Another name: still signed in, so no line.
    pushGog(`${PLANTED_NAME}-renamed`)
    // Another store's identity: neither boolean moves.
    pushFromShell({
      store: 'configStore',
      key: 'userInfo',
      value: { displayName: 'Epic Name' }
    })
    pushFromShell({
      store: 'nileConfigStore',
      key: 'userData',
      value: { user_id: PLANTED_NAME, name: PLANTED_NAME }
    })
    pushFromShell({ store: 'gogConfigStore', key: 'userData', deleted: true })

    expect(identityLines()).toEqual([
      '[identityFollow] gogSignedIn=true amazonSignedIn=false',
      '[identityFollow] gogSignedIn=true amazonSignedIn=true',
      '[identityFollow] gogSignedIn=false amazonSignedIn=true'
    ])
    expect(JSON.stringify(logInfo.mock.calls)).not.toContain(PLANTED_NAME)
  })
})

// A damaged Amazon account file (quick 261223-m5k): the shell drops `nileConfigStore.userData` and the renderer, with no
// change of its own, reads Amazon as signed out and offers Sign in.
describe('the Amazon account copy dropped by the shell (quick 261223-m5k)', () => {
  it('clears the Amazon identity and resolves Amazon as not-connected', () => {
    pushFromShell({
      store: 'nileConfigStore',
      key: 'userData',
      value: { user_id: 'amzn-1', name: 'Player One' }
    })
    expect(useAuthState.getState().amazonUserId).toBe('amzn-1')

    pushFromShell({ store: 'nileConfigStore', key: 'userData', deleted: true })

    const s = useAuthState.getState()
    expect(s.amazonUserId).toBeUndefined()
    const states = resolveSignInStates(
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
    expect(states.nile).toBe('not-connected')
  })
})

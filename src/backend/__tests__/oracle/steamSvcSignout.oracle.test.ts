/**
 * The Steam sign-out oracle (90-04, D-14, D-10): `SteamUser.logout()` recorded from the real
 * TypeScript before the Rust sign-out port (90-11) replaces it. The order is the contract (Pitfall
 * 4): the generation bump that fences a logon in flight, the leases dropped, the one anonymous-session
 * close (`steamcm_anon_close {reason:'logout'}`), the sign-in state reset, the auth-trigger reset
 * (synchronous, before the first await, so a refresh racing a slow logout cannot consume a stale
 * grant), `steamcm_session_logout`, the token clear through the slot store, `isLoggedIn`, `userData`
 * and `credentialsMissing` deleted, and `noteSignedOut('steam')` last.
 *
 * The order is observed, not asserted by hand: each case wraps the Rust seam (every channel, the
 * keyring ones included), the two session resets, the lease reset, the generation counter, the
 * config deletes and `noteSignedOut` with a recorder that appends to one list, and the golden's
 * `result.order` is that list. The anonymous client is the real one over the scripted Rust seam, so
 * its close is a recorded `steamcm_anon_close` rather than a fake's no-op.
 *
 * `GAMELIB_WRITE_STEAMSVC_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-18 candidate
 * in the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import type { RequestRustInvoke } from 'backend/host'
import { SidecarKeyringTokenStore } from 'backend/sidecar/keyringTokenStore'
import { createAnonymousClient } from 'backend/storeManagers/steam/anonymousClient'
import type { SteamUser } from 'backend/storeManagers/steam/user'
import type { AuthenticatedLease } from 'backend/storeManagers/steam/userTypes'
import {
  assertManifest,
  expectEmptyCasesToFail,
  recordStep,
  retiredCases,
  seedSteamConfig,
  steamSvcGoldenMode,
  syncManifest,
  withSteamSvcOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenCase,
  type GoldenStep,
  type SteamSvcOracleProfile
} from 'backend/testUtils/steamServicesOracle/harness'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestSteamUser } from 'backend/testUtils/testSteamUser'
import { createTestTokenStoreSlot } from 'backend/testUtils/testTokenStore'

const FAMILY = 'signout'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const SIGNOUT_FLOOR = 6

const TOKEN = 'fake-refresh-token-0001'
const STEAM_ID = '76561190000000001'

const SIGN_IN: GateTag = 'sign-in'

/** A scripted channel reply that rejects with this message. */
class Rejects {
  constructor(readonly message: string) {}
}

/** Lets fire-and-forget Rust calls settle before the step is closed. */
const settle = (): Promise<void> => new Promise((r) => setImmediate(r))

interface Ctx {
  p: SteamSvcOracleProfile
  user: SteamUser
  session: ReturnType<typeof createTestSteamSession>
  /** Every observed call of the sign-out path, in the order it happened (cleared by `takeOrder`). */
  takeOrder(): string[]
  /** Closes one step. */
  step(op: string, input: unknown, result: unknown): void
  /** The state a sign-out resets, as a JSON view. */
  state(): Promise<unknown>
}

interface SignoutCase {
  id: string
  tag: GateTag
  config: Record<string, unknown> | null
  run(ctx: Ctx): Promise<void>
}

const SIGNED_IN = {
  isLoggedIn: true,
  userData: { username: 'synthetic-user', steamId: STEAM_ID }
}

function script(
  p: SteamSvcOracleProfile,
  channel: string,
  reply: unknown
): void {
  p.scriptRust(channel, (): unknown => {
    if (reply instanceof Rejects) throw new Error(reply.message)
    return reply
  })
}

/** Scripts the sign-out path's channels; a case overrides the one it breaks. */
function scriptSignOut(
  p: SteamSvcOracleProfile,
  broken: Record<string, unknown> = {}
): void {
  const replies: Record<string, unknown> = {
    steamcm_anon_close: { ok: true },
    steamcm_session_logout: { ok: true },
    keyring_delete: null,
    ...broken
  }
  for (const [channel, reply] of Object.entries(replies)) {
    script(p, channel, reply)
  }
}

/** Scripts one successful acquire, so a lease is held when the sign-out runs. */
function scriptHeldLease(p: SteamSvcOracleProfile): void {
  p.scriptRust('keyring_get', TOKEN)
  script(p, 'steamcm_session_acquire', {
    ok: true,
    leaseId: 1,
    steamId: STEAM_ID
  })
  script(p, 'steamcm_licenses', { ok: true, result: [{ package_id: 10 }] })
}

async function hold(c: Ctx): Promise<AuthenticatedLease> {
  const input = { reason: 'user-install' } as const
  const lease = await c.user.acquireAuthenticated(input)
  await settle()
  c.takeOrder()
  c.step('acquireAuthenticated', input, {
    ok: lease.ok,
    steamId: lease.ok ? (lease.client.steamID?.getSteamID64() ?? null) : null
  })
  return lease
}

/** Seeds every field a sign-out resets, so the reset is visible in the state view. */
function dirtyState(c: Ctx): void {
  c.session.signIn.setSession({ flowId: 'flow-0001' })
  c.session.signIn.setQrSessionState({
    status: 'done',
    username: 'synthetic-user'
  })
  c.session.signIn.setQrLastLoggedStatus('done')
  c.session.signIn.setCredSessionState({ status: 'waiting' })
  c.session.authTrigger.noteSteamAuthTrigger('user-refresh')
}

/** `logout()`, recorded with the order it ran in and the state it left. */
async function logout(c: Ctx): Promise<void> {
  const before = await c.state()
  c.takeOrder()
  await c.user.logout()
  await settle()
  const order = c.takeOrder()
  c.step('logout', { before }, { order, after: await c.state() })
}

function signoutCases(): SignoutCase[] {
  return [
    {
      id: 'signout--signed-in-with-lease',
      tag: SIGN_IN,
      config: SIGNED_IN,
      async run(c) {
        scriptHeldLease(c.p)
        scriptSignOut(c.p)
        await hold(c)
        dirtyState(c)
        await logout(c)
      }
    },
    {
      id: 'signout--rust-logout-rejects',
      tag: SIGN_IN,
      config: SIGNED_IN,
      async run(c) {
        scriptHeldLease(c.p)
        scriptSignOut(c.p, {
          steamcm_session_logout: new Rejects('rustInvoke timed out')
        })
        await hold(c)
        dirtyState(c)
        // The order is unchanged; the failure is a warning only.
        await logout(c)
      }
    },
    {
      id: 'signout--clear-token-fails',
      tag: SIGN_IN,
      config: SIGNED_IN,
      async run(c) {
        scriptHeldLease(c.p)
        scriptSignOut(c.p, {
          keyring_delete: new Rejects('keyring:unavailable:denied')
        })
        await hold(c)
        dirtyState(c)
        // Whatever the TS does is recorded: the slot store swallows the failure, so the sign-out
        // goes on to clear the session keys.
        await logout(c)
        const credentials = await c.user.getCredentials()
        c.step('getCredentials', {}, { credentials: credentials ?? null })
      }
    },
    {
      id: 'signout--then-acquire-refused',
      tag: SIGN_IN,
      config: SIGNED_IN,
      async run(c) {
        scriptHeldLease(c.p)
        scriptSignOut(c.p)
        await hold(c)
        dirtyState(c)
        await logout(c)
        // Signed out: the acquire is refused before any keyring read or Rust call.
        const input = { reason: 'user-refresh' } as const
        const lease = await c.user.acquireAuthenticated(input)
        c.step(
          'acquireAuthenticated',
          input,
          lease.ok ? { ok: true } : { ok: false, reason: lease.reason }
        )
        const credentials = await c.user.getCredentials()
        c.step('getCredentials', {}, { credentials: credentials ?? null })
      }
    },
    {
      id: 'signout--clears-credentials-missing',
      tag: SIGN_IN,
      // A latched `credentialsMissing` has no credential left to be missing once signed out.
      config: { ...SIGNED_IN, credentialsMissing: true },
      async run(c) {
        scriptSignOut(c.p)
        await logout(c)
      }
    },
    {
      id: 'signout--already-signed-out',
      tag: SIGN_IN,
      config: null,
      async run(c) {
        scriptSignOut(c.p)
        // Nothing held, nothing signed in: the same sequence still runs, twice.
        await logout(c)
        await logout(c)
      }
    }
  ]
}

async function runCase(c: SignoutCase): Promise<GoldenCase> {
  return withSteamSvcOracleProfile(async (p) => {
    const seedConfig = c.config === null ? null : seedSteamConfig(p, c.config)
    const order: string[] = []
    const note = (entry: string): void => void order.push(entry)

    // The Rust seam every part of the user shares: each channel is noted, then answered.
    const ordered = ((channel: string, args: unknown[]) => {
      note(channel)
      return p.requestRustInvoke(channel as never, args as never)
    }) as unknown as RequestRustInvoke

    const session = createTestSteamSession()
    const resetSignIn = session.signIn.resetSignInState.bind(session.signIn)
    session.signIn.resetSignInState = () => {
      note('resetSignInState')
      resetSignIn()
    }
    const resetTrigger = session.authTrigger.resetSteamAuthTrigger.bind(
      session.authTrigger
    )
    session.authTrigger.resetSteamAuthTrigger = () => {
      note('resetSteamAuthTrigger')
      resetTrigger()
    }

    const signIn = p.signIn
    const outcomes = signIn.outcomes as unknown as Record<
      string,
      (...a: unknown[]) => unknown
    >
    const noteSignedOut = outcomes.noteSignedOut as (...a: unknown[]) => unknown
    outcomes.noteSignedOut = (...a) => {
      note('noteSignedOut')
      return noteSignedOut(...a)
    }

    const configStore = p.stores.steam.configStore as unknown as {
      delete(key: string): unknown
    }
    const configDelete = configStore.delete.bind(configStore)
    configStore.delete = (key: string) => {
      note(`config.delete:${key}`)
      return configDelete(key)
    }

    const user = createTestSteamUser({
      stores: p.stores,
      steamSession: session,
      signIn,
      tokenStore: createTestTokenStoreSlot(
        new SidecarKeyringTokenStore(ordered)
      ),
      anonymousClient: createAnonymousClient({ requestRustInvoke: ordered }),
      sendFrontendMessage: (() => true) as never,
      rustInvoke: { requestRustInvoke: ordered }
    })

    // The two private pieces of the sign-out: the generation fence and the lease table's reset.
    const internals = user as unknown as {
      sessionGeneration: number
      rust: { reset(): void }
    }
    let generation = internals.sessionGeneration
    Object.defineProperty(internals, 'sessionGeneration', {
      configurable: true,
      get: () => generation,
      set: (next: number) => {
        note('generationBump')
        generation = next
      }
    })
    const resetLeases = internals.rust.reset.bind(internals.rust)
    internals.rust.reset = () => {
      note('leasesDropped')
      resetLeases()
    }

    const steps: GoldenStep[] = []
    const ctx: Ctx = {
      p,
      user,
      session,
      takeOrder: () => order.splice(0),
      step: (op, input, result) =>
        void steps.push(recordStep(p, op, input, result)),
      state: async () => {
        const live = user.getClient()
        return {
          isLoggedIn: user.isLoggedIn(),
          userData: (await user.getUserDetails()) ?? null,
          credentialsMissing:
            p.stores.steam.configStore.get_nodefault('credentialsMissing') ??
            null,
          liveClientHeld: live !== null,
          signIn: {
            session: session.signIn.getSession(),
            qr: session.signIn.getQrSessionState(),
            qrLastLogged: session.signIn.getQrLastLoggedStatus(),
            cred: session.signIn.getCredSessionState(),
            signOutCount: session.signIn.getSignOutCount()
          },
          trigger: {
            unlocked: session.authTrigger.isSteamAuthUnlocked(),
            label: session.authTrigger.currentTriggerLabel()
          }
        }
      }
    }
    await c.run(ctx)
    return {
      family: FAMILY,
      case: c.id,
      tag: c.tag,
      platform: p.platform,
      seed: { config: seedConfig, metadata: null, files: {} },
      steps
    }
  })
}

describe('steam services oracle: signout', () => {
  const cases = signoutCases()
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(
    cases.filter((c) => !retired.has(c.id)).map((c) => [c.id, c] as const)
  )('%s', async (_id, c) => {
    const golden = await runCase(c)
    writeOrCompareGolden(FAMILY, c.id, golden, MODE)
  })

  it('records the sign-out order the plan pins', async () => {
    const golden = await runCase(
      cases.find((c) => c.id === 'signout--signed-in-with-lease') as SignoutCase
    )
    const logoutStep = golden.steps.find((s) => s.op === 'logout')
    expect((logoutStep?.result as { order: string[] }).order).toEqual([
      'generationBump',
      'leasesDropped',
      'steamcm_anon_close',
      'resetSignInState',
      'resetSteamAuthTrigger',
      'steamcm_session_logout',
      'keyring_delete',
      'config.delete:isLoggedIn',
      'config.delete:userData',
      'config.delete:credentialsMissing',
      'noteSignedOut'
    ])
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    const ids = cases.map((c) => c.id)
    syncManifest(FAMILY, ids, SIGNOUT_FLOOR, MODE)
    assertManifest(FAMILY, ids, SIGNOUT_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, SIGNOUT_FLOOR)
  })
})

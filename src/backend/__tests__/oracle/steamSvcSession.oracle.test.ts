/**
 * The Steam session-policy oracle (90-04, D-14, D-10): `SteamUser` over `RustCmSession`, recorded
 * from the real TypeScript before the Rust session policy (90-08) ports it. What a golden pins:
 * every acquire refusal and its side effect (`credentialsMissing` for an absent token, the failure
 * and the credential-refusal verdict for a rejected logon), the sign-out generation fence while a
 * logon is in flight, the `healthy` verdict on success, `acquireOpen`, `ensureConnected`, and the
 * lease table (`getClient()` follows the latest held lease; with none held a call fails
 * `leaseUnknown`, 79 C1/CR-01).
 *
 * The user is built by `createTestSteamUser` over the real slot store (`SidecarKeyringTokenStore`)
 * and a real config store seeded through the store layer, with the harness's scripted
 * `requestRustInvoke`. The verdict path is the real `applySignInVerdict`: a call-through spy notes
 * each call (store, outcome, epoch, result) as an `applySignInVerdict` outcome, so a `healthy`
 * verdict that changed nothing is still on the record. Nothing else is mocked.
 *
 * `GAMELIB_WRITE_STEAMSVC_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-18 candidate
 * in the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import * as verdictModule from 'backend/signInProbe/verdict'
import { SidecarKeyringTokenStore } from 'backend/sidecar/keyringTokenStore'
import type { SteamUser } from 'backend/storeManagers/steam/user'
import type {
  AuthenticatedLease,
  AuthSessionReason
} from 'backend/storeManagers/steam/userTypes'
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

const FAMILY = 'session'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const SESSION_FLOOR = 28

const TOKEN = 'fake-refresh-token-0001'
const STEAM_ID = '76561190000000001'
const STEAM_ID_2 = '76561190000000002'

// ---------------------------------------------------------------------------------------------
// Scripting helpers
// ---------------------------------------------------------------------------------------------

/** A scripted channel reply that rejects with this message. */
class Rejects {
  constructor(readonly message: string) {}
}

/**
 * Scripts `channel` with an ordered queue of replies: a value, a `Rejects`, or a function (its
 * result, possibly a promise, is the reply). The returned list is what is left unused.
 */
function queue(
  p: SteamSvcOracleProfile,
  channel: string,
  replies: unknown[]
): unknown[] {
  const left = [...replies]
  p.scriptRust(channel, (): unknown => {
    if (left.length === 0) {
      throw new Error(`${channel} called more than scripted`)
    }
    const next = left.shift()
    if (next instanceof Rejects) throw new Error(next.message)
    if (typeof next === 'function') return (next as () => unknown)()
    return next
  })
  return left
}

/** Lets fire-and-forget Rust calls (a lease release) settle before the step is closed. */
const settle = (): Promise<void> => new Promise((r) => setImmediate(r))

const acquireOk = (leaseId: number, steamId = STEAM_ID) => ({
  ok: true,
  leaseId,
  steamId
})

const licensesOk = (ids: number[]) => ({
  ok: true,
  result: ids.map((package_id) => ({ package_id }))
})

const SYNTHETIC_ACCOUNT = {
  isLoggedIn: true,
  userData: { username: 'synthetic-user', steamId: STEAM_ID }
}

const shapeLease = (lease: AuthenticatedLease) =>
  lease.ok
    ? {
        ok: true,
        steamId: lease.client.steamID?.getSteamID64() ?? null,
        licenses: lease.client.licenses
      }
    : { ok: false, reason: lease.reason }

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

interface Ctx {
  p: SteamSvcOracleProfile
  user: SteamUser
  /** Closes one step: what was recorded since the last one, the config and the time. */
  step(op: string, input: unknown, result: unknown): void
  /** Scripts a channel with a queue and tracks it for `assertDrained`. */
  script(channel: string, replies: unknown[]): void
  /** Fails the case when a scripted queue was not used up (the script and the TS disagree). */
  assertDrained(): void
}

interface SessionCase {
  id: string
  tag: GateTag
  /** Seeded into `steam_store/config.json`; `null` leaves the file absent. */
  config: Record<string, unknown> | null
  run(ctx: Ctx): Promise<void>
}

const SIGN_IN: GateTag = 'sign-in'
/** Refusals a restart replays: a signed-in account whose token is missing or unreadable, a shutdown. */
const RESTART: GateTag = 'crash-boot-reconcile'

/** Resolves once the case's TS has issued `channel` (a logon is then in flight). */
async function untilCalled(
  p: SteamSvcOracleProfile,
  channel: string
): Promise<void> {
  for (let i = 0; i < 500; i++) {
    if (p.rust.some((r) => r.channel === channel)) return
    await settle()
  }
  throw new Error(`${channel} was never called`)
}

function deferred<T>(): { promise: Promise<T>; resolve: (v: T) => void } {
  let resolve!: (v: T) => void
  const promise = new Promise<T>((r) => {
    resolve = r
  })
  return { promise, resolve }
}

const shapeOpen = (
  lease: Awaited<ReturnType<SteamUser['acquireOpenAuthenticated']>>
) =>
  lease === null
    ? { lease: null }
    : {
        lease: true,
        steamId: lease.client.steamID?.getSteamID64() ?? null,
        licenses: lease.client.licenses
      }

const shapeLive = (user: SteamUser) => {
  const client = user.getClient()
  return client === null
    ? { held: false }
    : {
        held: true,
        steamId: client.steamID?.getSteamID64() ?? null,
        licenses: client.licenses
      }
}

const shapeError = (e: unknown) => ({
  rejected: true,
  message: e instanceof Error ? e.message : String(e),
  steamcmKind: (e as { steamcmKind?: string }).steamcmKind ?? null
})

const productInfoOk = {
  ok: true,
  result: { apps: {}, packages: {}, unknownApps: [], unknownPackages: [] }
}

/** One acquire step on `c.user`, recorded. */
async function acquire(
  c: Ctx,
  reason: AuthSessionReason = 'user-install'
): Promise<AuthenticatedLease> {
  const input = { reason }
  const lease = await c.user.acquireAuthenticated(input)
  await settle()
  c.step('acquireAuthenticated', input, shapeLease(lease))
  return lease
}

/** A credential logon refusal as the Rust session reports it. */
const logonRejected = (kind: string, eresult?: number) => ({
  ok: false,
  refusal: 'logon-rejected',
  logonFailure: { kind, ...(eresult === undefined ? {} : { eresult }) }
})

/** One refused acquire, then the logon failure the user reports. */
async function refusedWithFailure(c: Ctx): Promise<void> {
  const lease = await acquire(c)
  expect(lease.ok).toBe(false)
  c.step('getLogonFailure', {}, { failure: c.user.getLogonFailure() })
}

function credentialRefusalCases(): SessionCase[] {
  return [5, 26, 27, 63].map((eresult) => ({
    id: `session--logon-rejected-eresult-${eresult}`,
    tag: SIGN_IN,
    config: SYNTHETIC_ACCOUNT,
    async run(c) {
      c.p.scriptRust('keyring_get', TOKEN)
      c.script('steamcm_session_acquire', [logonRejected('Refused', eresult)])
      await refusedWithFailure(c)
      c.assertDrained()
    }
  }))
}

function sessionCases(): SessionCase[] {
  return [
    {
      id: 'session--acquire-ok-healthy',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [acquireOk(1)])
        c.script('steamcm_licenses', [licensesOk([10, 20])])
        c.script('steamcm_product_info', [
          {
            ok: true,
            result: {
              apps: { 10: { changenumber: 1 } },
              packages: {},
              unknownApps: [],
              unknownPackages: []
            }
          }
        ])
        c.script('steamcm_session_release', [{ ok: true }])

        const input = { reason: 'user-install' } as const
        const lease = await c.user.acquireAuthenticated(input)
        c.step('acquireAuthenticated', input, shapeLease(lease))
        if (!lease.ok) throw new Error('the tracer acquire must succeed')

        const info = await lease.client.getProductInfo([10], [])
        c.step(
          'client.getProductInfo',
          { apps: [10], packages: [] },
          { apps: Object.keys(info.apps), unknownApps: info.unknownApps }
        )

        lease.release()
        await settle()
        c.step('release', {}, { released: true })
        c.assertDrained()
      }
    },
    // -- the refusals before any Rust call ------------------------------------------------------
    {
      id: 'session--shutting-down',
      tag: RESTART,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        await c.user.releaseForShutdown()
        c.step('releaseForShutdown', {}, { done: true })
        await acquire(c)
        const open = await c.user.acquireOpenAuthenticated('prescreen')
        c.step(
          'acquireOpenAuthenticated',
          { reason: 'prescreen' },
          shapeOpen(open)
        )
        c.step(
          'ensureConnected',
          {},
          { connected: await c.user.ensureConnected() }
        )
        c.step('getClient', {}, shapeLive(c.user))
      }
    },
    {
      id: 'session--not-signed-in',
      tag: SIGN_IN,
      config: { isLoggedIn: false },
      async run(c) {
        await acquire(c)
        c.step('getClient', {}, shapeLive(c.user))
      }
    },
    {
      id: 'session--token-unreadable-timeout',
      tag: RESTART,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.script('keyring_get', [new Rejects('keyring:timeout')])
        await acquire(c)
        // Inside the 120 s failure memo: refused again without a second keyring read.
        await acquire(c)
        c.assertDrained()
      }
    },
    {
      id: 'session--token-absent-sets-credentials-missing',
      tag: RESTART,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.script('keyring_get', [null])
        await acquire(c)
        c.assertDrained()
      }
    },
    // -- the acquire and its refusals -----------------------------------------------------------
    {
      id: 'session--acquire-rejects-client-not-ready',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [
          new Rejects('rustInvoke timed out')
        ])
        await acquire(c)
        c.step('getLogonFailure', {}, { failure: c.user.getLogonFailure() })
        c.assertDrained()
      }
    },
    {
      id: 'session--acquire-refused-without-refusal-field',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [{ ok: false }])
        await acquire(c)
        c.assertDrained()
      }
    },
    {
      id: 'session--logon-rejected-credential',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [logonRejected('AccessDenied', 15)])
        await refusedWithFailure(c)
        c.assertDrained()
      }
    },
    {
      id: 'session--logon-rejected-credential-by-name',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [logonRejected('AccessDenied')])
        await refusedWithFailure(c)
        c.assertDrained()
      }
    },
    ...credentialRefusalCases(),
    {
      id: 'session--logon-rejected-not-credential',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [
          logonRejected('RateLimitExceeded', 84),
          acquireOk(1)
        ])
        c.script('steamcm_licenses', [licensesOk([10])])
        await refusedWithFailure(c)
        // The next acquire clears the recorded failure.
        await acquire(c)
        c.step('getLogonFailure', {}, { failure: c.user.getLogonFailure() })
        c.assertDrained()
      }
    },
    {
      id: 'session--logon-rejected-without-detail',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [
          { ok: false, refusal: 'logon-rejected' }
        ])
        await refusedWithFailure(c)
        c.assertDrained()
      }
    },
    // -- the fences -----------------------------------------------------------------------------
    {
      id: 'session--signout-during-logon',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        const logon = deferred<unknown>()
        c.script('steamcm_session_acquire', [() => logon.promise])
        c.script('steamcm_session_logout', [{ ok: true }])
        c.p.scriptRust('keyring_delete', null)
        c.script('steamcm_session_release', [{ ok: true }])

        const input = { reason: 'user-install' } as const
        const pending = c.user.acquireAuthenticated(input)
        await untilCalled(c.p, 'steamcm_session_acquire')
        await c.user.logout()
        // The logon finishes only now: the lease it opened must not be kept.
        logon.resolve(acquireOk(1))
        const lease = await pending
        await settle()
        c.step(
          'acquireAuthenticated',
          { ...input, signOutWhileLogonPending: true },
          shapeLease(lease)
        )
        c.step('getClient', {}, shapeLive(c.user))
        c.assertDrained()
      }
    },
    {
      id: 'session--shutdown-during-logon',
      tag: RESTART,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        const logon = deferred<unknown>()
        c.script('steamcm_session_acquire', [() => logon.promise])
        c.script('steamcm_session_release', [{ ok: true }])

        const input = { reason: 'user-install' } as const
        const pending = c.user.acquireAuthenticated(input)
        await untilCalled(c.p, 'steamcm_session_acquire')
        await c.user.releaseForShutdown()
        logon.resolve(acquireOk(1))
        const lease = await pending
        await settle()
        c.step(
          'acquireAuthenticated',
          { ...input, shutdownWhileLogonPending: true },
          shapeLease(lease)
        )
        c.assertDrained()
      }
    },
    // -- the licence list -----------------------------------------------------------------------
    {
      id: 'session--licences-unreadable',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [acquireOk(1)])
        c.script('steamcm_licenses', [{ ok: false, kind: 'timeout' }])
        c.script('steamcm_session_release', [{ ok: true }])
        const lease = await acquire(c)
        if (lease.ok) lease.release()
        await settle()
        c.step('release', {}, { released: lease.ok })
        c.assertDrained()
      }
    },
    {
      id: 'session--licences-rejects-client-not-ready',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [acquireOk(1)])
        c.script('steamcm_licenses', [new Rejects('rustInvoke timed out')])
        c.script('steamcm_session_release', [{ ok: true }])
        await acquire(c)
        c.step('getClient', {}, shapeLive(c.user))
        c.assertDrained()
      }
    },
    // -- acquireOpen ----------------------------------------------------------------------------
    {
      id: 'session--acquire-open-none',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.script('steamcm_session_acquire_open', [
          { ok: false },
          { ok: true },
          new Rejects('rustInvoke timed out')
        ])
        for (const shape of ['not-open', 'no-ids', 'rejects']) {
          const open = await c.user.acquireOpenAuthenticated('prescreen')
          c.step(
            'acquireOpenAuthenticated',
            { reason: 'prescreen', scripted: shape },
            shapeOpen(open)
          )
        }
        c.assertDrained()
      }
    },
    {
      id: 'session--acquire-open-reuse',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.script('steamcm_session_acquire_open', [acquireOk(5)])
        c.script('steamcm_licenses', [licensesOk([30])])
        c.script('steamcm_session_release', [{ ok: true }])
        const open = await c.user.acquireOpenAuthenticated('prescreen')
        c.step(
          'acquireOpenAuthenticated',
          { reason: 'prescreen' },
          shapeOpen(open)
        )
        c.step('getClient', {}, shapeLive(c.user))
        open?.release()
        await settle()
        c.step('release', {}, { released: open !== null })
        c.step('getClient', {}, shapeLive(c.user))
        c.assertDrained()
      }
    },
    // -- ensureConnected ------------------------------------------------------------------------
    {
      id: 'session--ensure-connected-open',
      tag: SIGN_IN,
      config: { ...SYNTHETIC_ACCOUNT, credentialsMissing: true },
      async run(c) {
        c.script('steamcm_session_status', [{ connected: true }])
        c.script('steamcm_session_ensure_connected', [{ connected: true }])
        c.step(
          'ensureConnected',
          {},
          { connected: await c.user.ensureConnected() }
        )
        c.assertDrained()
      }
    },
    {
      id: 'session--ensure-connected-closed-acquires',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_status', [{ connected: false }])
        c.script('steamcm_session_acquire', [acquireOk(1)])
        c.script('steamcm_licenses', [licensesOk([10])])
        c.script('steamcm_session_release', [{ ok: true }])
        const connected = await c.user.ensureConnected()
        await settle()
        c.step('ensureConnected', {}, { connected })
        c.assertDrained()
      }
    },
    {
      id: 'session--ensure-connected-status-rejects-acquires',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_status', [
          new Rejects('rustInvoke timed out')
        ])
        c.script('steamcm_session_acquire', [acquireOk(1)])
        c.script('steamcm_licenses', [licensesOk([10])])
        c.script('steamcm_session_release', [{ ok: true }])
        const connected = await c.user.ensureConnected()
        await settle()
        c.step('ensureConnected', {}, { connected })
        c.assertDrained()
      }
    },
    {
      id: 'session--ensure-connected-closed-refused',
      tag: SIGN_IN,
      config: { isLoggedIn: false },
      async run(c) {
        c.script('steamcm_session_status', [{ connected: false }])
        c.step(
          'ensureConnected',
          {},
          { connected: await c.user.ensureConnected() }
        )
        c.assertDrained()
      }
    },
    // -- the lease table ------------------------------------------------------------------------
    {
      id: 'session--two-leases-latest-wins',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [
          acquireOk(1),
          acquireOk(2, STEAM_ID_2)
        ])
        c.script('steamcm_licenses', [licensesOk([10]), licensesOk([20])])
        c.script('steamcm_product_info', [productInfoOk, productInfoOk])
        c.script('steamcm_session_release', [{ ok: true }, { ok: true }])

        const first = await acquire(c)
        const second = await acquire(c)
        const live = c.user.getClient()
        if (!first.ok || !second.ok || !live) throw new Error('leases expected')
        c.step('getClient', {}, shapeLive(c.user))

        await live.getProductInfo([1], [])
        c.step('liveClient.getProductInfo', { apps: [1] }, { via: 'latest' })

        second.release()
        await settle()
        c.step('release', { lease: 2 }, { released: true })

        await live.getProductInfo([2], [])
        c.step('liveClient.getProductInfo', { apps: [2] }, { via: 'first' })
        c.step('getClient', {}, shapeLive(c.user))

        first.release()
        await settle()
        c.step('release', { lease: 1 }, { released: true })
        c.step('getClient', {}, shapeLive(c.user))
        c.assertDrained()
      }
    },
    {
      id: 'session--no-lease-unknown',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [acquireOk(1)])
        c.script('steamcm_licenses', [licensesOk([10])])
        c.script('steamcm_session_release', [{ ok: true }])

        c.step('getClient', {}, shapeLive(c.user))
        const lease = await acquire(c)
        const live = c.user.getClient()
        if (!lease.ok || !live) throw new Error('a lease expected')
        lease.release()
        await settle()
        c.step('release', {}, { released: true })
        c.step('getClient', {}, shapeLive(c.user))
        // A live client taken while the lease was held now has none to resolve.
        let outcome: unknown
        try {
          await live.getProductInfo([1], [])
          outcome = { rejected: false }
        } catch (e) {
          outcome = shapeError(e)
        }
        c.step('staleLiveClient.getProductInfo', { apps: [1] }, outcome)
        c.assertDrained()
      }
    },
    {
      id: 'session--with-token-override',
      tag: SIGN_IN,
      // Signed out and no keyring script: the override skips both.
      config: null,
      async run(c) {
        c.script('steamcm_session_acquire', [acquireOk(1)])
        c.script('steamcm_licenses', [licensesOk([10])])
        c.script('steamcm_session_release', [{ ok: true }])
        const input = { reason: 'login' } as const
        const lease = await c.user.acquireAuthenticatedWithToken(
          input,
          'fake-refresh-token-0002'
        )
        c.step('acquireAuthenticatedWithToken', input, shapeLease(lease))
        if (lease.ok) lease.release()
        await settle()
        c.step('release', {}, { released: lease.ok })
        c.assertDrained()
      }
    }
  ]
}

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

async function runCase(c: SessionCase): Promise<GoldenCase> {
  return withSteamSvcOracleProfile(async (p) => {
    const seedConfig = c.config === null ? null : seedSteamConfig(p, c.config)

    // A call-through spy: the real verdict runs, and its call is noted as an outcome.
    const realApply = verdictModule.applySignInVerdict
    const spy = jest
      .spyOn(verdictModule, 'applySignInVerdict')
      .mockImplementation(((deps, store, outcome, epochAtStart) => {
        const result = realApply(deps, store, outcome, epochAtStart)
        p.recordOutcome(
          'applySignInVerdict',
          store,
          outcome,
          epochAtStart,
          result
        )
        return result
      }) as typeof realApply)

    try {
      const steamSession = createTestSteamSession()
      const user = createTestSteamUser({
        stores: p.stores,
        steamSession,
        signIn: p.signIn,
        tokenStore: createTestTokenStoreSlot(
          new SidecarKeyringTokenStore(p.requestRustInvoke)
        ),
        sendFrontendMessage: ((channel: string, ...args: unknown[]) => {
          p.emits.push({
            channel,
            args: JSON.parse(JSON.stringify(args)) as unknown[]
          })
          return true
        }) as never,
        rustInvoke: { requestRustInvoke: p.requestRustInvoke }
      })

      const steps: GoldenStep[] = []
      const queues: Array<[string, unknown[]]> = []
      const ctx: Ctx = {
        p,
        user,
        step: (op, input, result) =>
          void steps.push(recordStep(p, op, input, result)),
        script: (channel, replies) =>
          void queues.push([channel, queue(p, channel, replies)]),
        assertDrained: () => {
          for (const [channel, left] of queues) {
            expect({ channel, unused: left.length }).toEqual({
              channel,
              unused: 0
            })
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
    } finally {
      spy.mockRestore()
    }
  })
}

// ---------------------------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------------------------

describe('steam services oracle: session', () => {
  const cases = sessionCases()
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(
    cases.filter((c) => !retired.has(c.id)).map((c) => [c.id, c] as const)
  )('%s', async (_id, c) => {
    const golden = await runCase(c)
    writeOrCompareGolden(FAMILY, c.id, golden, MODE)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    const ids = cases.map((c) => c.id)
    syncManifest(FAMILY, ids, SESSION_FLOOR, MODE)
    assertManifest(FAMILY, ids, SESSION_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, SESSION_FLOOR)
  })
})

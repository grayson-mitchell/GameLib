/**
 * The Steam redeem oracle (90-04, D-14, D-11): the registered `redeemSteamKey` handler and
 * `redeemKey` recorded from the real TypeScript before the Rust redeem port (90-12) replaces them.
 * What a golden pins: every `EPurchaseResult` bucket (a non-OK `steamcm_redeem_key` reply becomes a
 * rejection carrying the purchase verdict, which `classifyPurchaseResult` buckets), a transport
 * failure (no verdict: `redeem-failed`), not-connected, the ambiguous result (the socket died after
 * the request left) with and without a pre-redeem licence list, and the trust boundary.
 *
 * An ambiguous redeem is NEVER resent (Pitfall 5, T-90-10): the first lease's licence list is the
 * pre-redeem snapshot, a second lease's list verifies it, and a package id the snapshot lacks answers
 * `success` with `{ '<id>': '' }`. Every ambiguous case therefore records exactly one
 * `steamcm_redeem_key`, and the test asserts it.
 *
 * The key is the synthetic `AAAAA-BBBBB-CCCCC` and never reaches a log line (T-90-09, Pitfall 7): each
 * step captures every logger call made while it ran and the test fails when one contains the key; the
 * golden records only that the check held (`keyFreeLogs`), never the lines.
 *
 * The boundary is driven end to end: `validateInbound` (the zod verdict the sidecar applies before a
 * handler runs) and, where the handler would still see the payload, the handler itself, which carries
 * its own check (`invalid-request`).
 *
 * `GAMELIB_WRITE_STEAMSVC_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-18 candidate
 * in the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import * as logger from 'backend/logger'
import { SidecarKeyringTokenStore } from 'backend/sidecar/keyringTokenStore'
import {
  formatRejectionLog,
  validateInbound
} from 'backend/sidecar/ipcValidation'
import {
  registerSteamAuthFlows,
  type SteamAuthFlowDeps
} from 'backend/sidecar/steamAuthFlowRegistration'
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

const FAMILY = 'redeem'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const REDEEM_FLOOR = 23

const TOKEN = 'fake-refresh-token-0001'
const KEY = 'AAAAA-BBBBB-CCCCC'
const STEAM_ID = '76561190000000001'

const REDEEM_ERRORS: GateTag = 'redeem-errors'

/** A scripted channel reply that rejects with this error. */
class Rejects {
  constructor(readonly error: Error) {}
}

/** Lets fire-and-forget Rust calls (a lease release) settle before the step is closed. */
const settle = (): Promise<void> => new Promise((r) => setImmediate(r))

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

type Handler = (event: unknown, ...args: unknown[]) => Promise<unknown>

interface Ctx {
  p: SteamSvcOracleProfile
  /** Scripts a channel with an ordered queue of replies (a value or a `Rejects`). */
  script(channel: string, replies: unknown[]): void
  /**
   * One redeem through the sidecar's path: the zod verdict first, then the handler when the verdict
   * is ok. Records one step whose result carries the answer and the key-free check.
   */
  redeem(payload: unknown): Promise<void>
  /** Validates `payload` and, regardless of the verdict, runs the handler on it directly. */
  boundary(payload: unknown): Promise<void>
  /** Validates `payload` only (the handler would accept it, so it is not driven). */
  validateOnly(payload: unknown): void
  /** How many `steamcm_redeem_key` calls the case made so far. */
  redeemCalls(): number
  assertDrained(): void
}

interface RedeemCase {
  id: string
  tag: GateTag
  config: Record<string, unknown> | null
  run(ctx: Ctx): Promise<void>
}

const SYNTHETIC_ACCOUNT = {
  isLoggedIn: true,
  userData: { username: 'synthetic-user', steamId: STEAM_ID }
}

const acquireOk = (leaseId: number) => ({
  ok: true,
  leaseId,
  steamId: STEAM_ID
})

const licensesOk = (ids: number[]) => ({
  ok: true,
  result: ids.map((package_id) => ({ package_id }))
})

/** A `steamcm_redeem_key` reply: the CM answered with this purchase verdict. */
const redeemReply = (
  eresult: number,
  purchaseResultDetails: number,
  packageList: Record<string, string> = {}
) => ({ ok: true, result: { eresult, purchaseResultDetails, packageList } })

const ambiguous = { ok: false, kind: 'ambiguous' }

const PAYLOAD = { store: 'steam', key: KEY }

/** Scripts the session for one lease and the redeem reply, then runs the valid payload. */
async function simple(c: Ctx, reply: unknown): Promise<void> {
  c.p.scriptRust('keyring_get', TOKEN)
  c.script('steamcm_session_acquire', [acquireOk(1)])
  c.script('steamcm_licenses', [licensesOk([1])])
  c.script('steamcm_redeem_key', [reply])
  c.script('steamcm_session_release', [{ ok: true }])
  await c.redeem(PAYLOAD)
  c.assertDrained()
}

/** One case per `EPurchaseResult` that the CM answers with (a non-OK eresult carries the verdict). */
function bucketCase(name: string, purchaseResultDetails: number): RedeemCase {
  return {
    id: `redeem--${name}`,
    tag: REDEEM_ERRORS,
    config: SYNTHETIC_ACCOUNT,
    run: (c) => simple(c, redeemReply(2, purchaseResultDetails))
  }
}

function redeemCases(): RedeemCase[] {
  return [
    {
      id: 'redeem--ok',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      run: (c) => simple(c, redeemReply(1, 0, { '777': 'Synthetic Game' }))
    },
    bucketCase('already-owned', 9),
    bucketCase('on-cooldown', 53),
    bucketCase('invalid-key', 14),
    bucketCase('duplicated-key', 15),
    bucketCase('region-locked', 13),
    bucketCase('base-game-required', 24),
    bucketCase('unknown', -1),
    bucketCase('other-code', 2),
    // A rejection carrying a numeric verdict (an Error property, as the old library set it).
    {
      id: 'redeem--rejection-with-purchase-result',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      run: (c) =>
        simple(
          c,
          new Rejects(
            Object.assign(new Error('steamcm redeem rejected'), {
              purchaseResultDetails: 53
            })
          )
        )
    },
    // A rejection with no verdict: a transport failure, never read as an invalid key.
    {
      id: 'redeem--rejection-without-purchase-result',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      run: (c) => simple(c, new Rejects(new Error('rustInvoke timed out')))
    },
    {
      id: 'redeem--op-failure-without-purchase-result',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      run: (c) => simple(c, { ok: false, kind: 'eresult', eresult: 2 })
    },
    {
      id: 'redeem--not-connected',
      tag: REDEEM_ERRORS,
      // Signed out: the acquire is refused before any keyring read or Rust call.
      config: { isLoggedIn: false },
      async run(c) {
        await c.redeem(PAYLOAD)
        expect(c.redeemCalls()).toBe(0)
      }
    },
    // -- the ambiguous result: never resent -----------------------------------------------------
    {
      id: 'redeem--ambiguous-no-prelist',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [acquireOk(1)])
        // The first lease's licence list is unreadable: nothing to verify against.
        c.script('steamcm_licenses', [{ ok: false, kind: 'timeout' }])
        c.script('steamcm_redeem_key', [ambiguous])
        c.script('steamcm_session_release', [{ ok: true }])
        await c.redeem(PAYLOAD)
        expect(c.redeemCalls()).toBe(1)
        c.assertDrained()
      }
    },
    {
      id: 'redeem--ambiguous-verified-new-package',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [acquireOk(1), acquireOk(2)])
        c.script('steamcm_licenses', [licensesOk([1]), licensesOk([1, 777])])
        c.script('steamcm_redeem_key', [ambiguous])
        c.script('steamcm_session_release', [{ ok: true }, { ok: true }])
        await c.redeem(PAYLOAD)
        expect(c.redeemCalls()).toBe(1)
        c.assertDrained()
      }
    },
    {
      id: 'redeem--ambiguous-no-new-package',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [acquireOk(1), acquireOk(2)])
        c.script('steamcm_licenses', [licensesOk([1]), licensesOk([1])])
        c.script('steamcm_redeem_key', [ambiguous])
        c.script('steamcm_session_release', [{ ok: true }, { ok: true }])
        await c.redeem(PAYLOAD)
        expect(c.redeemCalls()).toBe(1)
        c.assertDrained()
      }
    },
    {
      id: 'redeem--ambiguous-verify-lease-refused',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [
          acquireOk(1),
          { ok: false, refusal: 'client-not-ready' }
        ])
        c.script('steamcm_licenses', [licensesOk([1])])
        c.script('steamcm_redeem_key', [ambiguous])
        c.script('steamcm_session_release', [{ ok: true }])
        await c.redeem(PAYLOAD)
        expect(c.redeemCalls()).toBe(1)
        c.assertDrained()
      }
    },
    {
      id: 'redeem--ambiguous-verify-licences-unknown',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [acquireOk(1), acquireOk(2)])
        c.script('steamcm_licenses', [
          licensesOk([1]),
          { ok: false, kind: 'timeout' }
        ])
        c.script('steamcm_redeem_key', [ambiguous])
        c.script('steamcm_session_release', [{ ok: true }, { ok: true }])
        await c.redeem(PAYLOAD)
        expect(c.redeemCalls()).toBe(1)
        c.assertDrained()
      }
    },
    // -- the trust boundary ---------------------------------------------------------------------
    {
      id: 'redeem--malformed-store',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        await c.boundary({ store: 'gog', key: KEY })
        expect(c.redeemCalls()).toBe(0)
      }
    },
    {
      id: 'redeem--empty-key',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        await c.boundary({ store: 'steam', key: '' })
        expect(c.redeemCalls()).toBe(0)
      }
    },
    {
      id: 'redeem--non-string-key',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        await c.boundary({ store: 'steam', key: 12345 })
        expect(c.redeemCalls()).toBe(0)
      }
    },
    {
      id: 'redeem--null-payload',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        await c.boundary(null)
        expect(c.redeemCalls()).toBe(0)
      }
    },
    {
      id: 'redeem--zod-only-rejections',
      tag: REDEEM_ERRORS,
      config: SYNTHETIC_ACCOUNT,
      run(c) {
        // The handler's own check would let these through; the sidecar's schema refuses them first.
        c.validateOnly({ store: 'steam', key: KEY, extra: 1 })
        c.validateOnly({ store: 'steam', key: 'K'.repeat(65) })
        expect(c.redeemCalls()).toBe(0)
        return Promise.resolve()
      }
    }
  ]
}

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

const LOG_FUNCTIONS = [
  'logDebug',
  'logInfo',
  'logWarning',
  'logError',
  'logInfoSettled',
  'logErrorSettled',
  'logLine'
] as const

async function runCase(c: RedeemCase): Promise<GoldenCase> {
  return withSteamSvcOracleProfile(async (p) => {
    const seedConfig = c.config === null ? null : seedSteamConfig(p, c.config)

    // Every logger call a step makes, as one string, for the key-free check. The calls are captured,
    // not written: the logger module is the one seam a log line leaves through.
    let logged: string[] = []
    const spies = LOG_FUNCTIONS.map((name) =>
      jest.spyOn(logger, name).mockImplementation(((...args: unknown[]) => {
        logged.push(
          JSON.stringify(args, (_k, v: unknown) =>
            v instanceof Error ? `${v.name}: ${v.message}` : v
          )
        )
        return Promise.resolve()
      }) as never)
    )

    try {
      const user = createTestSteamUser({
        stores: p.stores,
        steamSession: createTestSteamSession(),
        signIn: p.signIn,
        tokenStore: createTestTokenStoreSlot(
          new SidecarKeyringTokenStore(p.requestRustInvoke)
        ),
        sendFrontendMessage: (() => true) as never,
        rustInvoke: { requestRustInvoke: p.requestRustInvoke }
      })

      // The registered handler, exactly as the sidecar boot registers it.
      const handlers = new Map<string, Handler>()
      registerSteamAuthFlows({
        ipc: {
          handle: (channel: string, handler: unknown) =>
            void handlers.set(channel, handler as Handler),
          on: () => undefined
        },
        stores: p.stores,
        steamUser: user,
        managers: { library: {} },
        host: {},
        signInProbe: p.signIn
      } as unknown as SteamAuthFlowDeps)
      const handler = handlers.get('redeemSteamKey')
      if (!handler) throw new Error('redeemSteamKey was not registered')

      const steps: GoldenStep[] = []
      const queues: Array<[string, unknown[]]> = []
      let redeemCalls = 0

      /** The zod verdict the sidecar applies before a handler runs. */
      const verdict = (payload: unknown) => {
        const v = validateInbound('redeemSteamKey', 'invoke', [payload])
        return v.ok
          ? { ok: true as const }
          : { ok: false as const, rejection: formatRejectionLog('invoke', v) }
      }

      /** Closes a step after asserting that no log line made since the last step holds the key. */
      const closeStep = async (
        op: string,
        input: unknown,
        result: Record<string, unknown>
      ): Promise<void> => {
        await settle()
        if (op === 'redeemSteamKey') {
          // Every redeem path logs a status line: an empty capture would make the check below vacuous.
          expect({ op, captured: logged.length > 0 }).toEqual({
            op,
            captured: true
          })
        }
        const leaked = logged.filter((line) => line.includes(KEY))
        expect({ op, leakedLogLines: leaked.length }).toEqual({
          op,
          leakedLogLines: 0
        })
        logged = []
        steps.push(recordStep(p, op, input, { ...result, keyFreeLogs: true }))
      }

      const ctx: Ctx = {
        p,
        script: (channel, replies) => {
          const left = [...replies]
          queues.push([channel, left])
          p.scriptRust(channel, (): unknown => {
            if (left.length === 0) {
              throw new Error(`${channel} called more than scripted`)
            }
            if (channel === 'steamcm_redeem_key') redeemCalls++
            const next = left.shift()
            if (next instanceof Rejects) throw next.error
            return next
          })
        },
        async redeem(payload) {
          const v = verdict(payload)
          if (!v.ok) throw new Error('the case payload must pass the schema')
          const answer = await handler(undefined, payload)
          await closeStep('redeemSteamKey', payload, {
            validated: true,
            answer
          })
        },
        async boundary(payload) {
          const v = verdict(payload)
          await closeStep('validateInbound', payload, { verdict: v })
          // The handler carries its own check: record what it answers when the schema is bypassed.
          const answer = await handler(undefined, payload)
          await closeStep('redeemSteamKey.handlerOnly', payload, { answer })
        },
        validateOnly(payload) {
          const v = verdict(payload)
          expect(v.ok).toBe(false)
          steps.push(
            recordStep(p, 'validateInbound', payload, {
              verdict: v,
              keyFreeLogs: true
            })
          )
        },
        redeemCalls: () => redeemCalls,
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
      // `validateOnly` never awaited a step: the same check, over everything logged since.
      expect(logged.filter((line) => line.includes(KEY))).toEqual([])
      return {
        family: FAMILY,
        case: c.id,
        tag: c.tag,
        platform: p.platform,
        seed: { config: seedConfig, metadata: null, files: {} },
        steps
      }
    } finally {
      for (const spy of spies) spy.mockRestore()
    }
  })
}

// ---------------------------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------------------------

describe('steam services oracle: redeem', () => {
  const cases = redeemCases()
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(
    cases.filter((c) => !retired.has(c.id)).map((c) => [c.id, c] as const)
  )('%s', async (_id, c) => {
    const golden = await runCase(c)
    writeOrCompareGolden(FAMILY, c.id, golden, MODE)
  })

  it('records every ambiguous case with exactly one steamcm_redeem_key', async () => {
    const ambiguousCases = cases.filter((c) =>
      c.id.startsWith('redeem--ambiguous-')
    )
    expect(ambiguousCases.length).toBeGreaterThanOrEqual(3)
    for (const c of ambiguousCases) {
      const golden = await runCase(c)
      const calls = golden.steps.flatMap((s) =>
        s.rust.filter((r) => r.channel === 'steamcm_redeem_key')
      )
      expect({ id: c.id, calls: calls.length }).toEqual({ id: c.id, calls: 1 })
    }
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    const ids = cases.map((c) => c.id)
    syncManifest(FAMILY, ids, REDEEM_FLOOR, MODE)
    assertManifest(FAMILY, ids, REDEEM_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, REDEEM_FLOOR)
  })
})

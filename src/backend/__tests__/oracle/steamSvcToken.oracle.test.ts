/**
 * The Steam token oracle (90-01, D-14, D-10): the refresh-token read cache the Rust token source
 * (90-07) must reproduce, recorded from the real TypeScript before any port exists.
 *
 * The code under test is the real one: `SidecarKeyringTokenStore` (the Steam slot store, with its
 * process-lifetime success cache, in-flight dedupe, 120 s failure memo and epoch invalidation) read
 * through `readTokenOutcome`, driven over a scripted `requestRustInvoke`. What a case records, per
 * step, is the outcome and the keyring calls (op, slot, value, pinned-clock time, reply or
 * rejection): the call list is what "no new Keychain prompt" means in practice, because a call that
 * is not issued cannot prompt (Pitfall 3, D-10).
 *
 * `GAMELIB_WRITE_STEAMSVC_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-18 candidate in
 * the plan's SUMMARY; it is never fixed inside a golden diff. Every secret is the synthetic
 * `fake-refresh-token-0001`.
 */
import { SidecarKeyringTokenStore } from 'backend/sidecar/keyringTokenStore'
import {
  readTokenOutcome,
  type TokenReadOutcome
} from 'backend/storeManagers/steam/tokenStore'
import {
  assertManifest,
  expectEmptyCasesToFail,
  recordStep,
  retiredCases,
  steamSvcGoldenMode,
  syncManifest,
  withSteamSvcOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenCase,
  type GoldenStep
} from 'backend/testUtils/steamServicesOracle/harness'

const FAMILY = 'token'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const TOKEN_FLOOR = 27

const TOKEN = 'fake-refresh-token-0001'
const SLOT = 'steam-refresh-token'

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

/** What the next call of one keyring channel does. */
type KeyringScript =
  | { reply: string | null }
  | { reject: string }
  /** The reply is held until the case releases it, so a read stays in flight. */
  | { deferred: string | null }
  /** Held the same way, then rejected with this message on release. */
  | { deferredReject: string }

type TokenOp = (
  | { op: 'read'; context?: string }
  | { op: 'readConcurrent'; n: number }
  | { op: 'write'; token: string }
  | { op: 'clear' }
  | { op: 'invalidate' }
  /**
   * Starts a read, invalidates the cache while its `keyring_get` is in flight, then releases it.
   * With `readAgain`, a second read is issued after the invalidation and before the release: it
   * must not join the superseded fetch, and its result is recorded beside the first's.
   */
  | { op: 'readInvalidateRelease'; readAgain?: boolean }
) & {
  /** Moves the pinned clock forward this many ms before the op runs. */
  afterMs?: number
}

interface TokenCase {
  id: string
  tag: GateTag
  /** The queue of `keyring_get` behaviours, one per call in order. */
  get?: KeyringScript[]
  /** `keyring_set` / `keyring_delete`: default is a successful void reply. */
  set?: KeyringScript[]
  delete?: KeyringScript[]
  steps: TokenOp[]
}

const caseOf = (
  id: string,
  steps: TokenOp[],
  extra: Partial<Pick<TokenCase, 'get' | 'set' | 'delete' | 'tag'>> = {}
): TokenCase => ({ id: `token--${id}`, tag: 'sign-in', steps, ...extra })

const read = (afterMs?: number): TokenOp => ({
  op: 'read',
  ...(afterMs !== undefined ? { afterMs } : {})
})

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

function tokenCases(): TokenCase[] {
  const TIMEOUT = 'keyring:timeout'
  const UNAVAILABLE = 'keyring:unavailable:Platform secure storage failure'
  const fail = (reject: string): KeyringScript => ({ reject })
  const ok: KeyringScript = { reply: TOKEN }
  const none: KeyringScript = { reply: null }
  return [
    // The tracer: one read of a stored token through the real slot store: one keyring_get.
    caseOf('present-read', [read()], { get: [ok] }),

    // The three outcomes of one read, and how a failure is classified.
    caseOf('absent-read', [read()], { get: [none] }),
    caseOf('unreadable-timeout', [read()], { get: [fail(TIMEOUT)] }),
    caseOf('unreadable-unavailable', [read()], { get: [fail(UNAVAILABLE)] }),
    caseOf('rustinvoke-timeout-is-timeout', [read()], {
      get: [fail('rustInvoke timed out after 60000ms')]
    }),
    caseOf('unknown-slot-is-unavailable', [read()], {
      get: [fail('keyring:unknown-slot')]
    }),

    // Pitfall 3: N concurrent readers are one keyring read (one Keychain prompt at most).
    caseOf('concurrent-readers-one-read', [{ op: 'readConcurrent', n: 5 }], {
      get: [ok]
    }),
    caseOf(
      'concurrent-readers-failure-one-read',
      [{ op: 'readConcurrent', n: 3 }],
      { get: [fail(TIMEOUT)] }
    ),

    // A success, present or absent, is cached for the life of the process.
    caseOf('success-cached', [read(), read(10 * 60 * 1000)], { get: [ok] }),
    caseOf('absent-cached', [read(), read(10 * 60 * 1000)], { get: [none] }),

    // The 120 s failure memo: inside the window no get, at or after it one get.
    caseOf('failure-memo-inside-window', [read(), read(119_000)], {
      get: [fail(TIMEOUT)]
    }),
    caseOf('failure-memo-one-ms-before-expiry', [read(), read(119_999)], {
      get: [fail(TIMEOUT)]
    }),
    caseOf('failure-memo-exact-boundary', [read(), read(120_000)], {
      get: [fail(TIMEOUT), ok]
    }),
    caseOf('failure-memo-expired', [read(), read(120_001)], {
      get: [fail(TIMEOUT), ok]
    }),
    // A memo hit answers with the class of the failure that armed it.
    caseOf('failure-memo-keeps-unavailable-reason', [read(), read(1000)], {
      get: [fail(UNAVAILABLE)]
    }),
    // A success after the window caches and clears the memo.
    caseOf(
      'failure-then-recovery-cached',
      [read(), read(120_001), read(60_000)],
      { get: [fail(TIMEOUT), ok] }
    ),

    // Epoch invalidation: a read in flight when the cache is invalidated never repopulates it.
    caseOf(
      'epoch-invalidation-drops-inflight',
      [{ op: 'readInvalidateRelease' }, read()],
      { get: [{ deferred: TOKEN }, ok] }
    ),
    caseOf(
      'epoch-invalidation-inflight-failure-arms-no-memo',
      [{ op: 'readInvalidateRelease' }, read()],
      { get: [{ deferredReject: TIMEOUT }, ok] }
    ),
    caseOf(
      'epoch-invalidation-new-read-does-not-join',
      [{ op: 'readInvalidateRelease', readAgain: true }, read()],
      { get: [{ deferred: TOKEN }, ok] }
    ),

    // Write and clear invalidate before the keyring call; success repopulates the cache.
    caseOf('write-then-read', [{ op: 'write', token: TOKEN }, read()], {
      get: []
    }),
    caseOf('clear-then-read', [{ op: 'clear' }, read()], { get: [] }),
    caseOf(
      'write-clears-failure-memo',
      [read(), { op: 'write', token: TOKEN }, read()],
      { get: [fail(TIMEOUT)] }
    ),
    caseOf('clear-clears-failure-memo', [read(), { op: 'clear' }, read()], {
      get: [fail(TIMEOUT)]
    }),
    caseOf(
      'invalidate-drops-success-cache',
      [read(), { op: 'invalidate' }, read()],
      { get: [ok, ok] }
    ),
    caseOf(
      'invalidate-drops-failure-memo',
      [read(), { op: 'invalidate' }, read()],
      { get: [fail(TIMEOUT), ok] }
    ),
    // A failed write or delete leaves the cache invalidated, never guessed.
    caseOf(
      'failed-write-leaves-invalidated',
      [read(), { op: 'write', token: TOKEN }, read()],
      { get: [ok, ok], set: [fail(UNAVAILABLE)] }
    ),
    caseOf(
      'failed-clear-leaves-invalidated',
      [read(), { op: 'clear' }, read()],
      { get: [ok, ok], delete: [fail(UNAVAILABLE)] }
    )
  ]
}

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

async function runCase(c: TokenCase): Promise<GoldenCase> {
  return withSteamSvcOracleProfile(async (p) => {
    const store = new SidecarKeyringTokenStore(p.requestRustInvoke)
    const queues = {
      keyring_get: [...(c.get ?? [])],
      keyring_set: [...(c.set ?? [])],
      keyring_delete: [...(c.delete ?? [])]
    }
    const held: Array<() => void> = []
    const faults: string[] = []

    const script = (channel: keyof typeof queues, defaultVoid: boolean) => {
      p.scriptRust(channel, (): unknown => {
        const next = queues[channel].shift()
        if (!next) {
          if (defaultVoid) return null
          faults.push(`${c.id}: ${channel} was called more often than scripted`)
          return null
        }
        if ('reject' in next) throw new Error(next.reject)
        if ('deferred' in next) {
          const value = next.deferred
          return new Promise<string | null>((resolve) => {
            held.push(() => resolve(value))
          })
        }
        if ('deferredReject' in next) {
          const message = next.deferredReject
          return new Promise<string | null>((_resolve, reject) => {
            held.push(() => reject(new Error(message)))
          })
        }
        return next.reply
      })
    }
    script('keyring_get', false)
    script('keyring_set', true)
    script('keyring_delete', true)

    const steps: GoldenStep[] = []
    for (const op of c.steps) {
      if (op.afterMs !== undefined) p.advance(op.afterMs)
      let result: unknown = null
      switch (op.op) {
        case 'read':
          result = await readTokenOutcome(store, op.context)
          break
        case 'readConcurrent':
          result = await Promise.all(
            Array.from({ length: op.n }, () => readTokenOutcome(store))
          )
          break
        case 'write':
          await store.setToken(op.token)
          break
        case 'clear':
          await store.clearToken()
          break
        case 'invalidate':
          store.invalidateCache()
          break
        case 'readInvalidateRelease': {
          const pending: Promise<TokenReadOutcome> = readTokenOutcome(store)
          // The slot store issues its keyring_get synchronously, so the reply is already held.
          const release = held.shift()
          if (!release) faults.push(`${c.id}: no keyring_get reply was held`)
          store.invalidateCache()
          const again = op.readAgain ? readTokenOutcome(store) : undefined
          release?.()
          const first = await pending
          result = again ? { first, second: await again } : first
          break
        }
      }
      steps.push(recordStep(p, op.op, op, result))
    }
    expect(faults).toEqual([])
    for (const [channel, queue] of Object.entries(queues)) {
      expect({ channel, unused: queue.length }).toEqual({ channel, unused: 0 })
    }
    return {
      family: FAMILY,
      case: c.id,
      tag: c.tag,
      platform: p.platform,
      seed: { config: null, metadata: null, files: {} },
      steps
    }
  })
}

/** T-90-01: the only secret a golden may carry is the synthetic token. */
function assertOnlySyntheticSecrets(golden: GoldenCase): void {
  for (const step of golden.steps) {
    for (const call of step.keyring) {
      for (const value of [call.value, call.reply]) {
        if (typeof value === 'string') expect(value).toBe(TOKEN)
      }
      expect(call.slot).toBe(SLOT)
    }
  }
}

// ---------------------------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------------------------

describe('steam services oracle: token', () => {
  const cases = tokenCases()
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(
    cases.filter((c) => !retired.has(c.id)).map((c) => [c.id, c] as const)
  )('%s', async (_id, c) => {
    const golden = await runCase(c)
    assertOnlySyntheticSecrets(golden)
    writeOrCompareGolden(FAMILY, c.id, golden, MODE)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    const ids = cases.map((c) => c.id)
    syncManifest(FAMILY, ids, TOKEN_FLOOR, MODE)
    assertManifest(FAMILY, ids, TOKEN_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, TOKEN_FLOOR)
  })
})

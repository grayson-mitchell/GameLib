/**
 * 92.2-05 (D-13, D-22): the sign-in probe's behaviour, recorded from the deployed TypeScript as goldens the Rust
 * `gamelib-signin` crate (92.2-08, 92.2-11) replays.
 *
 * Five families under `src-tauri/crates/gamelib-signin/tests/fixtures/golden/`:
 *   verdict   `applySignInVerdict` over every store x prior flag x outcome x epoch (the decide table)
 *   epochs    `createSignInEpochs` capture, isCurrent, bump and observeExternal sequences
 *   outcomes  `createSignInProbeOutcomes` record, publish, note and the registered getter
 *   pass      `runSignInProbePass` and the single-flight, edge-gated pass owner on a fake clock, plus the Rust-answer
 *             narrowing of `probeGogSession` and `probeLegendarySession`
 *
 * The inputs are scripts written here (a store's flags, a probe's delay and answer, a step at a fake millisecond). The
 * expectations are never typed: `GAMELIB_WRITE_SIGNIN_GOLDEN=1` records what the real TypeScript did, and the default
 * compares. Nothing is module-mocked: the verdict, the epochs, the outcomes and the pass are the real modules over
 * plain-function doubles, so the Jest ratchet that counts module mocks is unchanged.
 */
import type { SendFrontendMessage } from 'backend/host/frontendMessage'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { createIpcRegistry } from 'backend/sidecar/ipcRegistry'
import type { SignInProbeOutcome, SignInStore } from 'common/signInState'
import { SIGN_IN_STORES } from 'common/signInState'
import { createSignInProbeOutcomes } from '../../outcomes'
import {
  createSignInProbePass,
  runSignInProbePass,
  SIGN_IN_PROBE_BOUND_MS
} from '../../pass'
import type {
  SignInProbeDeps,
  SignInProbePassDeps,
  SignInProbeRegistration
} from '../../pass'
import {
  probeGogSession,
  probeLegendarySession,
  SIGN_IN_PROBE_ABORT_IDS
} from '../../runnerProbes'
import { createSignInEpochs } from '../../sessionEpoch'
import { applySignInVerdict } from '../../verdict'
import type { VerdictStore } from '../../verdict'
import { makeFakeSignInStores } from '../fakeFlagStore'
import {
  assertManifest,
  expectEmptyCasesToFail,
  SIGNIN_FIXTURES_ROOT,
  syncManifest,
  writeOrCompareGolden
} from './goldenIo'
import type { GoldenOptions } from './goldenIo'

const OPTIONS: GoldenOptions = { root: SIGNIN_FIXTURES_ROOT }

/** The case count each family must keep (the MANIFEST floor equals it; the test carries its own copy). */
const FLOORS = { verdict: 72, epochs: 10, outcomes: 14, pass: 73 }

interface OracleCase {
  id: string
  run: () => unknown
}

function registerFamily(
  family: keyof typeof FLOORS,
  cases: readonly OracleCase[]
): void {
  describe(`${family} goldens`, () => {
    const ids = cases.map((c) => c.id)

    it('has cases at or above the floor, and the MANIFEST agrees', () => {
      assertManifest(family, ids, FLOORS[family], OPTIONS)
      syncManifest(family, ids, FLOORS[family], OPTIONS)
    })

    it('fails the floor guard for an empty case list', () => {
      expectEmptyCasesToFail(family, FLOORS[family], OPTIONS)
    })

    it.each(cases.map((c) => [c.id, c] as const))('%s', async (_id, oracle) => {
      writeOrCompareGolden(family, oracle.id, await oracle.run(), OPTIONS)
    })
  })
}

afterEach(() => {
  jest.useRealTimers()
})

// ---------------------------------------------------------------------------------------------------------------------
// verdict: the whole decide table (verdict.test.ts)
// ---------------------------------------------------------------------------------------------------------------------

const VERDICT_STORES: readonly VerdictStore[] = SIGN_IN_STORES.filter(
  (store): store is VerdictStore => store !== 'humble'
)
const FLAG_KEY: Record<VerdictStore, 'expired' | 'credentialsMissing'> = {
  legendary: 'expired',
  gog: 'expired',
  nile: 'expired',
  steam: 'credentialsMissing'
}
const PRIORS = ['absent', 'false', 'true'] as const
const OUTCOMES: readonly SignInProbeOutcome[] = [
  'healthy',
  'expired',
  'unknown'
]

function verdictCase(
  store: VerdictStore,
  prior: (typeof PRIORS)[number],
  outcome: SignInProbeOutcome,
  epochMoved: boolean
): OracleCase {
  const id = `${store}-${prior}-${outcome}-${epochMoved ? 'moved' : 'unchanged'}`
  return {
    id,
    run: () => {
      const { fakes, stores } = makeFakeSignInStores()
      const epochs = createSignInEpochs()
      const frames: unknown[][] = []
      const flag = FLAG_KEY[store]
      if (prior !== 'absent') fakes[store].data.set(flag, prior === 'true')
      const epochAtStart = epochs.capture(store)
      if (epochMoved) epochs.bump(store)
      const result = applySignInVerdict(
        {
          stores,
          epochs,
          sendFrontendMessage: ((...args: unknown[]) => {
            frames.push(args)
          }) as unknown as SendFrontendMessage
        },
        store,
        outcome,
        epochAtStart
      )
      const writes: Record<string, unknown> = {}
      for (const other of SIGN_IN_STORES) {
        const fake = fakes[other]
        if (fake.sets.length > 0 || fake.deletes.length > 0) {
          writes[other] = { sets: fake.sets, deletes: fake.deletes }
        }
      }
      return {
        family: 'verdict',
        store,
        flagKey: flag,
        prior,
        outcome,
        epochAtStart,
        epochMoved,
        result,
        flagWrites: writes,
        flagAfter: fakes[store].data.get(flag) ?? null,
        frames
      }
    }
  }
}

const verdictCases: OracleCase[] = []
for (const store of VERDICT_STORES) {
  for (const prior of PRIORS) {
    for (const outcome of OUTCOMES) {
      for (const moved of [false, true]) {
        verdictCases.push(verdictCase(store, prior, outcome, moved))
      }
    }
  }
}
registerFamily('verdict', verdictCases)

// ---------------------------------------------------------------------------------------------------------------------
// epochs: sessionEpoch (outcomes.test.ts `sessionEpoch`, pass.test.ts `SignInEpochs.observeExternal`)
// ---------------------------------------------------------------------------------------------------------------------

type EpochOp =
  | { op: 'capture'; store: SignInStore; as: string; owner?: 'a' | 'b' }
  | { op: 'isCurrent'; store: SignInStore; of: string; owner?: 'a' | 'b' }
  | { op: 'bump'; store: SignInStore; owner?: 'a' | 'b' }
  | { op: 'observeExternal'; store: SignInStore; epoch: number }

function epochsCase(id: string, ops: readonly EpochOp[]): OracleCase {
  return {
    id,
    run: () => {
      const owners = { a: createSignInEpochs(), b: createSignInEpochs() }
      const captured = new Map<string, number>()
      const steps = ops.map((step) => {
        const owner = owners['owner' in step && step.owner ? step.owner : 'a']
        switch (step.op) {
          case 'capture': {
            const value = owner.capture(step.store)
            captured.set(step.as, value)
            return { ...step, answer: value }
          }
          case 'isCurrent':
            return {
              ...step,
              epoch: captured.get(step.of) ?? null,
              answer: owner.isCurrent(step.store, captured.get(step.of) ?? -1)
            }
          case 'bump':
            owner.bump(step.store)
            return { ...step, answer: null }
          case 'observeExternal':
            return {
              ...step,
              answer: owner.observeExternal(step.store, step.epoch)
            }
        }
      })
      const finalCaptures = Object.fromEntries(
        SIGN_IN_STORES.map((store) => [store, owners.a.capture(store)])
      )
      return { family: 'epochs', steps, finalCaptures }
    }
  }
}

const epochCases: OracleCase[] = [
  epochsCase('fresh-captures-are-zero-and-current', [
    ...SIGN_IN_STORES.map(
      (store): EpochOp => ({ op: 'capture', store, as: store })
    ),
    ...SIGN_IN_STORES.map(
      (store): EpochOp => ({ op: 'isCurrent', store, of: store })
    )
  ]),
  epochsCase('bump-invalidates-that-store-only', [
    { op: 'capture', store: 'gog', as: 'gog' },
    { op: 'capture', store: 'nile', as: 'nile' },
    { op: 'isCurrent', store: 'gog', of: 'gog' },
    { op: 'bump', store: 'gog' },
    { op: 'isCurrent', store: 'gog', of: 'gog' },
    { op: 'isCurrent', store: 'nile', of: 'nile' }
  ]),
  epochsCase('bump-nile-leaves-gog-current', [
    { op: 'capture', store: 'gog', as: 'gog' },
    { op: 'bump', store: 'nile' },
    { op: 'isCurrent', store: 'gog', of: 'gog' }
  ]),
  epochsCase('fresh-capture-after-bump-is-current', [
    { op: 'bump', store: 'steam' },
    { op: 'capture', store: 'steam', as: 'after' },
    { op: 'isCurrent', store: 'steam', of: 'after' }
  ]),
  epochsCase('two-instances-never-share-counters', [
    { op: 'capture', store: 'humble', as: 'humble', owner: 'a' },
    { op: 'bump', store: 'humble', owner: 'b' },
    { op: 'isCurrent', store: 'humble', of: 'humble', owner: 'a' },
    { op: 'capture', store: 'humble', as: 'humbleB', owner: 'b' }
  ]),
  epochsCase('repeated-bumps-count-up-per-store', [
    { op: 'bump', store: 'legendary' },
    { op: 'bump', store: 'legendary' },
    { op: 'capture', store: 'legendary', as: 'two' },
    { op: 'bump', store: 'legendary' },
    { op: 'isCurrent', store: 'legendary', of: 'two' },
    { op: 'capture', store: 'gog', as: 'gogZero' }
  ]),
  epochsCase('observe-external-first-equal-newer-then-older', [
    { op: 'observeExternal', store: 'gog', epoch: 5 },
    { op: 'observeExternal', store: 'gog', epoch: 5 },
    { op: 'observeExternal', store: 'gog', epoch: 6 },
    { op: 'observeExternal', store: 'gog', epoch: 3 },
    { op: 'observeExternal', store: 'gog', epoch: 6 }
  ]),
  epochsCase('observe-external-older-is-not-recorded', [
    { op: 'observeExternal', store: 'gog', epoch: 5 },
    { op: 'observeExternal', store: 'gog', epoch: 2 },
    { op: 'observeExternal', store: 'gog', epoch: 4 },
    { op: 'observeExternal', store: 'gog', epoch: 5 }
  ]),
  epochsCase('observe-external-keeps-one-newest-per-store-and-leaves-counter', [
    { op: 'capture', store: 'gog', as: 'before' },
    { op: 'observeExternal', store: 'gog', epoch: 9 },
    { op: 'observeExternal', store: 'nile', epoch: 1 },
    { op: 'observeExternal', store: 'nile', epoch: 0 },
    { op: 'observeExternal', store: 'gog', epoch: 8 },
    { op: 'isCurrent', store: 'gog', of: 'before' },
    { op: 'capture', store: 'gog', as: 'after' }
  ]),
  epochsCase('observe-external-zero-is-accepted-first', [
    { op: 'observeExternal', store: 'steam', epoch: 0 },
    { op: 'observeExternal', store: 'steam', epoch: 0 }
  ])
]
registerFamily('epochs', epochCases)

// ---------------------------------------------------------------------------------------------------------------------
// outcomes: createSignInProbeOutcomes (outcomes.test.ts)
// ---------------------------------------------------------------------------------------------------------------------

type OutcomeOp =
  | { op: 'record'; store: SignInStore; outcome: SignInProbeOutcome | null }
  | { op: 'publish' }
  | { op: 'registerHandler' }
  | { op: 'callHandler'; mutateResult?: boolean }
  | { op: 'noteSignInSucceeded'; store: SignInStore }
  | { op: 'noteSignedOut'; store: SignInStore }
  | { op: 'capture'; store: SignInStore; as: string }
  | { op: 'isCurrent'; store: SignInStore; of: string }
  | { op: 'get'; mutateResult?: boolean }

function outcomesCase(id: string, ops: readonly OutcomeOp[]): OracleCase {
  return {
    id,
    run: () => {
      const ipc = createIpcRegistry()
      const registered: string[] = []
      const frames: Array<{ channel: string; payload: unknown }> = []
      const epochs = createSignInEpochs()
      const outcomes = createSignInProbeOutcomes({
        ipc: {
          handle: (channel, handler) => {
            registered.push(channel)
            ipc.handle(channel, handler)
          }
        },
        push: (channel, payload) => {
          frames.push({ channel, payload })
        },
        epochs
      })
      const captured = new Map<string, number>()
      const steps = ops.map((step) => {
        switch (step.op) {
          case 'record':
            outcomes.record(step.store, step.outcome ?? undefined)
            return { ...step, answer: null }
          case 'publish':
            outcomes.publish()
            return { ...step, answer: null }
          case 'registerHandler':
            outcomes.registerHandler()
            return { ...step, answer: null }
          case 'callHandler': {
            const handler = ipc.handlerMap().get('getSignInProbeOutcomes') as
              | (() => Record<string, string>)
              | undefined
            if (!handler) return { ...step, answer: 'no-handler' }
            const answer = handler()
            const snapshot = { ...answer }
            if (step.mutateResult) answer.gog = 'healthy'
            return { ...step, answer: snapshot, mapAfter: outcomes.get() }
          }
          case 'noteSignInSucceeded':
            outcomes.noteSignInSucceeded(step.store)
            return { ...step, answer: null }
          case 'noteSignedOut':
            outcomes.noteSignedOut(step.store)
            return { ...step, answer: null }
          case 'capture': {
            const value = epochs.capture(step.store)
            captured.set(step.as, value)
            return { ...step, answer: value }
          }
          case 'isCurrent':
            return {
              ...step,
              answer: epochs.isCurrent(step.store, captured.get(step.of) ?? -1)
            }
          case 'get': {
            const answer = outcomes.get()
            const snapshot = { ...answer }
            if (step.mutateResult) {
              answer.gog = 'healthy'
              answer.nile = 'unknown'
            }
            return { ...step, answer: snapshot, mapAfter: outcomes.get() }
          }
        }
      })
      return {
        family: 'outcomes',
        steps,
        frames,
        handlerRegistrations: registered,
        finalMap: outcomes.get()
      }
    }
  }
}

const outcomeCases: OracleCase[] = [
  outcomesCase('record-and-get', [
    { op: 'record', store: 'gog', outcome: 'expired' },
    { op: 'get' }
  ]),
  outcomesCase('get-returns-a-copy', [
    { op: 'record', store: 'gog', outcome: 'expired' },
    { op: 'get', mutateResult: true }
  ]),
  outcomesCase('record-undefined-deletes-the-entry', [
    { op: 'record', store: 'gog', outcome: 'expired' },
    { op: 'record', store: 'gog', outcome: null },
    { op: 'get' }
  ]),
  outcomesCase('publish-pushes-the-whole-map-once', [
    { op: 'record', store: 'legendary', outcome: 'healthy' },
    { op: 'record', store: 'humble', outcome: 'unknown' },
    { op: 'publish' }
  ]),
  outcomesCase('publish-empty-map-is-all-pending', [{ op: 'publish' }]),
  outcomesCase('record-does-not-publish', [
    { op: 'record', store: 'nile', outcome: 'healthy' },
    { op: 'record', store: 'steam', outcome: 'expired' }
  ]),
  outcomesCase('register-handler-once-however-many-calls', [
    { op: 'registerHandler' },
    { op: 'registerHandler' }
  ]),
  outcomesCase('handler-returns-the-current-map-and-starts-nothing', [
    { op: 'registerHandler' },
    { op: 'record', store: 'nile', outcome: 'expired' },
    { op: 'callHandler' }
  ]),
  outcomesCase('handler-returns-a-copy', [
    { op: 'registerHandler' },
    { op: 'record', store: 'gog', outcome: 'expired' },
    { op: 'callHandler', mutateResult: true }
  ]),
  outcomesCase('sign-in-succeeded-bumps-records-healthy-publishes-once', [
    { op: 'capture', store: 'legendary', as: 'before' },
    { op: 'noteSignInSucceeded', store: 'legendary' },
    { op: 'isCurrent', store: 'legendary', of: 'before' },
    { op: 'get' }
  ]),
  outcomesCase('sign-in-succeeded-replaces-an-expired-outcome', [
    { op: 'record', store: 'legendary', outcome: 'expired' },
    { op: 'noteSignInSucceeded', store: 'legendary' },
    { op: 'get' }
  ]),
  outcomesCase('signed-out-bumps-drops-the-entry-publishes-once', [
    { op: 'record', store: 'gog', outcome: 'healthy' },
    { op: 'capture', store: 'gog', as: 'before' },
    { op: 'noteSignedOut', store: 'gog' },
    { op: 'isCurrent', store: 'gog', of: 'before' },
    { op: 'get' }
  ]),
  outcomesCase('note-one-store-leaves-another-epoch-current', [
    { op: 'capture', store: 'nile', as: 'nile' },
    { op: 'noteSignInSucceeded', store: 'gog' },
    { op: 'isCurrent', store: 'nile', of: 'nile' }
  ]),
  outcomesCase('every-store-signs-in-then-one-signs-out', [
    ...SIGN_IN_STORES.map(
      (store): OutcomeOp => ({ op: 'noteSignInSucceeded', store })
    ),
    { op: 'noteSignedOut', store: 'humble' },
    { op: 'get' }
  ])
]
registerFamily('outcomes', outcomeCases)

// ---------------------------------------------------------------------------------------------------------------------
// pass: the bounded parallel pass, the single-flight owner and the Rust-answer narrowing
// ---------------------------------------------------------------------------------------------------------------------

/** What one scripted probe does. `afterMs` is fake milliseconds from when the probe is called. */
type Reply =
  | { kind: 'resolve'; outcome: SignInProbeOutcome; afterMs?: number }
  | { kind: 'reject'; afterMs?: number }
  | { kind: 'throw' }
  | { kind: 'never' }

type LoggedIn =
  | boolean
  | 'throws'
  | 'async-true'
  | 'async-false'
  | 'rejects'
  | 'unset'

interface StoreScript {
  loggedIn?: LoggedIn
  /** The plain probe (Epic, Amazon, Steam; GOG and Humble when they carry no answer of their own). */
  probe?: Reply
  abortId?: string
  /** Humble's Rust-applied answer (`probeVerdict`). */
  verdict?:
    | { kind: 'answer'; outcome: SignInProbeOutcome; applied: boolean }
    | { kind: 'reject' }
  /** GOG's answer carrying the Rust epoch (`probeEpoch`). */
  epochAnswer?:
    | {
        kind: 'answer'
        outcome: SignInProbeOutcome
        epoch: number | null
        afterMs?: number
      }
    | { kind: 'never' }
}

interface PassStep {
  atMs: number
  bump: SignInStore
}

interface PassSpec {
  stores: Partial<Record<SignInStore, StoreScript>>
  steps?: readonly PassStep[]
  /** Fake ms the clock advances for this pass (a pass that has not settled by then is recorded as unsettled). */
  runForMs: number
}

interface PassScenario {
  id: string
  /** The persisted flags before the first pass (`expired`, or `credentialsMissing` for Steam). */
  flags?: Partial<Record<VerdictStore, boolean>>
  passes: readonly PassSpec[]
}

const BOUND = SIGN_IN_PROBE_BOUND_MS
const HEALTHY: Reply = { kind: 'resolve', outcome: 'healthy' }

function replyPromise(reply: Reply): Promise<SignInProbeOutcome> {
  switch (reply.kind) {
    case 'throw':
      throw new Error('scripted synchronous throw')
    case 'never':
      return new Promise(() => undefined)
    case 'reject':
      return new Promise((_resolve, reject) => {
        if (!reply.afterMs) reject(new Error('scripted rejection'))
        else setTimeout(() => reject(new Error('scripted')), reply.afterMs)
      })
    case 'resolve':
      return new Promise((resolve) => {
        if (!reply.afterMs) resolve(reply.outcome)
        else setTimeout(() => resolve(reply.outcome), reply.afterMs)
      })
  }
}

function loggedInOf(
  value: LoggedIn | undefined
): () => boolean | Promise<boolean> {
  switch (value) {
    case undefined:
    case 'unset':
    case true:
      return () => true
    case false:
      return () => false
    case 'throws':
      return () => {
        throw new Error('store unreadable')
      }
    case 'async-true':
      return () => Promise.resolve(true)
    case 'async-false':
      return () => Promise.resolve(false)
    case 'rejects':
      return () => Promise.reject(new Error('rust context not ready'))
  }
}

interface Instruments {
  probeStarts: Array<{ store: SignInStore; atMs: number }>
  aborts: Array<{ id: string; atMs: number }>
  frames: Array<{ atMs: number; outcomes: unknown }>
}

function registrationsFor(
  scripts: PassSpec['stores'],
  clock: () => number,
  instruments: Instruments
): Record<SignInStore, SignInProbeRegistration> {
  const out = {} as Record<SignInStore, SignInProbeRegistration>
  for (const store of SIGN_IN_STORES) {
    const script = scripts[store] ?? {}
    const probeScript = script.probe ?? HEALTHY
    const start = () => instruments.probeStarts.push({ store, atMs: clock() })
    const registration: SignInProbeRegistration = {
      isLoggedIn: loggedInOf(script.loggedIn),
      probe: () => {
        start()
        return replyPromise(probeScript)
      },
      ...(script.abortId ? { abortId: script.abortId } : {})
    }
    if (store === 'humble') {
      registration.probeVerdict = async () => {
        start()
        if (script.verdict?.kind === 'reject') throw new Error('rust rejected')
        if (script.verdict?.kind === 'answer') {
          return {
            outcome: script.verdict.outcome,
            applied: script.verdict.applied
          }
        }
        return { outcome: await replyPromise(probeScript), applied: true }
      }
    }
    if (script.epochAnswer) {
      const answer = script.epochAnswer
      registration.probeEpoch = async () => {
        start()
        if (answer.kind === 'never') return new Promise(() => undefined)
        if (answer.afterMs) {
          await new Promise((resolve) => setTimeout(resolve, answer.afterMs))
        }
        return {
          outcome: answer.outcome,
          epoch: answer.epoch === null ? undefined : answer.epoch
        }
      }
    }
    out[store] = registration
  }
  return out
}

function flagKeyOf(store: SignInStore): string {
  return store === 'steam' ? 'credentialsMissing' : 'expired'
}

async function runPassScenario(scenario: PassScenario): Promise<unknown> {
  jest.useFakeTimers({ now: 0 })
  const clock = () => Date.now()
  const { fakes, stores } = makeFakeSignInStores()
  for (const [store, set] of Object.entries(scenario.flags ?? {})) {
    if (set)
      fakes[store as SignInStore].data.set(
        flagKeyOf(store as SignInStore),
        true
      )
  }
  const epochs = createSignInEpochs()
  const instruments: Instruments = { probeStarts: [], aborts: [], frames: [] }
  const outcomes = createSignInProbeOutcomes({
    ipc: createIpcRegistry(),
    push: (_channel, payload) => {
      instruments.frames.push({ atMs: clock(), outcomes: payload.outcomes })
    },
    epochs
  })
  const writesSeen = Object.fromEntries(
    SIGN_IN_STORES.map((store) => [store, { sets: 0, deletes: 0 }])
  ) as Record<SignInStore, { sets: number; deletes: number }>

  const passes: unknown[] = []
  for (const spec of scenario.passes) {
    instruments.probeStarts = []
    instruments.aborts = []
    instruments.frames = []
    const deps: SignInProbePassDeps = {
      registrations: registrationsFor(spec.stores, clock, instruments),
      stores,
      epochs,
      outcomes,
      aborts: {
        call: (id: string) => {
          instruments.aborts.push({ id, atMs: clock() })
          return undefined as never
        }
      },
      sendFrontendMessage: (() => undefined) as unknown as SendFrontendMessage
    }
    const startedAtMs = clock()
    let settledAtMs: number | null = null
    const pass = runSignInProbePass(deps).then(() => {
      settledAtMs = clock()
    })
    await jest.advanceTimersByTimeAsync(0)
    let cursor = 0
    const steps = [...(spec.steps ?? [])].sort((a, b) => a.atMs - b.atMs)
    for (const step of steps) {
      await jest.advanceTimersByTimeAsync(step.atMs - cursor)
      cursor = step.atMs
      epochs.bump(step.bump)
    }
    await jest.advanceTimersByTimeAsync(spec.runForMs - cursor)
    const passSettled = settledAtMs !== null
    if (passSettled) await pass

    const flagWrites: Record<string, unknown> = {}
    for (const store of SIGN_IN_STORES) {
      const fake = fakes[store]
      const seen = writesSeen[store]
      const sets = fake.sets.slice(seen.sets)
      const deletes = fake.deletes.slice(seen.deletes)
      seen.sets = fake.sets.length
      seen.deletes = fake.deletes.length
      if (sets.length > 0 || deletes.length > 0) {
        flagWrites[store] = { sets, deletes }
      }
    }
    passes.push({
      startedAtMs,
      settledAtMs,
      passSettled,
      probeStarts: instruments.probeStarts,
      aborts: instruments.aborts,
      publishes: instruments.frames,
      outcomesAfter: outcomes.get(),
      flagWrites,
      pendingTimersAfter: jest.getTimerCount()
    })
  }
  const flagsAfter = Object.fromEntries(
    SIGN_IN_STORES.map((store) => [
      store,
      fakes[store].data.get(flagKeyOf(store)) ?? null
    ])
  )
  return {
    family: 'pass',
    case: scenario.id,
    boundMs: BOUND,
    flagsBefore: scenario.flags ?? {},
    passes,
    flagsAfter
  }
}

/** Only `store` is logged in. */
function only(
  store: SignInStore,
  script: StoreScript = {},
  runForMs = 0
): PassSpec {
  const stores: PassSpec['stores'] = {}
  for (const other of SIGN_IN_STORES) stores[other] = { loggedIn: false }
  stores[store] = { loggedIn: true, ...script }
  return { stores, runForMs }
}

const neverFor = (abortId?: string): StoreScript => ({
  probe: { kind: 'never' },
  ...(abortId ? { abortId } : {})
})

const scenarioCases: PassScenario[] = [
  // runSignInProbePass: parallel, once each
  {
    id: 'parallel-all-five-start-before-any-resolves',
    passes: [
      {
        stores: Object.fromEntries(
          SIGN_IN_STORES.map((store, index) => [
            store,
            {
              probe: {
                kind: 'resolve',
                outcome: 'healthy',
                afterMs: 100 + index
              }
            }
          ])
        ),
        runForMs: 200
      }
    ]
  },
  {
    id: 'logged-out-stores-are-not-probed',
    passes: [
      {
        stores: { humble: { loggedIn: false }, steam: { loggedIn: false } },
        runForMs: 0
      }
    ]
  },
  {
    id: 'is-logged-in-throws-counts-as-signed-out',
    passes: [{ stores: { nile: { loggedIn: 'throws' } }, runForMs: 0 }]
  },
  {
    id: 'async-is-logged-in-true-probes-false-skips',
    passes: [
      {
        stores: {
          legendary: { loggedIn: 'async-true' },
          gog: { loggedIn: 'async-false' },
          nile: { loggedIn: false },
          humble: { loggedIn: false },
          steam: { loggedIn: false }
        },
        runForMs: 0
      }
    ]
  },
  {
    id: 'is-logged-in-rejects-skips-one-store-others-probe',
    passes: [
      {
        stores: {
          legendary: { loggedIn: 'rejects' },
          humble: { loggedIn: false },
          steam: { loggedIn: false }
        },
        runForMs: 0
      }
    ]
  },
  // the 45 s bound and the abort by id
  {
    id: 'bound-aborts-the-spawn-probe-by-id-and-records-unknown',
    passes: [
      {
        stores: {
          gog: { loggedIn: false },
          nile: { loggedIn: false },
          humble: { loggedIn: false },
          legendary: neverFor(SIGN_IN_PROBE_ABORT_IDS.legendary),
          steam: neverFor()
        },
        runForMs: BOUND
      }
    ]
  },
  {
    id: 'bound-writes-nothing-for-a-bounded-probe',
    passes: [only('gog', neverFor(SIGN_IN_PROBE_ABORT_IDS.gog), BOUND)]
  },
  {
    id: 'bound-one-millisecond-inside-latches-expired',
    passes: [
      only(
        'gog',
        { probe: { kind: 'resolve', outcome: 'expired', afterMs: BOUND - 1 } },
        BOUND - 1
      )
    ]
  },
  {
    id: 'bound-exactly-at-the-bound-is-unknown-and-aborts',
    passes: [
      only(
        'gog',
        {
          abortId: SIGN_IN_PROBE_ABORT_IDS.gog,
          probe: { kind: 'resolve', outcome: 'expired', afterMs: BOUND }
        },
        BOUND
      )
    ]
  },
  {
    id: 'bound-probe-that-answers-after-the-bound-is-unknown',
    passes: [
      only(
        'nile',
        {
          abortId: SIGN_IN_PROBE_ABORT_IDS.nile,
          probe: { kind: 'resolve', outcome: 'expired', afterMs: BOUND + 500 }
        },
        BOUND + 500
      )
    ]
  },
  {
    id: 'bound-clears-no-flag-for-a-bounded-healthy-store',
    flags: { gog: true },
    passes: [only('gog', neverFor(SIGN_IN_PROBE_ABORT_IDS.gog), BOUND)]
  },
  {
    id: 'rejected-probe-is-unknown-recorded-no-write',
    passes: [only('nile', { probe: { kind: 'reject' } })]
  },
  {
    id: 'synchronously-throwing-probe-is-unknown',
    passes: [only('legendary', { probe: { kind: 'throw' } })]
  },
  // the verdict through the pass
  {
    id: 'expired-latches-unknown-steam-writes-nothing',
    passes: [
      {
        stores: {
          gog: { probe: { kind: 'resolve', outcome: 'expired' } },
          steam: { probe: { kind: 'resolve', outcome: 'unknown' } }
        },
        runForMs: 0
      }
    ]
  },
  {
    id: 'healthy-clears-a-latched-flag-per-store',
    flags: { legendary: true, gog: true, nile: true, steam: true },
    passes: [{ stores: {}, runForMs: 0 }]
  },
  {
    id: 'steam-presence-healthy-clears-credentials-missing',
    flags: { steam: true },
    passes: [only('steam', { probe: { kind: 'resolve', outcome: 'healthy' } })]
  },
  {
    id: 'steam-presence-expired-latches-credentials-missing',
    passes: [only('steam', { probe: { kind: 'resolve', outcome: 'expired' } })]
  },
  // publish per store, immediately
  {
    id: 'fast-store-publishes-without-waiting-for-a-slow-sibling',
    passes: [
      {
        stores: {
          gog: {
            probe: { kind: 'resolve', outcome: 'healthy', afterMs: 30_000 }
          }
        },
        runForMs: 30_000
      }
    ]
  },
  {
    id: 'staggered-probes-publish-in-completion-order',
    passes: [
      {
        stores: {
          legendary: {
            probe: { kind: 'resolve', outcome: 'healthy', afterMs: 50 }
          },
          gog: { probe: { kind: 'resolve', outcome: 'expired', afterMs: 20 } },
          nile: { probe: { kind: 'resolve', outcome: 'unknown', afterMs: 10 } },
          humble: {
            probe: { kind: 'resolve', outcome: 'healthy', afterMs: 40 }
          },
          steam: { probe: { kind: 'resolve', outcome: 'healthy', afterMs: 30 } }
        },
        runForMs: 100
      }
    ]
  },
  // the epoch fence
  {
    id: 'sign-in-landing-mid-probe-makes-the-verdict-stale',
    passes: [
      {
        ...only('gog', {
          probe: { kind: 'resolve', outcome: 'expired', afterMs: 100 }
        }),
        steps: [{ atMs: 50, bump: 'gog' }],
        runForMs: 200
      }
    ]
  },
  {
    id: 'stale-healthy-does-not-clear-a-latched-flag',
    flags: { nile: true },
    passes: [
      {
        ...only('nile', {
          probe: { kind: 'resolve', outcome: 'healthy', afterMs: 100 }
        }),
        steps: [{ atMs: 10, bump: 'nile' }],
        runForMs: 200
      }
    ]
  },
  {
    id: 'stale-one-store-others-still-record-and-publish',
    passes: [
      {
        stores: {
          gog: { probe: { kind: 'resolve', outcome: 'expired', afterMs: 100 } }
        },
        steps: [{ atMs: 50, bump: 'gog' }],
        runForMs: 200
      }
    ]
  },
  // Humble: Rust applies the verdict
  {
    id: 'humble-records-the-outcome-rust-answered-and-writes-nothing',
    passes: [
      only('humble', {
        verdict: { kind: 'answer', outcome: 'expired', applied: true }
      })
    ]
  },
  {
    id: 'humble-applied-false-is-stale-nothing-recorded',
    passes: [
      only('humble', {
        verdict: { kind: 'answer', outcome: 'expired', applied: false }
      })
    ]
  },
  {
    id: 'humble-moved-ts-epoch-is-stale-even-when-applied',
    passes: [
      {
        ...only('humble', {
          probe: { kind: 'resolve', outcome: 'expired', afterMs: 100 }
        }),
        steps: [{ atMs: 40, bump: 'humble' }],
        runForMs: 200
      }
    ]
  },
  {
    id: 'humble-rejected-rust-probe-is-unknown-and-recorded',
    passes: [only('humble', { verdict: { kind: 'reject' } })]
  },
  {
    id: 'humble-bounded-probe-is-unknown-recorded',
    passes: [only('humble', neverFor(), BOUND)]
  },
  // GOG: the Rust epoch answer
  {
    id: 'gog-answers-record-the-verdict-rust-answered',
    passes: (['healthy', 'expired', 'unknown'] as const).map((outcome) =>
      only('gog', { epochAnswer: { kind: 'answer', outcome, epoch: 0 } })
    )
  },
  {
    id: 'gog-expired-latches-then-healthy-clears',
    passes: [
      only('gog', {
        epochAnswer: { kind: 'answer', outcome: 'expired', epoch: 0 }
      }),
      only('gog', {
        epochAnswer: { kind: 'answer', outcome: 'healthy', epoch: 0 }
      })
    ]
  },
  {
    id: 'gog-older-rust-epoch-is-dropped-equal-and-newer-are-current',
    passes: [
      only('gog', {
        epochAnswer: { kind: 'answer', outcome: 'healthy', epoch: 5 }
      }),
      only('gog', {
        epochAnswer: { kind: 'answer', outcome: 'expired', epoch: 3 }
      }),
      only('gog', {
        epochAnswer: { kind: 'answer', outcome: 'expired', epoch: 5 }
      }),
      only('gog', {
        epochAnswer: { kind: 'answer', outcome: 'healthy', epoch: 6 }
      })
    ]
  },
  {
    id: 'gog-sign-in-frame-mid-probe-still-makes-the-verdict-stale',
    passes: [
      {
        ...only('gog', {
          epochAnswer: {
            kind: 'answer',
            outcome: 'expired',
            epoch: 0,
            afterMs: 100
          }
        }),
        steps: [{ atMs: 30, bump: 'gog' }],
        runForMs: 200
      }
    ]
  },
  {
    id: 'gog-epoch-absent-leaves-the-rust-fence-out-and-keeps-the-verdict',
    passes: [
      only('gog', {
        epochAnswer: { kind: 'answer', outcome: 'healthy', epoch: null }
      })
    ]
  },
  {
    id: 'gog-op-that-never-answers-ends-at-the-bound-and-aborts-gogdl',
    passes: [
      only(
        'gog',
        {
          abortId: SIGN_IN_PROBE_ABORT_IDS.gog,
          epochAnswer: { kind: 'never' }
        },
        BOUND
      )
    ]
  },
  {
    id: 'gog-bounded-then-a-later-pass-uses-a-fresh-fence',
    passes: [
      only(
        'gog',
        {
          abortId: SIGN_IN_PROBE_ABORT_IDS.gog,
          epochAnswer: { kind: 'never' }
        },
        BOUND
      ),
      only('gog', {
        epochAnswer: { kind: 'answer', outcome: 'expired', epoch: 1 }
      })
    ]
  },
  // sequential passes over one owner
  {
    id: 'two-passes-publish-once-per-store-each',
    passes: [
      { stores: {}, runForMs: 0 },
      { stores: {}, runForMs: 0 }
    ]
  },
  {
    id: 'sign-in-between-passes-moves-the-epoch-and-the-next-pass-is-current',
    flags: { legendary: true },
    passes: [
      only('legendary', { probe: { kind: 'resolve', outcome: 'expired' } }),
      only('legendary', { probe: { kind: 'resolve', outcome: 'healthy' } })
    ]
  }
]

// The pass owner: single-flight, edge-gated, held by whenReady.
type EdgeAction =
  | { atMs: number; fire: readonly string[] }
  | { atMs: number; resolveSeed: true }
  | { atMs: number; rejectSeed: true }
  | { atMs: number; request: true }
  | { atMs: number; requestOther: true }

interface EdgeScenario {
  id: string
  online: boolean
  /** The probe of the one store (gog) the owner's pass runs. */
  probe: Reply
  whenReady: 'none' | 'resolved' | 'deferred'
  /** Call `request()` before `start()`. */
  requestBeforeStart?: boolean
  /** Call `start()` a second time. */
  startTwice?: boolean
  actions: readonly EdgeAction[]
  runForMs: number
}

async function runEdgeScenario(scenario: EdgeScenario): Promise<unknown> {
  jest.useFakeTimers({ now: 0 })
  const clock = () => Date.now()
  const { stores } = makeFakeSignInStores()
  const epochs = createSignInEpochs()
  const outcomes = createSignInProbeOutcomes({
    ipc: createIpcRegistry(),
    push: () => undefined,
    epochs
  })
  const instruments: Instruments = { probeStarts: [], aborts: [], frames: [] }
  const depsFor = (store: SignInStore): SignInProbePassDeps => {
    const scripts: PassSpec['stores'] = {}
    for (const other of SIGN_IN_STORES) scripts[other] = { loggedIn: false }
    scripts[store] = { loggedIn: true, probe: scenario.probe }
    return {
      registrations: registrationsFor(scripts, clock, instruments),
      stores,
      epochs,
      outcomes,
      aborts: { call: () => undefined as never },
      sendFrontendMessage: (() => undefined) as unknown as SendFrontendMessage
    }
  }
  const listeners: Array<(status: string) => unknown> = []
  const slice = {
    onlineMonitor: {
      isOnline: () => scenario.online,
      onConnectivityChange: (callback: (status: string) => unknown) => {
        listeners.push(callback)
      }
    }
  } as unknown as SignInProbeDeps
  const owner = createSignInProbePass({ epochs, outcomes })
  const other = createSignInProbePass({ epochs, outcomes })
  const gogDeps = depsFor('gog')

  let seed!: { resolve: () => void; reject: (e: unknown) => void }
  const seedPromise = new Promise<void>((resolve, reject) => {
    seed = { resolve, reject }
  })
  const whenReady =
    scenario.whenReady === 'none'
      ? undefined
      : scenario.whenReady === 'resolved'
        ? Promise.resolve()
        : seedPromise
  if (scenario.requestBeforeStart) owner.request()
  const start = () =>
    owner.start(slice, { allowInTestWorker: true, deps: gogDeps, whenReady })
  start()
  if (scenario.startTwice) start()
  const listenersRegistered = listeners.length

  await jest.advanceTimersByTimeAsync(0)
  let cursor = 0
  const timeline: unknown[] = []
  const actions = [...scenario.actions].sort((a, b) => a.atMs - b.atMs)
  for (const action of actions) {
    await jest.advanceTimersByTimeAsync(action.atMs - cursor)
    cursor = action.atMs
    if ('fire' in action) {
      for (const status of action.fire) {
        for (const listener of listeners) listener(status)
      }
    } else if ('resolveSeed' in action) seed.resolve()
    else if ('rejectSeed' in action) seed.reject(new Error('seed failed'))
    else if ('request' in action) owner.request(gogDeps)
    else other.request(depsFor('nile'))
    timeline.push({
      ...action,
      probeStartsSoFar: instruments.probeStarts.length
    })
    await jest.advanceTimersByTimeAsync(0)
  }
  await jest.advanceTimersByTimeAsync(scenario.runForMs - cursor)
  return {
    family: 'pass',
    case: scenario.id,
    online: scenario.online,
    whenReady: scenario.whenReady,
    probe: scenario.probe,
    listenersRegistered,
    timeline,
    probeStarts: instruments.probeStarts,
    pendingTimersAfter: jest.getTimerCount()
  }
}

const gogHealthy: Reply = { kind: 'resolve', outcome: 'healthy' }
const slowGog: Reply = { kind: 'resolve', outcome: 'healthy', afterMs: 100 }

const edgeCases: EdgeScenario[] = [
  {
    id: 'owner-first-run-when-already-online',
    online: true,
    probe: gogHealthy,
    whenReady: 'none',
    actions: [],
    runForMs: 10
  },
  {
    id: 'owner-offline-starts-nothing-until-the-first-online-edge',
    online: false,
    probe: gogHealthy,
    whenReady: 'none',
    actions: [
      { atMs: 10, fire: ['check-online'] },
      { atMs: 20, fire: ['online'] }
    ],
    runForMs: 50
  },
  {
    id: 'owner-edges-repeat-offline-check-online',
    online: true,
    probe: gogHealthy,
    whenReady: 'none',
    actions: [
      { atMs: 10, fire: ['online', 'online'] },
      { atMs: 20, fire: ['offline', 'online'] },
      { atMs: 30, fire: ['check-online', 'online'] },
      { atMs: 40, fire: ['online'] }
    ],
    runForMs: 60
  },
  {
    id: 'owner-does-not-re-run-on-a-timer',
    online: true,
    probe: gogHealthy,
    whenReady: 'none',
    actions: [],
    runForMs: 24 * 60 * 60 * 1000
  },
  {
    id: 'owner-start-twice-registers-one-listener',
    online: true,
    probe: gogHealthy,
    whenReady: 'none',
    startTwice: true,
    actions: [],
    runForMs: 10
  },
  {
    id: 'owner-when-ready-holds-the-first-pass-until-the-seed-settles',
    online: true,
    probe: gogHealthy,
    whenReady: 'deferred',
    actions: [{ atMs: 100, resolveSeed: true }],
    runForMs: 200
  },
  {
    id: 'owner-when-ready-rejecting-seed-still-releases-the-pass',
    online: true,
    probe: gogHealthy,
    whenReady: 'deferred',
    actions: [{ atMs: 100, rejectSeed: true }],
    runForMs: 200
  },
  {
    id: 'owner-when-ready-settled-then-an-online-edge-starts-at-once',
    online: false,
    probe: gogHealthy,
    whenReady: 'resolved',
    actions: [{ atMs: 50, fire: ['online'] }],
    runForMs: 100
  },
  {
    id: 'owner-requests-during-a-pass-coalesce-into-one-more',
    online: false,
    probe: slowGog,
    whenReady: 'none',
    actions: [
      { atMs: 0, request: true },
      { atMs: 0, request: true },
      { atMs: 10, request: true },
      { atMs: 20, request: true }
    ],
    runForMs: 500
  },
  {
    id: 'owner-request-after-the-pass-settled-runs-a-fresh-pass',
    online: false,
    probe: slowGog,
    whenReady: 'none',
    actions: [
      { atMs: 0, request: true },
      { atMs: 300, request: true }
    ],
    runForMs: 600
  },
  {
    id: 'owner-request-before-start-runs-nothing',
    online: false,
    probe: gogHealthy,
    whenReady: 'none',
    requestBeforeStart: true,
    actions: [],
    runForMs: 50
  },
  {
    id: 'owner-two-owners-never-share-a-single-flight-latch',
    online: false,
    probe: slowGog,
    whenReady: 'none',
    actions: [
      { atMs: 0, request: true },
      { atMs: 0, requestOther: true }
    ],
    runForMs: 500
  },
  {
    id: 'owner-bounded-probe-then-a-coalesced-re-run',
    online: false,
    probe: { kind: 'never' },
    whenReady: 'none',
    actions: [
      { atMs: 0, request: true },
      { atMs: 100, request: true }
    ],
    runForMs: BOUND * 2
  }
]

// The Rust-answer narrowing of the GOG and Epic probes (runnerProbes.test.ts).
function rustInvokeDeps(
  answer: () => Promise<unknown>,
  calls: unknown[][]
): RustInvokeDeps {
  return {
    requestRustInvoke: (...args: unknown[]) => {
      calls.push(args)
      return answer()
    }
  } as unknown as RustInvokeDeps
}

const gogEpochOf = (epoch: unknown) => ({
  credentialsPresent: true,
  verdict: 'expired',
  epoch
})

const GOG_ANSWERS: ReadonlyArray<[string, () => Promise<unknown>]> = [
  ...OUTCOMES.map((verdict): [string, () => Promise<unknown>] => [
    `verdict-${verdict}-epoch-7`,
    () => Promise.resolve({ credentialsPresent: true, verdict, epoch: 7 })
  ]),
  [
    'verdict-outside-the-three',
    () => Promise.resolve({ verdict: 'bogus', epoch: 1 })
  ],
  ['no-verdict', () => Promise.resolve({ epoch: 1 })],
  ['a-string', () => Promise.resolve('healthy')],
  ['null', () => Promise.resolve(null)],
  ['epoch-zero-is-kept', () => Promise.resolve(gogEpochOf(0))],
  ['epoch-string-is-dropped', () => Promise.resolve(gogEpochOf('x'))],
  ['epoch-negative-is-dropped', () => Promise.resolve(gogEpochOf(-1))],
  ['epoch-fraction-is-dropped', () => Promise.resolve(gogEpochOf(1.5))],
  ['epoch-nan-is-dropped', () => Promise.resolve(gogEpochOf(Number.NaN))],
  ['epoch-absent-is-dropped', () => Promise.resolve(gogEpochOf(undefined))],
  [
    'the-call-rejects',
    () => Promise.reject(new Error('the shell is not ready'))
  ]
]

const LEGENDARY_ANSWERS: ReadonlyArray<[string, () => Promise<unknown>]> = [
  ...OUTCOMES.map((verdict): [string, () => Promise<unknown>] => [
    `verdict-${verdict}`,
    () => Promise.resolve(verdict)
  ]),
  ['answer-stale', () => Promise.resolve('stale')],
  ['answer-null', () => Promise.resolve(null)],
  ['answer-undefined', () => Promise.resolve(undefined)],
  ['answer-number', () => Promise.resolve(4)],
  ['answer-object', () => Promise.resolve({ outcome: 'expired' })],
  [
    'the-call-rejects',
    () => Promise.reject(new Error('legendary_probe:not-ready'))
  ]
]

const probeCases: OracleCase[] = [
  {
    id: 'probe-abort-ids',
    run: () => ({
      family: 'pass',
      case: 'probe-abort-ids',
      abortIds: SIGN_IN_PROBE_ABORT_IDS
    })
  },
  ...GOG_ANSWERS.map(([name, answer]): OracleCase => {
    const id = `probe-gog-${name}`
    return {
      id,
      run: async () => {
        const calls: unknown[][] = []
        const result = await probeGogSession(rustInvokeDeps(answer, calls))
        return {
          family: 'pass',
          case: id,
          invokes: calls,
          result: { outcome: result.outcome, epoch: result.epoch ?? null }
        }
      }
    }
  }),
  ...LEGENDARY_ANSWERS.map(([name, answer]): OracleCase => {
    const id = `probe-legendary-${name}`
    return {
      id,
      run: async () => {
        const calls: unknown[][] = []
        const result = await probeLegendarySession(
          rustInvokeDeps(answer, calls)
        )
        return { family: 'pass', case: id, invokes: calls, result }
      }
    }
  })
]

const passCases: OracleCase[] = [
  ...scenarioCases.map(
    (scenario): OracleCase => ({
      id: scenario.id,
      run: () => runPassScenario(scenario)
    })
  ),
  ...edgeCases.map(
    (scenario): OracleCase => ({
      id: scenario.id,
      run: () => runEdgeScenario(scenario)
    })
  ),
  ...probeCases
]
registerFamily('pass', passCases)

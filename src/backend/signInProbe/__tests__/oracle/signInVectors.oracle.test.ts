/**
 * 92.2-05 (D-13, D-22): the sign-in probe's behaviour, recorded from the deployed TypeScript as goldens the Rust
 * `gamelib-signin` crate (92.2-08, 92.2-11) replays.
 *
 * Five families under `src-tauri/crates/gamelib-signin/tests/fixtures/golden/`:
 *   verdict   `applySignInVerdict` over every store x prior flag x outcome x epoch (the decide table)
 *
 * The inputs are scripts written here (a store's flags, a probe's delay and answer, a step at a fake millisecond). The
 * expectations are never typed: `GAMELIB_WRITE_SIGNIN_GOLDEN=1` records what the real TypeScript did, and the default
 * compares. Nothing is module-mocked: the verdict, the epochs, the outcomes and the pass are the real modules over
 * plain-function doubles, so the Jest ratchet that counts module mocks is unchanged.
 */
import type { SendFrontendMessage } from 'backend/host/frontendMessage'
import type { SignInProbeOutcome } from 'common/signInState'
import { SIGN_IN_STORES } from 'common/signInState'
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
const FLOORS = { verdict: 72 }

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

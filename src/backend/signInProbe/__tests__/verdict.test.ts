/**
 * 49-04 Task 3 (R2, P1, D-10, D-18): `applySignInVerdict` is the single, fenced,
 * write-if-changed latch for the four stores whose verdict TypeScript writes (Humble's is Rust's since 94-29). `unknown` never writes (the
 * 260822-vov negative); a moved session epoch refuses the write (T-49-10).
 */
import { readdirSync, readFileSync } from 'fs'
import { join } from 'path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { logInfo } from 'backend/logger'
const sendFrontendMessage = jest.fn()
import type { SignInProbeOutcome } from 'common/signInState'
import { SIGN_IN_STORES } from 'common/signInState'
import type { VerdictStore } from '../verdict'

// 94-29 (D-24): Humble's verdict is applied by Rust (`humble_sign_in_probe`), so the arm is gone from verdict.ts.
const VERDICT_STORES: readonly VerdictStore[] = SIGN_IN_STORES.filter(
  (store): store is VerdictStore => store !== 'humble'
)
import { createSignInEpochs } from '../sessionEpoch'
import { applySignInVerdict } from '../verdict'
import { makeFakeSignInStores } from './fakeFlagStore'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  LogPrefix: { Backend: 'Backend' }
}))

const logInfoMock = logInfo as unknown as jest.Mock
const sendMock = sendFrontendMessage as unknown as jest.Mock

const { fakes, stores: verdictStores } = makeFakeSignInStores()
// One epoch instance, rebuilt per case (no reset hook: D-05, D-66.3-13).
let epochs = createSignInEpochs()
const deps = {
  sendFrontendMessage,
  stores: verdictStores,
  get epochs() {
    return epochs
  }
}
const bumpSignInEpoch = (store: VerdictStore) => epochs.bump(store)
const captureSignInEpoch = (store: VerdictStore) => epochs.capture(store)

const stores: Record<
  VerdictStore,
  { fake: (typeof fakes)[VerdictStore]; flag: string }
> = {
  legendary: { fake: fakes.legendary, flag: 'expired' },
  gog: { fake: fakes.gog, flag: 'expired' },
  nile: { fake: fakes.nile, flag: 'expired' },
  steam: { fake: fakes.steam, flag: 'credentialsMissing' }
}

beforeEach(() => {
  epochs = createSignInEpochs()
  for (const { fake } of Object.values(stores)) {
    fake.reset()
  }
})

const allWrites = () =>
  Object.values(stores).flatMap(({ fake }) => [...fake.sets, ...fake.deletes])

describe.each(VERDICT_STORES)('applySignInVerdict (%s)', (store) => {
  const { fake, flag } = stores[store]
  const epoch = () => captureSignInEpoch(store)

  it('expired with the flag unset latches with exactly one set', () => {
    expect(applySignInVerdict(deps, store, 'expired', epoch())).toBe('latched')
    expect(fake.sets).toEqual([[flag, true]])
    expect(fake.deletes).toEqual([])
  })

  it('expired again is unchanged and performs no set (R2 idempotency)', () => {
    fake.data.set(flag, true)
    expect(applySignInVerdict(deps, store, 'expired', epoch())).toBe(
      'unchanged'
    )
    expect(fake.sets).toEqual([])
    expect(fake.deletes).toEqual([])
  })

  it('two identical expired results set the flag once', () => {
    applySignInVerdict(deps, store, 'expired', epoch())
    expect(applySignInVerdict(deps, store, 'expired', epoch())).toBe(
      'unchanged'
    )
    expect(fake.sets).toHaveLength(1)
  })

  it('healthy with the flag set clears it with one delete', () => {
    fake.data.set(flag, true)
    expect(applySignInVerdict(deps, store, 'healthy', epoch())).toBe('cleared')
    expect(fake.deletes).toEqual([flag])
    expect(fake.sets).toEqual([])
  })

  it('healthy with the flag unset is unchanged and writes nothing', () => {
    expect(applySignInVerdict(deps, store, 'healthy', epoch())).toBe(
      'unchanged'
    )
    expect(allWrites()).toEqual([])
  })

  it.each([true, false])(
    '260822-vov: unknown never writes (flag set: %s)',
    (flagSet) => {
      if (flagSet) {
        fake.data.set(flag, true)
      }
      expect(applySignInVerdict(deps, store, 'unknown', epoch())).toBe(
        'unchanged'
      )
      expect(allWrites()).toEqual([])
      expect(fake.data.get(flag) === true).toBe(flagSet)
    }
  )

  it.each<SignInProbeOutcome>(['expired', 'healthy'])(
    'a moved epoch refuses a %s write and returns stale (R2 concurrency)',
    (outcome) => {
      const captured = epoch()
      bumpSignInEpoch(store)
      // `healthy` would clear a set flag, `expired` would latch an unset one.
      if (outcome === 'healthy') {
        fake.data.set(flag, true)
      }
      expect(applySignInVerdict(deps, store, outcome, captured)).toBe('stale')
      expect(allWrites()).toEqual([])
    }
  )

  it('touches no other store and only its own flag key', () => {
    applySignInVerdict(deps, store, 'expired', epoch())
    for (const other of VERDICT_STORES) {
      if (other === store) {
        continue
      }
      expect(stores[other].fake.sets).toEqual([])
      expect(stores[other].fake.deletes).toEqual([])
    }
    expect(fake.sets.map(([key]) => key)).toEqual([flag])
  })

  it('logs one store-and-result-only line per call', () => {
    applySignInVerdict(deps, store, 'expired', epoch())
    expect(logInfoMock).toHaveBeenCalledTimes(1)
    expect(logInfoMock).toHaveBeenCalledWith(
      `[signInProbe] ${store} verdict=latched`,
      'Backend'
    )
  })
})

describe('applySignInVerdict (Steam writes credentialsMissing, the rest write expired)', () => {
  it('the flag key per store', () => {
    expect(stores.steam.flag).toBe('credentialsMissing')
    for (const store of ['legendary', 'gog', 'nile'] as const) {
      expect(stores[store].flag).toBe('expired')
    }
  })
})

describe('Humble is not a verdict store (94-29, D-24)', () => {
  it("no store pushes humbleAuthState from here: the verdict and its push are Rust's", () => {
    for (const store of VERDICT_STORES) {
      applySignInVerdict(deps, store, 'expired', captureSignInEpoch(store))
    }
    expect(sendMock).not.toHaveBeenCalled()
  })

  it('verdict.ts names neither the Humble store nor its push', () => {
    const code = stripSourceComments(
      readFileSync(join(__dirname, '..', 'verdict.ts'), 'utf8')
    )
    expect(code).not.toMatch(/humbleConfigStore|humbleAuthState|stores\.humble/)
  })
})

describe('src/backend/signInProbe source gates', () => {
  const dir = join(__dirname, '..')
  const sources = readdirSync(dir)
    .filter((name) => name.endsWith('.ts'))
    .map((name) => ({
      name,
      code: stripSourceComments(readFileSync(join(dir, name), 'utf8'))
    }))

  it('finds the production modules this gate is meant to cover', () => {
    const names = sources.map((s) => s.name)
    expect(names).toEqual(
      expect.arrayContaining([
        'classify.ts',
        'outcomes.ts',
        'sessionEpoch.ts',
        'verdict.ts'
      ])
    )
  })

  it('references no GlobalConfig, setSetting or backend/config (D-10)', () => {
    for (const { name, code } of sources) {
      expect({
        name,
        hit: /GlobalConfig|setSetting|backend\/config/.test(code)
      }).toEqual({ name, hit: false })
    }
  })

  it('writes a flag to true only inside a latch lambda', () => {
    const verdict = sources.find((s) => s.name === 'verdict.ts')?.code ?? ''
    const writes = verdict.match(/\.set\([^)]*true\)/g)
    expect(writes ?? []).toEqual(['.set(key, true)'])
    expect(verdict).toMatch(/latch: \(\) => flagStore\.set\(key, true\)/)
  })
})

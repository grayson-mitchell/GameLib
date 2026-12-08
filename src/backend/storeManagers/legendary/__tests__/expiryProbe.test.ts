/**
 * 49-05 Task 1 (R2, P1, D-05, 260822-vov): Epic's expiry probe and its flag clear
 * sites. `expired` is set ONLY by `applySignInVerdict`, and only from an
 * authentication failure; sign-in success and logout clear it.
 *
 * `runRunnerCommand` is mocked and driven through `options.onOutput`, so no
 * binary is spawned (the isolated half of the fake-HOME two-profile rule holds
 * by construction).
 *
 * 91.1-12: the Epic probe's run and classification are Rust's (`legendary_probe`), so the
 * probe tests below answer its verdict over a mocked `requestRustInvoke` (the markers the
 * classifier reads are replayed by `golden_login.rs` and `classify.test.ts`); sign-in and
 * sign-out still run the TypeScript `LegendaryUser` here, through the mocked runner.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import {
  createTestSignInProbe,
  type TestSignInProbe
} from 'backend/testUtils/testSignInProbe'
import { applySignInVerdict } from 'backend/signInProbe/verdict'
import { probeLegendarySession } from 'backend/signInProbe/runnerProbes'
import type { FakeFlagStore } from 'backend/signInProbe/__tests__/fakeFlagStore'
import { LegendaryUser, type LegendaryUserDeps } from '../user'
import type { Stores } from 'backend/services/types'

const { legendaryConfigStore } = jest.requireMock<Stores['legendary']>(
  'backend/storeManagers/legendary/stores'
)

jest.mock('../constants', () => ({
  deriveLegendaryPaths: () => ({
    legendaryUserInfo: '/tmp/gamelib-legendary-expiry-test/user.json'
  })
}))
jest.mock('backend/logger', () => ({
  logDebug: jest.fn(),
  logInfo: jest.fn(),
  logError: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Legendary: 'Legendary', Backend: 'Backend' }
}))
jest.mock('../../../utils', () => ({
  clearCache: jest.fn(),
  startLegendaryCleanup: jest.fn()
}))
jest.mock('../../../login/userAgent', () => ({
  standardBrowserUserAgent: () => 'Mozilla/5.0 (Test)'
}))

const mockRunRunnerCommand = jest.fn()
const mockRustInvoke = jest.fn()

// Plain-object fake store (immune to resetMocks) for this store's verdict flag.
jest.mock('backend/storeManagers/legendary/stores', () => ({
  legendaryConfigStore: jest
    .requireActual<
      typeof import('backend/signInProbe/__tests__/fakeFlagStore')
    >('backend/signInProbe/__tests__/fakeFlagStore')
    .makeFakeFlagStore()
}))

const flag = legendaryConfigStore as unknown as FakeFlagStore
// One sign-in owner per case (D-05: no reset hooks); the deps read it at call time.
let probe: TestSignInProbe
const verdictDeps = {
  stores: { legendary: { legendaryConfigStore: flag } },
  get epochs() {
    return probe.epochs
  }
} as unknown as Parameters<typeof applySignInVerdict<'legendary'>>[0]
const probeDeps = {
  requestRustInvoke: (...args: unknown[]) => mockRustInvoke(...args)
} as unknown as Parameters<typeof probeLegendarySession>[0]

const kvsConfigStore = { delete: jest.fn(), set: jest.fn(), get: jest.fn() }

function userDeps(): LegendaryUserDeps {
  return {
    signIn: probe,
    libraryManagers: {
      legendary: {
        runRunnerCommand: (...args: unknown[]) => mockRunRunnerCommand(...args)
      }
    },
    stores: {
      kvs: { configStore: kvsConfigStore },
      legendary: { legendaryConfigStore }
    }
  } as unknown as LegendaryUserDeps
}

type RunOptions = { onOutput?: (chunk: string) => void }

function armRunner(
  chunks: string[],
  result: { error?: string; abort?: boolean } = {}
) {
  mockRunRunnerCommand.mockImplementation(
    (_command: unknown, options: RunOptions) => {
      chunks.forEach((chunk) => options.onOutput?.(chunk))
      return Promise.resolve({
        stdout: '',
        stderr: '',
        error: result.error,
        abort: result.abort ?? false
      })
    }
  )
}

/** The pass's shape: capture the epoch, probe, apply. */
async function probeAndApply() {
  const epoch = probe.epochs.capture('legendary')
  const outcome = await probeLegendarySession(probeDeps)
  return {
    outcome,
    result: applySignInVerdict(verdictDeps, 'legendary', outcome, epoch)
  }
}

beforeEach(() => {
  flag.reset()
  probe = createTestSignInProbe()
  armRunner([])
})

describe('Epic: an authentication failure latches the flag', () => {
  it('latches expired for the expired verdict Rust classified, through applySignInVerdict', async () => {
    mockRustInvoke.mockResolvedValue('expired')

    const { outcome, result } = await probeAndApply()

    expect(outcome).toBe('expired')
    expect(result).toBe('latched')
    expect(flag.data.get('expired')).toBe(true)
  })
})

describe('Epic: a non-auth failure leaves the flag unchanged (260822-vov)', () => {
  it.each([
    [
      'an unknown verdict (a network failure, an abort or a joined spawn)',
      () => mockRustInvoke.mockResolvedValue('unknown')
    ],
    [
      'a rejected call (the shell not ready, a lost reply)',
      () =>
        mockRustInvoke.mockRejectedValue(new Error('legendary_probe:not-ready'))
    ],
    [
      'an answer that is not a verdict',
      () => mockRustInvoke.mockResolvedValue({ outcome: 'expired' })
    ]
  ])('%s does not set expired', async (_label, arm) => {
    arm()

    const applied = await probeAndApply()

    expect(applied.outcome).toBe('unknown')
    expect(applied.result).toBe('unchanged')
    expect(flag.sets).toEqual([])
    expect(flag.data.has('expired')).toBe(false)
  })

  it('does not clear an already latched flag on a non-auth failure either', async () => {
    flag.data.set('expired', true)
    mockRustInvoke.mockResolvedValue('unknown')

    await probeAndApply()

    expect(flag.data.get('expired')).toBe(true)
    expect(flag.deletes).toEqual([])
  })
})

describe('Epic: sign-in success and logout clear the flag', () => {
  it('login success deletes expired and publishes healthy via noteSignInSucceeded', async () => {
    flag.data.set('expired', true)
    armRunner([])

    const res = await LegendaryUser.login(userDeps(), 'auth-code-123')

    expect(res.status).toBe('done')
    expect(flag.deletes).toContain('expired')
    expect(flag.data.has('expired')).toBe(false)
    expect(probe.outcomes.get().legendary).toBe('healthy')
    expect(probe.pushed).toContainEqual(
      expect.objectContaining({ legendary: 'healthy' })
    )
  })

  it('a failed login leaves the flag and the outcome alone', async () => {
    flag.data.set('expired', true)
    armRunner([], { error: 'login exploded' })

    const res = await LegendaryUser.login(userDeps(), 'auth-code-123')

    expect(res.status).toBe('failed')
    expect(flag.data.get('expired')).toBe(true)
    expect(probe.outcomes.get().legendary).toBeUndefined()
  })

  it('logout deletes expired, returns the outcome to pending and bumps the epoch', async () => {
    flag.data.set('expired', true)
    probe.outcomes.noteSignInSucceeded('legendary')
    const epochBefore = probe.epochs.capture('legendary')
    armRunner([])

    // The cookie wipe steps are not under test (no login-window seam is
    // installed, so the fatal step rejects); the credential-side cleanup runs
    // unconditionally before that rethrow (Phase 40 CR-03).
    await LegendaryUser.logout(userDeps()).catch(() => undefined)

    expect(flag.data.has('expired')).toBe(false)
    expect(probe.outcomes.get().legendary).toBeUndefined()
    expect(probe.epochs.capture('legendary')).not.toBe(epochBefore)
  })
})

describe('Epic: the only latch is applySignInVerdict (source gate)', () => {
  it('legendary/user.ts never writes set("expired", true)', () => {
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'user.ts'), 'utf8')
    )
    expect(source).not.toMatch(/set\(\s*'expired'\s*,\s*true\s*\)/)
  })
})

describe('Epic: a probe that began before a sign-in cannot re-set expired', () => {
  it('returns stale with no write when the epoch moved after the probe started', () => {
    const epochAtStart = probe.epochs.capture('legendary')
    probe.outcomes.noteSignInSucceeded('legendary')

    const result = applySignInVerdict(
      verdictDeps,
      'legendary',
      'expired',
      epochAtStart
    )

    expect(result).toBe('stale')
    expect(flag.sets).toEqual([])
    expect(flag.data.has('expired')).toBe(false)
  })
})

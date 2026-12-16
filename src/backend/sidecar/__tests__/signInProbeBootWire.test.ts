/**
 * Phase 49 Plan 08 (R3, A10) wired the sign-in probe pass into `init()` AFTER the READY write and registered its outcomes pull
 * handler BEFORE it. Phase 92.3 plan 14 moved both to the shell's Rust sign-in owner (`signin_dispatch.rs`, activated at the READY
 * line; `getSignInProbeOutcomes` is a native `signin` channel), so `init()` now writes READY and does neither: the boot steps
 * `sign-in-probe` and `sign-in-probe-outcomes` are gone. The `signInProbe/` modules stay, unread, until 92.3-19 deletes them.
 *
 * Each case boots once via bootFresh() into a fresh module registry (D-08).
 *
 * NO `expect(...).toHaveBeenCalled()` on `runOnceWhenOnline` or
 * `onConnectivityChange` anywhere in this file -- the vacuous shape banned in
 * this file family. Every assertion is on ORDER, an effect only the real
 * `init()` can produce.
 *
 * NO reference to the `'node:os'` specifier. Containment is structural via
 * `src/backend/jest.setupContainment.ts`.
 */

// ── electron / electron-store — route Jest's resolution at the REAL sidecar shims ──────────
// ── axios — never a real network call (initOnlineMonitor()'s pingSites() runs during init()) ─
jest.mock('axios', () => ({
  __esModule: true,
  default: {
    head: jest.fn(() => Promise.resolve({ status: 200 })),
    get: jest.fn(),
    create: jest.fn(() => ({ get: jest.fn(), head: jest.fn() }))
  }
}))

// ── online_monitor — stubbed so init()'s own listener registration never runs against the
//    mocked emitter shape. Plain functions: `resetMocks: true` would strip a `jest.fn` body.

// ── The two modules under test's collaborators: each records its call order. ──────────────
const mockOrder: string[] = []
const mockFullOrder: string[] = []
jest.mock('../../signInProbe/pass', () => ({
  createSignInProbePass: () => ({
    request: () => undefined,
    start: () => {
      mockOrder.push('start')
      mockFullOrder.push('start')
    }
  })
}))
jest.mock('../../signInProbe/outcomes', () => {
  const actual = jest.requireActual<
    typeof import('../../signInProbe/outcomes')
  >('../../signInProbe/outcomes')
  return {
    ...actual,
    createSignInProbeOutcomes: (
      deps: Parameters<typeof actual.createSignInProbeOutcomes>[0]
    ) => ({
      ...actual.createSignInProbeOutcomes(deps),
      registerHandler: () => {
        mockFullOrder.push('handler')
      }
    })
  }
})

// ── Imports (after mocks) ────────────────────────────────────────────────────
import { PassThrough } from 'node:stream'
import { READY_SENTINEL } from 'common/types/sidecarTransport'
import { bootFresh } from './helpers/sidecarHarness'

/** An output stream that records the moment the READY sentinel is written. */
function recordingOutput(): PassThrough {
  const output = new PassThrough()
  const write = output.write.bind(output) as (...args: unknown[]) => boolean
  output.write = ((chunk: unknown, ...rest: unknown[]) => {
    if (String(chunk).includes(READY_SENTINEL)) {
      mockOrder.push('ready')
      mockFullOrder.push('ready')
    }
    return write(chunk, ...rest)
  }) as typeof output.write
  return output
}

beforeEach(() => {
  mockOrder.length = 0
  mockFullOrder.length = 0
})

describe('Phase 92.3-14 -- the boot no longer owns the sign-in probe pass or the outcomes pull', () => {
  it('writes READY and starts no pass: the shell owns the pass from the READY line', () => {
    bootFresh({ output: recordingOutput() })

    expect(mockOrder).toEqual(['ready'])
  })

  it('registers no outcomes pull handler: `getSignInProbeOutcomes` is a native channel', () => {
    bootFresh({ output: recordingOutput() })

    expect(mockFullOrder).toEqual(['ready'])
  })

  it('one boot registers the handler and starts the pass zero times', () => {
    bootFresh({ output: recordingOutput() })

    expect(mockFullOrder.filter((e) => e === 'handler')).toHaveLength(0)
    expect(mockFullOrder.filter((e) => e === 'start')).toHaveLength(0)
  })
})

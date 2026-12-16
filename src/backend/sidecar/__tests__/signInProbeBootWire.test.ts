/**
 * Phase 49 Plan 08 (R3, A10) wired the sign-in probe pass into `init()` AFTER the READY write and registered its outcomes pull
 * handler BEFORE it. Phase 92.3 plan 14 moved both to the shell's Rust sign-in owner (`signin_dispatch.rs`, activated at the READY
 * line; `getSignInProbeOutcomes` is a native `signin` channel), so `init()` now writes READY and does neither: the boot steps
 * `sign-in-probe` and `sign-in-probe-outcomes` are gone. Phase 92.3 plan 19 deleted the `signInProbe/` modules and the third step,
 * `sign-in-probe-state`, so this file no longer replaces them with order recorders: it asserts READY alone and the step names' absence.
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

const mockOrder: string[] = []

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
    }
    return write(chunk, ...rest)
  }) as typeof output.write
  return output
}

beforeEach(() => {
  mockOrder.length = 0
})

describe('Phase 92.3-19 -- the boot owns no sign-in probe state, pass or outcomes pull', () => {
  it('writes READY and nothing else records an order: the shell owns the pass from the READY line', () => {
    bootFresh({ output: recordingOutput() })

    expect(mockOrder).toEqual(['ready'])
  })

  it('registers no step named for the sign-in probe: the TypeScript state, pass and handler are deleted', () => {
    const { BOOT_STEP_NAMES } = jest.requireActual<{
      BOOT_STEP_NAMES: readonly string[]
    }>('../bootstrap')
    for (const name of [
      'sign-in-probe',
      'sign-in-probe-outcomes',
      'sign-in-probe-state'
    ]) {
      expect(BOOT_STEP_NAMES).not.toContain(name)
    }
  })
})

/**
 * Records, then holds, the focus-reconcile goldens `gamelib_app::install_reconcile` replays (98.2-17). See `../harness.ts`.
 */
import {
  holdToFloor,
  record,
  recordOrCompare,
  type ReconcileCase
} from '../harness'

/** The fewest cases the family may hold; the Rust replay carries the same number. */
const CASE_FLOOR = 12

const PATH_A = '/steam/steamapps/common/Alpha'
const PATH_B = '/steam/steamapps/common/Beta'

/** One flipped app whose check, probe and write all answer. */
const checked = (verdict: '32' | '64' | null) => ({
  appId: '440',
  installPath: PATH_A,
  check: { reply: { needed: true } },
  verdict: { reply: verdict },
  apply: { reply: null }
})

const CASES: ReconcileCase[] = [
  {
    id: 'linux--flips',
    description: 'off macOS the pass is the reconcile alone, whatever it flips',
    platform: 'linux',
    flipped: [checked('32')]
  },
  {
    id: 'mac--no-flips',
    description: 'nothing flipped: no poll status read and no arch check',
    platform: 'darwin',
    flipped: []
  },
  {
    id: 'mac--polled-pathless-and-two-checked',
    description:
      'an app with an install poll and one with no install path are skipped; the two others are checked',
    platform: 'darwin',
    flipped: [
      { appId: '10', installPath: '/steam/polled', polling: true },
      { appId: '20', installPath: null },
      checked('32'),
      {
        appId: '620',
        installPath: PATH_B,
        check: { reply: { needed: true } },
        verdict: { reply: '64' },
        apply: { reply: null }
      }
    ]
  },
  {
    id: 'mac--check-not-needed',
    description: 'the owner says no probe is worth running',
    platform: 'darwin',
    flipped: [
      {
        appId: '440',
        installPath: PATH_A,
        check: { reply: { needed: false } }
      }
    ]
  },
  {
    id: 'mac--verdict-32',
    description: 'a 32-bit verdict is handed to the owner',
    platform: 'darwin',
    flipped: [checked('32')]
  },
  {
    id: 'mac--verdict-64',
    description: 'a 64-bit verdict is handed to the owner',
    platform: 'darwin',
    flipped: [checked('64')]
  },
  {
    id: 'mac--verdict-null',
    description: 'no verdict is logged as inconclusive and nothing is written',
    platform: 'darwin',
    flipped: [checked(null)]
  },
  {
    id: 'mac--check-rejects',
    description: 'a check the owner cannot answer is logged by kind',
    platform: 'darwin',
    flipped: [
      {
        appId: '440',
        installPath: PATH_A,
        check: { error: 'steamlib_mac_arch:no-owner' }
      }
    ]
  },
  {
    id: 'mac--probe-rejects',
    description: 'a probe that fails is inconclusive',
    platform: 'darwin',
    flipped: [
      {
        appId: '440',
        installPath: PATH_A,
        check: { reply: { needed: true } },
        verdict: { error: 'steampoll_mac_arch_verdict:failed' }
      }
    ]
  },
  {
    id: 'mac--verdict-write-rejects',
    description: 'a verdict the owner cannot take is logged by kind',
    platform: 'darwin',
    flipped: [
      {
        appId: '440',
        installPath: PATH_A,
        check: { reply: { needed: true } },
        verdict: { reply: '32' },
        apply: { error: 'steamlib_mac_arch:no-owner' }
      }
    ]
  },
  {
    id: 'mac--status-rejects',
    description: 'an unreadable poll status skips the whole arch check',
    platform: 'darwin',
    status: { error: 'steampoll_status:failed' },
    flipped: [checked('32')]
  },
  {
    id: 'mac--reconcile-rejects',
    description: 'a failed pass is warned and nothing else runs',
    platform: 'darwin',
    reconcile: { error: 'steamlib_reconcile:no-owner' },
    flipped: [checked('32')]
  }
]

describe('focus reconcile oracle', () => {
  it.each(CASES.map((one) => [one.id, one] as const))(
    '%s',
    async (_id, one) => {
      await recordOrCompare(one)
    }
  )

  it('the fake answers in shapes the TypeScript takes: both apps are checked through', async () => {
    const two = CASES.find(
      (one) => one.id === 'mac--polled-pathless-and-two-checked'
    )
    const golden = await record(two!)

    expect(Object.keys(golden.appCalls)).toEqual(['440', '620'])
    expect(golden.appCalls['620']!.map(([channel]) => channel)).toEqual([
      'steamlib_mac_arch',
      'steampoll_mac_arch_verdict',
      'steamlib_mac_arch'
    ])
    expect(golden.logs).toEqual([])
  })

  it('holds the family to its floor', () => {
    holdToFloor(
      CASES.map((one) => one.id),
      CASE_FLOOR
    )
  })
})

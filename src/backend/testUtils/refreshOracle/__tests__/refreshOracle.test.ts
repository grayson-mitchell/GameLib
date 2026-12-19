/**
 * The refresh oracle (98.2-15): drives the real `refreshLibrary` handler through each case and records, or compares, the
 * golden the Rust port (`gamelib_app::refresh`) replays. `GAMELIB_WRITE_REFRESH_GOLDEN=1` records; the default run
 * compares, so a hand edit of a golden or a change in the TypeScript fails here.
 */
import * as logger from 'backend/logger'
import { registerSteamFlows } from 'backend/sidecar/steamFlowRegistration'
import { createAuthTriggerShim } from 'backend/storeManagers/steam/session/authTriggerShim'
import {
  assertRefreshManifest,
  RUNNER_ORDER,
  runRefreshCase,
  syncRefreshManifest,
  writeOrCompareRefreshGolden,
  type RefreshCase,
  type RefreshGolden,
  type Wiring
} from '../harness'

/** The fewest cases the family may hold; the Rust replay carries the same number. */
const CASE_FLOOR = 33

const wiring: Wiring = {
  register: registerSteamFlows as unknown as Wiring['register'],
  createAuthTrigger: createAuthTriggerShim,
  captureLog: (sink) => {
    jest
      .spyOn(logger, 'logInfo')
      .mockImplementation((message, prefix) => sink('info', message, prefix))
    jest
      .spyOn(logger, 'logWarning')
      .mockImplementation((message, prefix) => sink('warning', message, prefix))
  }
}

const CASES: RefreshCase[] = [
  { id: 'all--no-args', args: [] },
  { id: 'all--undefined-args', args: [undefined, undefined] },
  { id: 'all--null', args: [null, null] },
  { id: 'all--word', args: ['all'] },
  ...RUNNER_ORDER.map((runner) => ({
    id: `single--${runner}`,
    args: [runner]
  })),
  { id: 'unknown--word', args: ['bogus'] },
  { id: 'unknown--empty', args: [''] },
  { id: 'unknown--constructor', args: ['constructor'] },
  { id: 'unknown--proto', args: ['__proto__'] },
  { id: 'unknown--capitalised', args: ['Steam'] },
  ...RUNNER_ORDER.map((runner) => ({
    id: `single--${runner}-rejects`,
    args: [runner],
    rejects: [runner]
  })),
  ...RUNNER_ORDER.map((runner) => ({
    id: `all--${runner}-rejects`,
    args: ['all'],
    rejects: [runner]
  })),
  { id: 'all--every-store-rejects', args: [], rejects: [...RUNNER_ORDER] },
  { id: 'single--steam-humble-rejects', args: ['steam'], humbleRejects: true },
  { id: 'all--humble-rejects', args: ['all'], humbleRejects: true },
  {
    id: 'all--steam-and-humble-reject',
    args: [null],
    rejects: ['steam'],
    humbleRejects: true
  },
  { id: 'origin--steam-user', args: ['steam', 'user'] },
  { id: 'origin--all-startup', args: [undefined, 'startup'] },
  { id: 'origin--gog-user', args: ['gog', 'user'] },
  { id: 'origin--unlisted', args: ['all', 'something-else'] },
  { id: 'origin--unknown-runner', args: ['bogus', 'user'] }
]

const IDS = CASES.map((testCase) => testCase.id)

describe('refresh goldens recorded from the TypeScript (98.2-15)', () => {
  const goldens = new Map<string, RefreshGolden>()

  it.each(CASES.map((testCase) => [testCase.id, testCase] as const))(
    '%s',
    async (id, testCase) => {
      const golden = await runRefreshCase(testCase, wiring)
      goldens.set(id, golden)
      writeOrCompareRefreshGolden(id, golden)
    }
  )

  it('keeps a manifest at or above the floor', () => {
    syncRefreshManifest(IDS, CASE_FLOOR)
    assertRefreshManifest(IDS, CASE_FLOOR)
  })

  it('refuses an empty case list', () => {
    expect(() => assertRefreshManifest([], CASE_FLOOR)).toThrow(
      /below the floor|at or above/
    )
  })

  it('recorded the trigger note first, and no refresh for an unknown runner', () => {
    expect(goldens.size).toBe(CASES.length)
    for (const [id, { effects }] of goldens) {
      expect([id, effects[0]?.rust]).toEqual([
        id,
        'steamsvc_note_refresh_trigger'
      ])
      if (/unknown/.test(id)) {
        expect([id, effects.filter((e) => 'refresh' in e)]).toEqual([id, []])
      }
    }
  })
})

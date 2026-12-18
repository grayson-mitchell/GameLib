/**
 * The connectivity oracle (98-04): drives the real `createOnlineMonitor` through each case and records, or compares, the
 * golden the Rust state machine (`gamelib_app::connectivity::Monitor`) replays. `GAMELIB_WRITE_CONNECTIVITY_GOLDEN=1`
 * records; the default run compares, so a hand edit of a golden or a change in `online_monitor.ts` fails here.
 */
import {
  assertConnectivityManifest,
  runConnectivityCase,
  syncConnectivityManifest,
  writeOrCompareConnectivityGolden,
  type ConnectivityCase
} from '../harness'

/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const CASE_FLOOR = 1

const CASES: ConnectivityCase[] = [
  {
    id: 'start-first-round-online',
    description:
      'start() runs the first round; one host answering (any HTTP status) makes the monitor online',
    steps: [
      { kind: 'start' },
      { kind: 'get-status' },
      {
        kind: 'probe-answered',
        round: 1,
        host: 'github.com',
        statusCode: 200,
        elapsedMs: 120
      },
      { kind: 'get-status' }
    ]
  }
]

describe('connectivity oracle', () => {
  it.each(CASES)('records $id', async (testCase) => {
    const golden = await runConnectivityCase(testCase)
    writeOrCompareConnectivityGolden(testCase.id, golden)
  })

  it('records the same golden twice: nothing in a case depends on the host or the run', async () => {
    const first = CASES[0]
    if (!first) throw new Error('no case to run')
    expect(JSON.stringify(await runConnectivityCase(first))).toBe(
      JSON.stringify(await runConnectivityCase(first))
    )
  })

  it('holds one golden per case, at or above the floor', () => {
    const ids = CASES.map((testCase) => testCase.id)
    syncConnectivityManifest(ids, CASE_FLOOR)
    assertConnectivityManifest(ids, CASE_FLOOR)
  })

  it('refuses an empty case list', () => {
    expect(() => assertConnectivityManifest([], CASE_FLOOR)).toThrow()
  })
})

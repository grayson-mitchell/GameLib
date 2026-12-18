/**
 * The connectivity oracle (98-04): drives the real `createOnlineMonitor` through each case and records, or compares, the
 * golden the Rust state machine (`gamelib_app::connectivity::Monitor`) replays. `GAMELIB_WRITE_CONNECTIVITY_GOLDEN=1`
 * records; the default run compares, so a hand edit of a golden or a change in `online_monitor.ts` fails here.
 */
import {
  assertConnectivityManifest,
  PROBE_HOSTS,
  runConnectivityCase,
  syncConnectivityManifest,
  writeOrCompareConnectivityGolden,
  type ConnectivityCase,
  type ConnectivityInput
} from '../harness'

/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const CASE_FLOOR = 22

const GITHUB = 'github.com'

const answered = (
  round: number,
  host: string = GITHUB,
  statusCode = 200,
  elapsedMs = 120
): ConnectivityInput => ({
  kind: 'probe-answered',
  round,
  host,
  statusCode,
  elapsedMs
})

const REASONS = ['ENOTFOUND', 'ECONNABORTED', 'ETIMEDOUT', 'ENETUNREACH']

/** Every host of round `round` fails, each with its own reason and time. */
const failed = (round: number): ConnectivityInput => ({
  kind: 'probe-failed',
  round,
  failures: PROBE_HOSTS.map((host, i) => ({
    host,
    reason: REASONS[i] ?? 'ENOTFOUND',
    elapsedMs: 40 + 10 * i
  }))
})

/** `count` countdown ticks of one second. */
const ticks = (count: number): ConnectivityInput[] =>
  Array.from({ length: count }, () => ({ kind: 'retry-tick' }))

const start: ConnectivityInput = { kind: 'start' }
const status: ConnectivityInput = { kind: 'get-status' }
const watchTick: ConnectivityInput = { kind: 'watch-tick' }
const renderer = (value: string): ConnectivityInput => ({
  kind: 'renderer-status',
  status: value
})
const rendererOnline: ConnectivityInput = { kind: 'renderer-online' }
const recheck: ConnectivityInput = {
  kind: 'recheck',
  reason: 'launch',
  finding: 'no-interface'
}
const checkDone = (offline: boolean): ConnectivityInput => ({
  kind: 'fresh-check-done',
  offline
})

const CASES: ConnectivityCase[] = [
  {
    id: 'start-first-round-online',
    description:
      'start() runs the first round; one host answering (any HTTP status) makes the monitor online',
    steps: [start, status, answered(1), status]
  },
  {
    id: 'first-round-http-error-answer-counts-online',
    description:
      'a 403 from one host is an answer: the probe checks the network path, not the site',
    steps: [start, answered(1, 'store.epicgames.com', 403, 85), status]
  },
  {
    id: 'failed-round-counts-down-5-then-round-2',
    description:
      'every host failing publishes retryIn 5, then 4 to 0 once a second; at 0 round 2 starts and an answer makes it online',
    steps: [
      start,
      failed(1),
      status,
      ...ticks(5),
      status,
      answered(2, 'gog.com', 200, 210),
      status
    ]
  },
  {
    id: 'second-failure-waits-10',
    description:
      'round 2 failing waits 10 seconds (the wait grows by 5 each failed round) before round 3',
    steps: [
      start,
      failed(1),
      ...ticks(5),
      failed(2),
      status,
      ...ticks(10),
      status
    ]
  },
  {
    id: 'backoff-grows-5-10-15-and-online-stops-it',
    description:
      'the waits run 5, 10, 15; a set-connectivity-online during the third countdown cancels it',
    steps: [
      start,
      failed(1),
      ...ticks(5),
      failed(2),
      ...ticks(10),
      failed(3),
      status,
      ...ticks(3),
      rendererOnline,
      status
    ]
  },
  {
    id: 'renderer-offline-during-countdown-cancels-it',
    description:
      'a renderer offline during the countdown cancels the timer and starts no round',
    steps: [start, failed(1), ...ticks(2), status, renderer('offline'), status]
  },
  {
    id: 'renderer-offline-cancels-round-late-answer-ignored',
    description:
      'a renderer offline cancels the running round; its host answering or failing afterwards changes nothing',
    steps: [start, renderer('offline'), answered(1), failed(1), status]
  },
  {
    id: 'set-connectivity-online-cancels-round-late-answer-ignored',
    description:
      'set-connectivity-online during a round makes the late answer of that round ignored',
    steps: [start, rendererOnline, answered(1, 'gog.com', 200, 300), status]
  },
  {
    id: 'renderer-check-online-replaces-running-round',
    description:
      'the renderer echoing check-online replaces the running round; the old round answering is ignored, the new one decides',
    steps: [
      start,
      renderer('check-online'),
      answered(1),
      answered(2, 'cloudflare-dns.com', 200, 95),
      status
    ]
  },
  {
    id: 'renderer-offline-resets-the-backoff',
    description:
      'a renderer move to offline resets the wait to 5, so the next failed round waits 5 and not 10',
    steps: [
      start,
      failed(1),
      renderer('offline'),
      renderer('check-online'),
      failed(2),
      status
    ]
  },
  {
    id: 'renderer-check-online-keeps-the-backoff',
    description:
      'a renderer check-online during a countdown does not reset the wait: the next failed round waits 10',
    steps: [start, failed(1), renderer('check-online'), failed(2), status]
  },
  {
    id: 'renderer-online-resets-the-backoff',
    description:
      'a renderer move to online resets the wait: after a later failed round it is 5 again',
    steps: [
      start,
      failed(1),
      ...ticks(5),
      failed(2),
      rendererOnline,
      renderer('check-online'),
      failed(3),
      status
    ]
  },
  {
    id: 'recheck-while-online-moves-to-check-online',
    description:
      'recheckConnectivity while online moves to check-online with the source text, starts a round and recovers on an answer',
    steps: [start, answered(1), recheck, status, answered(2), status]
  },
  {
    id: 'recheck-while-not-online-is-a-no-op',
    description:
      'recheckConnectivity while checking, counting down or offline changes nothing',
    steps: [
      start,
      recheck,
      failed(1),
      recheck,
      renderer('offline'),
      recheck,
      status
    ]
  },
  {
    id: 'watch-finds-offline-then-recovers',
    description:
      'a watch tick while online runs the fresh check; offline moves to check-online, the round fails, counts down and a later round answers',
    watch: true,
    steps: [
      start,
      answered(1),
      watchTick,
      checkDone(true),
      failed(2),
      ...ticks(5),
      answered(3),
      status
    ]
  },
  {
    id: 'watch-finds-online-no-move',
    description:
      'a watch check that finds the network online moves nothing, and the next beat runs another',
    watch: true,
    steps: [start, answered(1), watchTick, checkDone(false), watchTick, status]
  },
  {
    id: 'watch-check-fails-open',
    description:
      'a watch check that fails logs an error and does not move the status; the next beat runs another',
    watch: true,
    steps: [
      start,
      answered(1),
      watchTick,
      { kind: 'fresh-check-failed', error: 'Error: boom' },
      status,
      watchTick
    ]
  },
  {
    id: 'watch-tick-skipped-while-check-in-flight',
    description:
      'a beat that lands while a check is running is skipped, so at most one runs; the beat after it settles runs one',
    watch: true,
    steps: [
      start,
      answered(1),
      watchTick,
      watchTick,
      checkDone(false),
      watchTick
    ]
  },
  {
    id: 'watch-ticks-while-not-online-do-nothing',
    description:
      'the watch runs only while online: beats during the first round or while offline start no check',
    watch: true,
    steps: [start, watchTick, renderer('offline'), watchTick, status]
  },
  {
    id: 'watch-result-after-status-moved-is-ignored',
    description:
      'an offline finding that arrives after the status moved away from online is not ours to flip',
    watch: true,
    steps: [
      start,
      answered(1),
      watchTick,
      renderer('offline'),
      checkDone(true),
      status
    ]
  },
  {
    id: 'get-status-reply-equals-the-last-publish',
    description:
      'the get-connectivity-status reply is the last publish at every point of a failing, counting and recovering run',
    steps: [
      start,
      status,
      failed(1),
      status,
      ...ticks(1),
      status,
      rendererOnline,
      status
    ]
  },
  {
    id: 'renderer-unknown-status-string',
    description:
      'the TS accepts any string from the renderer as the status; the Rust machine takes a closed enum (see deltas.json)',
    steps: [start, renderer('banana'), status]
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

/**
 * The session oracle (89-06, D-17, D-25): the in-process game-session flags the Steam install poll
 * reads each tick, recorded before any Rust owner code exists. The Rust owner (89-10) takes the
 * session over, so what it must reproduce is pinned here from the real TypeScript.
 *
 * The code under test is the real one:
 *   - `createSteamGameSessionState`   the per-boot session: the native in-flight map (a
 *                                     `MirroredInFlightMap`), `bridgeFailedThisSession`, the
 *                                     `isNativeInstallInFlight` read,
 *   - `SteamGame.stop`                the `aborted` flip of a tracked native download, and the abort
 *                                     call that goes with it.
 *
 * The in-flight map pushes every change to Rust (`steampoll_native_in_flight { appId, inFlight }`) on
 * one promise chain, so Rust applies the pushes in call order even when a reply is slow (80-REVIEW
 * C-WR-06). A case scripts the latency of each push in event-loop turns, so a slow first reply is a
 * recorded fact: under the chain the events read `sent 0, settled 0, sent 1, settled 1`, never
 * `sent 0, sent 1, settled 1, settled 0`. A step runs its ops synchronously, back to back (a fast set
 * then delete), and then waits for the chain to go quiet. `rustView` is what Rust holds after each
 * push is delivered, in delivery order (a rejected push never reaches it): the flags a consumer that only
 * sees the pushes ends up with,
 * and what 89-10's token protocol must converge to in any delivery order (the STM-01 probe
 * "interrupted or parallel").
 *
 * The run ledger (D-11) has no TypeScript counterpart and is not recorded. A dialog or a real Rust
 * channel is never reached: `requestRustInvoke` is the case's own recorder.
 *
 * `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-20 candidate in
 * the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import { RUST_STEAMPOLL_NATIVE_IN_FLIGHT } from 'common/types/sidecarTransport'
import type { ManagerDeps } from 'backend/services/types'
import SteamGame from 'backend/storeManagers/steam/games'
import {
  createSteamGameSessionState,
  type SteamGameSessionState
} from 'backend/storeManagers/steam/gameSessionState'
import {
  GATE_TAGS,
  assertManifest,
  expectEmptyCasesToFail,
  normalisePaths,
  steamLibGoldenMode,
  syncManifest,
  withSteamLibOracleProfile,
  writeOrCompareGolden,
  type GateTag
} from 'backend/testUtils/steamLibOracle/harness'
import { spyLogs, type LogLine } from './oracleCommon'

const SLICE = 'session'
const MODE = steamLibGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const SESSION_FLOOR = 19

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

const A = '1000'
const B = '2000'

type SessionOp =
  /** `nativeInstallsInFlight.set(appId, { promise, aborted })` */
  | { op: 'inFlightSet'; appId: string; aborted?: boolean }
  | { op: 'inFlightDelete'; appId: string }
  | { op: 'inFlightClear' }
  /** `SteamGame.stop()` for an appId with a tracked native download. */
  | { op: 'stop'; appId: string }
  | { op: 'markBridgeFailed'; appId: string }
  | { op: 'clearBridgeFailed'; appId: string }

interface SessionCase {
  id: string
  tag: GateTag
  /** Each step runs its ops synchronously, then waits for the push chain to go quiet. */
  steps: SessionOp[][]
  /** The latency of push `n` (0-based, across the case) in event-loop turns; default 0. */
  latencyTurns?: number[]
  /** The pushes (by index) whose reply rejects. */
  rejectPushes?: number[]
  /** The session is built without a Rust seam (as the unit tests build it): nothing is pushed. */
  noRust?: boolean
}

const caseOf = (
  id: string,
  steps: SessionOp[][],
  extra: Partial<
    Pick<SessionCase, 'latencyTurns' | 'rejectPushes' | 'noRust'>
  > = {}
): SessionCase => ({ id: `session--${id}`, tag: 'none', steps, ...extra })

const set = (appId: string, aborted = false): SessionOp => ({
  op: 'inFlightSet',
  appId,
  ...(aborted ? { aborted } : {})
})
const del = (appId: string): SessionOp => ({ op: 'inFlightDelete', appId })
const clear: SessionOp = { op: 'inFlightClear' }
const mark = (appId: string): SessionOp => ({
  op: 'markBridgeFailed',
  appId
})
const unmark = (appId: string): SessionOp => ({
  op: 'clearBridgeFailed',
  appId
})

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

function sessionCases(): SessionCase[] {
  const stop = (appId: string): SessionOp => ({ op: 'stop', appId })
  return [
    // The tracer: a set then a delete for one app, back to back, with a slow first reply. The chain
    // sends the second push only after the first settled, so Rust sees true then false.
    caseOf('native-set-delete', [[set(A), del(A)]], { latencyTurns: [3] }),

    // Two apps interleaved, back to back, with uneven latencies: one global chain, in call order. The
    // final Rust view and the final flags agree whatever the latencies were.
    caseOf(
      'native-two-apps-interleaved',
      [[set(A), set(B), del(A), set(A), del(B), del(A)]],
      { latencyTurns: [4, 0, 2, 0, 3, 0] }
    ),
    // The flags the poll reads move at once; Rust's view follows, push by push.
    caseOf('native-set-then-delete-across-steps', [[set(A)], [del(A)]]),
    caseOf('native-clear', [[set(A), set(B)], [clear]]),
    // clear() pushes `false` for each tracked app (in map order) and nothing when the map is empty.
    caseOf('native-clear-empty', [[clear]]),
    caseOf('native-clear-after-delete', [[set(A), set(B), del(A)], [clear]]),
    // A second set for a tracked app replaces the entry and pushes nothing.
    caseOf('native-set-twice-pushes-once', [[set(A), set(A, true)]]),
    caseOf('native-delete-absent-no-push', [[del(A)]]),
    // stop() on a tracked native download flips `aborted` in place and calls the abort; the entry stays
    // tracked (no push) until the run's own finally deletes it.
    caseOf('aborted-flip', [[set(A)], [stop(A)], [del(A)]]),
    caseOf('aborted-flip-other-app-untouched', [[set(A), set(B)], [stop(B)]]),
    // A rejected push is logged and the chain goes on: the next push is still sent.
    caseOf('native-push-rejected-chain-continues', [[set(A), del(A)]], {
      rejectPushes: [0],
      latencyTurns: [2]
    }),
    // A rejected `false` is only logged, never retried: Rust keeps the app in flight until the next
    // push for it, while the TS flags (and the poll) say it is not.
    caseOf(
      'native-push-rejected-last-leaves-rust-in-flight',
      [[set(A), del(A)]],
      {
        rejectPushes: [1]
      }
    ),
    // A session built without the Rust seam tracks the flags and pushes nothing.
    caseOf('native-no-rust-no-push', [[set(A), set(B), del(A), clear]], {
      noRust: true
    }),

    caseOf('bridge-failed-mark', [[mark(A)]]),
    caseOf('bridge-failed-clear', [[mark(A)], [unmark(A)]]),
    caseOf('bridge-failed-mark-twice', [[mark(A), mark(A)]]),
    caseOf('bridge-failed-clear-absent', [[unmark(A)]]),
    caseOf('bridge-failed-two-apps-independent', [
      [mark(A), mark(B)],
      [unmark(A)]
    ]),
    // The two flag families do not touch each other, and a bridge failure pushes nothing to Rust.
    caseOf('bridge-failed-and-native-in-flight-independent', [
      [set(A), mark(A)],
      [del(A)],
      [unmark(A)]
    ])
  ]
}

const CASES: SessionCase[] = sessionCases()

// ---------------------------------------------------------------------------------------------
// Running a case
// ---------------------------------------------------------------------------------------------

/** The real event loop's next turn, `n` times. */
async function turns(n: number): Promise<void> {
  for (let i = 0; i < n; i++) {
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
}

/** The session flags a step records: what the install poll reads on a tick. */
interface Flags {
  nativeInFlight: { appId: string; aborted: boolean }[]
  isNativeInstallInFlight: Record<string, boolean>
  bridgeFailedThisSession: string[]
}

interface PushEvent {
  kind: 'sent' | 'settled' | 'rejected'
  push: number
  appId: string
  inFlight: boolean
}

async function runSessionCase(c: SessionCase): Promise<unknown> {
  return withSteamLibOracleProfile(async (p) => {
    const events: PushEvent[] = []
    const rustView: Record<string, boolean> = {}
    let pushes = 0
    let outstanding = 0

    // The case's own Rust: it answers each push after its scripted latency and records when each was
    // sent and settled, so the order the chain delivers is a fact of the golden.
    const requestRustInvoke = ((channel: string, args: unknown[]) => {
      if (channel !== RUST_STEAMPOLL_NATIVE_IN_FLIGHT) {
        return Promise.reject(new Error(`unscripted rust channel: ${channel}`))
      }
      const push = pushes++
      const { appId, inFlight } = args[0] as {
        appId: string
        inFlight: boolean
      }
      events.push({ kind: 'sent', push, appId, inFlight })
      // A rejected call never reached Rust's state, so it does not move the view.
      if (!c.rejectPushes?.includes(push)) rustView[appId] = inFlight
      outstanding += 1
      return turns(c.latencyTurns?.[push] ?? 0).then(() => {
        outstanding -= 1
        if (c.rejectPushes?.includes(push)) {
          events.push({ kind: 'rejected', push, appId, inFlight })
          throw new Error('scripted rust rejection')
        }
        events.push({ kind: 'settled', push, appId, inFlight })
        return null
      })
    }) as unknown as ManagerDeps['requestRustInvoke']

    const abortCalls: string[] = []
    const session: SteamGameSessionState = createSteamGameSessionState(
      c.noRust ? undefined : { requestRustInvoke }
    )
    const deps = {
      ...p.deps,
      steamSession: { ...p.deps.steamSession, gameSession: session },
      aborts: {
        ...p.deps.aborts,
        call: (appId: string) => {
          abortCalls.push(appId)
        }
      }
    } as unknown as ManagerDeps

    const sink: LogLine[] = []
    let stepIndex = 0
    const restoreLogs = spyLogs(sink, () => stepIndex, ['warning'])

    /** Waits until every push sent so far settled and the chain stayed quiet for a few turns. */
    const quiesce = async (): Promise<void> => {
      let quiet = 0
      let seen = events.length
      for (let i = 0; i < 400 && quiet < 4; i++) {
        await turns(1)
        if (outstanding === 0 && events.length === seen) quiet += 1
        else quiet = 0
        seen = events.length
      }
    }

    const tracked = [A, B]
    const flags = (): Flags => ({
      nativeInFlight: [...session.nativeInstallsInFlight.entries()].map(
        ([appId, entry]) => ({ appId, aborted: entry.aborted })
      ),
      isNativeInstallInFlight: Object.fromEntries(
        tracked.map((id) => [id, session.isNativeInstallInFlight(id)])
      ),
      bridgeFailedThisSession: [...session.bridgeFailedThisSession]
    })

    try {
      const steps: unknown[] = []
      for (const [i, ops] of c.steps.entries()) {
        stepIndex = i
        events.length = 0
        abortCalls.length = 0
        // The ops run synchronously, back to back: no await between them.
        for (const op of ops) {
          switch (op.op) {
            case 'inFlightSet':
              session.nativeInstallsInFlight.set(op.appId, {
                promise: Promise.resolve({ status: 'done' }),
                aborted: op.aborted === true
              })
              break
            case 'inFlightDelete':
              session.nativeInstallsInFlight.delete(op.appId)
              break
            case 'inFlightClear':
              session.nativeInstallsInFlight.clear()
              break
            case 'stop':
              void new SteamGame(op.appId, deps).stop()
              break
            case 'markBridgeFailed':
              session.markBridgeFailedThisSession(op.appId)
              break
            case 'clearBridgeFailed':
              session.clearBridgeFailedThisSession(op.appId)
              break
          }
        }
        // The flags right after the ops, before any push has settled: what the poll would read.
        const flagsAtOnce = flags()
        await quiesce()
        steps.push({
          input: { ops },
          flagsAtOnce,
          flagsAfter: flags(),
          events: [...events],
          rustView: { ...rustView },
          aborts: [...abortCalls],
          warnings: sink.filter((l) => l.step === i).map((l) => l.text)
        })
      }
      return normalisePaths({ tag: c.tag, steps }, p.home)
    } finally {
      restoreLogs()
    }
  })
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

interface RecordedStep {
  flagsAtOnce: Flags
  flagsAfter: Flags
  events: PushEvent[]
  rustView: Record<string, boolean>
  aborts: string[]
  warnings: string[]
}

async function recordedOf(id: string): Promise<RecordedStep[]> {
  const c = CASES.find((x) => x.id === `session--${id}`)
  expect(c).toBeDefined()
  return ((await runSessionCase(c as SessionCase)) as { steps: RecordedStep[] })
    .steps
}

/** The pushes a step sent, as `appId:inFlight`, in the order they were sent. */
const sent = (s: RecordedStep): string[] =>
  s.events
    .filter((e) => e.kind === 'sent')
    .map((e) => `${e.appId}:${e.inFlight}`)

describe('steam session oracle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    writeOrCompareGolden(SLICE, c.id, await runSessionCase(c), MODE)
  })

  it('has a case list at or above the floor, one golden per case, and a manifest that agrees', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, SESSION_FLOOR, MODE)
    assertManifest(SLICE, ids, SESSION_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(SLICE, SESSION_FLOOR)
  })

  it('tags every case with a D-12 gate item or none', () => {
    for (const c of CASES) expect(GATE_TAGS).toContain(c.tag)
  })

  it('pushes a fast set then delete as true then false, one at a time, in call order', async () => {
    const [s] = (await recordedOf('native-set-delete')) as [RecordedStep]
    expect(s.events.map((e) => [e.kind, e.push, e.inFlight])).toEqual([
      ['sent', 0, true],
      ['settled', 0, true],
      ['sent', 1, false],
      ['settled', 1, false]
    ])
    expect(s.flagsAtOnce.isNativeInstallInFlight[A]).toBe(false)
    expect(s.rustView).toEqual({ [A]: false })
  })

  it('pushes two apps interleaved in call order and converges to the same final flags', async () => {
    const [s] = (await recordedOf('native-two-apps-interleaved')) as [
      RecordedStep
    ]
    expect(sent(s)).toEqual([
      `${A}:true`,
      `${B}:true`,
      `${A}:false`,
      `${A}:true`,
      `${B}:false`,
      `${A}:false`
    ])
    // One chain: never two pushes outstanding, so each `sent` follows the previous `settled`.
    expect(s.events.map((e) => e.kind)).toEqual(
      Array.from({ length: 6 }, () => ['sent', 'settled']).flat()
    )
    expect(s.rustView).toEqual({ [A]: false, [B]: false })
    expect(s.flagsAfter.nativeInFlight).toEqual([])
  })

  it('pushes false for each tracked app on clear, and nothing for an empty map or an absent delete', async () => {
    const [, cleared] = (await recordedOf('native-clear')) as [
      RecordedStep,
      RecordedStep
    ]
    expect(sent(cleared)).toEqual([`${A}:false`, `${B}:false`])
    const [empty] = (await recordedOf('native-clear-empty')) as [RecordedStep]
    expect(empty.events).toEqual([])
    const [absent] = (await recordedOf('native-delete-absent-no-push')) as [
      RecordedStep
    ]
    expect(absent.events).toEqual([])
    const [, afterDelete] = (await recordedOf('native-clear-after-delete')) as [
      RecordedStep,
      RecordedStep
    ]
    expect(sent(afterDelete)).toEqual([`${B}:false`])
  })

  it('pushes once for a repeated set and replaces the tracked entry', async () => {
    const [s] = (await recordedOf('native-set-twice-pushes-once')) as [
      RecordedStep
    ]
    expect(sent(s)).toEqual([`${A}:true`])
    expect(s.flagsAfter.nativeInFlight).toEqual([{ appId: A, aborted: true }])
  })

  it('flips aborted on stop, calls the abort, keeps the entry tracked and pushes nothing', async () => {
    const [, stopped, deleted] = (await recordedOf('aborted-flip')) as [
      RecordedStep,
      RecordedStep,
      RecordedStep
    ]
    expect(stopped.flagsAfter.nativeInFlight).toEqual([
      { appId: A, aborted: true }
    ])
    expect(stopped.flagsAfter.isNativeInstallInFlight[A]).toBe(true)
    expect(stopped.aborts).toEqual([A])
    expect(stopped.events).toEqual([])
    expect(sent(deleted)).toEqual([`${A}:false`])
    const [, other] = (await recordedOf(
      'aborted-flip-other-app-untouched'
    )) as [RecordedStep, RecordedStep]
    expect(other.flagsAfter.nativeInFlight).toEqual([
      { appId: A, aborted: false },
      { appId: B, aborted: true }
    ])
  })

  it('logs a rejected push and still sends the next one', async () => {
    const [s] = (await recordedOf('native-push-rejected-chain-continues')) as [
      RecordedStep
    ]
    expect(s.events.map((e) => [e.kind, e.push])).toEqual([
      ['sent', 0],
      ['rejected', 0],
      ['sent', 1],
      ['settled', 1]
    ])
    expect(s.warnings).toHaveLength(1)
    expect(s.warnings[0]).toContain('steampoll native in-flight push failed')
  })

  it('leaves Rust holding an app in flight when the push that cleared it was rejected', async () => {
    const [s] = (await recordedOf(
      'native-push-rejected-last-leaves-rust-in-flight'
    )) as [RecordedStep]
    expect(s.flagsAfter.isNativeInstallInFlight[A]).toBe(false)
    expect(s.rustView).toEqual({ [A]: true })
    expect(s.events.map((e) => [e.kind, e.inFlight])).toEqual([
      ['sent', true],
      ['settled', true],
      ['sent', false],
      ['rejected', false]
    ])
  })

  it('tracks the flags and pushes nothing when the session has no Rust seam', async () => {
    const [s] = (await recordedOf('native-no-rust-no-push')) as [RecordedStep]
    expect(s.events).toEqual([])
    expect(s.flagsAfter.nativeInFlight).toEqual([])
  })

  it('marks, clears and re-marks a bridge failure per app, with set semantics', async () => {
    const [marked] = (await recordedOf('bridge-failed-mark')) as [RecordedStep]
    expect(marked.flagsAfter.bridgeFailedThisSession).toEqual([A])
    const [, cleared] = (await recordedOf('bridge-failed-clear')) as [
      RecordedStep,
      RecordedStep
    ]
    expect(cleared.flagsAfter.bridgeFailedThisSession).toEqual([])
    const [twice] = (await recordedOf('bridge-failed-mark-twice')) as [
      RecordedStep
    ]
    expect(twice.flagsAfter.bridgeFailedThisSession).toEqual([A])
    const [absent] = (await recordedOf('bridge-failed-clear-absent')) as [
      RecordedStep
    ]
    expect(absent.flagsAfter.bridgeFailedThisSession).toEqual([])
    const [, , independent] = (await recordedOf(
      'bridge-failed-and-native-in-flight-independent'
    )) as [RecordedStep, RecordedStep, RecordedStep]
    expect(independent.events).toEqual([])
  })
})

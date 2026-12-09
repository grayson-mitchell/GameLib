/**
 * The `steamInstallProgress` frame (Phase 90.1, 90.1-20, Headline 4, Pitfall 1): a Rust Steam install's progress
 * payload reaches the sidecar's event bus as `progressUpdate-<appId>`, so the download manager's stall watchdog
 * (`withStallTimeout`) re-arms during a Rust install exactly as it did for the TS one. A valid frame re-emits once, a
 * malformed one does nothing, and a real watchdog over a test bus is kept alive by frames and trips when they stop.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { createBackendEvents } from 'backend/backend_events'
import type { BackendEventBus } from 'backend/backend_events'
import {
  INSTALL_NO_PROGRESS_TIMEOUT_MS,
  isStallError,
  withStallTimeout
} from 'backend/downloadmanager/installStallWatchdog'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import type { GameStatus } from 'common/types'
import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import { registerSteamInstallProgressListener } from '../installProgressFrames'

type Listener = (event: unknown, ...args: unknown[]) => void

const CHANNEL = 'steamInstallProgress'
const APP = '70'
const EVENT = `progressUpdate-${APP}` as const

/** One frame as the Rust `ProgressMapper` sends it (`progress.rs`), with `over` and `progress` laid on top. */
function frameFor(
  percent: number,
  bytes: string,
  over: Record<string, unknown> = {},
  progress: Record<string, unknown> = {}
) {
  return {
    event: EVENT,
    payload: {
      appName: APP,
      runner: 'steam',
      status: 'installing',
      progress: {
        percent,
        bytes,
        downSpeed: 12.5,
        diskSpeed: 30,
        eta: '00:01:00',
        ...progress
      },
      ...over
    }
  }
}

function install() {
  const listeners = new Map<string, Listener>()
  const events: BackendEventBus = createBackendEvents()
  registerSteamInstallProgressListener(
    {
      on: (channel, listener) => {
        listeners.set(channel, listener)
      }
    },
    () => ({ appRuntime: { events } })
  )
  const frame = (...args: unknown[]): void => {
    listeners.get(CHANNEL)?.({}, ...args)
  }
  const seen: GameStatus[] = []
  events.on(EVENT, (payload) => seen.push(payload))
  return { listeners, events, frame, seen }
}

/** Lets a rejected race settle through `withStallTimeout`'s `await` and `finally` (no timers involved). */
async function flushMicrotasks(): Promise<void> {
  for (let i = 0; i < 10; i++) await Promise.resolve()
}

afterEach(() => {
  jest.useRealTimers()
  jest.restoreAllMocks()
})

describe('steamInstallProgress listener', () => {
  test('registers exactly one listener, on its channel', () => {
    const { listeners } = install()
    expect([...listeners.keys()]).toEqual([CHANNEL])
  })

  test('a valid frame re-emits its payload once, unchanged, on progressUpdate-<appId>', () => {
    const { events, frame, seen } = install()
    const emit = jest.spyOn(events, 'emit')
    const sent = frameFor(42, '1.5 GiB')
    frame(sent)
    expect(emit).toHaveBeenCalledTimes(1)
    expect(emit).toHaveBeenCalledWith(EVENT, sent.payload)
    expect(seen).toEqual([sent.payload])
  })

  test('a repair frame re-emits too', () => {
    const { frame, seen } = install()
    frame(frameFor(3, '12 MiB', { status: 'repairing' }))
    expect(seen).toHaveLength(1)
    expect(seen[0]?.status).toBe('repairing')
  })

  test.each([
    ['no frame', []],
    ['a non-object', ['progressUpdate-70']],
    ['a second argument', [frameFor(1, '1 B'), frameFor(2, '2 B')]],
    [
      'an event name that is not progressUpdate-<digits>',
      [{ ...frameFor(1, '1 B'), event: 'progressUpdate-70x' }]
    ],
    [
      'another bus event',
      [{ ...frameFor(1, '1 B'), event: 'gameStatusUpdate' }]
    ],
    [
      'an event for another game than the payload',
      [{ ...frameFor(1, '1 B'), event: 'progressUpdate-71' }]
    ],
    ['an extra key on the frame', [{ ...frameFor(1, '1 B'), extra: 1 }]],
    ['an extra key on the payload', [frameFor(1, '1 B', { token: 'x' })]],
    [
      'an extra key on the progress',
      [frameFor(1, '1 B', {}, { url: 'https://cdn.example/x' })]
    ],
    ['another runner', [frameFor(1, '1 B', { runner: 'gog' })]],
    ['an unknown status', [frameFor(1, '1 B', { status: 'done' })]],
    ['a percent over 100', [frameFor(101, '1 B')]],
    ['a negative percent', [frameFor(-1, '1 B')]],
    ['a negative speed', [frameFor(1, '1 B', {}, { downSpeed: -1 })]],
    ['an out-of-bound speed', [frameFor(1, '1 B', {}, { diskSpeed: 2e9 })]],
    ['an over-long bytes label', [frameFor(1, 'x'.repeat(65))]]
  ])('a malformed frame is dropped: %s', (_name, args) => {
    const { events, frame, seen } = install()
    const emit = jest.spyOn(events, 'emit')
    frame(...args)
    expect(emit).not.toHaveBeenCalled()
    expect(seen).toEqual([])
  })

  test('frames re-arm a real stall watchdog, and it trips once they stop', async () => {
    jest.useFakeTimers()
    const { events, frame } = install()
    const aborts = { has: jest.fn(() => true), call: jest.fn() }
    const never = new Promise<never>(() => {})
    const stallMs = INSTALL_NO_PROGRESS_TIMEOUT_MS
    const watched = withStallTimeout(
      { aborts, appRuntime: { events } },
      never,
      APP,
      stallMs,
      'steam install'
    )
    let settled: unknown = 'pending'
    watched.catch((err: unknown) => {
      settled = err
    })

    // Three windows' worth of time, an advancing frame inside each: the watchdog never trips.
    for (let i = 1; i <= 3; i++) {
      jest.advanceTimersByTime(stallMs - 1000)
      frame(frameFor(i * 10, `${i} GiB`))
    }
    await flushMicrotasks()
    expect(settled).toBe('pending')
    expect(aborts.call).not.toHaveBeenCalled()

    // A frame that does not advance (the depot heartbeat) does not re-arm it, and with no further frames it trips.
    jest.advanceTimersByTime(stallMs - 1000)
    frame(frameFor(30, '3 GiB'))
    jest.advanceTimersByTime(1000)
    await flushMicrotasks()
    expect(isStallError(settled)).toBe(true)
    expect(aborts.call).toHaveBeenCalledWith(APP)
  })

  test('a dropped frame does not re-arm the watchdog', async () => {
    jest.useFakeTimers()
    const { events, frame } = install()
    const aborts = { has: jest.fn(() => false), call: jest.fn() }
    const stallMs = 60_000
    const watched = withStallTimeout(
      { aborts, appRuntime: { events } },
      new Promise<never>(() => {}),
      APP,
      stallMs,
      'steam install'
    )
    let settled: unknown = 'pending'
    watched.catch((err: unknown) => {
      settled = err
    })
    jest.advanceTimersByTime(stallMs - 1000)
    frame({ ...frameFor(50, '5 GiB'), event: 'progressUpdate-71' })
    jest.advanceTimersByTime(1000)
    await flushMicrotasks()
    expect(isStallError(settled)).toBe(true)
  })

  test('the listener creates no timer, handle or promise (the sidecar exit contract)', () => {
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'installProgressFrames.ts'), 'utf8')
    )
    expect(source).not.toMatch(/setTimeout|setInterval|new Promise/)
  })
})

/**
 * The frames the shell sends (95.2-18, G-95.2-5). `steamInstallProgressFrames.json` is written by the Rust corpus test
 * `steaminstall_dispatch_sidecar_frames_over_the_recorded_corpus`: every recorded bus frame of the bridge install, the
 * redist runner, the depot progress mapper and the cancel-delete, split into what `sidecar_progress_frame` forwards
 * and what it drops. The schema half of the check lives here.
 */
describe('the frames the shell sends the sidecar (G-95.2-5)', () => {
  type Entry = {
    family: string
    frame: { event: string; payload: Record<string, unknown> }
  }
  const fixture = JSON.parse(
    readFileSync(
      join(__dirname, 'fixtures', 'steamInstallProgressFrames.json'),
      'utf8'
    )
  ) as { framed: Entry[]; dropped: Entry[] }
  const parses = (entry: Entry) =>
    sidecarInternalSendArgs.steamInstallProgress.safeParse([entry.frame])
      .success
  const named = (entry: Entry) => ({
    family: entry.family,
    event: entry.frame.event
  })
  const droppedWhere = (
    family: string,
    keep: (payload: Entry['frame']['payload']) => boolean
  ) => fixture.dropped.some((e) => e.family === family && keep(e.frame.payload))

  test('every frame the shell forwards parses against the strict schema', () => {
    expect(fixture.framed.length).toBeGreaterThan(0)
    expect(fixture.framed.filter((e) => !parses(e)).map(named)).toEqual([])
  })

  test('every frame the shell drops fails it, so the watchdog loses no tick', () => {
    expect(fixture.dropped.filter(parses).map(named)).toEqual([])
  })

  test('the fixture carries the logged shapes', () => {
    expect(
      droppedWhere(
        'steambridge/install_flow',
        (p) => p.context === 'steam-bridge-finishing'
      )
    ).toBe(true)
    expect(
      droppedWhere('steambridge/install_flow', (p) => p.status === 'done')
    ).toBe(true)
    expect(
      fixture.dropped.some(
        (e) =>
          e.family === 'steaminstall/resume_cancel' &&
          e.frame.event.startsWith('progressUpdate-')
      )
    ).toBe(true)
    expect(
      fixture.framed.some((e) => e.family === 'steaminstall/progress')
    ).toBe(true)
  })
})

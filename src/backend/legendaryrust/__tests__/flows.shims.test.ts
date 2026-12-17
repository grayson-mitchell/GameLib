/**
 * The Epic progress listener (Phase 91, 91-20, D-12): `legendaryrust/progressFrames.ts`. The install and update shims this file
 * also covered went with the TS download queue (93-21). The phase that deletes the listener is pinned by
 * `legendaryShimSchedule.test.ts`; this file pins that the `legendaryProgress` frame reaches the backend bus as
 * `progressUpdate-<app>`, validated.
 */
import type { GameStatus } from 'common/types'
import { createBackendEvents } from 'backend/backend_events'
import { createIpcRegistry } from 'backend/sidecar/ipcRegistry'

import { registerLegendaryProgressListener } from '../progressFrames'

/** A registry with the listener installed over a recording bus, and a way to send a frame as the shell does. */
function rig() {
  const events = createBackendEvents()
  const ipc = createIpcRegistry()
  registerLegendaryProgressListener(ipc, events)
  const seen: Array<[string, GameStatus]> = []
  const record = (appName: string) =>
    events.on(`progressUpdate-${appName}`, (payload) =>
      seen.push([appName, payload])
    )
  const send = (...args: unknown[]) => {
    for (const listener of ipc.getListeners('legendaryProgress'))
      listener(undefined, ...args)
  }
  return { events, ipc, seen, record, send }
}

const frame = {
  appName: 'Fortnite',
  runner: 'legendary',
  status: 'installing',
  progress: {
    bytes: '120.5MB',
    eta: '00:10:00',
    percent: 12.5,
    diskSpeed: 20.1,
    downSpeed: 30.2
  }
}

describe('registerLegendaryProgressListener', () => {
  it('installs exactly the legendaryProgress listener and arms nothing else', () => {
    const { ipc, events } = rig()
    expect([...ipc.listenerMap().keys()]).toEqual(['legendaryProgress'])
    expect(events.eventNames()).toEqual([])
  })

  it('emits a valid frame as progressUpdate-<app> with the progress block, for the watchdog', () => {
    const { seen, record, send } = rig()
    record('Fortnite')
    send(frame)
    expect(seen).toEqual([
      [
        'Fortnite',
        {
          appName: 'Fortnite',
          runner: 'legendary',
          status: 'installing',
          progress: frame.progress
        }
      ]
    ])
  })

  it('leaves a speed the parser could not read (null) and an absent percent out of the payload', () => {
    const { seen, record, send } = rig()
    record('Fortnite')
    send({
      ...frame,
      status: 'updating',
      progress: {
        bytes: frame.progress.bytes,
        eta: frame.progress.eta,
        diskSpeed: 20.1,
        downSpeed: null
      }
    })
    expect(seen).toHaveLength(1)
    const progress = seen[0]?.[1].progress
    expect(progress).toEqual({
      bytes: '120.5MB',
      eta: '00:10:00',
      diskSpeed: 20.1
    })
    expect(progress && 'percent' in progress).toBe(false)
  })

  it('emits only on the named app event', () => {
    const { seen, record, send } = rig()
    record('Other')
    send(frame)
    expect(seen).toEqual([])
  })

  it('drops a malformed frame and emits nothing', () => {
    const { seen, record, send } = rig()
    record('Fortnite')
    const malformed: unknown[][] = [
      [],
      [{ ...frame, runner: 'gog' }],
      [{ ...frame, status: 'done' }],
      [{ ...frame, appName: '' }],
      [{ ...frame, extra: 1 }],
      [{ ...frame, progress: { ...frame.progress, percent: 'x' } }],
      [{ ...frame, progress: { ...frame.progress, extra: 1 } }],
      [{ appName: 'Fortnite' }],
      [frame, frame],
      ['not an object']
    ]
    for (const args of malformed) send(...args)
    expect(seen).toEqual([])
    send(frame)
    expect(seen).toHaveLength(1)
  })
})

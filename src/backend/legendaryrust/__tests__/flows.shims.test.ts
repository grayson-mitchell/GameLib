/**
 * The Epic install and update transport shims and the progress listener (Phase 91, 91-20, D-12): `legendaryrust/flows.ts` and
 * `legendaryrust/progressFrames.ts`. The shape of each shim and the phase that deletes it are pinned by
 * `legendaryShimSchedule.test.ts`; this file pins the channel and the arguments that cross, that the arguments pass the same
 * zod tuple the sidecar checks before the frame is written, and that the `legendaryProgress` frame reaches the backend bus
 * as `progressUpdate-<app>` (the event the install stall watchdog re-arms on), validated.
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import {
  RUST_LEGENDARY_INSTALL,
  RUST_LEGENDARY_UPDATE
} from 'common/types/sidecarTransport'
import type { GameStatus } from 'common/types'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { createBackendEvents } from 'backend/backend_events'
import { createIpcRegistry } from 'backend/sidecar/ipcRegistry'

import { legendaryInstall, legendaryUpdate } from '../flows'
import type { LegendaryInstallRequest } from '../flows'
import { registerLegendaryProgressListener } from '../progressFrames'

function fakeTransport(answer: unknown): RustInvokeDeps & {
  calls: Array<[string, unknown[]]>
} {
  const calls: Array<[string, unknown[]]> = []
  return {
    calls,
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      calls.push([channel, args])
      return answer instanceof Error
        ? Promise.reject(answer)
        : Promise.resolve(answer)
    }) as unknown as RustInvokeDeps['requestRustInvoke']
  }
}

const install: LegendaryInstallRequest = {
  appName: 'Fortnite',
  path: '/games/epic',
  sdlList: ['dlc1', 'hd'],
  platformToInstall: 'Windows'
}

describe('legendaryInstall', () => {
  it('sends one legendary_install call carrying the request object and answers what Rust did', async () => {
    const reply = { status: 'done' }
    const deps = fakeTransport(reply)
    expect(await legendaryInstall(deps, install)).toBe(reply)
    expect(deps.calls).toEqual([[RUST_LEGENDARY_INSTALL, [install]]])
    expect(RUST_LEGENDARY_INSTALL).toBe('legendary_install')
  })

  it('sends a request that passes the channel schema, and the schema refuses a stray key and a missing field', async () => {
    const deps = fakeTransport({ status: 'done' })
    await legendaryInstall(deps, install)
    await legendaryInstall(deps, {
      appName: 'Fortnite',
      path: '/games/epic',
      platformToInstall: 'Mac'
    })
    const schema = rustInvokeArgs[RUST_LEGENDARY_INSTALL]
    for (const [, args] of deps.calls)
      expect(() => schema.parse(args)).not.toThrow()
    expect(() => schema.parse([{ ...install, extra: 1 }])).toThrow()
    expect(() => schema.parse([{ appName: 'x', path: '/p' }])).toThrow()
    expect(() => schema.parse([])).toThrow()
  })

  it('rejects with what the transport rejected with, with no TypeScript fallback', async () => {
    const deps = fakeTransport(new Error('legendary_install:not-ready'))
    await expect(legendaryInstall(deps, install)).rejects.toThrow(
      'legendary_install:not-ready'
    )
    expect(deps.calls).toHaveLength(1)
  })
})

describe('legendaryUpdate', () => {
  it('sends one legendary_update call carrying { appName } and answers what Rust did', async () => {
    const reply = { status: 'error' }
    const deps = fakeTransport(reply)
    expect(await legendaryUpdate(deps, { appName: 'Fortnite' })).toBe(reply)
    expect(deps.calls).toEqual([
      [RUST_LEGENDARY_UPDATE, [{ appName: 'Fortnite' }]]
    ])
    expect(RUST_LEGENDARY_UPDATE).toBe('legendary_update')
    const schema = rustInvokeArgs[RUST_LEGENDARY_UPDATE]
    for (const [, args] of deps.calls)
      expect(() => schema.parse(args)).not.toThrow()
    expect(() => schema.parse([{ appName: 'x', extra: 1 }])).toThrow()
  })

  it('rejects with what the transport rejected with', async () => {
    const deps = fakeTransport(new Error('legendary_update:failed'))
    await expect(legendaryUpdate(deps, { appName: 'x' })).rejects.toThrow(
      'legendary_update:failed'
    )
  })
})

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

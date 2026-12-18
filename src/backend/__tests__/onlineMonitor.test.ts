/**
 * Behaviour of backend/online_monitor.ts, the sidecar's read-only mirror of the Rust connectivity owner (Phase 98, 98-09).
 *
 * The probing, the retry countdown, the offline watch and the renderer channels are Rust's (`connectivity_native.rs`, its machine pinned by
 * the `gamelib-app` goldens recorded from the old TypeScript state machine). What stays here is what the sidecar's remaining readers
 * (`isOnline`, `runOnceWhenOnline`, `onConnectivityChange`, `getConnectivityStatus`) depend on: the seed from `RUST_CONNECTIVITY_STATUS`, the
 * `connectivityMirror` frames applied in seq order per epoch, and the callbacks fired on a change of status.
 *
 * `onlineMonitorWiring.test.ts` proves the mirror is wired into the sidecar's boot.
 */

// The import below makes this file a module: without an import/export its top-level names (`flush`...) are global script declarations
// and collide with other test files under `tsc --noEmit`.
import { defined } from './helpers/defined'
import { createOnlineMonitor, type OnlineMonitor } from '../online_monitor'
import { createIpcRegistry } from '../sidecar/ipcRegistry'
import {
  RUST_CONNECTIVITY_RECHECK,
  RUST_CONNECTIVITY_STATUS
} from 'common/types/sidecarTransport'

type Push = {
  status: string
  retryIn: number
  epoch: string
  seq: number
}

const mockLogError = jest.fn()

jest.mock('../logger', () => ({
  LogPrefix: { Connection: 'Connection' },
  logInfo: jest.fn(),
  logError: (...args: unknown[]) => mockLogError(...args),
  logWarning: jest.fn()
}))

let ipc: ReturnType<typeof createIpcRegistry>
let requestRustInvoke: jest.Mock

const push = (over: Partial<Push> = {}): Push => ({
  status: 'online',
  retryIn: 0,
  epoch: 'epoch-a',
  seq: 1,
  ...over
})

/** A fresh mirror with its own registry, its own request leg and the answer the seed call gets. */
const loadMonitor = (seed: unknown = push({ status: 'check-online' })) => {
  ipc = createIpcRegistry()
  requestRustInvoke = jest.fn().mockResolvedValue(seed)
  return createOnlineMonitor({ ipc, rust: { requestRustInvoke } })
}

/** Delivers one `connectivityMirror` frame the way the rpc server does. */
const frame = (...args: unknown[]) => {
  const listener = defined(
    ipc.getListeners('connectivityMirror')[0],
    'the connectivityMirror listener'
  ) as (event: unknown, ...args: unknown[]) => void
  listener({}, ...args)
}

/** Lets the seed request's promise chain settle. */
const flush = () => new Promise<void>((resolve) => setImmediate(resolve))

beforeEach(() => {
  mockLogError.mockClear()
})

describe('start', () => {
  it('registers one connectivityMirror listener and asks Rust once, with no argument', () => {
    const monitor = loadMonitor()
    monitor.start()

    expect(ipc.getListeners('connectivityMirror')).toHaveLength(1)
    expect(requestRustInvoke).toHaveBeenCalledTimes(1)
    expect(requestRustInvoke).toHaveBeenCalledWith(RUST_CONNECTIVITY_STATUS, [])
  })

  it('registers none of the renderer-facing channels: Rust answers them', () => {
    const monitor = loadMonitor()
    monitor.start()

    for (const channel of [
      'connectivity-changed',
      'set-connectivity-online',
      'get-connectivity-status'
    ]) {
      expect(ipc.has(channel)).toBe(false)
    }
  })

  it('reads check-online (unknown) before the seed lands, which is not online', () => {
    const monitor = loadMonitor()
    monitor.start()

    expect(monitor.getConnectivityStatus()).toBe('check-online')
    expect(monitor.isOnline()).toBe(false)
  })
})

describe('the seed', () => {
  it('takes the status Rust has already reached', async () => {
    const monitor = loadMonitor(push({ status: 'online', seq: 7 }))
    monitor.start()
    await flush()

    expect(monitor.getConnectivityStatus()).toBe('online')
    expect(monitor.isOnline()).toBe(true)
  })

  it('does not roll back a newer frame that landed before it', async () => {
    const monitor = loadMonitor(push({ status: 'offline', seq: 3 }))
    monitor.start()
    frame(push({ status: 'online', seq: 5 }))
    await flush()

    expect(monitor.getConnectivityStatus()).toBe('online')
  })

  it('a malformed reply leaves the mirror unknown', async () => {
    const monitor = loadMonitor({ status: 'maybe' })
    monitor.start()
    await flush()

    expect(monitor.getConnectivityStatus()).toBe('check-online')
  })

  it('a rejected seed is logged once and leaves the mirror unknown until a frame arrives', async () => {
    const monitor = loadMonitor()
    requestRustInvoke.mockRejectedValue(new Error('shell not ready'))
    monitor.start()
    await flush()

    expect(mockLogError).toHaveBeenCalledTimes(1)
    expect(monitor.getConnectivityStatus()).toBe('check-online')
    frame(push({ status: 'online', seq: 2 }))
    expect(monitor.getConnectivityStatus()).toBe('online')
  })
})

describe('frames: applied in seq order per epoch', () => {
  it('a newer seq of the same epoch moves the status', () => {
    const monitor = loadMonitor()
    monitor.start()

    frame(push({ status: 'check-online', seq: 1 }))
    frame(push({ status: 'online', seq: 2 }))
    expect(monitor.getConnectivityStatus()).toBe('online')
    frame(push({ status: 'offline', seq: 3 }))
    expect(monitor.getConnectivityStatus()).toBe('offline')
  })

  it('an older or repeated seq of the same epoch is ignored', () => {
    const monitor = loadMonitor()
    monitor.start()

    frame(push({ status: 'online', seq: 4 }))
    frame(push({ status: 'offline', seq: 3 }))
    frame(push({ status: 'offline', seq: 4 }))
    expect(monitor.getConnectivityStatus()).toBe('online')
  })

  it('a new epoch resets the order: a restarted shell starts again from a low seq', () => {
    const monitor = loadMonitor()
    monitor.start()

    frame(push({ status: 'online', seq: 9 }))
    frame(push({ status: 'check-online', seq: 1, epoch: 'epoch-b' }))
    expect(monitor.getConnectivityStatus()).toBe('check-online')
    frame(push({ status: 'online', seq: 2, epoch: 'epoch-b' }))
    expect(monitor.getConnectivityStatus()).toBe('online')
  })

  it('drops a malformed frame without moving the status', () => {
    const monitor = loadMonitor()
    monitor.start()
    frame(push({ status: 'online', seq: 2 }))

    frame({ ...push({ seq: 3 }), extra: 1 })
    frame(push({ status: 'banana' as never, seq: 4 }))
    frame(push({ seq: -1 }))
    frame()
    frame('online')
    expect(monitor.getConnectivityStatus()).toBe('online')
  })
})

describe('onConnectivityChange / runOnceWhenOnline', () => {
  it('onConnectivityChange sees each change of status; runOnceWhenOnline waits for the next online', () => {
    const monitor = loadMonitor()
    const seen: string[] = []
    monitor.onConnectivityChange((status) => seen.push(status))
    const once = jest.fn()
    monitor.runOnceWhenOnline(once)
    monitor.start()
    expect(once).not.toHaveBeenCalled()

    frame(push({ status: 'check-online', seq: 1 }))
    frame(push({ status: 'online', seq: 2 }))
    expect(seen).toEqual(['online'])
    expect(once).toHaveBeenCalledTimes(1)

    // online already: runs immediately, and the earlier registration does not run again
    const now = jest.fn()
    monitor.runOnceWhenOnline(now)
    expect(now).toHaveBeenCalledTimes(1)
    frame(push({ status: 'check-online', seq: 3 }))
    frame(push({ status: 'online', seq: 4 }))
    expect(once).toHaveBeenCalledTimes(1)
    expect(seen).toEqual(['online', 'check-online', 'online'])
  })

  it('a publish inside one status (the countdown) is not a change', () => {
    const monitor = loadMonitor()
    const seen: string[] = []
    monitor.onConnectivityChange((status) => seen.push(status))
    monitor.start()

    frame(push({ status: 'check-online', retryIn: 5, seq: 2 }))
    frame(push({ status: 'check-online', retryIn: 4, seq: 3 }))
    frame(push({ status: 'check-online', retryIn: 0, seq: 4 }))
    expect(seen).toEqual([])
  })

  it('a throwing listener is logged and does not stop the next one or the mirror', () => {
    const monitor = loadMonitor()
    const second = jest.fn()
    monitor.onConnectivityChange(() => {
      throw new Error('listener bug')
    })
    monitor.onConnectivityChange(second)
    monitor.start()

    frame(push({ status: 'online', seq: 2 }))

    expect(monitor.isOnline()).toBe(true)
    expect(second).toHaveBeenCalledWith('online')
    expect(mockLogError).toHaveBeenCalledWith(
      [expect.stringContaining("'online'"), expect.any(Error)],
      'Connection'
    )
  })
})

describe('recheckConnectivity', () => {
  it('forwards a fresh offline finding to Rust as [reason, finding] when the mirror says online', async () => {
    const monitor = loadMonitor(push({ status: 'online', seq: 2 }))
    monitor.start()
    await flush()
    requestRustInvoke.mockClear()

    monitor.recheckConnectivity('launch 730', 'dns-failed')

    expect(requestRustInvoke).toHaveBeenCalledTimes(1)
    expect(requestRustInvoke).toHaveBeenCalledWith(RUST_CONNECTIVITY_RECHECK, [
      'launch 730',
      'dns-failed'
    ])
  })

  it('sends nothing when the mirror is not online: Rust would ignore it', async () => {
    const monitor = loadMonitor(push({ status: 'offline', seq: 2 }))
    monitor.start()
    await flush()
    requestRustInvoke.mockClear()

    monitor.recheckConnectivity('launch 730', 'dns-failed')

    expect(requestRustInvoke).not.toHaveBeenCalled()
  })

  it('leaves the status to the next frame: the call changes nothing locally', async () => {
    const monitor = loadMonitor(push({ status: 'online', seq: 2 }))
    monitor.start()
    await flush()

    monitor.recheckConnectivity('launch 730', 'dns-failed')

    expect(monitor.getConnectivityStatus()).toBe('online')
  })

  it('logs a failed delivery once, however many fail, and never throws', async () => {
    const monitor = loadMonitor(push({ status: 'online', seq: 2 }))
    monitor.start()
    await flush()
    mockLogError.mockClear()
    requestRustInvoke.mockRejectedValue(new Error('shell not ready'))

    expect(() => {
      monitor.recheckConnectivity('launch 1', 'dns-failed')
      monitor.recheckConnectivity('launch 2', 'dns-failed')
    }).not.toThrow()
    await flush()

    expect(mockLogError).toHaveBeenCalledTimes(1)
  })
})

describe('no module state', () => {
  it('two mirrors built in one module registry hold their own status', async () => {
    const first: OnlineMonitor = loadMonitor(push({ status: 'online', seq: 2 }))
    first.start()
    await flush()
    const second = loadMonitor()
    second.start()

    expect(first.getConnectivityStatus()).toBe('online')
    expect(second.getConnectivityStatus()).toBe('check-online')
  })
})

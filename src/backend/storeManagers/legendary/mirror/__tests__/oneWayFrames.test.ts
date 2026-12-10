/**
 * The ack-less shell frame `legendaryMacArchVerdict` (91.2-08, D-48 bits32): Rust's Epic library found a 32-bit native Mac
 * title, and the listener queues the Windows reinstall offer on the existing prompt chain. It starts no reinstall itself: the
 * user's answer to the prompt does.
 */
import * as logger from 'backend/logger'
import * as recovery from 'backend/macArch/recovery'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import {
  LEGENDARY_MAC_ARCH_VERDICT_DROPPED,
  registerLegendaryMacArchVerdictListener
} from '../oneWayFrames'

type Listener = (event: unknown, ...args: unknown[]) => void

const channel = 'legendaryMacArchVerdict'

function install(manager: () => ReturnType<typeof createTestManagerDeps>) {
  const listeners = new Map<string, Listener>()
  registerLegendaryMacArchVerdictListener(
    {
      on: (name, listener) => {
        listeners.set(name, listener)
      }
    },
    manager
  )
  return listeners
}

/** Lets the prompt chain (`promise.then(task)`) run what a frame queued. */
const settle = () => new Promise((resolve) => setImmediate(resolve))

let offer: jest.SpyInstance
let logWarning: jest.SpyInstance

beforeEach(() => {
  offer = jest
    .spyOn(recovery, 'offerWindowsReinstall')
    .mockResolvedValue(undefined)
  logWarning = jest.spyOn(logger, 'logWarning').mockImplementation(() => {})
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('legendaryMacArchVerdict listener', () => {
  test('registers exactly one listener, on its channel', () => {
    const listeners = install(() => createTestManagerDeps())
    expect([...listeners.keys()]).toEqual([channel])
  })

  test("a valid '32' frame queues the Windows reinstall offer once, for the legendary runner", async () => {
    const deps = createTestManagerDeps()
    const listeners = install(() => deps)
    listeners.get(channel)?.({}, { appName: 'Fortnite', verdict: '32' })
    await settle()
    expect(offer).toHaveBeenCalledTimes(1)
    expect(offer.mock.calls[0]?.[0]).toBe(deps)
    expect(offer.mock.calls[0]?.[1]).toBe('legendary')
    expect(offer.mock.calls[0]?.[2]).toBe('Fortnite')
    expect(logWarning).not.toHaveBeenCalled()
  })

  test('the offer runs on the shared prompt chain, so two frames never stack their dialogs', async () => {
    const deps = createTestManagerDeps()
    const order: string[] = []
    let release: () => void = () => {}
    offer.mockImplementation(async (_deps, _runner, appName: string) => {
      order.push(`start ${appName}`)
      if (appName === 'A')
        await new Promise<void>((resolve) => {
          release = resolve
        })
      order.push(`end ${appName}`)
    })
    const listeners = install(() => deps)
    listeners.get(channel)?.({}, { appName: 'A', verdict: '32' })
    listeners.get(channel)?.({}, { appName: 'B', verdict: '32' })
    await settle()
    expect(order).toEqual(['start A'])
    release()
    await settle()
    expect(order).toEqual(['start A', 'end A', 'start B', 'end B'])
  })

  test('a frame that fails its schema calls nothing and logs one fixed line', () => {
    const listeners = install(() => createTestManagerDeps())
    const on = listeners.get(channel)
    on?.({}, { appName: 'Fortnite', verdict: '64' })
    on?.({}, { appName: '', verdict: '32' })
    on?.({}, { appName: 'Fortnite' })
    on?.({}, { appName: 'Fortnite', verdict: '32', extra: 1 })
    on?.({})
    expect(offer).not.toHaveBeenCalled()
    expect(logWarning).toHaveBeenCalledTimes(5)
    for (const call of logWarning.mock.calls)
      expect(call[0]).toBe(LEGENDARY_MAC_ARCH_VERDICT_DROPPED)
  })

  test('a frame delivered before ManagerDeps exist reads them per frame, once, and is not replayed', async () => {
    const services: { built?: ReturnType<typeof createTestManagerDeps> } = {}
    let reads = 0
    const listeners = install(() => {
      reads += 1
      if (!services.built) throw new Error('services not built yet')
      return services.built
    })
    // Registration reads nothing: the deps are built per frame.
    expect(reads).toBe(0)
    // A frame before the services are built throws from the manager read and is lost, not replayed.
    expect(() =>
      listeners.get(channel)?.({}, { appName: 'Early', verdict: '32' })
    ).toThrow('services not built yet')
    await settle()
    expect(offer).not.toHaveBeenCalled()
    // Once built, the same listener offers once for the next frame.
    services.built = createTestManagerDeps()
    listeners.get(channel)?.({}, { appName: 'Late', verdict: '32' })
    await settle()
    expect(offer).toHaveBeenCalledTimes(1)
    expect(offer.mock.calls[0]?.[2]).toBe('Late')
  })

  test('a title the manager cannot name still queues the offer, with no title', async () => {
    const deps = createTestManagerDeps()
    const listeners = install(() => deps)
    listeners.get(channel)?.({}, { appName: 'Fortnite', verdict: '32' })
    await settle()
    expect(offer).toHaveBeenCalledTimes(1)
    expect(offer.mock.calls[0]?.[3]).toBeUndefined()
  })
})

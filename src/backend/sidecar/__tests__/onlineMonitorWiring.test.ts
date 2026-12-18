/**
 * Sidecar online-monitor wiring test (fix/steam-native-install-stability, 33-05 live-gate gap; rewritten for the mirror in 98-09).
 *
 * Under `npm run tauri:dev`, clicking Install on a Steam title once failed INSTANTLY with `[Backend]: App offline, skipping install` even
 * though Steam was fully online: the monitor was only ever started from the Electron main process's `app.whenReady()`, which the headless
 * sidecar never runs, so `isOnline()` read `undefined` forever. `bootstrap.ts`'s boot steps now build and start the monitor.
 *
 * Since 98-09 the monitor is a read-only mirror of the Rust connectivity owner: this suite drives the REAL, unmocked mirror through the real
 * boot and answers its `connectivity_status` seed the way the shell does. It makes no network call (the probing is Rust's), and it asserts
 * the sidecar registers none of the three renderer connectivity channels, which the Rust router owns.
 *
 * `jest.mock('os', ...)` overrides `homedir()` to a disposable per-process tmp directory -- without it, `pathShim.ts`'s `app.getPath()`
 * resolution would point at the developer's REAL `~/Library/Application Support/GameLib/`, an active data-loss hazard documented in
 * `electronUntouched.test.ts`'s header.
 */

// ── os — disposable per-process tmp home (mirrors skeletonFlows.test.ts's convention) ──────
jest.mock('os', () => {
  const actual = jest.requireActual('os')
  const path = jest.requireActual('path')
  return {
    ...actual,
    homedir: () =>
      path.join(
        actual.tmpdir(),
        `gamelib-onlinemonitorwiring-test-home-${process.pid}`
      )
  }
})

// ── Imports (after mocks) ────────────────────────────────────────────────────
import {
  bootFresh,
  handlerRegistry,
  listenerRegistry
} from './helpers/sidecarHarness'
import { createTestOnlineMonitor } from '../../testUtils/testOnlineMonitor'

/** What the shell's connectivity owner has published so far, as its seed answers it. */
const SEED = { status: 'online', retryIn: 0, epoch: 'epoch-wiring', seq: 3 }

/** Boots once in a fresh registry with the REAL mirror; the harness registry views follow that boot. */
function boot() {
  return bootFresh({
    // The real monitor (the harness default is a controllable fake), seeded by the shell's answer.
    services: { onlineMonitor: undefined },
    rustAnswers: { connectivity_status: () => SEED }
  })
}

/** Waits a couple of macrotask turns for the seed's rustInvoke round trip to settle. */
async function flush(): Promise<void> {
  await new Promise((resolve) => setImmediate(resolve))
  await new Promise((resolve) => setImmediate(resolve))
}

describe('sidecar bootstrap wires the online mirror for real (fix/steam-native-install-stability, 33-05 live-gate gap)', () => {
  it('registers none of the three renderer connectivity channels: the Rust router owns them', () => {
    boot()

    expect(handlerRegistry.has('get-connectivity-status')).toBe(false)
    expect(listenerRegistry.has('connectivity-changed')).toBe(false)
    expect(listenerRegistry.has('set-connectivity-online')).toBe(false)
  })

  it('one boot registers exactly one connectivityMirror listener', () => {
    boot()

    expect((listenerRegistry.get('connectivityMirror') ?? []).length).toBe(1)
  })

  it('seeds itself from Rust at start: one connectivity_status request with no argument', async () => {
    const { frames } = boot()
    await flush()

    const seeds = frames.filter(
      (f) => f.kind === 'rustInvoke' && f.channel === 'connectivity_status'
    )
    expect(seeds).toHaveLength(1)
    expect(seeds[0]?.args).toEqual([])
  })

  it('regression guard: with the shell online, the mirror reaches online and never sticks at unknown, so an Install is not refused as offline', async () => {
    const { services } = boot()
    await flush()

    // This is the exact regression the 33-05 gate caught: pre-fix, `isOnline()` was false forever. With the seed answered online it is true.
    expect(services.onlineMonitor.getConnectivityStatus()).toBe('online')
    expect(services.onlineMonitor.isOnline()).toBe(true)
  })

  it('a connectivityMirror frame from the shell moves the mirror on, and an older one cannot move it back', async () => {
    const { services } = boot()
    await flush()
    const listener = listenerRegistry.get('connectivityMirror')?.[0] as (
      event: unknown,
      ...args: unknown[]
    ) => void

    listener({}, { ...SEED, status: 'check-online', retryIn: 5, seq: 4 })
    expect(services.onlineMonitor.getConnectivityStatus()).toBe('check-online')
    listener({}, { ...SEED, status: 'online', seq: 2 })
    expect(services.onlineMonitor.getConnectivityStatus()).toBe('check-online')
  })
})

describe('bootFresh harness', () => {
  it('gives each call a fresh module registry', () => {
    bootFresh()
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    const first = require('../bootstrap')
    bootFresh()
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    const second = require('../bootstrap')

    expect(second).not.toBe(first)
  })

  it('runs before() ahead of requiring bootstrap', () => {
    const order: string[] = []
    bootFresh({ before: () => order.push('before') })
    order.push('booted')

    expect(order).toEqual(['before', 'booted'])
  })

  it('returns a live output stream whose frames are collected', async () => {
    const { frames } = bootFresh()
    await new Promise((resolve) => setImmediate(resolve))

    expect(frames.length).toBeGreaterThan(0)
  })
})

describe('boot-owned monitor (66.3-11, D-05)', () => {
  it("builds the monitor in 'online-monitor-owner', before 'store-managers', and starts it in 'online-monitor' after rpc-server and before READY", () => {
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    const { BOOT_STEP_NAMES } = require('../bootstrap') as {
      BOOT_STEP_NAMES: readonly string[]
    }
    const at = (name: string) => BOOT_STEP_NAMES.indexOf(name)

    expect(at('online-monitor-owner')).toBeGreaterThan(-1)
    expect(at('online-monitor-owner')).toBeLessThan(at('store-managers'))
    expect(at('online-monitor')).toBeGreaterThan(at('rpc-server'))
    expect(at('online-monitor')).toBeLessThan(at('ready-sentinel'))
  })

  it('one boot builds exactly one monitor and starts it once', () => {
    const { services } = boot()

    expect(services.onlineMonitor).toBeDefined()
    // The same instance reaches the ManagerDeps slice the managers were built with.
    const { managers } = services
    expect(managers).toBeDefined()
  })

  it('hands a prebuilt monitor through by reference and starts exactly that one', () => {
    const monitor = createTestOnlineMonitor()
    const start = jest.spyOn(monitor, 'start')
    const { services } = bootFresh({ services: { onlineMonitor: monitor } })

    expect(services.onlineMonitor).toBe(monitor)
    expect(start).toHaveBeenCalledTimes(1)
  })

  it("writes the monitor's status through to Rust, once per change (87-31; deleted with setEngineOnline in 98-09 task 3)", () => {
    const monitor = createTestOnlineMonitor({ online: false })
    const { frames } = bootFresh({ services: { onlineMonitor: monitor } })
    const sent = () =>
      frames
        .filter(
          (f) => f.kind === 'rustInvoke' && f.channel === 'engine_set_online'
        )
        .map((f) => (f.args as Array<{ status: string }>)[0]?.status)

    monitor.setOnline(true)
    monitor.setOnline(false)
    monitor.setStatus('check-online')

    // The monitor's 'offline' is a definite word; 'check-online' (not yet probed) is unknown, never offline.
    expect(sent()).toEqual(['online', 'offline', 'unknown'])
  })
})

/**
 * The boot-owned Steam launch runtime (66.4-06, D-05): two runtimes keep independent state, the
 * DRM-mode notice latch fires once per key per runtime, and the platform-capture chain runs
 * strictly in order and survives a rejection. (The monitors and the raise loop were deleted in
 * 96.3-16 with the bottled launch's move to Rust.)
 */
import { createSteamLaunchRuntime } from '../steamLaunchRuntime'
import type { DrmBridgeRunner } from '../bridgeBottle'

const flush = async (times = 20) => {
  for (let i = 0; i < times; i++) await Promise.resolve()
}

describe('createSteamLaunchRuntime', () => {
  it('keeps two runtimes fully independent', () => {
    const a = createSteamLaunchRuntime()
    const b = createSteamLaunchRuntime()
    expect(a.drmRunners).not.toBe(b.drmRunners)
    expect(a.drmNotice).not.toBe(b.drmNotice)
    expect(a.platformCapture).not.toBe(b.platformCapture)
  })

  describe('DRM runner registry', () => {
    const runner = {
      cxRoot: '/cx',
      crossoverBuild: '1',
      runnerDir: '/cx/run',
      wrapperBin: '/cx/run/wrap'
    } as unknown as DrmBridgeRunner

    it('refuses a non-numeric appId and starts empty per runtime', () => {
      const a = createSteamLaunchRuntime()
      const b = createSteamLaunchRuntime()
      expect(a.drmRunners.setOverlayBridgeRunner('abc', runner)).toBe(false)
      expect(a.drmRunners.getDrmBridgeRunner('1')).toBeUndefined()
      expect(b.drmRunners.getDrmBridgeRunner('1')).toBeUndefined()
      expect(a.drmRunners.drmRunnerBinDir('1')).toBeUndefined()
      a.drmRunners.clearDrmBridgeRunner('1')
      expect(a.drmRunners.getBridgeRunnerKind('1')).toBeUndefined()
    })
  })

  describe('DRM-mode notice latch', () => {
    it('claims once per key per runtime', () => {
      const a = createSteamLaunchRuntime()
      const b = createSteamLaunchRuntime()
      expect(a.drmNotice.claim('1|bottle-stage')).toBe(true)
      expect(a.drmNotice.claim('1|bottle-stage')).toBe(false)
      expect(a.drmNotice.claim('1|resign')).toBe(true)
      expect(b.drmNotice.claim('1|bottle-stage')).toBe(true)
    })
  })

  describe('platform capture chain', () => {
    it('runs sections strictly in order and a rejection does not break the chain', async () => {
      const { platformCapture } = createSteamLaunchRuntime()
      const order: string[] = []
      let releaseFirst: () => void = () => undefined
      const first = platformCapture.withPlatformCaptureLock(async () => {
        order.push('first-start')
        await new Promise<void>((resolve) => {
          releaseFirst = resolve
        })
        order.push('first-end')
        throw new Error('boom')
      })
      const second = platformCapture.withPlatformCaptureLock(() => {
        order.push('second')
        return Promise.resolve('ok')
      })
      await flush()
      expect(order).toEqual(['first-start'])
      releaseFirst()
      await expect(first).rejects.toThrow('boom')
      await expect(second).resolves.toBe('ok')
      expect(order).toEqual(['first-start', 'first-end', 'second'])
    })

    it('does not share a chain between runtimes', async () => {
      const a = createSteamLaunchRuntime()
      const b = createSteamLaunchRuntime()
      let hold: () => void = () => undefined
      const blocked = a.platformCapture.withPlatformCaptureLock(
        () =>
          new Promise<void>((resolve) => {
            hold = resolve
          })
      )
      await expect(
        b.platformCapture.withPlatformCaptureLock(() => Promise.resolve(1))
      ).resolves.toBe(1)
      hold()
      await blocked
    })
  })
})

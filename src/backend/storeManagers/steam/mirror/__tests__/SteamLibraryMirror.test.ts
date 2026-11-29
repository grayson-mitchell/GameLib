/**
 * The sidecar's Steam library mirror (Phase 89-15, D-01, D-02): rev-guarded frames, snapshot and shim replies, the
 * listener that installs `steamLibraryChanged`, and a synchronous reader (`SteamGame.getGameInfo()`) reading what a
 * frame wrote.
 */
import type { SteamGameInfo } from 'common/types/steam'
import { steamGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import SteamGame from '../../games'
import { readFileSync } from 'fs'
import { join } from 'path'
import { RUST_STEAMLIB_SNAPSHOT } from 'common/types/sidecarTransport'
import {
  hydrateSteamLibraryMirror,
  registerSteamLibraryMirror,
  STEAM_LIBRARY_PULL_BOUND_MS,
  SteamLibraryMirror,
  type SteamLibraryFrame
} from '../SteamLibraryMirror'
import { logInfo } from 'backend/logger'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_t, k) => String(k) })
}))

const game = (appId: string, title = `Game ${appId}`): SteamGameInfo =>
  steamGameInfoFixture({ app_name: appId, title })

const frame = (over: Partial<SteamLibraryFrame> = {}): SteamLibraryFrame => ({
  rev: 1,
  full: false,
  upserts: [],
  removed: [],
  ...over
})

describe('SteamLibraryMirror', () => {
  test('a frame upserts and removes, and the Map read surface sees it', () => {
    const mirror = new SteamLibraryMirror()
    mirror.applyFrame(frame({ rev: 1, upserts: [game('10'), game('20')] }))
    expect([...mirror.keys()]).toEqual(['10', '20'])
    expect(mirror.size).toBe(2)
    expect(mirror.has('10')).toBe(true)
    expect(mirror.get('20')?.title).toBe('Game 20')
    expect([...mirror.values()].map((g) => g.app_name)).toEqual(['10', '20'])
    expect([...mirror].map(([k]) => k)).toEqual(['10', '20'])
    const seen: string[] = []
    mirror.forEach((v, k) => seen.push(`${k}:${v.title}`))
    expect(seen).toEqual(['10:Game 10', '20:Game 20'])

    mirror.applyFrame(frame({ rev: 2, removed: ['10'] }))
    expect(mirror.has('10')).toBe(false)
    expect(mirror.size).toBe(1)
  })

  test('an older frame is dropped, and so is a repeat of the same rev', () => {
    const mirror = new SteamLibraryMirror()
    mirror.applyFrame(frame({ rev: 5, upserts: [game('10', 'new')] }))
    mirror.applyFrame(frame({ rev: 4, upserts: [game('10', 'old')] }))
    expect(mirror.get('10')?.title).toBe('new')
    mirror.applyFrame(frame({ rev: 5, upserts: [game('10', 'same-rev')] }))
    expect(mirror.get('10')?.title).toBe('new')
  })

  test('a reply that is not newer than the entry is dropped; a newer one applies', () => {
    const mirror = new SteamLibraryMirror()
    mirror.applyFrame(frame({ rev: 5, upserts: [game('10', 'five')] }))
    mirror.applyReply(4, '10', game('10', 'four'))
    expect(mirror.get('10')?.title).toBe('five')
    mirror.applyReply(6, '10', game('10', 'six'))
    expect(mirror.get('10')?.title).toBe('six')
    mirror.applyReply(7, '10', null)
    expect(mirror.has('10')).toBe(false)
  })

  test('a tombstone blocks a stale upsert and a stale reply', () => {
    const mirror = new SteamLibraryMirror()
    mirror.applyFrame(frame({ rev: 1, upserts: [game('10')] }))
    mirror.applyFrame(frame({ rev: 3, removed: ['10'] }))
    mirror.applyFrame(frame({ rev: 2, upserts: [game('10', 'stale')] }))
    mirror.applyReply(2, '10', game('10', 'stale reply'))
    expect(mirror.has('10')).toBe(false)
    // A change newer than the tombstone brings it back.
    mirror.applyFrame(frame({ rev: 4, upserts: [game('10', 'back')] }))
    expect(mirror.get('10')?.title).toBe('back')
  })

  test('a full frame replaces every entry whose rev is older and keeps none it does not list', () => {
    const mirror = new SteamLibraryMirror()
    mirror.applyFrame(frame({ rev: 1, upserts: [game('10'), game('20')] }))
    mirror.applyFrame(
      frame({
        rev: 5,
        full: true,
        upserts: [game('20', 'whole'), game('30')]
      })
    )
    expect([...mirror.keys()]).toEqual(['20', '30'])
    expect(mirror.get('20')?.title).toBe('whole')
    // Nothing below the full frame's rev comes back, even for an app the frame did not list.
    mirror.applyReply(3, '10', game('10', 'late'))
    mirror.applyFrame(frame({ rev: 4, upserts: [game('40')] }))
    expect([...mirror.keys()]).toEqual(['20', '30'])
  })

  test('a full frame may repeat the last rev (a resend) and refills a hole', () => {
    const mirror = new SteamLibraryMirror()
    mirror.applyFrame(frame({ rev: 7, upserts: [game('10')] }))
    mirror.applyFrame(
      frame({ rev: 7, full: true, upserts: [game('10'), game('20')] })
    )
    expect([...mirror.keys()]).toEqual(['10', '20'])
  })

  test('an entry newer than a full frame survives it', () => {
    const mirror = new SteamLibraryMirror()
    mirror.applyFrame(frame({ rev: 9, upserts: [game('10', 'nine')] }))
    mirror.applyFrame(
      frame({ rev: 6, full: true, upserts: [game('10', 'six'), game('20')] })
    )
    // The frame's rev is below the entry's, so the entry stays; the app it lists that the mirror lacks lands.
    expect(mirror.get('10')?.title).toBe('nine')
    expect(mirror.get('20')?.title).toBe('Game 20')
  })

  test('a frame and a reply crossing end on the newer one, in both orders', () => {
    const frameFirst = new SteamLibraryMirror()
    frameFirst.applyFrame(frame({ rev: 2, upserts: [game('10', 'frame')] }))
    frameFirst.applyReply(2, '10', game('10', 'reply'))
    expect(frameFirst.get('10')?.title).toBe('frame')
    frameFirst.applyReply(3, '10', game('10', 'newer reply'))
    frameFirst.applyFrame(frame({ rev: 3, upserts: [game('10', 'frame 3')] }))
    expect(frameFirst.get('10')?.title).toBe('newer reply')

    const replyFirst = new SteamLibraryMirror()
    replyFirst.applyReply(3, '10', game('10', 'reply 3'))
    replyFirst.applyFrame(frame({ rev: 2, upserts: [game('10', 'frame 2')] }))
    replyFirst.applyFrame(frame({ rev: 3, upserts: [game('10', 'frame 3')] }))
    expect(replyFirst.get('10')?.title).toBe('reply 3')
    replyFirst.applyFrame(frame({ rev: 4, upserts: [game('10', 'frame 4')] }))
    expect(replyFirst.get('10')?.title).toBe('frame 4')
  })

  test('a snapshot is the whole picture at its rev; frames that arrived first and are newer win', () => {
    const mirror = new SteamLibraryMirror()
    mirror.applyFrame(frame({ rev: 8, upserts: [game('10', 'frame 8')] }))
    mirror.applyFrame(frame({ rev: 9, removed: ['20'] }))
    mirror.applySnapshot({
      rev: 7,
      games: [game('10', 'snap'), game('20'), game('30')],
      syncedAt: 1234,
      bridgeFailed: ['30'],
      updates: []
    })
    expect(mirror.get('10')?.title).toBe('frame 8')
    expect(mirror.has('20')).toBe(false)
    expect(mirror.has('30')).toBe(true)
    expect(mirror.syncedAt()).toBe(1234)
    expect(mirror.bridgeFailedHas('30')).toBe(true)
  })

  test('a snapshot older than a full frame is dropped whole', () => {
    const mirror = new SteamLibraryMirror()
    mirror.applyFrame(frame({ rev: 9, full: true, upserts: [game('10')] }))
    mirror.applySnapshot({
      rev: 4,
      games: [game('99')],
      syncedAt: 1,
      bridgeFailed: [],
      updates: []
    })
    expect([...mirror.keys()]).toEqual(['10'])
  })

  test('syncedAt, the bridge-failed set and the update states ride in frames under the same rule', () => {
    const mirror = new SteamLibraryMirror()
    const state = {
      appId: '10',
      kind: 'registered' as const,
      state: 'stale' as const,
      installedBuild: '1',
      branch: 'public',
      checkedAt: 5
    }
    mirror.applyFrame(
      frame({
        rev: 2,
        syncedAt: 500,
        bridgeFailed: ['10', '20'],
        updates: [{ appId: '10', state }]
      })
    )
    expect(mirror.syncedAt()).toBe(500)
    expect(mirror.bridgeFailedHas('20')).toBe(true)
    expect(mirror.updateState('10')).toEqual(state)

    // An older frame changes none of it; a newer one replaces the set whole and drops a state.
    mirror.applyFrame(
      frame({ rev: 1, syncedAt: 1, bridgeFailed: [], updates: [] })
    )
    expect(mirror.syncedAt()).toBe(500)
    mirror.applyFrame(
      frame({
        rev: 3,
        bridgeFailed: ['30'],
        updates: [{ appId: '10', state: null }]
      })
    )
    expect(mirror.bridgeFailedHas('20')).toBe(false)
    expect(mirror.bridgeFailedHas('30')).toBe(true)
    expect(mirror.updateState('10')).toBeUndefined()
    expect(mirror.syncedAt()).toBe(500)
  })

  test('a bridge-failed reply is per app: an older whole-set frame cannot undo it and a newer one replaces it', () => {
    const mirror = new SteamLibraryMirror()
    mirror.applyBridgeFailedReply(5, '10', true)
    expect(mirror.bridgeFailedHas('10')).toBe(true)
    // The frame of an earlier op crosses the reply on the pipe: it does not list the app, and does not undo the mark.
    mirror.applyFrame(frame({ rev: 4, bridgeFailed: ['20'] }))
    expect(mirror.bridgeFailedHas('10')).toBe(true)
    expect(mirror.bridgeFailedHas('20')).toBe(true)
    // The frame of the same op carries the same value.
    mirror.applyFrame(frame({ rev: 5, bridgeFailed: ['10', '20'] }))
    expect(mirror.bridgeFailedHas('10')).toBe(true)
    // A clear answers at a newer rev; the older mark frame that arrives after it cannot bring the app back.
    mirror.applyBridgeFailedReply(7, '10', false)
    mirror.applyFrame(frame({ rev: 6, bridgeFailed: ['10', '20'] }))
    expect(mirror.bridgeFailedHas('10')).toBe(false)
    expect(mirror.bridgeFailedHas('20')).toBe(true)
    // A reply that is not newer than what the app holds changes nothing.
    mirror.applyBridgeFailedReply(7, '10', true)
    expect(mirror.bridgeFailedHas('10')).toBe(false)
  })

  test('the mirror has no set, delete or clear: a reintroduced TS writer fails codecheck (89-20, T-89-35)', () => {
    const mirror = new SteamLibraryMirror()
    mirror.applyFrame(frame({ rev: 1, upserts: [game('10', 'rust')] }))
    // Each `@ts-expect-error` errors only while the member does not exist, so adding a writer back makes
    // `pnpm codecheck` fail on the unused directive. At run time the call is not a function.
    expect(() => {
      // @ts-expect-error the transitional `set` was removed in 89-20
      mirror.set('10', game('10', 'ts'))
    }).toThrow(TypeError)
    expect(() => {
      // @ts-expect-error the transitional `delete` was removed in 89-20
      mirror.delete('10')
    }).toThrow(TypeError)
    expect(() => {
      // @ts-expect-error the transitional `clear` was removed in 89-20
      mirror.clear()
    }).toThrow(TypeError)
    // Nothing changed, and the frame path still writes.
    expect(mirror.get('10')?.title).toBe('rust')
    mirror.applyFrame(frame({ rev: 2, removed: ['10'] }))
    expect(mirror.size).toBe(0)
  })
})

describe('registerSteamLibraryMirror', () => {
  type Listener = (event: unknown, ...args: unknown[]) => void
  function install(mirror: SteamLibraryMirror) {
    const listeners = new Map<string, Listener>()
    registerSteamLibraryMirror(
      {
        on: (channel: string, listener: Listener) => {
          listeners.set(channel, listener)
        }
      },
      () => mirror
    )
    const send = listeners.get('steamLibraryChanged')
    if (!send) throw new Error('steamLibraryChanged was not registered')
    return { send, channels: [...listeners.keys()] }
  }

  test('installs exactly one listener, on the one channel', () => {
    const { channels } = install(new SteamLibraryMirror())
    expect(channels).toEqual(['steamLibraryChanged'])
  })

  test('a shell frame lands in the mirror and SteamGame.getGameInfo() reads it back', () => {
    const steamSession = createTestSteamSession()
    const deps = createTestManagerDeps({ steamSession })
    const { send } = install(steamSession.libraryState.library)

    send(
      {},
      {
        rev: 1,
        full: false,
        upserts: [game('220', 'Half-Life 2')],
        removed: []
      }
    )

    const info = new SteamGame('220', deps).getGameInfo()
    expect(info.app_name).toBe('220')
    expect(info.title).toBe('Half-Life 2')
  })

  test('a malformed frame is dropped, not applied', () => {
    const mirror = new SteamLibraryMirror()
    const { send } = install(mirror)
    send({}, { rev: -1, full: false, upserts: [game('10')], removed: [] })
    send(
      {},
      { rev: 1, full: false, upserts: [{ app_name: '10' }], removed: [] }
    )
    send({}, { rev: 1, full: false, upserts: [], removed: ['x'] })
    send({}, 'not a frame')
    send({})
    expect(mirror.size).toBe(0)
    // A good frame after the bad ones still lands (the bad ones moved no rev).
    send({}, { rev: 1, full: false, upserts: [game('10')], removed: [] })
    expect(mirror.has('10')).toBe(true)
  })
})

describe('hydrateSteamLibraryMirror (the boot pull, D-13)', () => {
  const snapshot = (over: Record<string, unknown> = {}) => ({
    rev: 4,
    games: [game('10', 'pulled')],
    syncedAt: 99,
    bridgeFailed: ['10'],
    updates: [],
    ...over
  })

  afterEach(() => {
    jest.useRealTimers()
  })

  test('fills the mirror from the snapshot the host answers, asking for it once', async () => {
    const mirror = new SteamLibraryMirror()
    const requestRustInvoke = jest.fn().mockResolvedValue(snapshot())
    await hydrateSteamLibraryMirror({ requestRustInvoke }, mirror)
    expect(requestRustInvoke).toHaveBeenCalledTimes(1)
    expect(requestRustInvoke.mock.calls[0]?.[0]).toBe(RUST_STEAMLIB_SNAPSHOT)
    expect(mirror.get('10')?.title).toBe('pulled')
    expect(mirror.syncedAt()).toBe(99)
    expect(mirror.bridgeFailedHas('10')).toBe(true)
  })

  test('settles within the bound against a host that never answers, starts empty and logs once', async () => {
    jest.useFakeTimers()
    const mirror = new SteamLibraryMirror()
    const requestRustInvoke = jest.fn(() => new Promise<never>(() => undefined))
    let settled = false
    const pulled = hydrateSteamLibraryMirror(
      { requestRustInvoke },
      mirror
    ).then(() => {
      settled = true
    })
    await jest.advanceTimersByTimeAsync(STEAM_LIBRARY_PULL_BOUND_MS - 1)
    expect(settled).toBe(false)
    await jest.advanceTimersByTimeAsync(1)
    await pulled
    expect(settled).toBe(true)
    expect(mirror.size).toBe(0)
    expect(logInfo).toHaveBeenCalledTimes(1)
    expect(String(jest.mocked(logInfo).mock.calls[0]?.[0])).toBe(
      'steam library mirror: snapshot timeout'
    )
    // The timer is cleared, so nothing is left to hold the process.
    expect(jest.getTimerCount()).toBe(0)
  })

  test('the bound is 5 s', () => {
    expect(STEAM_LIBRARY_PULL_BOUND_MS).toBe(5000)
  })

  test('clears its timer when the answer comes first', async () => {
    jest.useFakeTimers()
    const mirror = new SteamLibraryMirror()
    await hydrateSteamLibraryMirror(
      { requestRustInvoke: jest.fn().mockResolvedValue(snapshot()) },
      mirror
    )
    expect(jest.getTimerCount()).toBe(0)
  })

  test('starts empty on an error, logging the kind only', async () => {
    const mirror = new SteamLibraryMirror()
    await hydrateSteamLibraryMirror(
      {
        requestRustInvoke: jest
          .fn()
          .mockRejectedValue(new Error('steamlib_snapshot:no-owner /secret'))
      },
      mirror
    )
    expect(mirror.size).toBe(0)
    expect(logInfo).toHaveBeenCalledTimes(1)
    expect(String(jest.mocked(logInfo).mock.calls[0]?.[0])).toBe(
      'steam library mirror: snapshot error'
    )
  })

  test('starts empty when the answer is not a snapshot', async () => {
    const mirror = new SteamLibraryMirror()
    await hydrateSteamLibraryMirror(
      {
        requestRustInvoke: jest
          .fn()
          .mockResolvedValue(snapshot({ games: [{ app_name: '10' }] }))
      },
      mirror
    )
    expect(mirror.size).toBe(0)
    await hydrateSteamLibraryMirror(
      { requestRustInvoke: jest.fn().mockResolvedValue(undefined) },
      mirror
    )
    expect(mirror.size).toBe(0)
  })

  test('a frame that arrived before the answer wins over an older snapshot', async () => {
    const mirror = new SteamLibraryMirror()
    mirror.applyFrame(frame({ rev: 9, upserts: [game('10', 'frame')] }))
    await hydrateSteamLibraryMirror(
      { requestRustInvoke: jest.fn().mockResolvedValue(snapshot()) },
      mirror
    )
    expect(mirror.get('10')?.title).toBe('frame')
  })
})

describe('the steam-library-mirror boot step', () => {
  test('is listed after rpc-server and steam-session-state, and after host-services', () => {
    const src = readFileSync(
      join(__dirname, '..', '..', '..', '..', 'sidecar', 'bootstrap.ts'),
      'utf8'
    )
    const match = /export const BOOT_STEP_NAMES = \[([\s\S]*?)\] as const/.exec(
      src
    )
    const names = [...(match?.[1] ?? '').matchAll(/'([a-z0-9-]+)'/g)].map(
      (m) => m[1]
    )
    const at = (n: string) => names.indexOf(n)
    expect(at('steam-library-mirror')).toBeGreaterThan(-1)
    expect(at('steam-library-mirror')).toBeGreaterThan(at('host-services'))
    expect(at('steam-library-mirror')).toBeGreaterThan(
      at('steam-session-state')
    )
    expect(at('steam-library-mirror')).toBeGreaterThan(at('register-handlers'))
    expect(at('steam-library-mirror')).toBeGreaterThan(at('rpc-server'))
    expect(at('steam-library-mirror')).toBeLessThan(at('ready-sentinel'))
  })
})

/**
 * The session shims (Phase 89-18, D-26): the native in-flight table sends run tokens to the owner and the bridge-failed
 * flag is one awaited call. What Rust does with a token is pinned by the owner's goldens (`golden/session`, the
 * permutation replay of 89-10), not here: these tests prove the shim is called with the right channel and args, and
 * that the mirror holds the answer when an awaited shim resolves.
 */
import {
  RUST_STEAMLIB_BRIDGE_FAILED,
  RUST_STEAMLIB_BRIDGE_RUNNING,
  RUST_STEAMLIB_SESSION_NATIVE
} from 'common/types/sidecarTransport'
import { createSteamLibShimFake } from 'backend/testUtils/steamLibShimFake'
import * as logger from 'backend/logger'
import { at } from '../../__tests__/fixtures/indexed'
import { createSteamLibraryState } from '../../state'
import { createSteamGameSessionState } from '../../gameSessionState'
import {
  steamlibBridgeFailed,
  steamlibBridgeRunningClear,
  steamlibBridgeRunningSet,
  steamlibSessionNative
} from '../sessionShims'

let logWarningSpy: jest.SpyInstance

beforeEach(() => {
  logWarningSpy = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(() => undefined)
})

const entry = (aborted = false) => ({
  promise: Promise.resolve({ status: 'done' as const }),
  aborted
})

const flush = () => new Promise<void>((resolve) => setImmediate(resolve))

describe('steamlibSessionNative', () => {
  test('sends one steamlib_session_native call and applies no reply', async () => {
    const fake = createSteamLibShimFake()
    const steamSession = { libraryState: createSteamLibraryState() }
    const before = steamSession.libraryState.library.size

    await steamlibSessionNative(
      { requestRustInvoke: fake.requestRustInvoke },
      { appId: '730', token: 3, op: 'begin' }
    )

    expect(fake.calls).toEqual([
      {
        channel: RUST_STEAMLIB_SESSION_NATIVE,
        args: [{ appId: '730', token: 3, op: 'begin' }]
      }
    ])
    expect(steamSession.libraryState.library.size).toBe(before)
  })
})

describe('steamlibBridgeRunningSet', () => {
  test('sends one steamlib_bridge_running set and applies no reply', async () => {
    const fake = createSteamLibShimFake()
    const steamSession = { libraryState: createSteamLibraryState() }
    const before = steamSession.libraryState.library.size

    await steamlibBridgeRunningSet(
      { requestRustInvoke: fake.requestRustInvoke },
      '730'
    )

    expect(fake.calls).toEqual([
      {
        channel: RUST_STEAMLIB_BRIDGE_RUNNING,
        args: [{ appId: '730', op: 'set' }]
      }
    ])
    expect(steamSession.libraryState.library.size).toBe(before)
  })

  test('a Rust rejection propagates to the caller', async () => {
    const fake = createSteamLibShimFake()
    fake.reply(RUST_STEAMLIB_BRIDGE_RUNNING, () =>
      Promise.reject(new Error('steamlib_bridge_running:no-owner'))
    )
    await expect(
      steamlibBridgeRunningSet(
        { requestRustInvoke: fake.requestRustInvoke },
        '730'
      )
    ).rejects.toThrow('steamlib_bridge_running:no-owner')
  })
})

describe('steamlibBridgeRunningClear', () => {
  test('sends one steamlib_bridge_running clear and applies no reply', async () => {
    const fake = createSteamLibShimFake()
    await steamlibBridgeRunningClear(
      { requestRustInvoke: fake.requestRustInvoke },
      '730'
    )
    expect(fake.calls).toEqual([
      {
        channel: RUST_STEAMLIB_BRIDGE_RUNNING,
        args: [{ appId: '730', op: 'clear' }]
      }
    ])
  })
})

describe('steamlibBridgeFailed', () => {
  const setup = () => {
    const fake = createSteamLibShimFake()
    const steamSession = { libraryState: createSteamLibraryState() }
    return {
      fake,
      mirror: steamSession.libraryState.library,
      deps: { requestRustInvoke: fake.requestRustInvoke, steamSession }
    }
  }

  test('a mark sends the op and the mirror holds the app flag when it resolves', async () => {
    const { fake, mirror, deps } = setup()
    await steamlibBridgeFailed(deps, '730', 'mark')
    expect(fake.calls).toEqual([
      {
        channel: RUST_STEAMLIB_BRIDGE_FAILED,
        args: [{ appId: '730', op: 'mark' }]
      }
    ])
    expect(mirror.bridgeFailedHas('730')).toBe(true)
    await steamlibBridgeFailed(deps, '730', 'clear')
    expect(mirror.bridgeFailedHas('730')).toBe(false)
  })

  test('the answer of a mark on one app leaves another app alone', async () => {
    const { mirror, deps } = setup()
    await steamlibBridgeFailed(deps, '730', 'mark')
    await steamlibBridgeFailed(deps, '440', 'mark')
    await steamlibBridgeFailed(deps, '730', 'clear')
    expect(mirror.bridgeFailedHas('730')).toBe(false)
    expect(mirror.bridgeFailedHas('440')).toBe(true)
  })

  test('a rejection from the owner propagates and applies nothing', async () => {
    const { fake, mirror, deps } = setup()
    fake.reply(RUST_STEAMLIB_BRIDGE_FAILED, () => {
      throw new Error('owner gone')
    })
    await expect(steamlibBridgeFailed(deps, '730', 'mark')).rejects.toThrow(
      'owner gone'
    )
    expect(mirror.bridgeFailedHas('730')).toBe(false)
  })

  test('an answer that is not the session reply is logged and not applied', async () => {
    const { fake, mirror, deps } = setup()
    fake.reply(RUST_STEAMLIB_BRIDGE_FAILED, () => ({ rev: 1, entry: null }))
    await steamlibBridgeFailed(deps, '730', 'mark')
    expect(mirror.bridgeFailedHas('730')).toBe(false)
    expect(logWarningSpy).toHaveBeenCalledWith(
      expect.stringContaining('steamlib_bridge_failed'),
      expect.anything()
    )
  })
})

describe('TokenedInFlightMap (nativeInstallsInFlight)', () => {
  const build = () => {
    const fake = createSteamLibShimFake()
    const session = createSteamGameSessionState({
      requestRustInvoke: fake.requestRustInvoke
    })
    return { fake, session, map: session.nativeInstallsInFlight }
  }

  test('a fast set then delete sends Begin then End with one token', async () => {
    const { fake, map, session } = build()
    map.set('730', entry())
    expect(session.isNativeInstallInFlight('730')).toBe(true)
    map.delete('730')
    expect(session.isNativeInstallInFlight('730')).toBe(false)
    await flush()

    const calls = fake.callsOn(RUST_STEAMLIB_SESSION_NATIVE)
    expect(calls.map((c) => (c.args[0] as { op: string }).op)).toEqual([
      'begin',
      'end'
    ])
    const tokens = calls.map((c) => (c.args[0] as { token: number }).token)
    expect(tokens[0]).toBeGreaterThan(0)
    expect(tokens[1]).toBe(tokens[0])
  })

  test('the push is sent without awaiting: set returns before the owner answers', () => {
    const fake = createSteamLibShimFake()
    fake.reply(
      RUST_STEAMLIB_SESSION_NATIVE,
      () => new Promise(() => undefined) as never
    )
    const session = createSteamGameSessionState({
      requestRustInvoke: fake.requestRustInvoke
    })
    session.nativeInstallsInFlight.set('730', entry())
    // Sent synchronously, after the register, and the caller is not held by it.
    expect(fake.callsOn(RUST_STEAMLIB_SESSION_NATIVE)).toHaveLength(1)
    expect(session.isNativeInstallInFlight('730')).toBe(true)
  })

  test('a later run of the same app gets a higher token than the earlier one', async () => {
    const { fake, map } = build()
    map.set('730', entry())
    map.delete('730')
    map.set('730', entry())
    map.delete('730')
    await flush()
    const tokens = fake
      .callsOn(RUST_STEAMLIB_SESSION_NATIVE)
      .map((c) => (c.args[0] as { token: number }).token)
    expect(tokens).toHaveLength(4)
    expect(at(tokens, 2)).toBeGreaterThan(at(tokens, 0))
    expect(at(tokens, 3)).toBe(at(tokens, 2))
  })

  test('replacing a live entry keeps its token and sends no second Begin', async () => {
    const { fake, map } = build()
    map.set('730', entry())
    map.set('730', entry())
    await flush()
    expect(fake.callsOn(RUST_STEAMLIB_SESSION_NATIVE)).toHaveLength(1)
  })

  test('delete of an absent app and clear of an empty table send nothing', async () => {
    const { fake, map } = build()
    expect(map.delete('730')).toBe(false)
    map.clear()
    await flush()
    expect(fake.calls).toEqual([])
  })

  test('clear sends an End with each entry token', async () => {
    const { fake, map } = build()
    map.set('730', entry())
    map.set('440', entry())
    map.clear()
    await flush()
    const ends = fake
      .callsOn(RUST_STEAMLIB_SESSION_NATIVE)
      .map((c) => c.args[0] as { appId: string; token: number; op: string })
      .filter((a) => a.op === 'end')
    expect(ends.map((a) => a.appId).sort()).toEqual(['440', '730'])
    const begins = fake
      .callsOn(RUST_STEAMLIB_SESSION_NATIVE)
      .map((c) => c.args[0] as { appId: string; token: number; op: string })
      .filter((a) => a.op === 'begin')
    for (const end of ends) {
      expect(begins.find((b) => b.appId === end.appId)?.token).toBe(end.token)
    }
    expect(map.size).toBe(0)
  })

  test('markAborted flips the entry and sends Aborted with its token', async () => {
    const { fake, map } = build()
    const held = entry()
    map.set('730', held)
    map.markAborted('730')
    await flush()
    expect(held.aborted).toBe(true)
    const calls = fake
      .callsOn(RUST_STEAMLIB_SESSION_NATIVE)
      .map((c) => c.args[0] as { token: number; op: string })
    expect(calls.map((a) => a.op)).toEqual(['begin', 'aborted'])
    expect(at(calls, 1).token).toBe(at(calls, 0).token)
  })

  test('markAborted of an app that is not in flight does nothing', async () => {
    const { fake, map } = build()
    map.markAborted('730')
    await flush()
    expect(fake.calls).toEqual([])
  })

  test('a failed push is logged once and never throws into the caller', async () => {
    const fake = createSteamLibShimFake()
    fake.reply(RUST_STEAMLIB_SESSION_NATIVE, () => {
      throw new Error('owner gone')
    })
    const session = createSteamGameSessionState({
      requestRustInvoke: fake.requestRustInvoke
    })
    const map = session.nativeInstallsInFlight
    expect(() => map.set('730', entry())).not.toThrow()
    map.delete('730')
    map.set('440', entry())
    await flush()
    expect(logWarningSpy).toHaveBeenCalledTimes(1)
    // The table itself is unaffected by the failure.
    expect(session.isNativeInstallInFlight('440')).toBe(true)
  })

  test('without a transport the table is a plain Map', () => {
    const session = createSteamGameSessionState()
    session.nativeInstallsInFlight.set('730', entry())
    expect(session.isNativeInstallInFlight('730')).toBe(true)
    session.nativeInstallsInFlight.delete('730')
    expect(session.isNativeInstallInFlight('730')).toBe(false)
  })

  test('two boots never share a token counter', () => {
    const a = build()
    const b = build()
    a.map.set('730', entry())
    b.map.set('730', entry())
    const token = (f: {
      callsOn: (c: string) => { args: readonly unknown[] }[]
    }) =>
      (
        at(f.callsOn(RUST_STEAMLIB_SESSION_NATIVE), 0).args[0] as {
          token: number
        }
      ).token
    expect(token(a.fake)).toBe(token(b.fake))
  })
})

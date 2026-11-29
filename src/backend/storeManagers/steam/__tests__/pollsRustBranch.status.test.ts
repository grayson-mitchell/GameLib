import * as logger from 'backend/logger'
import { createSteamLibShimFake } from 'backend/testUtils/steamLibShimFake'
import { createSteamGameSessionState } from '../gameSessionState'

type Push = { appId: string; token: number; op: string }

/**
 * The native in-flight table's pushes (89-18, D-26). The flag is the owner's: each registered install sends its run
 * token to `steamlib_session_native`, and the owner's max registers (golden/session, the 89-10 permutation replay) make
 * any delivery order converge. These tests pin what the TS sends, not what Rust does with it.
 */
beforeEach(() => {
  jest.spyOn(logger, 'logDebug').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
})

const flush = () => new Promise((r) => setImmediate(r))

describe('native in-flight table', () => {
  const entry = () => ({
    promise: Promise.resolve({ status: 'done' as const }),
    aborted: false
  })
  const pushes = (fake: ReturnType<typeof createSteamLibShimFake>): Push[] =>
    fake.callsOn('steamlib_session_native').map((c) => c.args[0] as Push)

  it('rust: a new key sends a Begin, a present-key delete sends its End with the same token, nothing else is sent', async () => {
    const fake = createSteamLibShimFake()
    const s = createSteamGameSessionState({
      requestRustInvoke: fake.requestRustInvoke
    })
    s.nativeInstallsInFlight.set('1', entry())
    s.nativeInstallsInFlight.set('1', entry())
    s.nativeInstallsInFlight.delete('2')
    s.nativeInstallsInFlight.delete('1')
    await flush()
    expect(fake.calls.map((c) => c.channel)).toEqual([
      'steamlib_session_native',
      'steamlib_session_native'
    ])
    const [begin, end] = pushes(fake)
    expect(begin).toEqual({
      appId: '1',
      token: expect.any(Number),
      op: 'begin'
    })
    expect(end).toEqual({ appId: '1', token: begin?.token, op: 'end' })
    expect(s.isNativeInstallInFlight('1')).toBe(false)
  })

  it('C-WR-06 the End is sent while the Begin is still unanswered: the receiver orders them by token, not the sender', async () => {
    const fake = createSteamLibShimFake()
    fake.reply('steamlib_session_native', () => new Promise(() => undefined))
    const s = createSteamGameSessionState({
      requestRustInvoke: fake.requestRustInvoke
    })
    s.nativeInstallsInFlight.set('1', entry())
    s.nativeInstallsInFlight.delete('1')
    await flush()
    expect(pushes(fake).map((p) => p.op)).toEqual(['begin', 'end'])
  })

  it('C-WR-06 clear() sends an End for every removed key', async () => {
    const fake = createSteamLibShimFake()
    const s = createSteamGameSessionState({
      requestRustInvoke: fake.requestRustInvoke
    })
    s.nativeInstallsInFlight.set('1', entry())
    s.nativeInstallsInFlight.set('2', entry())
    s.nativeInstallsInFlight.clear()
    await flush()
    expect(
      pushes(fake)
        .filter((p) => p.op === 'end')
        .map((p) => p.appId)
        .sort()
    ).toEqual(['1', '2'])
    expect(s.isNativeInstallInFlight('1')).toBe(false)
  })

  it('rust: a rejected push is logged once with the channel and appId, not thrown', async () => {
    const fake = createSteamLibShimFake()
    fake.reply('steamlib_session_native', () => {
      throw new Error('boom')
    })
    const s = createSteamGameSessionState({
      requestRustInvoke: fake.requestRustInvoke
    })
    s.nativeInstallsInFlight.set('9', entry())
    s.nativeInstallsInFlight.delete('9')
    await flush()
    expect(logger.logWarning).toHaveBeenCalledTimes(1)
    expect(logger.logWarning).toHaveBeenCalledWith(
      [
        expect.stringContaining('steamlib_session_native, begin, appId 9'),
        expect.anything()
      ],
      expect.anything()
    )
  })
})

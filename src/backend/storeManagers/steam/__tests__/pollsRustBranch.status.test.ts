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

  describe('a rejected End is sent once more (quick 261203-chz)', () => {
    const ended = (p: Push) => p.op === 'end'

    it('the first End is rejected and the resend is answered: begin, end, end with one token, nothing logged', async () => {
      const fake = createSteamLibShimFake()
      let ends = 0
      fake.reply('steamlib_session_native', (args) => {
        if ((args[0] as Push).op === 'end' && ends++ === 0) {
          throw new Error('timed out')
        }
        return undefined
      })
      const s = createSteamGameSessionState({
        requestRustInvoke: fake.requestRustInvoke
      })
      s.nativeInstallsInFlight.set('1', entry())
      s.nativeInstallsInFlight.delete('1')
      await flush()
      await flush()
      const sent = pushes(fake)
      expect(sent.map((p) => p.op)).toEqual(['begin', 'end', 'end'])
      const token = sent[0]?.token
      expect(sent[1]).toEqual({ appId: '1', token, op: 'end' })
      expect(sent[2]).toEqual({ appId: '1', token, op: 'end' })
      expect(logger.logWarning).not.toHaveBeenCalled()
    })

    it('every End is rejected: two Ends at most, one warning that names the op and appId, nothing thrown', async () => {
      const fake = createSteamLibShimFake()
      fake.reply('steamlib_session_native', (args) => {
        if ((args[0] as Push).op === 'end') throw new Error('timed out')
        return undefined
      })
      const s = createSteamGameSessionState({
        requestRustInvoke: fake.requestRustInvoke
      })
      s.nativeInstallsInFlight.set('1', entry())
      s.nativeInstallsInFlight.delete('1')
      await flush()
      await flush()
      expect(pushes(fake).filter(ended)).toHaveLength(2)
      await flush()
      await flush()
      expect(pushes(fake).filter(ended)).toHaveLength(2)
      expect(logger.logWarning).toHaveBeenCalledTimes(1)
      expect(logger.logWarning).toHaveBeenCalledWith(
        [
          expect.stringContaining('steamlib_session_native, end, appId 1'),
          expect.anything()
        ],
        expect.anything()
      )
    })

    it('a newer run begins while the first End is unanswered: the resend still carries the OLD token', async () => {
      const fake = createSteamLibShimFake()
      const rejectors: Array<(e: Error) => void> = []
      fake.reply('steamlib_session_native', (args) => {
        const p = args[0] as Push
        if (p.op === 'end' && rejectors.length === 0) {
          return new Promise((_, reject) => rejectors.push(reject))
        }
        return undefined
      })
      const s = createSteamGameSessionState({
        requestRustInvoke: fake.requestRustInvoke
      })
      s.nativeInstallsInFlight.set('1', entry())
      s.nativeInstallsInFlight.delete('1')
      await flush()
      s.nativeInstallsInFlight.set('1', entry())
      await flush()
      rejectors[0]?.(new Error('timed out'))
      await flush()
      await flush()
      const sent = pushes(fake)
      expect(sent.map((p) => p.op)).toEqual(['begin', 'end', 'begin', 'end'])
      const t1 = sent[0]?.token
      const t2 = sent[2]?.token
      expect(t2).not.toBe(t1)
      expect(sent[1]).toEqual({ appId: '1', token: t1, op: 'end' })
      expect(sent[3]).toEqual({ appId: '1', token: t1, op: 'end' })
      expect(sent.some((p) => ended(p) && p.token === t2)).toBe(false)
      expect(s.isNativeInstallInFlight('1')).toBe(true)
      s.nativeInstallsInFlight.delete('1')
      await flush()
      expect(pushes(fake).at(-1)).toEqual({
        appId: '1',
        token: t2,
        op: 'end'
      })
    })

    it('clear() with two held apps whose first Ends are rejected: each End is sent twice with its own token', async () => {
      const fake = createSteamLibShimFake()
      const seen = new Set<string>()
      fake.reply('steamlib_session_native', (args) => {
        const p = args[0] as Push
        if (p.op === 'end' && !seen.has(p.appId)) {
          seen.add(p.appId)
          throw new Error('timed out')
        }
        return undefined
      })
      const s = createSteamGameSessionState({
        requestRustInvoke: fake.requestRustInvoke
      })
      s.nativeInstallsInFlight.set('1', entry())
      s.nativeInstallsInFlight.set('2', entry())
      const begins = new Map(
        pushes(fake).map((p) => [p.appId, p.token] as const)
      )
      s.nativeInstallsInFlight.clear()
      await flush()
      await flush()
      for (const appId of ['1', '2']) {
        const own = pushes(fake).filter((p) => ended(p) && p.appId === appId)
        expect(own).toEqual([
          { appId, token: begins.get(appId), op: 'end' },
          { appId, token: begins.get(appId), op: 'end' }
        ])
      }
    })

    it('a rejected Begin and a rejected Aborted are each sent exactly once', async () => {
      const fake = createSteamLibShimFake()
      fake.reply('steamlib_session_native', () => {
        throw new Error('boom')
      })
      const s = createSteamGameSessionState({
        requestRustInvoke: fake.requestRustInvoke
      })
      s.nativeInstallsInFlight.set('1', entry())
      s.nativeInstallsInFlight.markAborted('1')
      await flush()
      await flush()
      expect(pushes(fake).map((p) => p.op)).toEqual(['begin', 'aborted'])
    })
  })
})

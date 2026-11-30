import * as loggerModule from 'backend/logger'
import { answerSteamPlayHere } from '../playHere'

// No jest.mock (the backend-di ceilings jestMock ratchet): the logger is spied on the real module,
// and the helper runner is a fake ProcessRunner handed in through the SteamGame deps. resetMocks
// (Jest 29) wipes the spies before each test, so beforeEach re-arms them.
let mockedLogWarning: jest.SpyInstance

beforeEach(() => {
  jest.spyOn(loggerModule, 'logInfo').mockImplementation(() => undefined)
  mockedLogWarning = jest
    .spyOn(loggerModule, 'logWarning')
    .mockImplementation(() => undefined)
})

const HELPER = '/h/steam-bridge-helper'
const line = (o: Record<string, unknown>) => `${JSON.stringify(o)}\n`
const KICKED_CLEARED = line({
  result: 'ok',
  loggedOn: 1,
  otherSessionPlaying: 1,
  otherAppId: 264160,
  kicked: 1,
  returned: 1,
  callMs: 0,
  stillPlaying: 0,
  waitMs: 510,
  cleared: 1
})

/** A fake game whose runner answers one helper result; the real SteamGame is not needed. */
function fakeGame(stdout: string, code: number | null = 0) {
  const run = jest.fn().mockResolvedValue({
    stdout,
    stderr: '',
    code,
    truncated: false,
    timedOut: false
  })
  const game = {
    deps: { paths: { steamBridgeHelperPath: HELPER }, runner: { run } }
  } as unknown as ReturnType<Parameters<typeof answerSteamPlayHere>[0]>
  return { game, run }
}

const HOST = { platform: 'darwin' as const, exists: () => true, env: {} }

describe('answerSteamPlayHere (the steamPlayHere handler body)', () => {
  it('a cleared kick answers true, through the helper with the guarded arguments', async () => {
    const { game, run } = fakeGame(KICKED_CLEARED)
    const getGame = jest.fn(() => game)
    await expect(answerSteamPlayHere(getGame, '3205720', HOST)).resolves.toBe(
      true
    )
    expect(getGame).toHaveBeenCalledWith('3205720')
    expect(run).toHaveBeenCalledTimes(1)
    expect(run.mock.calls[0][0]).toBe(HELPER)
    expect(run.mock.calls[0][1]).toEqual([
      '--steam-kick-other-session',
      '--wait',
      '8'
    ])
  })

  it('nobody playing any more answers true (nothing to disconnect, the renderer may launch)', async () => {
    const { game } = fakeGame(
      line({
        result: 'ok',
        loggedOn: 1,
        otherSessionPlaying: 0,
        kicked: 0,
        reason: 'nobody-playing'
      })
    )
    await expect(
      answerSteamPlayHere(() => game, '3205720', HOST)
    ).resolves.toBe(true)
  })

  it.each([
    [
      'the other session still playing after the wait',
      line({
        result: 'ok',
        loggedOn: 1,
        otherSessionPlaying: 1,
        kicked: 1,
        returned: 1,
        stillPlaying: 1,
        waitMs: 8000,
        cleared: 0
      }),
      0
    ],
    [
      'a signed-out Steam',
      line({ result: 'ok', loggedOn: 0, kicked: 0, reason: 'signed-out' }),
      0
    ],
    [
      'an unverified method',
      line({
        result: 'unavailable',
        reason: 'method-unverified:BKickOtherPlayingSession'
      }),
      2
    ],
    ['a timed-out helper', KICKED_CLEARED, null],
    ['no output', '', 0]
  ])(
    '%s answers false: the dialog stays and nothing launches',
    async (_n, out, code) => {
      const { game } = fakeGame(out, code)
      await expect(
        answerSteamPlayHere(() => game, '3205720', HOST)
      ).resolves.toBe(false)
    }
  )

  it.each([
    ['a non-string', 3205720],
    ['undefined', undefined],
    ['an empty string', ''],
    ['letters', 'abc'],
    ['an eleven-digit id', '12345678901'],
    ['a path-shaped string', '../440']
  ])(
    'renderer input that is %s answers false without reading the game or spawning',
    async (_n, appId) => {
      const getGame = jest.fn()
      await expect(answerSteamPlayHere(getGame, appId, HOST)).resolves.toBe(
        false
      )
      expect(getGame).not.toHaveBeenCalled()
    }
  )

  it('a game lookup that throws answers false and logs, never rejects', async () => {
    const getGame = jest.fn(() => {
      throw new Error('no such game')
    })
    await expect(answerSteamPlayHere(getGame, '440', HOST)).resolves.toBe(false)
    expect(mockedLogWarning).toHaveBeenCalledTimes(1)
  })

  it('off macOS it answers false without spawning (the helper is a macOS binary)', async () => {
    const { game, run } = fakeGame(KICKED_CLEARED)
    await expect(
      answerSteamPlayHere(() => game, '3205720', {
        ...HOST,
        platform: 'linux'
      })
    ).resolves.toBe(false)
    expect(run).not.toHaveBeenCalled()
  })
})

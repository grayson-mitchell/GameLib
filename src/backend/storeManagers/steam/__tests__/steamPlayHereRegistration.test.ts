/**
 * The `steamPlayHere` registration (96-17, T-96-42): the appId is renderer input, so only a string of one to ten digits
 * reaches `steambridge_play_here`; the handler answers the reply's `ok` and never launches.
 */
import { RUST_STEAMBRIDGE_PLAY_HERE } from 'common/types/sidecarTransport'
import * as logger from 'backend/logger'
import {
  registerSteamFlows,
  type SteamFlowDeps
} from 'backend/sidecar/steamFlowRegistration'

type Handler = (event: unknown, ...args: unknown[]) => Promise<unknown>

function register(answer: () => Promise<unknown>) {
  const handlers = new Map<string, Handler>()
  const calls: Array<{ channel: string; args: unknown[] }> = []
  const deps = {
    ipc: {
      handle: (channel: string, handler: Handler) => {
        handlers.set(channel, handler)
      },
      on: () => undefined
    },
    launcher: {
      requestRustInvoke: (channel: string, args: unknown[]) => {
        calls.push({ channel, args })
        return answer()
      }
    }
  } as unknown as SteamFlowDeps
  registerSteamFlows(deps)
  const handler = handlers.get('steamPlayHere')
  if (!handler) throw new Error('steamPlayHere is not registered')
  return { handler, calls }
}

beforeEach(() => {
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
})

describe('steamPlayHere (96-17)', () => {
  it("sends one steambridge_play_here for a digit string and answers the reply's ok", async () => {
    const { handler, calls } = register(() =>
      Promise.resolve({ ok: true, outcome: 'cleared' })
    )
    await expect(handler({}, '206060')).resolves.toBe(true)
    expect(calls).toEqual([
      { channel: RUST_STEAMBRIDGE_PLAY_HERE, args: [{ appId: '206060' }] }
    ])
  })

  it.each(['1', '1234567890'])('accepts the boundary appId %s', async (id) => {
    const { handler, calls } = register(() => Promise.resolve({ ok: true }))
    await expect(handler({}, id)).resolves.toBe(true)
    expect(calls).toHaveLength(1)
  })

  it.each([
    ['a number', 12],
    ['letters', 'abc'],
    ['an 11-digit string', '12345678901'],
    ['an empty string', ''],
    ['digits with a suffix', '12a'],
    ['a signed number', '-5'],
    ['null', null],
    ['undefined', undefined]
  ])('answers false with no call for %s', async (_label, appId) => {
    const { handler, calls } = register(() => Promise.resolve({ ok: true }))
    await expect(handler({}, appId)).resolves.toBe(false)
    expect(calls).toEqual([])
  })

  it.each([
    ['a refusal', { ok: false, reason: 'bad-app-id' }],
    ['an unreadable reply', { nope: 1 }],
    ['null', null]
  ])('answers false for %s', async (_label, reply) => {
    const { handler } = register(() => Promise.resolve(reply))
    await expect(handler({}, '206060')).resolves.toBe(false)
  })

  it('answers false when the call rejects', async () => {
    const { handler } = register(() =>
      Promise.reject(new Error('steambridge:not-ready'))
    )
    await expect(handler({}, '206060')).resolves.toBe(false)
  })
})

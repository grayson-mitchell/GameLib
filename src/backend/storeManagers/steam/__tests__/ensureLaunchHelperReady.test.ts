/**
 * `ensureLaunchHelperReady` (96-17): a bridged Play's helper readiness is one `steambridge_helper_ensure` call. It
 * sends the Play's own connectivity reading, narrows the answer fail closed, and never logs the launch secret (T-96-34).
 */
import { RUST_STEAMBRIDGE_HELPER_ENSURE } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import * as logger from 'backend/logger'
import { ensureLaunchHelperReady } from '../gameBridgeLaunch'
import type { SteamGameHandle } from '../router/steamGameHandle'

const APP = '1297900'
const SECRET = '0123456789abcdef'.repeat(4)

function handleAnswering(answer: () => Promise<unknown>) {
  const calls: Array<{ channel: string; args: unknown[] }> = []
  const handle = {
    appId: APP,
    deps: {
      requestRustInvoke: (channel: string, args: unknown[]) => {
        calls.push({ channel, args })
        return answer()
      }
    } as unknown as RustInvokeDeps
  } as unknown as SteamGameHandle
  return { handle, calls }
}

let logged: jest.SpyInstance[]

beforeEach(() => {
  logged = (['logInfo', 'logWarning', 'logError', 'logDebug'] as const).map(
    (name) => jest.spyOn(logger, name).mockImplementation(() => undefined)
  )
})
afterEach(() => {
  jest.restoreAllMocks()
})

/** Every argument any logger call received, as one string. */
const everythingLogged = () =>
  JSON.stringify(logged.flatMap((spy) => spy.mock.calls))

describe('ensureLaunchHelperReady (96-17)', () => {
  it.each([true, false])(
    "sends exactly one steambridge_helper_ensure with the Play's own offline reading (%s) and returns the narrowed reply",
    async (offline) => {
      const reply = {
        status: 'ready',
        ready: true,
        port: 50001,
        secret: SECRET
      }
      const { handle, calls } = handleAnswering(() => Promise.resolve(reply))
      await expect(ensureLaunchHelperReady(handle, offline)).resolves.toEqual(
        reply
      )
      expect(calls).toEqual([
        {
          channel: RUST_STEAMBRIDGE_HELPER_ENSURE,
          args: [{ appId: APP, offline }]
        }
      ])
    }
  )

  it('passes a Steam-state answer through, with no port and no secret', async () => {
    const { handle } = handleAnswering(() =>
      Promise.resolve({ status: 'steam-not-running', ready: false })
    )
    await expect(ensureLaunchHelperReady(handle, false)).resolves.toEqual({
      status: 'steam-not-running',
      ready: false
    })
  })

  it.each([
    'steambridge_helper_ensure:not-macos',
    'steambridge:shutting-down',
    'steambridge:not-ready',
    'helper:helper-missing',
    'helper:spawn-failed'
  ])(
    'a rejection with %s answers rejected, carrying its word, and never throws',
    async (word) => {
      const { handle } = handleAnswering(() => Promise.reject(new Error(word)))
      await expect(ensureLaunchHelperReady(handle, false)).resolves.toEqual({
        status: 'rejected',
        ready: false,
        error: word
      })
    }
  )

  it('answers unreachable for a reply with an out-of-range port or a bad secret, and logs neither the reply nor the secret', async () => {
    for (const bad of [
      { status: 'ready', ready: true, port: 80, secret: SECRET },
      { status: 'ready', ready: true, port: 50001, secret: SECRET.slice(1) },
      {
        status: 'ready',
        ready: true,
        port: 50001,
        secret: SECRET.toUpperCase()
      }
    ]) {
      const { handle } = handleAnswering(() => Promise.resolve(bad))
      await expect(ensureLaunchHelperReady(handle, false)).resolves.toEqual({
        status: 'unreachable',
        ready: false
      })
    }
    expect(everythingLogged()).not.toContain(SECRET.slice(1))
    expect(everythingLogged().toLowerCase()).not.toContain(SECRET.slice(1))
  })

  it('logs no line holding the secret when the reply is good', async () => {
    const { handle } = handleAnswering(() =>
      Promise.resolve({
        status: 'fallback-identity',
        ready: true,
        port: 50002,
        secret: SECRET
      })
    )
    await ensureLaunchHelperReady(handle, false)
    expect(everythingLogged()).not.toContain(SECRET)
  })
})

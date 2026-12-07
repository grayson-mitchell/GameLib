/**
 * The `steamSignInChanged` frame (Phase 90, 90-15, P-10): the Rust Steam services tell the sidecar a sign-in
 * changed, and the listener applies it to the TS sign-in probe state (the epoch fence, the outcome map and the
 * persisted `credentialsMissing` flag) through the same calls the TypeScript `SteamUser` made. Each kind applies
 * once, a malformed frame does nothing, and a verdict that follows a `signedOut` frame is still applied.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import { registerSteamSignInChangedListener } from '../signInFrames'

type Listener = (event: unknown, ...args: unknown[]) => void

const CHANNEL = 'steamSignInChanged'

function install() {
  const listeners = new Map<string, Listener>()
  const deps = createTestManagerDeps()
  // The test stores outlive a case, so the flag a case latched is cleared before the next one starts.
  deps.stores.steam.configStore.delete('credentialsMissing')
  registerSteamSignInChangedListener(
    {
      on: (channel, listener) => {
        listeners.set(channel, listener)
      }
    },
    () => deps
  )
  const frame = (...args: unknown[]): void => {
    listeners.get(CHANNEL)?.({}, ...args)
  }
  const flag = (): unknown =>
    deps.stores.steam.configStore.get_nodefault('credentialsMissing')
  return { listeners, deps, frame, flag }
}

afterEach(() => {
  jest.restoreAllMocks()
})

describe('steamSignInChanged listener', () => {
  test('registers exactly one listener, on its channel', () => {
    const { listeners } = install()
    expect([...listeners.keys()]).toEqual([CHANNEL])
  })

  test('a signedIn frame notes the sign-in once: the epoch moves and the outcome is healthy', () => {
    const { deps, frame } = install()
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignInSucceeded')
    const before = deps.signIn.epochs.capture('steam')
    frame({ kind: 'signedIn' })
    expect(note).toHaveBeenCalledTimes(1)
    expect(note).toHaveBeenCalledWith('steam')
    expect(deps.signIn.epochs.isCurrent('steam', before)).toBe(false)
    expect(deps.signIn.outcomes.get().steam).toBe('healthy')
  })

  test('a signedOut frame notes the sign-out once: the epoch moves and the outcome is dropped', () => {
    const { deps, frame } = install()
    frame({ kind: 'signedIn' })
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignedOut')
    const before = deps.signIn.epochs.capture('steam')
    frame({ kind: 'signedOut' })
    expect(note).toHaveBeenCalledTimes(1)
    expect(note).toHaveBeenCalledWith('steam')
    expect(deps.signIn.epochs.isCurrent('steam', before)).toBe(false)
    expect(deps.signIn.outcomes.get().steam).toBeUndefined()
  })

  test('a signedOut frame drops the shim leases once, before the sign-out is noted (P-10)', () => {
    const { deps, frame } = install()
    const drop = jest.spyOn(deps.steamUser, 'dropLeases')
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignedOut')
    frame({ kind: 'signedOut' })
    expect(drop).toHaveBeenCalledTimes(1)
    expect(drop.mock.invocationCallOrder[0]).toBeLessThan(
      note.mock.invocationCallOrder[0] as number
    )
  })

  test('a signedIn or verdict frame leaves the leases held', () => {
    const { deps, frame } = install()
    const drop = jest.spyOn(deps.steamUser, 'dropLeases')
    frame({ kind: 'signedIn' })
    frame({ kind: 'verdict', outcome: 'expired' })
    frame({ kind: 'verdict', outcome: 'healthy' })
    expect(drop).not.toHaveBeenCalled()
  })

  test('an expired verdict latches the flag, records the outcome and publishes once; a repeat changes nothing', () => {
    const { deps, frame, flag } = install()
    const record = jest.spyOn(deps.signIn.outcomes, 'record')
    const publish = jest.spyOn(deps.signIn.outcomes, 'publish')
    frame({ kind: 'verdict', outcome: 'expired' })
    expect(flag()).toBe(true)
    expect(record).toHaveBeenCalledTimes(1)
    expect(record).toHaveBeenCalledWith('steam', 'expired')
    expect(publish).toHaveBeenCalledTimes(1)
    expect(deps.signIn.outcomes.get().steam).toBe('expired')
    // write-if-changed: the same verdict again is unchanged, so nothing is re-recorded or re-published.
    frame({ kind: 'verdict', outcome: 'expired' })
    expect(record).toHaveBeenCalledTimes(1)
    expect(publish).toHaveBeenCalledTimes(1)
  })

  test('a healthy verdict clears a latched flag, records the outcome and publishes', () => {
    const { deps, frame, flag } = install()
    frame({ kind: 'verdict', outcome: 'expired' })
    const record = jest.spyOn(deps.signIn.outcomes, 'record')
    const publish = jest.spyOn(deps.signIn.outcomes, 'publish')
    frame({ kind: 'verdict', outcome: 'healthy' })
    expect(flag()).toBeUndefined()
    expect(record).toHaveBeenCalledWith('steam', 'healthy')
    expect(publish).toHaveBeenCalledTimes(1)
  })

  test('a healthy verdict with no latched flag changes nothing', () => {
    const { deps, frame, flag } = install()
    const record = jest.spyOn(deps.signIn.outcomes, 'record')
    const publish = jest.spyOn(deps.signIn.outcomes, 'publish')
    frame({ kind: 'verdict', outcome: 'healthy' })
    expect(flag()).toBeUndefined()
    expect(record).not.toHaveBeenCalled()
    expect(publish).not.toHaveBeenCalled()
  })

  test('an unknown verdict never writes (a verdict that cannot tell is not evidence of a signed-out account)', () => {
    const { deps, frame, flag } = install()
    frame({ kind: 'verdict', outcome: 'expired' })
    const record = jest.spyOn(deps.signIn.outcomes, 'record')
    const publish = jest.spyOn(deps.signIn.outcomes, 'publish')
    frame({ kind: 'verdict', outcome: 'unknown' })
    expect(flag()).toBe(true)
    expect(record).not.toHaveBeenCalled()
    expect(publish).not.toHaveBeenCalled()
  })

  test('a verdict after a signedOut frame is still applied with the epoch taken at receipt (Rust fenced it)', () => {
    const { deps, frame, flag } = install()
    frame({ kind: 'signedIn' })
    frame({ kind: 'signedOut' })
    frame({ kind: 'verdict', outcome: 'expired' })
    expect(flag()).toBe(true)
    expect(deps.signIn.outcomes.get().steam).toBe('expired')
  })

  test.each([
    ['no frame', []],
    ['a non-object', ['signedIn']],
    ['an unknown kind', [{ kind: 'loggedIn' }]],
    ['a verdict with no outcome', [{ kind: 'verdict' }]],
    ['a verdict with an unknown outcome', [{ kind: 'verdict', outcome: 'ok' }]],
    [
      'a signedIn that carries an outcome',
      [{ kind: 'signedIn', outcome: 'healthy' }]
    ],
    [
      'a signedOut that carries an outcome',
      [{ kind: 'signedOut', outcome: 'expired' }]
    ],
    ['an extra key', [{ kind: 'signedIn', token: 'x' }]],
    ['a second argument', [{ kind: 'signedIn' }, { kind: 'signedOut' }]]
  ])('a malformed frame is dropped: %s', (_name, args) => {
    const { deps, frame, flag } = install()
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignInSucceeded')
    const out = jest.spyOn(deps.signIn.outcomes, 'noteSignedOut')
    const record = jest.spyOn(deps.signIn.outcomes, 'record')
    const publish = jest.spyOn(deps.signIn.outcomes, 'publish')
    const drop = jest.spyOn(deps.steamUser, 'dropLeases')
    const before = deps.signIn.epochs.capture('steam')
    frame(...args)
    expect(drop).not.toHaveBeenCalled()
    expect(note).not.toHaveBeenCalled()
    expect(out).not.toHaveBeenCalled()
    expect(record).not.toHaveBeenCalled()
    expect(publish).not.toHaveBeenCalled()
    expect(flag()).toBeUndefined()
    expect(deps.signIn.epochs.isCurrent('steam', before)).toBe(true)
  })

  test('the listener creates no timer, handle or promise (the sidecar exit contract)', () => {
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'signInFrames.ts'), 'utf8')
    )
    expect(source).not.toMatch(/setTimeout|setInterval|new Promise/)
  })
})

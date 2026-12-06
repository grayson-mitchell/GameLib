/**
 * The `humbleSignInChanged` frame (Phase 94, 94-28, D-24): Rust's Humble sign-in owner tells the sidecar a sign-in
 * completed or a disconnect finished, and the listener applies the two notes to the TS sign-in probe state (the epoch
 * fence and the outcome map). A null note applies nothing and a malformed frame is dropped.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import { registerHumbleSignInChangedListener } from '../signInFrames'

type Listener = (event: unknown, ...args: unknown[]) => void

const CHANNEL = 'humbleSignInChanged'

function install() {
  const listeners = new Map<string, Listener>()
  const deps = createTestManagerDeps()
  registerHumbleSignInChangedListener(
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
  return { listeners, deps, frame }
}

afterEach(() => {
  jest.restoreAllMocks()
})

describe('humbleSignInChanged listener', () => {
  test('registers exactly one listener, on its channel', () => {
    const { listeners } = install()
    expect([...listeners.keys()]).toEqual([CHANNEL])
  })

  test('a signedIn note notes the sign-in once: the epoch moves and the outcome is healthy', () => {
    const { deps, frame } = install()
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignInSucceeded')
    const before = deps.signIn.epochs.capture('humble')
    frame({ isLoggedIn: true, note: 'signedIn' })
    expect(note).toHaveBeenCalledTimes(1)
    expect(note).toHaveBeenCalledWith('humble')
    expect(deps.signIn.epochs.isCurrent('humble', before)).toBe(false)
    expect(deps.signIn.outcomes.get().humble).toBe('healthy')
  })

  test('a signedOut note notes the sign-out once: the epoch moves and the outcome is dropped', () => {
    const { deps, frame } = install()
    frame({ isLoggedIn: true, note: 'signedIn' })
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignedOut')
    const before = deps.signIn.epochs.capture('humble')
    frame({ isLoggedIn: false, note: 'signedOut' })
    expect(note).toHaveBeenCalledTimes(1)
    expect(note).toHaveBeenCalledWith('humble')
    expect(deps.signIn.epochs.isCurrent('humble', before)).toBe(false)
    expect(deps.signIn.outcomes.get().humble).toBeUndefined()
  })

  test('a null note applies nothing', () => {
    const { deps, frame } = install()
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignInSucceeded')
    const out = jest.spyOn(deps.signIn.outcomes, 'noteSignedOut')
    const before = deps.signIn.epochs.capture('humble')
    frame({ isLoggedIn: true, note: null })
    expect(note).not.toHaveBeenCalled()
    expect(out).not.toHaveBeenCalled()
    expect(deps.signIn.epochs.isCurrent('humble', before)).toBe(true)
  })

  test.each([
    ['no frame', []],
    ['a non-object', ['signedIn']],
    ['an unknown note', [{ isLoggedIn: true, note: 'verdict' }]],
    ['a missing flag', [{ note: 'signedIn' }]],
    ['a string flag', [{ isLoggedIn: 'true', note: 'signedIn' }]],
    ['an extra key', [{ isLoggedIn: true, note: 'signedIn', cookie: 'x' }]],
    [
      'a second argument',
      [
        { isLoggedIn: true, note: 'signedIn' },
        { isLoggedIn: false, note: 'signedOut' }
      ]
    ]
  ])('a malformed frame is dropped: %s', (_name, args) => {
    const { deps, frame } = install()
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignInSucceeded')
    const out = jest.spyOn(deps.signIn.outcomes, 'noteSignedOut')
    const before = deps.signIn.epochs.capture('humble')
    frame(...args)
    expect(note).not.toHaveBeenCalled()
    expect(out).not.toHaveBeenCalled()
    expect(deps.signIn.epochs.isCurrent('humble', before)).toBe(true)
  })

  test('the listener creates no timer, handle or promise (the sidecar exit contract)', () => {
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'signInFrames.ts'), 'utf8')
    )
    expect(source).not.toMatch(/setTimeout|setInterval|new Promise/)
  })
})

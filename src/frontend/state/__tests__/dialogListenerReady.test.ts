import {
  DIALOG_LISTENER_WAIT_MS,
  __resetDialogListenerReadyForTests,
  markDialogListenerRegistered,
  whenDialogListenerRegistered
} from '../dialogListenerReady'

describe('dialogListenerReady', () => {
  /** The outcome so far; `'pending'` while the wait has not settled. */
  const watch = (bound: number) => {
    const state = { outcome: 'pending' }
    void whenDialogListenerRegistered(bound).then((o) => (state.outcome = o))
    return state
  }

  beforeEach(() => {
    jest.useFakeTimers()
    __resetDialogListenerReadyForTests()
  })

  afterEach(() => {
    jest.useRealTimers()
  })

  it('the bound is ten seconds', () => {
    expect(DIALOG_LISTENER_WAIT_MS).toBe(10000)
  })

  it("resolves 'registered' at once when the mark came first", async () => {
    markDialogListenerRegistered()
    const wait = watch(DIALOG_LISTENER_WAIT_MS)
    await jest.advanceTimersByTimeAsync(0)
    expect(wait.outcome).toBe('registered')
    expect(jest.getTimerCount()).toBe(0)
  })

  it("resolves 'registered' when the mark comes during the wait", async () => {
    const wait = watch(DIALOG_LISTENER_WAIT_MS)
    await jest.advanceTimersByTimeAsync(DIALOG_LISTENER_WAIT_MS - 1)
    expect(wait.outcome).toBe('pending')
    markDialogListenerRegistered()
    await jest.advanceTimersByTimeAsync(0)
    expect(wait.outcome).toBe('registered')
    expect(jest.getTimerCount()).toBe(0)
  })

  it("resolves 'timeout' after the bound when no mark comes", async () => {
    const wait = watch(500)
    await jest.advanceTimersByTimeAsync(499)
    expect(wait.outcome).toBe('pending')
    await jest.advanceTimersByTimeAsync(1)
    expect(wait.outcome).toBe('timeout')
  })

  it('a second mark is a no-op', async () => {
    markDialogListenerRegistered()
    expect(() => markDialogListenerRegistered()).not.toThrow()
    const wait = watch(500)
    await jest.advanceTimersByTimeAsync(0)
    expect(wait.outcome).toBe('registered')
  })

  it('the reset helper makes the next wait pend again', async () => {
    markDialogListenerRegistered()
    __resetDialogListenerReadyForTests()
    const wait = watch(500)
    await jest.advanceTimersByTimeAsync(499)
    expect(wait.outcome).toBe('pending')
    await jest.advanceTimersByTimeAsync(1)
    expect(wait.outcome).toBe('timeout')
  })
})

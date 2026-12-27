/**
 * Todo `2026-10-12-gamesubmenu-shows-remove-shortcuts-before-the-write-is-known` (quick
 * 261012-ca6).
 *
 * The old ⋮ menu used to flip `hasShortcuts` the moment it fired the send-kind `addShortcut` /
 * `removeShortcut`, before anyone knew whether the write worked. `toggleShortcuts` awaits the
 * invoke-kind channel instead and sets the state from the sidecar's answer, "do shortcuts exist
 * on disk now". This file proves that for each outcome, plus the busy flag and the rejection path.
 *
 * No jsdom is installed (testEnvironment: 'node'), so the helper is called directly and
 * `window.api` is a plain object of jest mocks (same approach as rowAction.test.ts). The
 * component itself cannot be rendered, so a source gate pins that `handleShortcuts` delegates.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { toggleShortcuts } from '../shortcutsToggle'
import { at } from '../../../../__tests__/fixtures/indexed'

const FRONTEND = join(__dirname, '..', '..', '..', '..', '..')

describe('toggleShortcuts (261012-ca6)', () => {
  let addShortcut: jest.Mock
  let removeShortcut: jest.Mock
  let logError: jest.Mock
  let logInfo: jest.Mock
  let shortcutsExists: jest.Mock
  let setHasShortcuts: jest.Mock
  let setBusy: jest.Mock
  let consoleErrorSpy: jest.SpyInstance

  beforeEach(() => {
    addShortcut = jest.fn()
    removeShortcut = jest.fn()
    logError = jest.fn()
    logInfo = jest.fn()
    shortcutsExists = jest.fn()
    setHasShortcuts = jest.fn()
    setBusy = jest.fn()

    const globalWithWindow = globalThis as unknown as { window?: unknown }
    if (!globalWithWindow.window) {
      globalWithWindow.window = {}
    }
    ;(globalThis as unknown as { window: { api: unknown } }).window.api = {
      addShortcut,
      removeShortcut,
      shortcutsExists,
      logError,
      logInfo
    }
    consoleErrorSpy = jest.spyOn(console, 'error').mockImplementation(() => {})
  })

  afterEach(() => {
    consoleErrorSpy.mockRestore()
  })

  const run = (hasShortcuts: boolean) =>
    toggleShortcuts({
      hasShortcuts,
      appName: 'MyGame',
      runner: 'legendary',
      setHasShortcuts,
      setBusy
    })

  it('add, write fails: the sidecar answers false, so the state is set to false and never to true', async () => {
    addShortcut.mockResolvedValue(false)

    await run(false)

    expect(setHasShortcuts).toHaveBeenCalledTimes(1)
    expect(setHasShortcuts).toHaveBeenCalledWith(false)
    expect(setHasShortcuts).not.toHaveBeenCalledWith(true)
    expect(removeShortcut).not.toHaveBeenCalled()
  })

  it('add, success: the sidecar answers true, so the state flips to true', async () => {
    addShortcut.mockResolvedValue(true)

    await run(false)

    expect(addShortcut).toHaveBeenCalledWith('MyGame', 'legendary', true)
    expect(setHasShortcuts).toHaveBeenCalledTimes(1)
    expect(setHasShortcuts).toHaveBeenCalledWith(true)
  })

  it('add, malformed reply: undefined never flips the state to true', async () => {
    addShortcut.mockResolvedValue(undefined)

    await run(false)

    expect(setHasShortcuts).toHaveBeenCalledWith(false)
    expect(setHasShortcuts).not.toHaveBeenCalledWith(true)
  })

  it('remove, success: the sidecar answers false, so the state is set to false', async () => {
    removeShortcut.mockResolvedValue(false)

    await run(true)

    expect(removeShortcut).toHaveBeenCalledWith('MyGame', 'legendary')
    expect(setHasShortcuts).toHaveBeenCalledWith(false)
    expect(addShortcut).not.toHaveBeenCalled()
  })

  it('remove, failure: the sidecar answers true, so the entry keeps reading "Remove shortcuts"', async () => {
    removeShortcut.mockResolvedValue(true)

    await run(true)

    expect(setHasShortcuts).toHaveBeenCalledWith(true)
    expect(setHasShortcuts).not.toHaveBeenCalledWith(false)
  })

  it.each([
    ['addShortcut', false],
    ['removeShortcut', true]
  ])(
    'a rejecting %s leaves the state unchanged, logs the channel and appName, and never rejects',
    async (channel, hasShortcuts) => {
      const mock = channel === 'addShortcut' ? addShortcut : removeShortcut
      mock.mockRejectedValue(new Error('transport down'))

      await expect(run(hasShortcuts)).resolves.toBeUndefined()

      expect(setHasShortcuts).not.toHaveBeenCalled()
      expect(logError).toHaveBeenCalledTimes(1)
      const message = String(logError.mock.calls[0][0])
      expect(message).toContain(channel)
      expect(message).toContain('MyGame')
      expect(setBusy).toHaveBeenLastCalledWith(false)
    }
  )

  it('busy: setBusy(true) precedes the api call and setBusy(false) is the last call, on success', async () => {
    addShortcut.mockResolvedValue(true)

    await run(false)

    expect(setBusy.mock.calls[0]).toEqual([true])
    expect(setBusy.mock.invocationCallOrder[0]).toBeLessThan(
      at(addShortcut.mock.invocationCallOrder, 0)
    )
    expect(setBusy).toHaveBeenLastCalledWith(false)
    expect(setBusy.mock.invocationCallOrder.at(-1)).toBeGreaterThan(
      at(setHasShortcuts.mock.invocationCallOrder, 0)
    )
  })

  describe('setFailed (Phase 100 D-12/D-18)', () => {
    let setFailed: jest.Mock

    beforeEach(() => {
      setFailed = jest.fn()
    })

    const runWithFailed = (hasShortcuts: boolean) =>
      toggleShortcuts({
        hasShortcuts,
        appName: 'MyGame',
        runner: 'legendary',
        setHasShortcuts,
        setBusy,
        setFailed
      })

    it('clears the failure flag when the toggle starts', async () => {
      addShortcut.mockResolvedValue(true)

      await runWithFailed(false)

      expect(setFailed.mock.calls[0]).toEqual([false])
      expect(setFailed.mock.invocationCallOrder[0]).toBeLessThan(
        at(addShortcut.mock.invocationCallOrder, 0)
      )
    })

    it('add answered true: not a failure', async () => {
      addShortcut.mockResolvedValue(true)

      await runWithFailed(false)

      expect(setFailed).toHaveBeenLastCalledWith(false)
    })

    it('add answered false: a failure', async () => {
      addShortcut.mockResolvedValue(false)

      await runWithFailed(false)

      expect(setFailed).toHaveBeenLastCalledWith(true)
    })

    // Quick 261204-oyh: after quick 261128-t0m refuses an existing macOS bundle
    // GameLib did not write, Rust no longer counts that foreign bundle as a
    // shortcut, so the add answers false and the inline failure agrees with
    // Rust's ADD_FAILED notice.
    it('add refused over a foreign macOS bundle (261128-t0m): answered false, so the switch is off and the inline failure shows', async () => {
      addShortcut.mockResolvedValue(false)

      await runWithFailed(false)

      expect(setHasShortcuts).toHaveBeenCalledTimes(1)
      expect(setHasShortcuts).toHaveBeenCalledWith(false)
      expect(setFailed).toHaveBeenLastCalledWith(true)
    })

    it('remove answered false: not a failure', async () => {
      removeShortcut.mockResolvedValue(false)

      await runWithFailed(true)

      expect(setFailed).toHaveBeenLastCalledWith(false)
    })

    it('remove answered true: a failure (the shortcut is still there)', async () => {
      removeShortcut.mockResolvedValue(true)

      await runWithFailed(true)

      expect(setFailed).toHaveBeenLastCalledWith(true)
    })

    it('a rejected add is a failure and setBusy still ends false', async () => {
      addShortcut.mockRejectedValue(new Error('transport down'))

      await expect(runWithFailed(false)).resolves.toBeUndefined()

      expect(setFailed).toHaveBeenLastCalledWith(true)
      expect(setHasShortcuts).not.toHaveBeenCalled()
      expect(setBusy).toHaveBeenLastCalledWith(false)
    })

    it('options without setFailed still resolve undefined', async () => {
      addShortcut.mockRejectedValue(new Error('transport down'))

      await expect(run(false)).resolves.toBeUndefined()
    })
  })

  describe('optimistic target (D-24)', () => {
    let setFailed: jest.Mock
    let setPending: jest.Mock

    beforeEach(() => {
      setFailed = jest.fn()
      setPending = jest.fn()
    })

    const runPending = (hasShortcuts: boolean) =>
      toggleShortcuts({
        hasShortcuts,
        appName: 'MyGame',
        runner: 'legendary',
        setHasShortcuts,
        setBusy,
        setFailed,
        setPending
      })

    it.each([
      ['addShortcut', false, true],
      ['removeShortcut', true, false]
    ])(
      '%s: the target is set after setBusy(true) and before the call',
      async (channel, hasShortcuts, target) => {
        const mock = channel === 'addShortcut' ? addShortcut : removeShortcut
        mock.mockResolvedValue(target)

        await runPending(hasShortcuts)

        expect(setPending.mock.calls[0]).toEqual([target])
        expect(setPending.mock.invocationCallOrder[0]).toBeGreaterThan(
          at(setBusy.mock.invocationCallOrder, 0)
        )
        expect(setPending.mock.invocationCallOrder[0]).toBeLessThan(
          at(mock.mock.invocationCallOrder, 0)
        )
      }
    )

    it('clears the target in the finally, before setBusy(false), which stays the last call', async () => {
      addShortcut.mockResolvedValue(true)

      await runPending(false)

      expect(setPending).toHaveBeenLastCalledWith(null)
      expect(setBusy).toHaveBeenLastCalledWith(false)
      expect(setPending.mock.invocationCallOrder.at(-1)).toBeLessThan(
        setBusy.mock.invocationCallOrder.at(-1) as number
      )
    })

    it('add answered true: state, then not failed, then the target cleared', async () => {
      addShortcut.mockResolvedValue(true)

      await runPending(false)

      expect(setHasShortcuts).toHaveBeenCalledWith(true)
      expect(setFailed).toHaveBeenLastCalledWith(false)
      expect(setPending).toHaveBeenLastCalledWith(null)
      expect(setHasShortcuts.mock.invocationCallOrder[0]).toBeLessThan(
        setPending.mock.invocationCallOrder.at(-1) as number
      )
    })

    it('add answered false: the confirmed value stays off, failed, target cleared (revert)', async () => {
      addShortcut.mockResolvedValue(false)

      await runPending(false)

      expect(setHasShortcuts).toHaveBeenCalledWith(false)
      expect(setFailed).toHaveBeenLastCalledWith(true)
      expect(setPending).toHaveBeenLastCalledWith(null)
    })

    it('a generic rejection: state untouched, failed, target cleared', async () => {
      addShortcut.mockRejectedValue(new Error('transport down'))

      await expect(runPending(false)).resolves.toBeUndefined()

      expect(setHasShortcuts).not.toHaveBeenCalled()
      expect(setFailed).toHaveBeenLastCalledWith(true)
      expect(setPending).toHaveBeenLastCalledWith(null)
    })

    it.each<[string, unknown]>([
      ['string', 'sidecar invoke timed out: addShortcut'],
      ['Error', new Error('sidecar invoke timed out: addShortcut')]
    ])(
      'a timeout (%s form) is not a failure: the state is re-read from disk',
      async (_form, rejection) => {
        addShortcut.mockRejectedValue(rejection)
        shortcutsExists.mockResolvedValue(true)

        await expect(runPending(false)).resolves.toBeUndefined()

        expect(setFailed).not.toHaveBeenCalledWith(true)
        expect(shortcutsExists).toHaveBeenCalledTimes(1)
        expect(shortcutsExists).toHaveBeenCalledWith('MyGame', 'legendary')
        expect(setHasShortcuts).toHaveBeenCalledWith(true)
        expect(logInfo).toHaveBeenCalledTimes(1)
        expect(logError).not.toHaveBeenCalled()
        expect(setPending).toHaveBeenLastCalledWith(null)
        expect(setBusy).toHaveBeenLastCalledWith(false)
      }
    )

    it('a timeout whose re-read also rejects resolves, logs and shows no failure', async () => {
      addShortcut.mockRejectedValue('sidecar invoke timed out: addShortcut')
      shortcutsExists.mockRejectedValue(new Error('transport down'))

      await expect(runPending(false)).resolves.toBeUndefined()

      expect(logError).toHaveBeenCalledTimes(1)
      expect(setFailed).not.toHaveBeenCalledWith(true)
      expect(setHasShortcuts).not.toHaveBeenCalled()
      expect(setPending).toHaveBeenLastCalledWith(null)
    })
  })

  it('source gate: IntegrationRows handleShortcuts delegates to toggleShortcuts and never sets the state itself', () => {
    const source = readFileSync(
      join(
        FRONTEND,
        'screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx'
      ),
      'utf-8'
    )
    // The handler is an expression-bodied arrow, so slice to the next declaration
    // instead of a brace block (which would return only the options object literal).
    const start = source.indexOf('const handleShortcuts = () =>')
    const end = source.indexOf('const shortcutsLabel', start)
    expect(start).toBeGreaterThan(-1)
    expect(end).toBeGreaterThan(start)
    const body = source.slice(start, end)

    expect(body).toContain('toggleShortcuts(')
    // The delegate is handed the setter; it must not call it from the handler.
    expect(body).not.toMatch(/setHasShortcuts\s*\(/)
    // The pending state rides inside the switch row (no spinner swap).
    expect(source).toMatch(/busy=\{shortcutsBusy\}/)
    // D-24: the rendered position is the pending target while one exists.
    expect(source).toContain(
      'checked={optimisticChecked(hasShortcuts, shortcutsPending)}'
    )
    expect(source).not.toMatch(/refreshCircle/)
  })
})

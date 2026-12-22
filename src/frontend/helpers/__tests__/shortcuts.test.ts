/**
 * Behavioral proof for the renderer-served shortcuts (98.4-06). Node-env, no DOM (see `src/frontend/jest.config.js`):
 * `window` and `document` are stubbed on `globalThis`, as `gamepadDisconnect.test.ts` does.
 *
 * It drives the real `handleShortcutKey` and asserts on what the navigator and `window.api.quit` were handed, so a shortcut that
 * went back to the sidecar (`processShortcut`) would call neither and fail.
 */
import {
  handleShortcutKey,
  initShortcuts,
  registerShortcutNavigator,
  type ShortcutKeyEvent
} from '../shortcuts'

const STATE = { state: { fromGameCard: false } }

function key(
  keyName: string,
  mods: Partial<ShortcutKeyEvent> = {}
): ShortcutKeyEvent {
  return { ctrlKey: true, metaKey: false, key: keyName, ...mods }
}

describe('renderer shortcuts (98.4-06)', () => {
  const quit = jest.fn()
  const focus = jest.fn()
  let unregister: (() => void) | undefined

  beforeEach(() => {
    quit.mockReset()
    focus.mockReset()
    const globals = globalThis as unknown as Record<string, unknown>
    globals.window = { api: { quit } }
    globals.document = {
      getElementById: (id: string) => (id === 'search' ? { focus } : null),
      addEventListener: jest.fn()
    }
  })

  afterEach(() => {
    unregister?.()
    unregister = undefined
  })

  it.each([
    ['k', '/settings/general'],
    ['j', '/download-manager'],
    ['l', '/library']
  ])(
    'Ctrl+%s navigates to %s with the not-from-a-game-card state',
    (k, route) => {
      const navigate = jest.fn()
      unregister = registerShortcutNavigator(navigate)

      handleShortcutKey(key(k))

      expect(navigate).toHaveBeenCalledTimes(1)
      expect(navigate).toHaveBeenCalledWith(route, STATE)
      expect(quit).not.toHaveBeenCalled()
    }
  )

  it('Cmd (metaKey) works the same as Ctrl', () => {
    const navigate = jest.fn()
    unregister = registerShortcutNavigator(navigate)

    handleShortcutKey(key('k', { ctrlKey: false, metaKey: true }))

    expect(navigate).toHaveBeenCalledWith('/settings/general', STATE)
  })

  it('Ctrl+Q sends the native quit and navigates nowhere', () => {
    const navigate = jest.fn()
    unregister = registerShortcutNavigator(navigate)

    handleShortcutKey(key('q'))

    expect(quit).toHaveBeenCalledTimes(1)
    expect(navigate).not.toHaveBeenCalled()
  })

  it('Ctrl+R and Ctrl+Shift+I stay no-ops (declared degraded, T-34.5-27)', () => {
    const navigate = jest.fn()
    unregister = registerShortcutNavigator(navigate)

    handleShortcutKey(key('r'))
    handleShortcutKey(key('I', { ctrlKey: true }))

    expect(navigate).not.toHaveBeenCalled()
    expect(quit).not.toHaveBeenCalled()
  })

  it('a key without Ctrl or Cmd does nothing', () => {
    const navigate = jest.fn()
    unregister = registerShortcutNavigator(navigate)

    for (const k of ['k', 'j', 'l', 'q', 'f']) {
      handleShortcutKey(key(k, { ctrlKey: false }))
    }

    expect(navigate).not.toHaveBeenCalled()
    expect(quit).not.toHaveBeenCalled()
    expect(focus).not.toHaveBeenCalled()
  })

  it('a key the shortcuts do not name never reaches the navigator (no prototype lookups)', () => {
    const navigate = jest.fn()
    unregister = registerShortcutNavigator(navigate)

    for (const k of ['constructor', 'toString', '__proto__', 'x']) {
      handleShortcutKey(key(k))
    }

    expect(navigate).not.toHaveBeenCalled()
  })

  it('with no navigator registered a navigation key does nothing and throws nothing', () => {
    expect(() => {
      handleShortcutKey(key('k'))
      handleShortcutKey(key('j'))
      handleShortcutKey(key('l'))
    }).not.toThrow()
    expect(quit).not.toHaveBeenCalled()
  })

  it('an unregistered navigator is no longer called, and a stale unregister leaves a newer one alone', () => {
    const first = jest.fn()
    const second = jest.fn()
    const unregisterFirst = registerShortcutNavigator(first)
    unregister = registerShortcutNavigator(second)

    unregisterFirst()
    handleShortcutKey(key('l'))

    expect(first).not.toHaveBeenCalled()
    expect(second).toHaveBeenCalledWith('/library', STATE)
  })

  it('Ctrl+F still focuses the search bar', () => {
    handleShortcutKey(key('f'))

    expect(focus).toHaveBeenCalledTimes(1)
  })

  it('initShortcuts listens to keydown on the document', () => {
    initShortcuts()

    const doc = (
      globalThis as unknown as { document: { addEventListener: jest.Mock } }
    ).document
    expect(doc.addEventListener).toHaveBeenCalledWith(
      'keydown',
      handleShortcutKey
    )
  })
})

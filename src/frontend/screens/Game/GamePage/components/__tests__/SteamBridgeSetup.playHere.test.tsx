/**
 * Debug play-here-other-device: the "Playing on another device" dialog's "Play here" button. No jsdom
 * here, so the component is driven with the tiny hook harness the AdoptionNote suite uses: useState
 * keeps slots, a state change is seen by calling the component again, and the button handlers are
 * invoked straight off the returned element tree.
 *
 * What this pins: the button exists only for that dialog, sits before Cancel as the primary action,
 * and its pending and failure states; a cleared disconnect closes the dialog and then launches
 * through the existing `launch` channel; a failed or rejected one launches NOTHING and leaves the
 * dialog open with one inline line; a dialog dismissed while the disconnect ran is not launched
 * from. The copy asserted is the shipped catalog's, through the faithful translator.
 */
import 'frontend/testUtils/tauriWindow'
import React from 'react'
import type { ReactElement } from 'react'
// react-i18next re-exports through non-configurable getters, so the module that owns the hook is spied.
const useTranslationModule = jest.requireActual<{
  useTranslation: () => unknown
}>(
  '../../../../../../../node_modules/react-i18next/dist/commonjs/useTranslation.js'
)
import { faithfulReactI18next } from './faithfulTranslate'
import SteamBridgeSetup from '../SteamBridgeSetup'
import * as bridgeSetupStore from 'frontend/state/SteamBridgeSetup'

// No jest.mock anywhere (the backend-di ceiling): React's hooks, the zustand hook and react-i18next
// are spied on their real modules in beforeEach (resetMocks clears them between tests).
const slots: unknown[] = []
let idx = 0
let effects: Array<{ fn: () => unknown; deps: unknown[] | undefined }> = []

const realStore = bridgeSetupStore.useSteamBridgeSetup
beforeEach(() => {
  idx = 0
  slots.length = 0
  effects = []
  jest.spyOn(React, 'useState').mockImplementation(((init: unknown) => {
    const i = idx++
    if (!(i in slots)) slots[i] = init
    return [
      slots[i],
      (v: unknown) => {
        slots[i] = v
      }
    ]
  }) as never)
  jest.spyOn(React, 'useEffect').mockImplementation(((
    fn: () => unknown,
    deps?: unknown[]
  ) => {
    idx++
    effects.push({ fn, deps })
  }) as never)
  jest
    .spyOn(useTranslationModule, 'useTranslation')
    .mockImplementation(faithfulReactI18next().useTranslation as never)
  const spy = jest
    .spyOn(bridgeSetupStore, 'useSteamBridgeSetup')
    .mockImplementation((() => realStore.getState()) as never)
  Object.assign(spy, { getState: realStore.getState })
  realStore.setState({ isOpen: false })
})
afterAll(() => jest.restoreAllMocks())

const flush = () => new Promise((r) => setTimeout(r, 0))
const settle = async () => {
  for (let i = 0; i < 4; i++) await flush()
}

function render(): ReactElement | null {
  idx = 0
  effects = []
  return SteamBridgeSetup() as ReactElement | null
}

function collectText(node: unknown): string {
  if (node === null || node === undefined || typeof node === 'boolean')
    return ''
  if (typeof node === 'string' || typeof node === 'number') return String(node)
  if (Array.isArray(node)) return node.map(collectText).join(' ')
  const el = node as ReactElement<{ children?: unknown }>
  return collectText(el.props?.children)
}

interface Btn {
  className: string
  disabled?: boolean
  onClick: () => void
}
function findButtons(node: unknown, found: ReactElement<Btn>[] = []) {
  if (!node || typeof node !== 'object') return found
  if (Array.isArray(node)) {
    node.forEach((n) => findButtons(n, found))
    return found
  }
  const el = node as ReactElement<Btn & { children?: unknown }>
  if (el.type === 'button') found.push(el as ReactElement<Btn>)
  findButtons(el.props?.children, found)
  return found
}
const labels = (out: ReactElement | null) =>
  findButtons(out).map((b) => collectText(b).trim())
const buttonLabelled = (out: ReactElement | null, label: string) =>
  findButtons(out).find((b) => collectText(b).trim() === label)

/** Finds an element by className anywhere in the tree (the inline failure line). */
function findByClass(
  node: unknown,
  cls: string
): ReactElement<{ role?: string; children?: unknown }> | null {
  if (!node || typeof node !== 'object') return null
  if (Array.isArray(node)) {
    for (const n of node) {
      const f = findByClass(n, cls)
      if (f) return f
    }
    return null
  }
  const el = node as ReactElement<{ className?: string; children?: unknown }>
  if (el.props?.className?.split(' ').includes(cls)) {
    return el as ReactElement<{ role?: string; children?: unknown }>
  }
  return findByClass(el.props?.children, cls)
}

let steamPlayHere: jest.Mock
let launch: jest.Mock
let logError: jest.Mock<void, [string]>
let launchSawDialogOpen: boolean[]
function useApi(playHereAnswer: unknown = true) {
  launchSawDialogOpen = []
  steamPlayHere = jest.fn(() =>
    playHereAnswer instanceof Error
      ? Promise.reject(playHereAnswer)
      : Promise.resolve(playHereAnswer)
  )
  launch = jest.fn(() => {
    launchSawDialogOpen.push(realStore.getState().isOpen)
    return Promise.resolve({ status: 'done' })
  })
  logError = jest.fn<void, [string]>()
  ;(window as unknown as { api: object }).api = {
    steamPlayHere,
    launch,
    logError
  }
}

const openOtherSession = (appName = '3205720') =>
  realStore.getState().open(appName, {
    reason: 'other-session-playing',
    fallbackAvailable: false
  })

describe('SteamBridgeSetup "Play here" (debug play-here-other-device)', () => {
  it('offers Play here as the primary action before Cancel, with the plain no-claims copy', () => {
    useApi()
    openOtherSession()
    const out = render()
    expect(labels(out)).toEqual(['Play here', 'Cancel'])
    const play = buttonLabelled(out, 'Play here')!
    expect(play.props.className).toContain('is-primary')
    expect(buttonLabelled(out, 'Cancel')!.props.className).toContain(
      'is-secondary'
    )
    const text = collectText(out)
    expect(text).toContain('Playing on another device')
    expect(text).toContain(
      'Play here disconnects that device from Steam; its game may keep running offline.'
    )
    // The measured behaviour: the other device's game is NOT closed, so the copy never says it is.
    expect(text).not.toMatch(/\bcloses?\b/i)
    expect(text).not.toMatch(/sign one of the two/i)
  })

  it.each([
    'steam-not-running',
    'steam-not-signed-in',
    'not-inited',
    'scan-miss',
    undefined
  ])('is absent from the %s dialog', (reason) => {
    useApi()
    realStore
      .getState()
      .open('3205720', { reason, fallbackAvailable: reason === 'scan-miss' })
    expect(labels(render())).not.toContain('Play here')
  })

  it('pressing it asks the backend once with the appId and shows a pending state (both buttons disabled)', async () => {
    useApi()
    let finish: (v: boolean) => void = () => undefined
    openOtherSession()
    const out = render()
    steamPlayHere.mockImplementation(
      () => new Promise<boolean>((r) => (finish = r))
    )
    buttonLabelled(out, 'Play here')!.props.onClick()
    expect(steamPlayHere).toHaveBeenCalledTimes(1)
    expect(steamPlayHere).toHaveBeenCalledWith('3205720')

    const pending = render()
    expect(labels(pending)).toEqual(['Disconnecting...', 'Cancel'])
    expect(buttonLabelled(pending, 'Disconnecting...')!.props.disabled).toBe(
      true
    )
    expect(buttonLabelled(pending, 'Cancel')!.props.disabled).toBe(true)
    expect(launch).not.toHaveBeenCalled()
    finish(true)
    await settle()
  })

  it('a cleared disconnect closes the dialog and THEN launches through the existing launch channel, exactly as Play again would', async () => {
    useApi(true)
    openOtherSession()
    buttonLabelled(render(), 'Play here')!.props.onClick()
    await settle()
    expect(launch).toHaveBeenCalledTimes(1)
    expect(launch).toHaveBeenCalledWith({
      appName: '3205720',
      runner: 'steam',
      args: []
    })
    // Closed before the launch: a setup dialog that launch raises itself must not be closed after.
    expect(launchSawDialogOpen).toEqual([false])
    expect(realStore.getState().isOpen).toBe(false)
    expect(render()).toBeNull()
  })

  it.each([
    ['the backend answers false', false],
    ['the call rejects', new Error('sidecar down')]
  ])(
    'when %s the dialog stays, shows one inline failure line and launches nothing',
    async (_n, answer) => {
      useApi(answer)
      openOtherSession()
      buttonLabelled(render(), 'Play here')!.props.onClick()
      await settle()
      expect(launch).not.toHaveBeenCalled()
      expect(realStore.getState().isOpen).toBe(true)
      const out = render()
      const line = findByClass(out, 'steamBridgeSetupError')
      expect(line).not.toBeNull()
      expect(collectText(line)).toBe(
        'Could not disconnect the other device. Try again, or close the game on that device.'
      )
      expect(line!.props.role).toBe('alert')
      // Back to the actionable state, so the user can retry or cancel.
      expect(labels(out)).toEqual(['Play here', 'Cancel'])
      expect(buttonLabelled(out, 'Play here')!.props.disabled).toBeFalsy()
    }
  )

  it('a retry after a failure clears the failure line while it runs, then launches on success', async () => {
    useApi(false)
    openOtherSession()
    buttonLabelled(render(), 'Play here')!.props.onClick()
    await settle()
    expect(findByClass(render(), 'steamBridgeSetupError')).not.toBeNull()

    steamPlayHere.mockImplementation(() => Promise.resolve(true))
    buttonLabelled(render(), 'Play here')!.props.onClick()
    expect(findByClass(render(), 'steamBridgeSetupError')).toBeNull()
    await settle()
    expect(launch).toHaveBeenCalledTimes(1)
  })

  it('a dialog dismissed (Escape or the close button) while the disconnect ran is not launched from', async () => {
    useApi()
    let finish: (v: boolean) => void = () => undefined
    openOtherSession()
    const out = render()
    steamPlayHere.mockImplementation(
      () => new Promise<boolean>((r) => (finish = r))
    )
    buttonLabelled(out, 'Play here')!.props.onClick()
    realStore.getState().close()
    finish(true)
    await settle()
    expect(launch).not.toHaveBeenCalled()
  })

  it('a different dialog shown while the disconnect ran is not launched from either', async () => {
    useApi()
    let finish: (v: boolean) => void = () => undefined
    openOtherSession('3205720')
    const out = render()
    steamPlayHere.mockImplementation(
      () => new Promise<boolean>((r) => (finish = r))
    )
    buttonLabelled(out, 'Play here')!.props.onClick()
    openOtherSession('440')
    finish(true)
    await settle()
    expect(launch).not.toHaveBeenCalled()
    expect(realStore.getState().isOpen).toBe(true)
  })

  it('a launch that rejects after the disconnect is logged, never thrown (the dialog is already closed)', async () => {
    useApi(true)
    launch.mockImplementation(() => Promise.reject(new Error('launch blew up')))
    openOtherSession()
    buttonLabelled(render(), 'Play here')!.props.onClick()
    await settle()
    expect(logError).toHaveBeenCalledTimes(1)
    expect(String(logError.mock.calls[0]?.[0])).toContain('launch blew up')
    expect(String(logError.mock.calls[0]?.[0])).toContain('3205720')
  })

  it('Cancel still just closes the dialog and asks the backend for nothing', () => {
    useApi()
    openOtherSession()
    buttonLabelled(render(), 'Cancel')!.props.onClick()
    expect(realStore.getState().isOpen).toBe(false)
    expect(steamPlayHere).not.toHaveBeenCalled()
    expect(launch).not.toHaveBeenCalled()
  })

  it('opening a new dialog resets the pending and failure state (the reset effect)', async () => {
    useApi(false)
    openOtherSession()
    buttonLabelled(render(), 'Play here')!.props.onClick()
    await settle()
    expect(findByClass(render(), 'steamBridgeSetupError')).not.toBeNull()
    openOtherSession('440')
    render()
    effects.forEach((e) => e.fn())
    expect(findByClass(render(), 'steamBridgeSetupError')).toBeNull()
  })
})

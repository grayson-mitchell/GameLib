/**
 * 90.5 D-07: the early-exit dialog. No jsdom here, so the component is driven with the same tiny
 * hook harness SteamBridgeSetup.playHere.test.tsx uses: useState keeps slots, a state change is
 * seen by calling the component again, and button handlers are invoked straight off the returned
 * element tree. No jest.mock: React's hooks, the zustand hook and react-i18next are spied on their
 * real modules. The copy asserted is the shipped en catalogue, through the faithful translator.
 *
 * Pins: both variants' copy and buttons; Play with Steam turns the setting off, waits until a read
 * shows it landed, closes, then launches through the existing `launch` channel; a setting that
 * never lands shows the failed line and launches nothing; Not now / Keep it on only close; Turn
 * off writes the setting and closes without launching (D-09); a dialog retracted or replaced while
 * the write settled is not launched from.
 */
import 'frontend/testUtils/tauriWindow'
import React from 'react'
import type { ReactElement } from 'react'
// react-i18next re-exports through non-configurable getters, so the module that owns the hook is spied.
const useTranslationModule = jest.requireActual<{
  useTranslation: () => unknown
}>(
  '../../../../../../node_modules/react-i18next/dist/commonjs/useTranslation.js'
)
import { makeFaithfulT } from '../../../../screens/Game/GamePage/components/__tests__/faithfulTranslate'
import SteamDirectExitDialog, { SETTING_POLL_TIMEOUT_MS } from '../index'
import * as dialogStore from 'frontend/state/SteamDirectExitDialog'

const slots: unknown[] = []
let idx = 0
let effects: Array<{ fn: () => unknown; deps: unknown[] | undefined }> = []

const realStore = dialogStore.useSteamDirectExitDialog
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
  // The shared faithful translator resolves the shipped catalogue but does not interpolate;
  // this copy's {{game}} is part of what the dialog shows, so the placeholder is filled here.
  const faithful = makeFaithfulT('gamelib')
  jest
    .spyOn(useTranslationModule, 'useTranslation')
    .mockImplementation((() => ({
      t: (key: string, options?: Record<string, string>) =>
        faithful(key).replace(
          /\{\{(\w+)\}\}/g,
          (_m, name: string) => options?.[name] ?? ''
        )
    })) as never)
  const spy = jest
    .spyOn(dialogStore, 'useSteamDirectExitDialog')
    .mockImplementation((() => realStore.getState()) as never)
  Object.assign(spy, { getState: realStore.getState })
  realStore.setState({ open: null, lastSeq: 0 })
})
afterEach(() => jest.useRealTimers())
afterAll(() => jest.restoreAllMocks())

const flush = () => new Promise((r) => setTimeout(r, 0))
const settle = async () => {
  for (let i = 0; i < 4; i++) await flush()
}

function render(): ReactElement | null {
  idx = 0
  effects = []
  return SteamDirectExitDialog() as ReactElement | null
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

function findAlert(node: unknown): ReactElement | null {
  if (!node || typeof node !== 'object') return null
  if (Array.isArray(node)) {
    for (const n of node) {
      const f = findAlert(n)
      if (f) return f
    }
    return null
  }
  const el = node as ReactElement<{ role?: string; children?: unknown }>
  if (el.props?.role === 'alert') return el
  return findAlert(el.props?.children)
}

let setSetting: jest.Mock
let requestGameSettings: jest.Mock
let launch: jest.Mock
let logError: jest.Mock<void, [string]>
let launchSawDialogOpen: boolean[]
/** `reads` are the answers to successive per-game settings reads; the last repeats. */
function useApi(reads: unknown[] = [{ launchWithoutSteam: false }]) {
  launchSawDialogOpen = []
  let n = 0
  setSetting = jest.fn()
  requestGameSettings = jest.fn(() => {
    const answer = reads[Math.min(n++, reads.length - 1)]
    return answer instanceof Error
      ? Promise.reject(answer)
      : Promise.resolve(answer)
  })
  launch = jest.fn(() => {
    launchSawDialogOpen.push(realStore.getState().open !== null)
    return Promise.resolve({ status: 'done' })
  })
  logError = jest.fn<void, [string]>()
  ;(window as unknown as { api: object }).api = {
    setSetting,
    requestGameSettings,
    launch,
    logError
  }
}

const show = (
  kind:
    | 'direct-launch-exit-offer-play'
    | 'direct-launch-exit-offer-setting-off' = 'direct-launch-exit-offer-play',
  appId = '264160',
  seq = 1
) => realStore.getState().show({ appId, title: 'Some Game', kind, seq })

describe('SteamDirectExitDialog (90.5 D-07)', () => {
  it('renders nothing while no offer is open', () => {
    useApi()
    expect(render()).toBeNull()
  })

  it('offer-play shows the Play with Steam copy, primary first, Not now second', () => {
    useApi()
    show()
    const out = render()
    expect(labels(out)).toEqual(['Play with Steam', 'Not now'])
    expect(buttonLabelled(out, 'Play with Steam')!.props.className).toContain(
      'is-primary'
    )
    expect(buttonLabelled(out, 'Not now')!.props.className).toContain(
      'is-secondary'
    )
    const text = collectText(out)
    expect(text).toContain('Some Game closed right after starting')
    expect(text).toContain(
      'Some Game closed right after it started without Steam, so it probably needs the Steam app. Play it with Steam? This turns off Launch without Steam for this game.'
    )
  })

  it('setting-off shows the Turn off copy', () => {
    useApi()
    show('direct-launch-exit-offer-setting-off')
    const out = render()
    expect(labels(out)).toEqual(['Turn off Launch without Steam', 'Keep it on'])
    const text = collectText(out)
    expect(text).toContain('Steam is running Some Game')
    expect(text).toContain(
      'Some Game needed the Steam app, so Steam started it. Turn off Launch without Steam for this game so it starts through Steam next time?'
    )
  })

  it('Play with Steam writes the setting off, waits for it to land, closes, then launches through Steam', async () => {
    useApi([{ launchWithoutSteam: true }, { launchWithoutSteam: false }])
    show()
    buttonLabelled(render(), 'Play with Steam')!.props.onClick()
    expect(setSetting).toHaveBeenCalledWith({
      appName: '264160',
      key: 'launchWithoutSteam',
      value: false
    })
    await settle()
    // The first read still showed the setting on: no launch yet.
    expect(launch).not.toHaveBeenCalled()
    await new Promise((r) => setTimeout(r, 250))
    expect(requestGameSettings).toHaveBeenCalledTimes(2)
    expect(launch).toHaveBeenCalledTimes(1)
    expect(launch).toHaveBeenCalledWith({
      appName: '264160',
      runner: 'steam',
      args: []
    })
    // Closed before the launch, so a dialog the launch raises is not closed after.
    expect(launchSawDialogOpen).toEqual([false])
    expect(render()).toBeNull()
  })

  it('both buttons are disabled while the click runs', async () => {
    useApi([{ launchWithoutSteam: true }, { launchWithoutSteam: false }])
    show()
    buttonLabelled(render(), 'Play with Steam')!.props.onClick()
    const busy = render()
    expect(buttonLabelled(busy, 'Play with Steam')!.props.disabled).toBe(true)
    expect(buttonLabelled(busy, 'Not now')!.props.disabled).toBe(true)
    await new Promise((r) => setTimeout(r, 250))
  })

  it('a setting that never lands shows the failed line, keeps the dialog and launches nothing', async () => {
    jest.useFakeTimers()
    useApi([{ launchWithoutSteam: true }])
    show()
    buttonLabelled(render(), 'Play with Steam')!.props.onClick()
    await jest.advanceTimersByTimeAsync(SETTING_POLL_TIMEOUT_MS + 500)
    expect(launch).not.toHaveBeenCalled()
    expect(realStore.getState().open).not.toBeNull()
    const out = render()
    expect(collectText(findAlert(out))).toBe(
      "Couldn't turn off Launch without Steam for Some Game. Try again from its settings."
    )
    expect(labels(out)).toEqual(['Play with Steam', 'Not now'])
    expect(buttonLabelled(out, 'Play with Steam')!.props.disabled).toBe(false)
  })

  it('a read that rejects counts as a miss and the poll carries on', async () => {
    useApi([new Error('sidecar down'), { launchWithoutSteam: false }])
    show()
    buttonLabelled(render(), 'Play with Steam')!.props.onClick()
    await new Promise((r) => setTimeout(r, 250))
    expect(launch).toHaveBeenCalledTimes(1)
  })

  it.each([
    ['Not now', 'direct-launch-exit-offer-play'],
    ['Keep it on', 'direct-launch-exit-offer-setting-off']
  ] as const)('%s only closes: no write, no launch', (label, kind) => {
    useApi()
    show(kind)
    buttonLabelled(render(), label)!.props.onClick()
    expect(realStore.getState().open).toBeNull()
    expect(setSetting).not.toHaveBeenCalled()
    expect(requestGameSettings).not.toHaveBeenCalled()
    expect(launch).not.toHaveBeenCalled()
  })

  it('Turn off writes the setting off and closes, and never launches (D-09)', async () => {
    useApi()
    show('direct-launch-exit-offer-setting-off')
    buttonLabelled(render(), 'Turn off Launch without Steam')!.props.onClick()
    await settle()
    expect(setSetting).toHaveBeenCalledWith({
      appName: '264160',
      key: 'launchWithoutSteam',
      value: false
    })
    expect(realStore.getState().open).toBeNull()
    expect(launch).not.toHaveBeenCalled()
  })

  it('a dialog retracted while the write settled is not launched from', async () => {
    useApi([{ launchWithoutSteam: true }, { launchWithoutSteam: false }])
    show()
    buttonLabelled(render(), 'Play with Steam')!.props.onClick()
    realStore.getState().retract('264160', 2)
    await new Promise((r) => setTimeout(r, 250))
    expect(launch).not.toHaveBeenCalled()
  })

  it('a launch that rejects is logged, never thrown', async () => {
    useApi()
    launch.mockImplementation(() => Promise.reject(new Error('launch blew up')))
    show()
    buttonLabelled(render(), 'Play with Steam')!.props.onClick()
    await settle()
    expect(logError).toHaveBeenCalledTimes(1)
    expect(String(logError.mock.calls[0]?.[0])).toContain('launch blew up')
    expect(String(logError.mock.calls[0]?.[0])).toContain('264160')
  })

  it('a new offer resets the busy and failed state (the reset effect)', async () => {
    jest.useFakeTimers()
    useApi([{ launchWithoutSteam: true }])
    show()
    buttonLabelled(render(), 'Play with Steam')!.props.onClick()
    await jest.advanceTimersByTimeAsync(SETTING_POLL_TIMEOUT_MS + 500)
    expect(findAlert(render())).not.toBeNull()
    show('direct-launch-exit-offer-play', '264160', 2)
    render()
    effects.forEach((e) => e.fn())
    expect(findAlert(render())).toBeNull()
  })
})

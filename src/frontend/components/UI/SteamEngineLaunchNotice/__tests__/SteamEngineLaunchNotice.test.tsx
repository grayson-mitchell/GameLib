/**
 * No jsdom in this project: the component is called as a function against a
 * minimal hand-rolled hook runtime (state / ref / effect with cleanups).
 */
import type { ReactElement, ReactNode } from 'react'

jest.mock('../index.scss', () => ({}))
jest.mock('@fortawesome/react-fontawesome', () => ({
  FontAwesomeIcon: () => null
}))
jest.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (
      _key: string,
      defaultValue: string,
      opts?: Record<string, string>
    ): string =>
      defaultValue.replace(/\{\{(\w+)\}\}/g, (_m, k: string) => opts?.[k] ?? '')
  })
}))
jest.mock(
  'frontend/components/UI/NavShell/StoreEmbedSuppressionContext',
  () => ({
    useSuppressStoreEmbedWhile: jest.fn()
  })
)

let storeState: Record<string, unknown> = {}
jest.mock('frontend/state/EngineState', () => ({
  useEngineState: (sel: (s: { byGame: unknown }) => unknown) =>
    sel({ byGame: storeState })
}))

let requestState: unknown = null
jest.mock('frontend/state/SteamRequestNotice', () => ({
  useSteamRequestNotice: (sel: (s: { latest: unknown }) => unknown) =>
    sel({ latest: requestState })
}))

const mockUndoSet = jest.fn()
jest.mock('frontend/state/launchWithoutSteamSetting', () => ({
  liveLaunchWithoutSteamSetting: {
    set: (...a: unknown[]) => mockUndoSet(...a)
  }
}))

jest.mock('react', () => {
  const rt = {
    states: [] as unknown[],
    refs: [] as { current: unknown }[],
    deps: [] as (unknown[] | undefined)[],
    cleanups: [] as (void | (() => void))[],
    pending: [] as (() => void)[],
    sc: 0,
    rc: 0,
    ec: 0,
    dirty: false
  }
  const changed = (a?: unknown[], b?: unknown[]) =>
    !a || !b || a.some((d, i) => !Object.is(d, b[i]))
  return {
    ...jest.requireActual<typeof import('react')>('react'),
    __rt: rt,
    useState: (init: unknown) => {
      const i = rt.sc++
      if (!(i in rt.states)) rt.states[i] = init
      return [
        rt.states[i],
        (v: unknown) => {
          rt.states[i] = v
          rt.dirty = true
        }
      ]
    },
    useRef: (init: unknown) => {
      const i = rt.rc++
      if (!rt.refs[i]) rt.refs[i] = { current: init }
      return rt.refs[i]
    },
    useEffect: (fn: () => void | (() => void), deps?: unknown[]) => {
      const i = rt.ec++
      if (changed(rt.deps[i], deps)) {
        rt.deps[i] = deps
        rt.pending.push(() => {
          const c = rt.cleanups[i]
          if (typeof c === 'function') c()
          rt.cleanups[i] = fn()
        })
      }
    }
  }
})

import * as React from 'react'
import {
  faClock,
  faEyeSlash,
  faHourglassHalf,
  faMagnifyingGlass,
  faRightToBracket,
  faTriangleExclamation,
  faWrench
} from '@fortawesome/free-solid-svg-icons'
import { useSuppressStoreEmbedWhile } from 'frontend/components/UI/NavShell/StoreEmbedSuppressionContext'
import { PHASE_FALLBACK_MS } from 'frontend/components/UI/NoticeStack/noticeSlot'
import SteamEngineLaunchNotice, { OVERLAY_STEP_KEYS } from '../index'

// The step text table the Rust `overlay/notice.rs` produces (the TS notice module is deleted); a test guards drift.
const OVERLAY_STEP_TEXT = {
  'steam-dylibs': {
    key: 'steam.overlay.step.steamDylibs',
    en: "Mac Steam's overlay files were not found."
  },
  shim: {
    key: 'steam.overlay.step.shim',
    en: "GameLib's overlay helper is missing from this build."
  },
  'crossover-detect': {
    key: 'steam.overlay.step.crossoverDetect',
    en: 'CrossOver could not be found.'
  },
  clone: {
    key: 'steam.overlay.step.clone',
    en: 'The overlay copy of CrossOver could not be prepared.'
  },
  resign: {
    key: 'steam.overlay.step.resign',
    en: 'The overlay copy of CrossOver could not be signed.'
  },
  env: {
    key: 'steam.overlay.step.env',
    en: 'An overlay path contains a character GameLib cannot pass to the game.'
  }
}

type Rt = {
  states: unknown[]
  refs: unknown[]
  deps: unknown[]
  cleanups: (void | (() => void))[]
  pending: (() => void)[]
  sc: number
  rc: number
  ec: number
  dirty: boolean
}
const rt = (React as unknown as { __rt: Rt }).__rt

type El = ReactElement<{
  children?: ReactNode
  role?: string
  icon?: unknown
  className?: string
  onClick?: () => void
  onMouseEnter?: () => void
  onMouseLeave?: () => void
  onAnimationEnd?: (e: unknown) => void
}>
const text = (n: ReactNode): string =>
  Array.isArray(n)
    ? n.map(text).join('')
    : typeof n === 'string'
      ? n
      : n && typeof n === 'object'
        ? text((n as El).props.children)
        : ''
const find = (n: ReactNode, pred: (e: El) => boolean): El | undefined => {
  if (Array.isArray(n)) {
    for (const c of n) {
      const r = find(c, pred)
      if (r) return r
    }
    return undefined
  }
  if (!n || typeof n !== 'object') return undefined
  return pred(n as El) ? (n as El) : find((n as El).props.children, pred)
}

// Render, run effects, and re-render until settled.
const render = (): ReactNode => {
  let out: ReactNode = null
  for (let i = 0; i < 10; i++) {
    rt.sc = rt.rc = rt.ec = 0
    rt.dirty = false
    out = SteamEngineLaunchNotice() as ReactNode
    const effects = rt.pending.splice(0)
    effects.forEach((e) => e())
    if (!rt.dirty && effects.length === 0) break
  }
  return out
}
const unmount = () => rt.cleanups.forEach((c) => typeof c === 'function' && c())

const notice = (reason: string, seq: number) => ({
  '63000': { runner: 'steam', appName: '63000', launchNotice: { reason, seq } }
})

// No jsdom: stub the window/document focus surface the overlay timer reads.
const focusListeners: Record<string, (() => void)[]> = {}
const env = { focused: true, visible: 'visible' }
const fire = (type: string) => (focusListeners[type] ?? []).forEach((f) => f())
const overlay = (step: string, seq: number) => ({
  '3205720': {
    runner: 'steam',
    appName: '3205720',
    overlayNotice: { step, seq }
  }
})
const cls = (e: El | undefined): string => e?.props.className ?? ''
const toast = (out: ReactNode): El | undefined =>
  find(out, (e) => e.props.role === 'status')
const slotOf = (out: ReactNode): El | undefined =>
  find(out, (e) => cls(e).startsWith('noticeStackSlot'))
const ev = (name: string, same = true) => ({
  target: 'a',
  currentTarget: same ? 'a' : 'b',
  animationName: name
})
const OUT = 'noticeStackToastOut'
const CLOSE = 'noticeStackSlotClose'
// Dismiss then drive the exit through both animationends.
const exit = (out: ReactNode): ReactNode => {
  toast(out)?.props.onAnimationEnd?.(ev(OUT))
  const o2 = render()
  slotOf(o2)?.props.onAnimationEnd?.(ev(CLOSE))
  return render()
}
const dismiss = (out: ReactNode): ReactNode => {
  find(out, (e) => typeof e.props.onClick === 'function')?.props.onClick?.()
  return render()
}
const statuses = (out: ReactNode): El[] => {
  const all: El[] = []
  const walk = (n: ReactNode): void => {
    if (Array.isArray(n)) return n.forEach(walk)
    if (!n || typeof n !== 'object') return
    const e = n as El
    if (e.props.role === 'status') all.push(e)
    walk(e.props.children)
  }
  walk(out)
  return all
}

beforeEach(() => {
  for (const k of Object.keys(focusListeners)) delete focusListeners[k]
  env.focused = true
  env.visible = 'visible'
  const add = (t: string, f: () => void) =>
    void (focusListeners[t] = [...(focusListeners[t] ?? []), f])
  const rem = (t: string, f: () => void) =>
    void (focusListeners[t] = (focusListeners[t] ?? []).filter((x) => x !== f))
  Object.assign(globalThis, {
    window: { addEventListener: add, removeEventListener: rem },
    document: {
      addEventListener: add,
      removeEventListener: rem,
      hasFocus: () => env.focused,
      get visibilityState() {
        return env.visible
      }
    }
  })
  jest.useFakeTimers()
  rt.states = []
  rt.refs = []
  rt.deps = []
  rt.cleanups = []
  rt.pending = []
  storeState = {}
  requestState = null
})
afterEach(() => jest.useRealTimers())

describe('SteamEngineLaunchNotice', () => {
  it('renders nothing when no state carries a launchNotice', () => {
    storeState = {
      '63000': { runner: 'steam', appName: '63000', launchNotice: null }
    }
    expect(render()).toBeNull()
  })

  it('shows the trial-expired reason in a role=status container', () => {
    storeState = notice('cx-expired', 1)
    const out = render()
    expect(find(out, (e) => e.props.role === 'status')).toBeDefined()
    expect(text(out)).toBe(
      'CrossOver trial expired Using the built-in engine for this launch.'
    )
    expect(find(out, (e) => e.props.icon === faClock)).toBeDefined()
  })

  it('maps cx-missing and cx-broken to their messages', () => {
    storeState = notice('cx-missing', 1)
    const o1 = render()
    expect(text(o1)).toBe(
      'CrossOver not found Using the built-in engine for this launch.'
    )
    expect(find(o1, (e) => e.props.icon === faMagnifyingGlass)).toBeDefined()
    rt.states = []
    rt.refs = []
    rt.deps = []
    storeState = notice('cx-broken', 1)
    const o2 = render()
    expect(text(o2)).toBe(
      "CrossOver isn't working Using the built-in engine for this launch."
    )
    expect(find(o2, (e) => e.props.icon === faWrench)).toBeDefined()
  })

  it('returns its slots as a fragment and owns no region (NoticeStack does)', () => {
    storeState = {
      ...notice('cx-expired', 1),
      ...overlay('shim', 1)
    }
    const out = render() as ReactElement
    expect(out.type).toBe(React.Fragment)
    const stray = find(
      out,
      (e) => cls(e).includes('Region') || cls(e) === 'noticeStack'
    )
    expect(stray).toBeUndefined()
  })

  it('renders nothing for an unknown reason value (T-59-72)', () => {
    storeState = notice('<script>', 1)
    expect(render()).toBeNull()
  })

  it('hides on dismiss, stays hidden on re-fetch, reappears on a newer seq', () => {
    storeState = notice('cx-expired', 1)
    const out = render()
    const leaving = dismiss(out)
    expect(toast(leaving)).toBeDefined()
    expect(cls(toast(leaving))).toContain('noticeStackToast--leaving')
    expect(jest.mocked(useSuppressStoreEmbedWhile).mock.calls.at(-1)).toEqual([
      true
    ])
    expect(exit(leaving)).toBeNull()
    expect(jest.mocked(useSuppressStoreEmbedWhile).mock.calls.at(-1)).toEqual([
      false
    ])
    storeState = {
      '63000': { runner: 'steam', appName: '63000', launchNotice: null }
    }
    expect(render()).toBeNull()
    storeState = notice('cx-expired', 1)
    expect(render()).toBeNull()
    storeState = notice('cx-expired', 2)
    expect(text(render())).toContain('CrossOver trial expired')
  })

  it('ignores bubbled or non-exit animationend events', () => {
    storeState = notice('cx-expired', 1)
    const leaving = dismiss(render())
    toast(leaving)?.props.onAnimationEnd?.(ev(OUT, false))
    toast(leaving)?.props.onAnimationEnd?.(ev('steamEngineLaunchNoticeIn'))
    toast(leaving)?.props.onAnimationEnd?.(ev('steamEngineLaunchNoticeBar'))
    const o = render()
    expect(slotOf(o)?.props.className).not.toContain('--collapsing')
    toast(o)?.props.onAnimationEnd?.(ev(OUT))
    const c = render()
    expect(slotOf(c)?.props.className).toContain('--collapsing')
    slotOf(c)?.props.onAnimationEnd?.(ev(CLOSE, false))
    slotOf(c)?.props.onAnimationEnd?.(ev('steamEngineLaunchNoticeSlotOpen'))
    expect(render()).not.toBeNull()
  })

  it('falls back when no animationend arrives (T-vvz-02)', () => {
    storeState = notice('cx-expired', 1)
    dismiss(render())
    jest.advanceTimersByTime(PHASE_FALLBACK_MS)
    expect(slotOf(render())?.props.className).toContain('--collapsing')
    jest.advanceTimersByTime(PHASE_FALLBACK_MS)
    expect(render()).toBeNull()
    expect(jest.mocked(useSuppressStoreEmbedWhile).mock.calls.at(-1)).toEqual([
      false
    ])
  })

  it('auto-hides after 8 seconds', () => {
    storeState = notice('cx-expired', 1)
    expect(render()).not.toBeNull()
    jest.advanceTimersByTime(7999)
    expect(cls(toast(render()))).not.toContain('--leaving')
    jest.advanceTimersByTime(1)
    expect(cls(toast(render()))).toContain('--leaving')
  })

  it('hover pauses the real countdown and carries the budget over', () => {
    storeState = notice('cx-expired', 1)
    render()
    jest.advanceTimersByTime(5000)
    toast(render())?.props.onMouseEnter?.()
    const paused = render()
    expect(cls(toast(paused))).toContain('steamEngineLaunchNotice--paused')
    jest.advanceTimersByTime(10000)
    expect(cls(toast(render()))).not.toContain('--leaving')
    toast(render())?.props.onMouseLeave?.()
    render()
    jest.advanceTimersByTime(2999)
    expect(cls(toast(render()))).not.toContain('--leaving')
    jest.advanceTimersByTime(1)
    expect(cls(toast(render()))).toContain('--leaving')
  })

  it('a newer notice replaces the current one through its exit', () => {
    storeState = notice('cx-expired', 1)
    render()
    storeState = notice('cx-broken', 2)
    const o = render()
    expect(cls(toast(o))).toContain('--leaving')
    expect(text(o)).toContain('CrossOver trial expired')
    const next = exit(o)
    expect(text(next)).toContain("CrossOver isn't working")
    expect(cls(toast(next))).not.toContain('--leaving')
    jest.advanceTimersByTime(7999)
    expect(cls(toast(render()))).not.toContain('--leaving')
    jest.advanceTimersByTime(1)
    expect(cls(toast(render()))).toContain('--leaving')
  })

  it('clears the auto-hide timer on unmount', () => {
    storeState = notice('cx-expired', 1)
    render()
    expect(jest.getTimerCount()).toBe(1)
    unmount()
    expect(jest.getTimerCount()).toBe(0)
  })

  describe('overlay notice (G4)', () => {
    it('shows title and step body in a second status element', () => {
      storeState = overlay('shim', 5)
      const out = render()
      const [el] = statuses(out)
      expect(cls(el)).toContain('steamEngineLaunchNotice')
      expect(cls(el)).toContain('steamEngineLaunchNotice--overlay')
      expect(find(out, (e) => e.props.icon === faEyeSlash)).toBeDefined()
      expect(text(out)).toBe(
        "Steam overlay unavailable GameLib's overlay helper is missing from this build. The game is launching without the Steam overlay."
      )
    })

    it('same seq does not re-show after dismissal; a newer seq does (D-09)', () => {
      storeState = overlay('shim', 5)
      const out = render()
      expect(exit(dismiss(out))).toBeNull()
      storeState = overlay('shim', 5)
      expect(render()).toBeNull()
      storeState = overlay('shim', 6)
      expect(render()).not.toBeNull()
    })

    it('stacks with an engine notice, each with its own dismiss', () => {
      storeState = {
        '3205720': {
          runner: 'steam',
          appName: '3205720',
          launchNotice: { reason: 'cx-expired', seq: 1 },
          overlayNotice: { step: 'env', seq: 2 }
        }
      }
      const out = render()
      expect(statuses(out)).toHaveLength(2)
      expect(statuses(out).map((e) => cls(e).includes('--overlay'))).toEqual([
        true,
        false
      ])
      expect(text(out)).toContain('CrossOver trial expired')
      expect(text(out)).toContain('Steam overlay unavailable')
    })

    it('waits for focus before the 8 s auto-hide starts', () => {
      env.focused = false
      storeState = overlay('shim', 5)
      render()
      jest.advanceTimersByTime(20000)
      const waiting = render()
      expect(cls(toast(waiting))).toContain('steamEngineLaunchNotice--waiting')
      expect(cls(toast(waiting))).not.toContain('--leaving')
      env.focused = true
      fire('focus')
      expect(cls(toast(render()))).not.toContain('--waiting')
      jest.advanceTimersByTime(7999)
      expect(cls(toast(render()))).not.toContain('--leaving')
      jest.advanceTimersByTime(1)
      expect(cls(toast(render()))).toContain('--leaving')
    })

    it('removes listeners and timer on unmount', () => {
      env.focused = false
      storeState = overlay('shim', 5)
      render()
      expect(focusListeners.focus).toHaveLength(1)
      unmount()
      expect(focusListeners.focus).toHaveLength(0)
      expect(focusListeners.visibilitychange).toHaveLength(0)
    })

    it('renders nothing for a step outside the closed set (T-60-14-01)', () => {
      storeState = overlay('<script>', 5)
      expect(render()).toBeNull()
      storeState = overlay('__proto__', 6)
      expect(render()).toBeNull()
    })

    it('step keys and defaults equal the Rust overlay notice text', () => {
      expect(OVERLAY_STEP_KEYS).toEqual(OVERLAY_STEP_TEXT)
    })
  })
  describe('overlay exit notice (261105-ast)', () => {
    const exitState = (seq: unknown) => ({
      '3205720': { runner: 'steam', appName: '3205720', exitNotice: { seq } }
    })
    const BODY =
      "The game exited within 30 seconds with the Steam overlay on. If this is a crash and keeps happening, try turning the overlay off in this game's settings: Run > Steam overlay."

    it('shows the title and the exact body in a status toast with its own dismiss', () => {
      storeState = exitState(3)
      const out = render()
      expect(statuses(out)).toHaveLength(1)
      expect(text(out)).toBe(`Game closed soon after starting ${BODY}`)
      expect(
        find(out, (e) => e.props.icon === faTriangleExclamation)
      ).toBeDefined()
      expect(
        find(out, (e) => typeof e.props.onClick === 'function')
      ).toBeDefined()
    })

    it('same seq does not re-show after dismissal; a higher seq does', () => {
      storeState = exitState(3)
      expect(exit(dismiss(render()))).toBeNull()
      storeState = exitState(3)
      expect(render()).toBeNull()
      storeState = exitState(4)
      expect(render()).not.toBeNull()
    })

    it('stacks with overlay and engine notices, three statuses', () => {
      storeState = {
        '3205720': {
          runner: 'steam',
          appName: '3205720',
          launchNotice: { reason: 'cx-expired', seq: 1 },
          overlayNotice: { step: 'env', seq: 2 },
          exitNotice: { seq: 3 }
        }
      }
      const out = render()
      expect(statuses(out)).toHaveLength(3)
      expect(text(out)).toContain('Game closed soon after starting')
      expect(text(out)).toContain('Steam overlay unavailable')
      expect(text(out)).toContain('CrossOver trial expired')
    })

    it('waits for focus, then auto-hides after 8 s', () => {
      env.focused = false
      storeState = exitState(3)
      render()
      jest.advanceTimersByTime(20000)
      const waiting = render()
      expect(cls(toast(waiting))).toContain('steamEngineLaunchNotice--waiting')
      expect(cls(toast(waiting))).not.toContain('--leaving')
      env.focused = true
      fire('focus')
      expect(cls(toast(render()))).not.toContain('--waiting')
      jest.advanceTimersByTime(7999)
      expect(cls(toast(render()))).not.toContain('--leaving')
      jest.advanceTimersByTime(1)
      expect(cls(toast(render()))).toContain('--leaving')
    })

    it('hover pauses the countdown', () => {
      storeState = exitState(3)
      const out = render()
      toast(out)?.props.onMouseEnter?.()
      const hovered = render()
      expect(cls(toast(hovered))).toContain('steamEngineLaunchNotice--paused')
      jest.advanceTimersByTime(20000)
      expect(cls(toast(render()))).not.toContain('--leaving')
    })

    it('removes listeners and timers on unmount', () => {
      env.focused = false
      storeState = exitState(3)
      render()
      expect(focusListeners.focus).toHaveLength(1)
      unmount()
      expect(focusListeners.focus).toHaveLength(0)
      expect(focusListeners.visibilitychange).toHaveLength(0)
    })

    it('renders nothing for a non-number seq', () => {
      storeState = exitState('3')
      expect(render()).toBeNull()
    })
  })
})

describe('launch deadline notice (61-27, WR-02)', () => {
  const deadlineState = (
    seq: unknown,
    extra: Record<string, unknown> = {}
  ) => ({
    legendary_Quail: {
      runner: 'legendary',
      appName: 'Quail',
      deadlineNotice: { title: 'Quail', seconds: 180, seq, ...extra }
    }
  })
  const BODY =
    "GameLib couldn't confirm that Quail started within 180 seconds. It has not been stopped. If it is stuck, stop it from its game page and check the launch log (Settings > Logs)."

  it('shows the title and body in a status toast with its own dismiss', () => {
    storeState = deadlineState(4)
    const out = render()
    expect(statuses(out)).toHaveLength(1)
    expect(text(out)).toBe(`Couldn't confirm the game started ${BODY}`)
    expect(
      find(out, (e) => e.props.icon === faTriangleExclamation)
    ).toBeDefined()
    expect(
      find(out, (e) => typeof e.props.onClick === 'function')
    ).toBeDefined()
  })

  it('same seq does not re-show after dismissal; a higher seq does', () => {
    storeState = deadlineState(4)
    expect(exit(dismiss(render()))).toBeNull()
    storeState = deadlineState(4)
    expect(render()).toBeNull()
    storeState = deadlineState(5)
    expect(render()).not.toBeNull()
  })

  it('renders nothing for a malformed notice', () => {
    storeState = deadlineState('4')
    expect(render()).toBeNull()
    storeState = deadlineState(6, { title: 7 })
    expect(render()).toBeNull()
    storeState = deadlineState(7, { seconds: '180' })
    expect(render()).toBeNull()
  })

  it('waits while GameLib is not in front, then auto-hides', () => {
    env.focused = false
    storeState = deadlineState(4)
    render()
    jest.advanceTimersByTime(20000)
    const waiting = render()
    expect(cls(toast(waiting))).toContain('steamEngineLaunchNotice--waiting')
    expect(cls(toast(waiting))).not.toContain('--leaving')
    env.focused = true
    fire('focus')
    expect(cls(toast(render()))).not.toContain('--waiting')
    jest.advanceTimersByTime(8000)
    expect(cls(toast(render()))).toContain('--leaving')
  })
})

describe('SteamEngineLaunchNotice request slot (quick 261106-pvk)', () => {
  const req = (over: Record<string, unknown> = {}) => ({
    appId: '203160',
    title: '7 Days to Die',
    kind: 'install-not-started',
    seq: 1,
    ...over
  })

  it('renders the install give-up sentence in a role=status slot', () => {
    requestState = req()
    const out = render()
    expect(toast(out)).toBeDefined()
    expect(text(out)).toBe(
      "7 Days to Die Steam didn't start the install. Make sure Steam is signed in, then try again."
    )
    expect(find(out, (e) => e.props.icon === faRightToBracket)).toBeDefined()
  })

  it('renders the uninstall sentence for uninstall-not-started', () => {
    requestState = req({ kind: 'uninstall-not-started' })
    expect(text(render())).toBe(
      "7 Days to Die Steam didn't uninstall 7 Days to Die. If you cancelled, nothing was changed. Otherwise, make sure Steam is signed in, then try again."
    )
  })

  it.each([
    [
      { kind: 'uninstall-refused-running', title: 'WazHack' },
      'WazHack WazHack is running. Quit it, then uninstall again.'
    ],
    [
      { kind: 'uninstall-steam-error', code: 2, title: 'WazHack' },
      "WazHack Steam couldn't uninstall WazHack (error 2)."
    ],
    [
      { kind: 'uninstall-check-failed', title: 'WazHack' },
      "WazHack Couldn't check whether WazHack is running, so it was not uninstalled. Try again."
    ],
    [
      { kind: 'uninstall-refused-installing', title: 'WazHack' },
      'WazHack Another operation is running for WazHack, so it was not uninstalled. Try again when that finishes.'
    ],
    [
      { kind: 'uninstall-refused-bottle-contents', title: 'WazHack' },
      "WazHack The Steam bridge install of WazHack was not removed. GameLib found something new in its bottle, or couldn't check all of it. Uninstall again to see what it found."
    ],
    [
      { kind: 'uninstall-refused-unfinished', title: 'WazHack' },
      'WazHack WazHack has an unfinished download or update, so it was not uninstalled. Finish it first, then uninstall again.'
    ],
    [
      { kind: 'uninstall-refused-unverified', title: 'WazHack' },
      "WazHack GameLib couldn't confirm WazHack's install folder is safe to remove, so nothing was deleted."
    ],
    [
      { kind: 'verify-helper-failed', title: 'WazHack' },
      "WazHack GameLib's Steam helper failed while verifying WazHack, so Steam was asked to verify it instead."
    ],
    [
      { kind: 'uninstall-failed', title: 'WazHack' },
      "WazHack Couldn't finish uninstalling WazHack. Some files may remain; try uninstalling again."
    ],
    [
      { kind: 'adopt-restart-game-running', title: 'Dota 2' },
      'Dota 2 Quit the game running in Steam, then try again to finish setting up Dota 2.'
    ],
    [
      { kind: 'adopt-restart-busy', title: 'Dota 2' },
      'Dota 2 Steam is busy with a GameLib sign-in. Try again in a moment.'
    ],
    [
      { kind: 'adopt-restart-quit-timeout', title: 'Dota 2' },
      "Dota 2 Steam didn't quit, so Dota 2 couldn't be set up. Quit Steam and try again."
    ],
    [
      { kind: 'direct-launch-failed', title: 'Legends of Aethereus' },
      'Legends of Aethereus Could not launch Legends of Aethereus without Steam.'
    ],
    [
      { kind: 'direct-launch-needs-steam', title: 'Avernum 6' },
      'Avernum 6 Avernum 6 closed right after starting without Steam, so it probably needs the Steam app. If Launch without Steam is on for this game, turn it off in its settings: Run > Launch without Steam.'
    ],
    [
      { kind: 'stop-not-permitted', title: 'Avernum 6' },
      "Avernum 6 Avernum 6 is still running. GameLib isn't allowed to stop it, so quit it from the game itself."
    ],
    [
      { kind: 'uninstall-failed', title: '' },
      "Steam Couldn't finish uninstalling Steam. Some files may remain; try uninstalling again."
    ],
    [
      { kind: 'uninstall-refused-running', title: '' },
      'Steam Steam is running. Quit it, then uninstall again.'
    ],
    [
      {
        kind: 'uninstall-bottle-left',
        title: 'WazHack',
        bottle: 'GameLibSteamBridge-730'
      },
      'WazHack The bottle GameLibSteamBridge-730 of WazHack could not be deleted. You can delete it yourself. It is here: ~/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-730'
    ],
    [
      {
        kind: 'uninstall-bottle-kept',
        title: 'WazHack',
        bottle: 'GameLibSteamBridge-730'
      },
      "WazHack GameLib kept the bottle GameLibSteamBridge-730 of WazHack, because it holds something that was not in the list you confirmed, or GameLib couldn't check all of it. Look inside it here: ~/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-730"
    ]
  ])('renders refusal notice %j', (over, expected) => {
    requestState = req(over)
    expect(text(render())).toBe(expected)
  })

  // The one place the user learns that a bottle is still there, so it does not hide itself.
  it.each(['uninstall-bottle-left', 'uninstall-bottle-kept'])(
    'keeps %s until it is dismissed',
    (kind) => {
      requestState = req({ kind, bottle: 'GameLibSteamBridge-730' })
      const out = render()
      expect(toast(out)).toBeDefined()
      expect(
        find(out, (e) => cls(e).includes('steamEngineLaunchNoticeBar'))
      ).toBeUndefined()
    }
  )

  it.each(['direct-launch-failed', 'direct-launch-needs-steam'])(
    'renders %s with the warning icon and no action button',
    (kind) => {
      requestState = req({ kind, title: 'Avernum 6' })
      const out = render()
      expect(
        find(out, (e) => e.props.icon === faTriangleExclamation)
      ).toBeDefined()
      expect(
        find(out, (e) => e.props.icon === faRightToBracket)
      ).toBeUndefined()
      expect(
        find(out, (e) => cls(e).includes('noticeStackAction'))
      ).toBeUndefined()
    }
  )

  it('renders launch-steam-other-account with the sign-in icon and no action', () => {
    requestState = req({ kind: 'launch-steam-other-account', title: 'WazHack' })
    const out = render()
    expect(text(out)).toBe(
      "WazHack WazHack doesn't seem to have started: Steam is signed in to a different account than GameLib. Switch accounts in Steam, then press Play again."
    )
    expect(find(out, (e) => e.props.icon === faRightToBracket)).toBeDefined()
    expect(
      find(out, (e) => cls(e).includes('noticeStackAction'))
    ).toBeUndefined()
  })

  it.each([
    [
      'launch-steam-updating',
      'WazHack Steam is updating WazHack. Press Play when the update finishes.',
      faHourglassHalf
    ],
    [
      'launch-not-started',
      "WazHack WazHack doesn't seem to have started. Check Steam for a message, then press Play again.",
      faTriangleExclamation
    ]
  ])(
    'renders %s with its icon, no action button and the normal countdown',
    (kind, expected, icon) => {
      requestState = req({ kind, title: 'WazHack' })
      const out = render()
      expect(text(out)).toBe(expected)
      expect(find(out, (e) => e.props.icon === icon)).toBeDefined()
      expect(
        find(out, (e) => e.props.icon === faRightToBracket)
      ).toBeUndefined()
      expect(
        find(out, (e) => cls(e).includes('noticeStackAction'))
      ).toBeUndefined()
      expect(
        find(out, (e) => cls(e).includes('steamEngineLaunchNoticeBar'))
      ).toBeDefined()
      jest.advanceTimersByTime(8000)
      expect(cls(toast(render()))).toContain('noticeStackToast--leaving')
    }
  )

  describe('Phase 81 D-05: Launch without Steam on a refused Play restart', () => {
    const adopt = (over: Record<string, unknown> = {}) =>
      req({
        appId: '570',
        title: 'Dota 2',
        kind: 'adopt-restart-game-running',
        launchWithoutSteam: true,
        ...over
      })
    const actionOf = (out: ReactNode) =>
      find(out, (e) => cls(e).includes('noticeStackAction'))
    const launchOnce = jest.fn()
    beforeEach(() => {
      launchOnce.mockReset().mockResolvedValue(true)
      ;(
        globalThis as unknown as { window: Record<string, unknown> }
      ).window.api = { steamLaunchWithoutSteamOnce: launchOnce }
    })

    it('shows the button for an adopt-restart kind whose verdict applies', () => {
      requestState = adopt()
      const out = render()
      expect(text(actionOf(out))).toBe('Launch without Steam')
      expect(cls(actionOf(out))).toContain('steamEngineLaunchNoticeAction')
    })

    it.each([
      ['the verdict does not apply', adopt({ launchWithoutSteam: false })],
      ['the flag is absent', adopt({ launchWithoutSteam: undefined })],
      [
        'the kind is not an adopt-restart kind',
        adopt({ kind: 'uninstall-failed' })
      ]
    ])('hides the button when %s', (_name, state) => {
      requestState = state
      expect(actionOf(render())).toBeUndefined()
    })

    it('clicking it calls steamLaunchWithoutSteamOnce once with the appId and starts the leave', () => {
      requestState = adopt()
      const out = render()
      actionOf(out)?.props.onClick?.()
      expect(launchOnce).toHaveBeenCalledTimes(1)
      expect(launchOnce).toHaveBeenCalledWith('570')
      const leaving = render()
      expect(cls(toast(leaving))).toContain('noticeStackToast--leaving')
      // A second click on the leaving notice does nothing.
      actionOf(leaving)?.props.onClick?.()
      expect(launchOnce).toHaveBeenCalledTimes(1)
    })
  })

  // 90.5-18, D-12 case (a): Steam started the game and GameLib turned the setting off.
  describe('90.5 D-12: the took-over notice', () => {
    const took = (over: Record<string, unknown> = {}) =>
      req({
        appId: '264160',
        title: 'WazHack',
        kind: 'direct-launch-exit-steam-took-over',
        turnedOff: true,
        ...over
      })
    const actionOf = (out: ReactNode) =>
      find(out, (e) => cls(e).includes('noticeStackAction'))
    const logError = jest.fn()
    beforeEach(() => {
      mockUndoSet.mockReset().mockResolvedValue(true)
      logError.mockReset()
      ;(
        globalThis as unknown as { window: Record<string, unknown> }
      ).window.api = { logError }
    })

    it('turned off: names the game, says so, and carries one Undo action', () => {
      requestState = took()
      const out = render()
      expect(text(out)).toContain(
        'WazHack Steam started WazHack, so Launch without Steam is now off for this game.'
      )
      expect(text(actionOf(out))).toBe('Undo')
    })

    it('clicking Undo writes on for that game once and starts the leave', () => {
      requestState = took()
      const out = render()
      actionOf(out)?.props.onClick?.()
      expect(mockUndoSet).toHaveBeenCalledTimes(1)
      expect(mockUndoSet).toHaveBeenCalledWith('264160', true)
      const leaving = render()
      expect(cls(toast(leaving))).toContain('noticeStackToast--leaving')
      actionOf(leaving)?.props.onClick?.()
      expect(mockUndoSet).toHaveBeenCalledTimes(1)
    })

    it('an Undo that answers false logs one line naming the app id only', async () => {
      mockUndoSet.mockResolvedValue(false)
      requestState = took()
      actionOf(render())?.props.onClick?.()
      await Promise.resolve()
      await Promise.resolve()
      expect(logError).toHaveBeenCalledTimes(1)
      const line = String(logError.mock.calls[0]?.[0])
      expect(line).toContain('264160')
      expect(line).not.toContain('WazHack')
    })

    it('an Undo that rejects logs once too', async () => {
      mockUndoSet.mockRejectedValue(new Error('C:\\secret\\path'))
      requestState = took()
      actionOf(render())?.props.onClick?.()
      await Promise.resolve()
      await Promise.resolve()
      expect(logError).toHaveBeenCalledTimes(1)
      expect(String(logError.mock.calls[0]?.[0])).not.toContain('secret')
    })

    it('turned off false: the failed copy and no action', () => {
      requestState = took({ turnedOff: false })
      const out = render()
      expect(text(out)).toContain(
        "Steam started WazHack, but GameLib couldn't turn off Launch without Steam for it. Turn it off in its settings: Run > Launch without Steam."
      )
      expect(actionOf(out)).toBeUndefined()
    })
  })

  it('falls back to the title Steam when the title is empty', () => {
    requestState = req({ title: '' })
    expect(text(render())).toMatch(/^Steam Steam didn't start the install/)
  })

  it('renders nothing for an unknown kind (T-pvk-01)', () => {
    requestState = req({ kind: '<script>' })
    expect(render()).toBeNull()
  })

  it('shows once per seq: dismiss removes it, same seq stays gone, higher seq returns', () => {
    requestState = req()
    const leaving = dismiss(render())
    expect(cls(toast(leaving))).toContain('noticeStackToast--leaving')
    expect(jest.mocked(useSuppressStoreEmbedWhile).mock.calls.at(-1)).toEqual([
      true
    ])
    expect(exit(leaving)).toBeNull()
    expect(jest.mocked(useSuppressStoreEmbedWhile).mock.calls.at(-1)).toEqual([
      false
    ])
    requestState = req()
    expect(render()).toBeNull()
    requestState = req({ seq: 2 })
    expect(text(render())).toContain('7 Days to Die')
  })

  it('freezes the countdown until GameLib is in front, then auto-hides after 8s', () => {
    env.focused = false
    requestState = req()
    const waiting = render()
    expect(cls(toast(waiting))).toContain('steamEngineLaunchNotice--waiting')
    jest.advanceTimersByTime(20000)
    expect(cls(toast(render()))).toContain('--waiting')
    expect(cls(toast(render()))).not.toContain('--leaving')
    env.focused = true
    fire('focus')
    expect(cls(toast(render()))).not.toContain('--waiting')
    jest.advanceTimersByTime(8000)
    expect(cls(toast(render()))).toContain('noticeStackToast--leaving')
  })
})

// debug bridged-launch-steam-signed-out: the bridged Play's "Waiting for Steam"
// hold, moved off notify() (a macOS system notification nobody saw) onto the
// request slot. Persistent: no countdown, retracted by `bridge-wait-end`.
describe('SteamEngineLaunchNotice bridge wait notice', () => {
  const wait = (over: Record<string, unknown> = {}) => ({
    appId: '3205720',
    title: 'Schedule I',
    kind: 'bridge-wait-steam-not-signed-in',
    seq: 1,
    ...over
  })
  const end = (over: Record<string, unknown> = {}) =>
    wait({ kind: 'bridge-wait-end', seq: 2, ...over })
  // Any other request notice, for the same game unless told otherwise.
  const req = (over: Record<string, unknown> = {}) => ({
    appId: '3205720',
    title: 'Schedule I',
    kind: 'install-not-started',
    seq: 1,
    ...over
  })
  const barOf = (out: ReactNode) =>
    find(out, (e) => cls(e).includes('steamEngineLaunchNoticeBar'))
  const embedHeld = () =>
    jest.mocked(useSuppressStoreEmbedWhile).mock.calls.at(-1)?.[0]

  it('shows the signing-in wait with the hourglass, the title and the signing-in body', () => {
    requestState = wait()
    const out = render()
    expect(toast(out)).toBeDefined()
    expect(text(out)).toBe(
      'Waiting for Steam Waiting for Steam to finish signing in. The game will launch once it has.'
    )
    expect(find(out, (e) => e.props.icon === faHourglassHalf)).toBeDefined()
    expect(embedHeld()).toBe(true)
  })

  it('shows the Steam-not-running wording for the other cause', () => {
    requestState = wait({ kind: 'bridge-wait-steam-not-running' })
    expect(text(render())).toBe(
      'Waiting for Steam Starting Steam. The game will launch once Steam has signed in.'
    )
  })

  it('has no countdown hairline and a dismiss button', () => {
    requestState = wait()
    const out = render()
    expect(barOf(out)).toBeUndefined()
    expect(
      find(out, (e) => cls(e).includes('noticeStackDismiss'))
    ).toBeDefined()
  })

  it('does not auto-hide: still up after the 60 s hold budget and a minute more', () => {
    requestState = wait()
    render()
    jest.advanceTimersByTime(120_000)
    const out = render()
    expect(toast(out)).toBeDefined()
    expect(cls(toast(out))).not.toContain('noticeStackToast--leaving')
  })

  it('bridge-wait-end for the same game starts the leave, then removes it and frees the embed', () => {
    requestState = wait()
    render()
    requestState = end()
    const leaving = render()
    expect(cls(toast(leaving))).toContain('noticeStackToast--leaving')
    expect(exit(leaving)).toBeNull()
    expect(embedHeld()).toBe(false)
  })

  it('bridge-wait-end for a different game leaves the wait notice up', () => {
    requestState = wait()
    render()
    requestState = end({ appId: '570' })
    const out = render()
    expect(cls(toast(out))).not.toContain('noticeStackToast--leaving')
    expect(text(out)).toContain('Waiting for Steam')
  })

  it('an older or equal bridge-wait-end seq is ignored', () => {
    requestState = wait({ seq: 5 })
    render()
    requestState = end({ seq: 5 })
    expect(cls(toast(render()))).not.toContain('noticeStackToast--leaving')
  })

  it('bridge-wait-end shows nothing when no wait notice is on screen', () => {
    requestState = end()
    expect(render()).toBeNull()
  })

  it('bridge-wait-end does not retract a different notice for the same game', () => {
    requestState = req({ appId: '3205720', kind: 'install-not-started' })
    render()
    requestState = end({ appId: '3205720' })
    const out = render()
    expect(cls(toast(out))).not.toContain('noticeStackToast--leaving')
    expect(text(out)).toContain("Steam didn't start the install")
  })

  it('bridge-wait-end after a manual dismiss does not bring the notice back', () => {
    requestState = wait()
    const out = render()
    expect(exit(dismiss(out))).toBeNull()
    requestState = end()
    expect(render()).toBeNull()
  })

  it('bridge-wait-end drops a wait notice that is still queued behind a leaving one', () => {
    requestState = req({ appId: '3205720', kind: 'install-not-started' })
    render()
    requestState = wait({ seq: 2 })
    const leaving = render()
    // The install notice is leaving and the wait notice is queued, not shown.
    expect(cls(toast(leaving))).toContain('noticeStackToast--leaving')
    requestState = end({ seq: 3 })
    render()
    expect(exit(render())).toBeNull()
  })

  it('a queued wait notice is promoted when nothing retracts it', () => {
    requestState = req({ appId: '3205720', kind: 'install-not-started' })
    render()
    requestState = wait({ seq: 2 })
    const out = exit(render())
    expect(text(out)).toContain('Waiting for Steam')
  })

  it('a newer request notice replaces the wait notice through its exit', () => {
    requestState = wait()
    render()
    requestState = req({
      appId: '3205720',
      kind: 'direct-launch-failed',
      seq: 2
    })
    const out = exit(render())
    expect(text(out)).toContain('Could not launch Schedule I without Steam.')
    expect(barOf(out)).toBeDefined()
  })
})

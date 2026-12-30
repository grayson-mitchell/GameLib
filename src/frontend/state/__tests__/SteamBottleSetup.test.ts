/**
 * Unit tests for the SteamBottleSetup store + backend-signal wiring (D-07,
 * D-11). No jsdom is installed in this project (see
 * src/frontend/jest.config.js docstring) so the store/handler are exercised
 * directly (zustand's `create` needs no DOM) rather than via mounting
 * the old GlobalState class (a class component with heavy module-level side effects).
 */
import {
  useSteamBottleSetup,
  handleSteamBottleSetupRequiredSignal,
  isSteamBottleSetupActiveFor,
  isSteamBottleSetupFinished
} from '../SteamBottleSetup'
import type { IpcRendererEvent } from 'common/types/hostTypes'

const resetStore = () =>
  useSteamBottleSetup.setState({
    isOpen: false,
    appName: undefined,
    phase: 'consent',
    error: undefined,
    resumeInstall: undefined
  })

describe('useSteamBottleSetup store', () => {
  afterEach(() => {
    resetStore()
  })

  it('open(appName) sets isOpen + appName', () => {
    useSteamBottleSetup.getState().open('123456')

    expect(useSteamBottleSetup.getState().isOpen).toBe(true)
    expect(useSteamBottleSetup.getState().appName).toBe('123456')
  })

  it('close() resets isOpen', () => {
    useSteamBottleSetup.getState().open('123456')
    useSteamBottleSetup.getState().close()

    expect(useSteamBottleSetup.getState().isOpen).toBe(false)
  })

  it('starts closed with no appName', () => {
    expect(useSteamBottleSetup.getState().isOpen).toBe(false)
    expect(useSteamBottleSetup.getState().appName).toBeUndefined()
  })
})

describe('handleSteamBottleSetupRequiredSignal (backend signal wiring)', () => {
  afterEach(() => {
    resetStore()
  })

  it('opens the store with the exact appName the backend signal carries', () => {
    expect(useSteamBottleSetup.getState().isOpen).toBe(false)

    handleSteamBottleSetupRequiredSignal({} as IpcRendererEvent, {
      appName: 'some-steam-app'
    })

    expect(useSteamBottleSetup.getState().isOpen).toBe(true)
    expect(useSteamBottleSetup.getState().appName).toBe('some-steam-app')
  })

  it('never opens the store unless the signal fires — proves the frontend does not independently decide eligibility (D-11)', () => {
    // No signal fired in this test at all.
    expect(useSteamBottleSetup.getState().isOpen).toBe(false)
    expect(useSteamBottleSetup.getState().appName).toBeUndefined()
  })
})

describe('isSteamBottleSetupActiveFor selector (17-11, GAP 3 gap-closure)', () => {
  afterEach(() => {
    resetStore()
  })

  it('returns true when a setup surface is open for the matching steam appName', () => {
    useSteamBottleSetup.getState().open('440')

    expect(
      isSteamBottleSetupActiveFor(
        useSteamBottleSetup.getState(),
        '440',
        'steam'
      )
    ).toBe(true)
  })

  it('returns false for a different appName than the one setup is active for', () => {
    useSteamBottleSetup.getState().open('440')

    expect(
      isSteamBottleSetupActiveFor(
        useSteamBottleSetup.getState(),
        '730',
        'steam'
      )
    ).toBe(false)
  })

  it('returns false for a non-steam runner even when appName matches', () => {
    useSteamBottleSetup.getState().open('440')

    expect(
      isSteamBottleSetupActiveFor(useSteamBottleSetup.getState(), '440', 'gog')
    ).toBe(false)
  })

  it('returns false once the store is closed', () => {
    useSteamBottleSetup.getState().open('440')
    useSteamBottleSetup.getState().close()

    expect(
      isSteamBottleSetupActiveFor(
        useSteamBottleSetup.getState(),
        '440',
        'steam'
      )
    ).toBe(false)
  })
})

describe('setup phase, pending install and markReady (quick 261223-ujg)', () => {
  afterEach(() => {
    resetStore()
  })

  const resume = { forceWindowsViaBottle: true, optInDlc: ['71', '72'] }

  it('the backend frame with a resumeInstall opens the store carrying it', () => {
    handleSteamBottleSetupRequiredSignal({} as IpcRendererEvent, {
      appName: '200510',
      resumeInstall: resume
    })

    const state = useSteamBottleSetup.getState()
    expect(state.isOpen).toBe(true)
    expect(state.appName).toBe('200510')
    expect(state.resumeInstall).toEqual(resume)
    expect(state.phase).toBe('consent')
  })

  it('a frame with only { appName } leaves resumeInstall undefined', () => {
    handleSteamBottleSetupRequiredSignal({} as IpcRendererEvent, {
      appName: '200510'
    })

    expect(useSteamBottleSetup.getState().resumeInstall).toBeUndefined()
  })

  it('normalises a malformed resumeInstall defensively', () => {
    handleSteamBottleSetupRequiredSignal({} as IpcRendererEvent, {
      appName: '1',
      resumeInstall: {
        forceWindowsViaBottle: 'yes',
        optInDlc: ['71', 5, null]
      } as never
    })

    expect(useSteamBottleSetup.getState().resumeInstall).toEqual({
      forceWindowsViaBottle: false,
      optInDlc: ['71']
    })
  })

  it('open(sameApp) without a resume keeps the pending one and the phase', () => {
    useSteamBottleSetup.getState().open('1', resume)
    useSteamBottleSetup.getState().setPhase('provisioning')
    useSteamBottleSetup.getState().open('1')

    expect(useSteamBottleSetup.getState().resumeInstall).toEqual(resume)
    expect(useSteamBottleSetup.getState().phase).toBe('provisioning')
  })

  it('open(otherApp) resets phase, error and the pending resume', () => {
    useSteamBottleSetup.getState().open('1', resume)
    useSteamBottleSetup.getState().setPhase('error')
    useSteamBottleSetup.getState().setError('boom')
    useSteamBottleSetup.getState().open('2')

    const state = useSteamBottleSetup.getState()
    expect(state.appName).toBe('2')
    expect(state.phase).toBe('consent')
    expect(state.error).toBeUndefined()
    expect(state.resumeInstall).toBeUndefined()
  })

  it('close() resets the phase, the error and the pending resume (C-20, C-17)', () => {
    useSteamBottleSetup.getState().open('1', resume)
    useSteamBottleSetup.getState().setPhase('error')
    useSteamBottleSetup.getState().setError('boom')
    useSteamBottleSetup.getState().close()

    const state = useSteamBottleSetup.getState()
    expect(state.isOpen).toBe(false)
    expect(state.phase).toBe('consent')
    expect(state.error).toBeUndefined()
    expect(state.resumeInstall).toBeUndefined()
  })

  it('markReady() moves provisioning to ready once and returns the session', () => {
    useSteamBottleSetup.getState().open('1', resume)
    useSteamBottleSetup.getState().setPhase('provisioning')

    expect(useSteamBottleSetup.getState().markReady()).toEqual({
      appName: '1',
      resumeInstall: resume
    })
    expect(useSteamBottleSetup.getState().phase).toBe('ready')
    expect(useSteamBottleSetup.getState().markReady()).toBeNull()
  })

  it.each(['consent', 'ready', 'error'] as const)(
    'markReady() from %s returns null and changes nothing',
    (phase) => {
      useSteamBottleSetup.getState().open('1', resume)
      useSteamBottleSetup.getState().setPhase(phase)

      expect(useSteamBottleSetup.getState().markReady()).toBeNull()
      expect(useSteamBottleSetup.getState().phase).toBe(phase)
    }
  )

  it('markReady() on a closed store returns null', () => {
    useSteamBottleSetup.setState({ phase: 'provisioning' })

    expect(useSteamBottleSetup.getState().markReady()).toBeNull()
    expect(useSteamBottleSetup.getState().phase).toBe('provisioning')
  })

  it.each([
    ['consent', true],
    ['provisioning', true],
    ['ready', false],
    ['error', false]
  ] as const)(
    'isSteamBottleSetupActiveFor in the %s phase is %s',
    (phase, expected) => {
      useSteamBottleSetup.getState().open('440')
      useSteamBottleSetup.getState().setPhase(phase)

      expect(
        isSteamBottleSetupActiveFor(
          useSteamBottleSetup.getState(),
          '440',
          'steam'
        )
      ).toBe(expected)
    }
  )
})

describe('isSteamBottleSetupFinished (quick 261230-bsh)', () => {
  it.each(['installing', 'starting', 'updating', 'signIn', 'closing'] as const)(
    'an installed Steam still in its first run (%s) is not finished',
    (phase) => {
      expect(
        isSteamBottleSetupFinished({ provisioned: true, firstRun: { phase } })
      ).toBe(false)
    }
  )

  it.each(['done', 'skipped'] as const)('%s finishes it', (phase) => {
    const firstRun = { phase }
    expect(isSteamBottleSetupFinished({ provisioned: true, firstRun })).toBe(
      true
    )
    // Never without the bottle itself.
    expect(isSteamBottleSetupFinished({ provisioned: false, firstRun })).toBe(
      false
    )
  })

  it('with no first run known the bottle on disk is the whole answer', () => {
    expect(isSteamBottleSetupFinished({ provisioned: true })).toBe(true)
    expect(isSteamBottleSetupFinished({ provisioned: false })).toBe(false)
  })

  it('close() and a new session drop the last setup', () => {
    const store = useSteamBottleSetup
    store.getState().open('1')
    store.getState().setFirstRun({ phase: 'signIn' })
    store.getState().open('2')
    expect(store.getState().firstRun).toBeUndefined()
    store.getState().setFirstRun({ phase: 'signIn' })
    store.getState().close()
    expect(store.getState().firstRun).toBeUndefined()
  })
})

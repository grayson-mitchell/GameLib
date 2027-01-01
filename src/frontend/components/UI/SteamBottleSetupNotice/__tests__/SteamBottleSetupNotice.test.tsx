/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'

import i18next from 'i18next'
import { initReactI18next } from 'react-i18next'
import { MemoryRouter } from 'react-router-dom'
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import { AppNoticeStack } from 'frontend/components/UI/NoticeStack'
import { StoreEmbedSuppressionProvider } from 'frontend/components/UI/NavShell/StoreEmbedSuppressionContext'
import { PHASE_FALLBACK_MS } from 'frontend/components/UI/NoticeStack/noticeSlot'
import { useSteamBottleSetup } from 'frontend/state/SteamBottleSetup'
import type { SteamBottleSetupPhase } from 'frontend/state/SteamBottleSetup'
import type { SteamBottleFirstRun } from 'common/types/steam'

void i18next.use(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

const resetStore = () =>
  useSteamBottleSetup.setState({
    isOpen: false,
    appName: undefined,
    phase: 'consent',
    error: undefined,
    firstRun: undefined,
    resumeInstall: undefined
  })

afterEach(() => {
  cleanup()
  resetStore()
  jest.useRealTimers()
})

const mountStack = () =>
  render(
    <MemoryRouter>
      <StoreEmbedSuppressionProvider>
        <AppNoticeStack />
      </StoreEmbedSuppressionProvider>
    </MemoryRouter>
  )

const RESUME = { forceWindowsViaBottle: true, optInDlc: ['71'] }

const openAt = (
  phase: SteamBottleSetupPhase,
  opts: {
    resume?: boolean
    error?: string
    firstRun?: SteamBottleFirstRun
  } = {}
) =>
  act(() =>
    useSteamBottleSetup.setState({
      isOpen: true,
      appName: '200510',
      phase,
      error: opts.error,
      firstRun: opts.firstRun,
      resumeInstall: opts.resume ? RESUME : undefined
    })
  )

const toastText = (container: HTMLElement) =>
  container.querySelector('.noticeStack .steamBottleSetupNotice')?.textContent

const INSTALLER_BODY =
  'GameLib is installing Steam in its own bottle. This takes a minute or two.'
const CONTINUE_LINE = 'GameLib continues your install once Steam is in place.'
const FIRST_PLAY =
  'The first time you play, Steam updates itself and asks you to sign in. That can take a few minutes. Use the same Steam account as in GameLib.'

describe('SteamBottleSetupNotice', () => {
  it('renders nothing while the store is closed or at the consent step', () => {
    const { container } = mountStack()
    expect(container.querySelector('.steamBottleSetupNotice')).toBeNull()
    openAt('consent', { resume: true })
    expect(container.querySelector('.steamBottleSetupNotice')).toBeNull()
  })

  it('provisioning with an install waiting: installer body, continue line, one Cancel install button that drops the install', () => {
    const { container } = mountStack()
    openAt('provisioning', { resume: true })
    expect(toastText(container)).toBe(
      `Setting up Steam${INSTALLER_BODY}${CONTINUE_LINE}Cancel install`
    )
    expect(screen.queryByRole('button', { name: 'Dismiss' })).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Cancel install' }))
    const state = useSteamBottleSetup.getState()
    expect(state.isOpen).toBe(false)
    expect(state.resumeInstall).toBeUndefined()
  })

  it('provisioning with no install waiting: no continue line, the button reads Close', () => {
    const { container } = mountStack()
    openAt('provisioning')
    expect(toastText(container)).toBe(`Setting up Steam${INSTALLER_BODY}Close`)
    fireEvent.click(screen.getByRole('button', { name: 'Close' }))
    expect(useSteamBottleSetup.getState().isOpen).toBe(false)
  })

  it('ready with an install resumed: title and body agree, and no installer instructions remain', () => {
    const { container } = mountStack()
    openAt('provisioning', { resume: true })
    openAt('ready', { resume: true })
    const text = toastText(container)
    expect(text).toBe(
      `Steam is readySteam is installed in its bottle. GameLib has started your install.${FIRST_PLAY}`
    )
    expect(text).not.toMatch(/untick/i)
    expect(text).not.toMatch(/Run Steam/)
    expect(text).not.toMatch(/GameLib will start Steam/)
  })

  it('ready with nothing to resume: the idle body, and the X closes the store', () => {
    const { container } = mountStack()
    openAt('ready')
    expect(toastText(container)).toBe(
      `Steam is readySteam is installed in its bottle. Windows Steam games can now install and play.${FIRST_PLAY}`
    )
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }))
    expect(useSteamBottleSetup.getState().isOpen).toBe(false)
  })

  it.each<[SteamBottleFirstRun, string]>([
    [{ phase: 'installing' }, INSTALLER_BODY],
    [{ phase: 'starting' }, 'Steam is starting for the first time.'],
    [
      { phase: 'updating', percent: 45 },
      'Steam is downloading its update: 45%'
    ],
    [
      { phase: 'updating' },
      'Steam is installing its update. It restarts by itself.'
    ],
    [
      { phase: 'signIn' },
      'Sign in to Steam in the window that opened. Use the same Steam account as in GameLib.'
    ],
    [
      { phase: 'closing' },
      'You are signed in. GameLib is closing Steam to finish the setup.'
    ]
  ])('provisioning says what the setup is doing: %j', (firstRun, body) => {
    const { container } = mountStack()
    openAt('provisioning', { firstRun })
    expect(toastText(container)).toBe(`Setting up Steam${body}Close`)
    // The bar is there only while there is a download to measure.
    const bar = screen.queryByRole('progressbar')
    expect(bar?.getAttribute('aria-valuenow')).toBe(
      firstRun.percent === undefined ? undefined : String(firstRun.percent)
    )
  })

  it('ready after a sign-in does not say one is still ahead; a skipped one does', () => {
    const { container } = mountStack()
    openAt('ready', { firstRun: { phase: 'done' } })
    expect(toastText(container)).toBe(
      'Steam is readySteam is installed in its bottle. Windows Steam games can now install and play.'
    )
    openAt('ready', { firstRun: { phase: 'skipped' } })
    expect(toastText(container)).toContain(FIRST_PLAY)
  })

  it('error: the store error text, Try again returns to the consent step with the store open, the X closes', () => {
    const { container } = mountStack()
    openAt('error', { error: 'CrossOver is missing', resume: true })
    expect(toastText(container)).toBe(
      'Steam setup stoppedCrossOver is missingTry again'
    )
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }))
    const state = useSteamBottleSetup.getState()
    expect(state.isOpen).toBe(true)
    expect(state.phase).toBe('consent')
    expect(state.resumeInstall).toEqual(RESUME)
  })

  it('error X closes the store', () => {
    mountStack()
    openAt('error', { error: 'boom' })
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }))
    expect(useSteamBottleSetup.getState().isOpen).toBe(false)
  })

  it('sits inside the one .noticeStack region', () => {
    const { container } = mountStack()
    openAt('provisioning')
    expect(
      container.querySelector('.noticeStack .steamBottleSetupNotice')
    ).not.toBeNull()
    expect(
      container.querySelector(
        '.noticeStack > .noticeStackItems > .noticeStackSlot'
      )
    ).not.toBeNull()
  })

  it('no phase says GameLib will start Steam itself', () => {
    const { container } = mountStack()
    for (const phase of ['provisioning', 'ready', 'error'] as const) {
      openAt(phase, { resume: true, error: 'x' })
      expect(toastText(container)).not.toMatch(/start Steam itself/)
    }
  })

  it('stays with no timer, keeps its text through the exit, then leaves after a close', () => {
    jest.useFakeTimers()
    const { container } = mountStack()
    openAt('provisioning', { resume: true })
    act(() => {
      jest.advanceTimersByTime(60_000)
    })
    expect(container.querySelector('.steamBottleSetupNotice')).not.toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Cancel install' }))
    // The store has reset, but the toast still reads what it showed while it leaves.
    expect(toastText(container)).toContain('Setting up Steam')
    act(() => {
      jest.advanceTimersByTime(PHASE_FALLBACK_MS + 1)
    })
    act(() => {
      jest.advanceTimersByTime(PHASE_FALLBACK_MS + 1)
    })
    expect(container.querySelector('.noticeStackSlot')).toBeNull()
  })
})

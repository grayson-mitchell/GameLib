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
import { useHumbleRefreshFailedNotice } from 'frontend/state/HumbleRefreshFailedNotice'
import useAuthState from 'frontend/state/authState'

void i18next.use(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

const refreshedAt = (syncedAt?: number | null) =>
  useAuthState.setState({ humble: { syncedAt } })

afterEach(() => {
  cleanup()
  refreshedAt(null)
  useHumbleRefreshFailedNotice.setState({ visible: false, seq: 0 })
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

const TITLE = "Couldn't refresh your Humble library"
const BODY =
  'Showing the data from your last successful refresh. Try again in a moment.'
const BODY_NO_DATA = 'No refresh has succeeded yet. Try again in a moment.'

describe('HumbleRefreshFailedNotice', () => {
  it('shows its text and a dismiss button in the one notice region', () => {
    refreshedAt(Date.now())
    const { container } = mountStack()
    expect(container.querySelector('.humbleRefreshFailedNotice')).toBeNull()
    act(() => useHumbleRefreshFailedNotice.getState().show())
    const toast = container.querySelector(
      '.noticeStackItems > .noticeStackSlot .humbleRefreshFailedNotice'
    )
    expect(toast?.textContent).toBe(`${TITLE}${BODY}`)
    expect(toast?.getAttribute('role')).toBe('status')
    expect(screen.getByRole('button', { name: 'Dismiss' })).toBeTruthy()
  })

  it.each([
    ['is null', null],
    ['is missing', undefined]
  ])(
    'speaks of no older data when the last successful refresh %s',
    (_name, syncedAt) => {
      refreshedAt(syncedAt)
      const { container } = mountStack()
      act(() => useHumbleRefreshFailedNotice.getState().show())

      expect(
        container.querySelector('.humbleRefreshFailedNotice')?.textContent
      ).toBe(`${TITLE}${BODY_NO_DATA}`)
    }
  )

  it('stays with no timer, then leaves after a dismiss and the exit phases', () => {
    jest.useFakeTimers()
    const { container } = mountStack()
    act(() => useHumbleRefreshFailedNotice.getState().show())
    act(() => {
      jest.advanceTimersByTime(60_000)
    })
    expect(container.querySelector('.humbleRefreshFailedNotice')).not.toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }))
    expect(useHumbleRefreshFailedNotice.getState().visible).toBe(false)
    act(() => {
      jest.advanceTimersByTime(PHASE_FALLBACK_MS + 1)
    })
    act(() => {
      jest.advanceTimersByTime(PHASE_FALLBACK_MS + 1)
    })
    expect(container.querySelector('.noticeStackSlot')).toBeNull()
  })

  it('a second failure re-shows a dismissed notice (the seq changes)', () => {
    jest.useFakeTimers()
    const { container } = mountStack()
    act(() => useHumbleRefreshFailedNotice.getState().show())
    const first = useHumbleRefreshFailedNotice.getState().seq
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }))
    act(() => {
      jest.advanceTimersByTime(PHASE_FALLBACK_MS + 1)
    })
    act(() => {
      jest.advanceTimersByTime(PHASE_FALLBACK_MS + 1)
    })
    expect(container.querySelector('.humbleRefreshFailedNotice')).toBeNull()
    act(() => useHumbleRefreshFailedNotice.getState().show())
    expect(useHumbleRefreshFailedNotice.getState().seq).toBe(first + 1)
    expect(container.querySelector('.humbleRefreshFailedNotice')).not.toBeNull()
  })
})
